//! Bounded admission gate for heavy Pack work (Raptor slots).
//!
//! A [`PackLimiters`](crate::PackLimiters) semaphore bounds resources but its
//! waiter queue is unbounded: under sustained overload every caller keeps
//! waiting, memory grows and the failure surfaces much later (fork failure,
//! OOM) instead of at the door. [`AdmissionController`] adds the missing
//! policy: at most `max_in_flight` slots are held at once and at most
//! `max_waiters` callers may queue for them; anything beyond is refused with
//! the typed [`AdmissionError::Busy`]. Callers turn that refusal into an
//! explicit answer (the relay returns a tool error before any Raptor spawns).
//!
//! Slots are weighted: a hunt admits `concurrency` slots (one per Raptor it
//! may run at once) and holds them for its whole run, so the sum over
//! admitted hunts never exceeds `max_in_flight` Raptors.
//!
//! Permits are RAII ([`AdmissionPermit`]): dropping one, including on error,
//! cancellation or panic, releases its slots. Waiting is cancel-aware: a
//! cancelled caller leaves the queue (its semaphore waiter is dropped) and
//! returns [`AdmissionError::Cancelled`].

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, TryAcquireError};

use rowser_raptor::CancellationToken;

/// Admission policy: weighted slots in flight and how many callers may wait.
/// `max_in_flight` must be at least 1; `max_waiters` may be 0 (refuse instead
/// of queueing). Fields are public like [`PackLimits`](crate::PackLimits);
/// [`AdmissionController::new`] validates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionLimits {
    /// Slots (for example Raptors) that may be held at once.
    pub max_in_flight: usize,
    /// Callers allowed to wait for a slot; 0 refuses when no slot is free.
    pub max_waiters: usize,
}

impl AdmissionLimits {
    /// Strict default: one slot, no queue. Overload is refused immediately
    /// until the caller configures the capacity it actually has.
    #[must_use]
    pub fn new() -> Self {
        Self { max_in_flight: 1, max_waiters: 0 }
    }

    /// Override the in-flight slot count.
    #[must_use]
    pub fn with_max_in_flight(mut self, max: usize) -> Self {
        self.max_in_flight = max;
        self
    }

    /// Override how many callers may wait.
    #[must_use]
    pub fn with_max_waiters(mut self, max: usize) -> Self {
        self.max_waiters = max;
        self
    }

    /// `max_in_flight` must be at least 1.
    pub fn validate(self) -> Result<(), AdmissionError> {
        if self.max_in_flight == 0 {
            return Err(AdmissionError::Invalid { field: "max_in_flight", value: 0 });
        }
        Ok(())
    }
}

impl Default for AdmissionLimits {
    fn default() -> Self {
        Self::new()
    }
}

/// Typed admission failures. `Busy` is the bounded-queue refusal (overload,
/// answered by the caller), `TooLarge` a request that could never fit,
/// `Cancelled` the caller's token firing while queued, `Closed` a closed
/// semaphore and `Invalid` a configuration or argument error.
#[derive(Debug, thiserror::Error)]
pub enum AdmissionError {
    /// A limit or requested slot count is unusable.
    #[error("invalid admission {field}: {value}")]
    Invalid {
        /// Offending field.
        field: &'static str,
        /// Offending value.
        value: usize,
    },
    /// The request needs more slots than the gate can ever provide.
    #[error("admission request of {requested} slots exceeds the capacity of {max_in_flight}")]
    TooLarge {
        /// Slots requested.
        requested: usize,
        /// Configured in-flight capacity.
        max_in_flight: usize,
    },
    /// No slot was free and the bounded wait queue was already full.
    #[error("admission busy: {max_in_flight} slots in flight and {max_waiters} callers already waiting")]
    Busy {
        /// Configured in-flight capacity.
        max_in_flight: usize,
        /// Configured queue bound.
        max_waiters: usize,
    },
    /// The caller's token fired while waiting.
    #[error("admission wait cancelled")]
    Cancelled,
    /// The gate's semaphore was closed.
    #[error("admission gate closed")]
    Closed,
}

/// Point-in-time admission occupancy, serialized for reports/telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionSnapshot {
    /// Slots currently held.
    pub in_flight: usize,
    /// Callers currently waiting in the bounded queue.
    pub waiters: usize,
    /// Highest simultaneous slot use observed.
    pub peak: usize,
    /// Configured in-flight capacity.
    pub max_in_flight: usize,
    /// Configured queue bound.
    pub max_waiters: usize,
}

/// Atomic counters behind one gate.
#[derive(Debug, Default)]
struct AdmissionStats {
    in_flight: AtomicUsize,
    waiters: AtomicUsize,
    peak: AtomicUsize,
}

impl AdmissionStats {
    fn enter(&self, slots: usize) {
        let now = self.in_flight.fetch_add(slots, Ordering::SeqCst) + slots;
        self.peak.fetch_max(now, Ordering::SeqCst);
    }

    fn leave(&self, slots: usize) {
        self.in_flight.fetch_sub(slots, Ordering::SeqCst);
    }

    fn snapshot(&self, limits: AdmissionLimits) -> AdmissionSnapshot {
        AdmissionSnapshot {
            in_flight: self.in_flight.load(Ordering::SeqCst),
            waiters: self.waiters.load(Ordering::SeqCst),
            peak: self.peak.load(Ordering::SeqCst),
            max_in_flight: limits.max_in_flight,
            max_waiters: limits.max_waiters,
        }
    }
}

/// Weighted, bounded admission gate. Cloneable (shared `Arc`s); permits are
/// RAII guards that release their slots on drop.
#[derive(Clone)]
pub struct AdmissionController {
    limits: AdmissionLimits,
    semaphore: Arc<Semaphore>,
    stats: Arc<AdmissionStats>,
}

impl AdmissionController {
    /// Build from validated limits (`max_in_flight` at least 1).
    pub fn new(limits: AdmissionLimits) -> Result<Self, AdmissionError> {
        limits.validate()?;
        Ok(Self { limits, semaphore: Arc::new(Semaphore::new(limits.max_in_flight)), stats: Arc::new(AdmissionStats::default()) })
    }

    /// Fail-closed gate: one slot, no queue. The fallback for a caller whose
    /// configured limits were somehow rejected.
    #[must_use]
    pub fn strict() -> Self {
        Self {
            limits: AdmissionLimits { max_in_flight: 1, max_waiters: 0 },
            semaphore: Arc::new(Semaphore::new(1)),
            stats: Arc::new(AdmissionStats::default()),
        }
    }

    /// Configured limits.
    #[must_use]
    pub fn limits(&self) -> AdmissionLimits {
        self.limits
    }

    /// Occupancy snapshot (held slots, waiters, peak).
    #[must_use]
    pub fn snapshot(&self) -> AdmissionSnapshot {
        self.stats.snapshot(self.limits)
    }

    /// Wait for `slots` slots, honouring `cancel`. Joins the bounded queue only
    /// when no slot is free and there is room among the waiters; otherwise
    /// returns `Busy` immediately. Held until the permit drops.
    pub async fn admit(&self, slots: usize, cancel: &CancellationToken) -> Result<AdmissionPermit, AdmissionError> {
        self.check_request(slots)?;
        if cancel.is_cancelled() {
            return Err(AdmissionError::Cancelled);
        }
        // Fast path only when nobody is queued, so a newcomer never barges
        // ahead of a waiter (the semaphore itself is FIFO).
        if self.stats.waiters.load(Ordering::SeqCst) == 0 {
            match self.semaphore.clone().try_acquire_many_owned(self.slots_u32(slots)?) {
                Ok(permit) => return Ok(self.permit(permit, slots)),
                Err(TryAcquireError::NoPermits) => {}
                Err(TryAcquireError::Closed) => return Err(AdmissionError::Closed),
            }
        }
        // Exact bound under races: only increment below the limit.
        let joined = self.stats.waiters.try_update(Ordering::SeqCst, Ordering::SeqCst, |waiting| (waiting < self.limits.max_waiters).then_some(waiting + 1));
        if joined.is_err() {
            return Err(AdmissionError::Busy { max_in_flight: self.limits.max_in_flight, max_waiters: self.limits.max_waiters });
        }
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(AdmissionError::Cancelled),
            permit = self.semaphore.clone().acquire_many_owned(self.slots_u32(slots)?) => permit.map_err(|_| AdmissionError::Closed),
        };
        self.stats.waiters.fetch_sub(1, Ordering::SeqCst);
        result.map(|permit| self.permit(permit, slots))
    }

    /// Non-blocking admission: takes the slots if free, else `Busy` (never
    /// queues).
    pub fn try_admit(&self, slots: usize) -> Result<AdmissionPermit, AdmissionError> {
        self.check_request(slots)?;
        match self.semaphore.clone().try_acquire_many_owned(self.slots_u32(slots)?) {
            Ok(permit) => Ok(self.permit(permit, slots)),
            Err(TryAcquireError::NoPermits) => Err(AdmissionError::Busy { max_in_flight: self.limits.max_in_flight, max_waiters: self.limits.max_waiters }),
            Err(TryAcquireError::Closed) => Err(AdmissionError::Closed),
        }
    }

    fn check_request(&self, slots: usize) -> Result<(), AdmissionError> {
        if slots == 0 {
            return Err(AdmissionError::Invalid { field: "slots", value: 0 });
        }
        if slots > self.limits.max_in_flight {
            return Err(AdmissionError::TooLarge { requested: slots, max_in_flight: self.limits.max_in_flight });
        }
        Ok(())
    }

    fn slots_u32(&self, slots: usize) -> Result<u32, AdmissionError> {
        u32::try_from(slots).map_err(|_| AdmissionError::Invalid { field: "slots", value: slots })
    }

    fn permit(&self, permit: OwnedSemaphorePermit, slots: usize) -> AdmissionPermit {
        self.stats.enter(slots);
        AdmissionPermit { _permit: permit, stats: Arc::clone(&self.stats), slots }
    }
}

impl std::fmt::Debug for AdmissionController {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AdmissionController").field("limits", &self.limits).field("snapshot", &self.snapshot()).finish()
    }
}

/// RAII admission permit: dropping it releases its slots.
pub struct AdmissionPermit {
    // Held only for its Drop (releases the semaphore slots).
    _permit: OwnedSemaphorePermit,
    stats: Arc<AdmissionStats>,
    slots: usize,
}

impl AdmissionPermit {
    /// Slots this permit holds.
    #[must_use]
    pub fn slots(&self) -> usize {
        self.slots
    }
}

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        self.stats.leave(self.slots);
    }
}

impl std::fmt::Debug for AdmissionPermit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AdmissionPermit").field("slots", &self.slots).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn token() -> CancellationToken {
        CancellationToken::new()
    }

    fn gate(max_in_flight: usize, max_waiters: usize) -> AdmissionController {
        AdmissionController::new(AdmissionLimits { max_in_flight, max_waiters }).expect("valid limits")
    }

    #[test]
    fn zero_capacity_is_invalid_and_strict_is_one_slot() {
        match AdmissionController::new(AdmissionLimits { max_in_flight: 0, max_waiters: 1 }) {
            Err(AdmissionError::Invalid { field: "max_in_flight", value: 0 }) => {}
            other => panic!("expected Invalid(max_in_flight), got {other:?}"),
        }
        let strict = AdmissionController::strict();
        assert_eq!(strict.limits(), AdmissionLimits { max_in_flight: 1, max_waiters: 0 });
        let _held = strict.try_admit(1).expect("strict slot");
        assert!(matches!(strict.try_admit(1), Err(AdmissionError::Busy { .. })));
    }

    #[test]
    fn try_admit_is_typed_weighted_and_raii_releases() {
        let gate = gate(4, 0);
        let two = gate.try_admit(2).expect("two slots");
        let _two_more = gate.try_admit(2).expect("the rest");
        assert!(matches!(gate.try_admit(1), Err(AdmissionError::Busy { max_in_flight: 4, .. })));
        assert!(matches!(gate.try_admit(5), Err(AdmissionError::TooLarge { requested: 5, max_in_flight: 4 })));
        assert!(matches!(gate.try_admit(0), Err(AdmissionError::Invalid { field: "slots", .. })));
        assert_eq!(gate.snapshot().in_flight, 4);
        assert_eq!(gate.snapshot().peak, 4);
        drop(two);
        assert_eq!(gate.snapshot().in_flight, 2);
        let _again = gate.try_admit(2).expect("released slots are reusable");
        assert_eq!(gate.snapshot().in_flight, 4);
    }

    #[tokio::test]
    async fn waiter_queue_is_bounded_and_rejects_typed() {
        let gate = gate(1, 1);
        let held = gate.admit(1, &token()).await.expect("slot one");
        let queued_gate = gate.clone();
        let queued = tokio::spawn(async move { queued_gate.admit(1, &token()).await.map(|permit| permit.slots()) });
        while gate.snapshot().waiters == 0 {
            tokio::task::yield_now().await;
        }
        // One waiter fits the queue; the next caller is refused, not queued.
        match gate.admit(1, &token()).await {
            Err(AdmissionError::Busy { max_in_flight: 1, max_waiters: 1 }) => {}
            other => panic!("expected typed Busy, got {other:?}"),
        }
        assert_eq!(gate.snapshot().waiters, 1, "the refused caller never joined the queue");
        drop(held);
        let admitted =
            tokio::time::timeout(Duration::from_secs(5), queued).await.expect("waiter finishes").expect("waiter joins").expect("queued caller admitted");
        assert_eq!(admitted, 1);
        let snapshot = gate.snapshot();
        assert_eq!(snapshot.in_flight, 0);
        assert_eq!(snapshot.waiters, 0);
        assert_eq!(snapshot.peak, 1);
    }

    #[tokio::test]
    async fn admit_is_cancel_aware_and_releases_the_queue() {
        let gate = gate(1, 2);
        let held = gate.try_admit(1).expect("held");
        let cancel = token();
        let waiter = cancel.clone();
        let queued_gate = gate.clone();
        let queued = tokio::spawn(async move { queued_gate.admit(1, &waiter).await.map(|permit| permit.slots()) });
        while gate.snapshot().waiters == 0 {
            tokio::task::yield_now().await;
        }
        cancel.cancel();
        let outcome = tokio::time::timeout(Duration::from_secs(5), queued).await.expect("cancelled waiter finishes").expect("waiter joins");
        assert!(matches!(outcome, Err(AdmissionError::Cancelled)), "{outcome:?}");
        assert_eq!(gate.snapshot().waiters, 0);
        assert_eq!(gate.snapshot().in_flight, 1, "the holder keeps its slot");
        drop(held);
        assert_eq!(gate.snapshot().in_flight, 0);
    }

    #[tokio::test]
    async fn already_cancelled_token_never_queues() {
        let gate = gate(1, 1);
        let _held = gate.try_admit(1).expect("held");
        let cancel = token();
        cancel.cancel();
        assert!(matches!(gate.admit(1, &cancel).await, Err(AdmissionError::Cancelled)));
        assert_eq!(gate.snapshot().waiters, 0);
    }

    #[tokio::test]
    async fn zero_waiters_refuses_instead_of_blocking() {
        let gate = gate(2, 0);
        let _held = gate.try_admit(2).expect("all slots");
        let started = std::time::Instant::now();
        assert!(matches!(gate.admit(1, &token()).await, Err(AdmissionError::Busy { .. })));
        assert!(started.elapsed() < Duration::from_secs(1), "a full queue refuses promptly");
    }
}
