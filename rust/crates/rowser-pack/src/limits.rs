//! Separate semaphores for the three scarce resources of a Pack:
//! Raptor processes, browser contexts/tabs, and in-flight CDP commands.
//!
//! Each resource has its own [`PackLimiters`] slot with RAII permits
//! ([`RaptorPermit`], [`ContextPermit`], [`CdpPermit`]): the permit is
//! released on drop, including error and panic paths. Acquisition is
//! cancel-aware (a cancelled hunt token stops waiting) and `try_*`
//! variants fail fast with a typed [`LimitError::Full`] instead of
//! blocking, which keeps backpressure explicit and deadlock-free: callers
//! always acquire in the order raptors -> contexts -> CDP.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use rowser_raptor::CancellationToken;

/// Which scarce resource a limit applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LimitResource {
    /// Raptor processes (one actor == one process lifetime).
    Raptors,
    /// Browser contexts/tabs owned by live Raptors.
    Contexts,
    /// CDP commands in flight.
    CdpInflight,
}

impl LimitResource {
    /// Stable lowercase label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Raptors => "raptors",
            Self::Contexts => "contexts",
            Self::CdpInflight => "cdp_inflight",
        }
    }
}

impl std::fmt::Display for LimitResource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Typed limiter failures. `Full` is backpressure (try-acquire), `Cancelled`
/// means the caller's token fired while waiting, `Closed` means the
/// semaphore itself was closed (never in production paths here, but kept
/// typed so no `unwrap` hides it), and `Invalid` is a configuration error.
#[derive(Debug, thiserror::Error)]
pub enum LimitError {
    /// A limit was zero (or otherwise unusable) at configuration time.
    #[error("invalid limit for {resource}: {value}")]
    Invalid {
        /// Resource whose limit is invalid.
        resource: LimitResource,
        /// Offending value.
        value: usize,
    },
    /// Try-acquire found no free slot.
    #[error("{resource} limit reached (max {max})")]
    Full {
        /// Exhausted resource.
        resource: LimitResource,
        /// Configured maximum.
        max: usize,
    },
    /// The cancellation token fired while waiting for a slot.
    #[error("limit wait cancelled")]
    Cancelled,
    /// The semaphore was closed while waiting.
    #[error("limiters closed")]
    Closed,
}

/// Configuration for the three independent semaphores. Every limit must be
/// at least 1; use [`PackLimits::validate`] before constructing limiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackLimits {
    /// Max live Raptors (processes).
    pub max_raptors: usize,
    /// Max live browser contexts/tabs.
    pub max_contexts: usize,
    /// Max CDP commands in flight at once.
    pub max_cdp_inflight: usize,
}

impl PackLimits {
    /// Defaults: 16 Raptors, 32 contexts, 128 CDP in flight.
    #[must_use]
    pub fn new() -> Self {
        Self {
            max_raptors: 16,
            max_contexts: 32,
            max_cdp_inflight: 128,
        }
    }

    /// Override the Raptor (process) limit.
    #[must_use]
    pub fn with_max_raptors(mut self, max: usize) -> Self {
        self.max_raptors = max;
        self
    }

    /// Override the context/tab limit.
    #[must_use]
    pub fn with_max_contexts(mut self, max: usize) -> Self {
        self.max_contexts = max;
        self
    }

    /// Override the in-flight CDP limit.
    #[must_use]
    pub fn with_max_cdp_inflight(mut self, max: usize) -> Self {
        self.max_cdp_inflight = max;
        self
    }

    /// The maximum for one resource.
    #[must_use]
    pub fn max_for(self, resource: LimitResource) -> usize {
        match resource {
            LimitResource::Raptors => self.max_raptors,
            LimitResource::Contexts => self.max_contexts,
            LimitResource::CdpInflight => self.max_cdp_inflight,
        }
    }

    /// Every limit must be >= 1.
    pub fn validate(self) -> Result<(), LimitError> {
        for resource in [
            LimitResource::Raptors,
            LimitResource::Contexts,
            LimitResource::CdpInflight,
        ] {
            let value = self.max_for(resource);
            if value == 0 {
                return Err(LimitError::Invalid { resource, value });
            }
        }
        Ok(())
    }
}

impl Default for PackLimits {
    fn default() -> Self {
        Self::new()
    }
}

/// Point-in-time occupancy per resource: active holders, waiters queued on
/// the semaphore, and the historical peak. Serialized for telemetry/reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceSnapshot {
    /// Permits currently held.
    pub active: usize,
    /// Acquirers currently waiting.
    pub waiting: usize,
    /// Highest simultaneous holders observed.
    pub peak: usize,
    /// Configured maximum.
    pub max: usize,
}

/// Occupancy snapshot for all three resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitSnapshot {
    /// Raptor process slots.
    pub raptors: ResourceSnapshot,
    /// Browser context/tab slots.
    pub contexts: ResourceSnapshot,
    /// In-flight CDP slots.
    pub cdp_inflight: ResourceSnapshot,
}

/// Atomic counters behind one semaphore.
#[derive(Debug, Default)]
struct ResourceStats {
    active: AtomicUsize,
    waiting: AtomicUsize,
    peak: AtomicUsize,
}

impl ResourceStats {
    fn inc_active(&self) {
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
    }

    fn dec_active(&self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }

    fn snapshot(&self, max: usize) -> ResourceSnapshot {
        ResourceSnapshot {
            active: self.active.load(Ordering::SeqCst),
            waiting: self.waiting.load(Ordering::SeqCst),
            peak: self.peak.load(Ordering::SeqCst),
            max,
        }
    }
}

/// One semaphore plus its counters.
struct Slot {
    semaphore: Arc<Semaphore>,
    stats: Arc<ResourceStats>,
    max: usize,
    resource_kind: LimitResource,
}

impl Slot {
    fn new(max: usize, resource_kind: LimitResource) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max)),
            stats: Arc::new(ResourceStats::default()),
            max,
            resource_kind,
        }
    }

    async fn acquire(
        &self,
        cancel: &CancellationToken,
    ) -> Result<OwnedSemaphorePermit, LimitError> {
        if cancel.is_cancelled() {
            return Err(LimitError::Cancelled);
        }
        self.stats.waiting.fetch_add(1, Ordering::SeqCst);
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(LimitError::Cancelled),
            permit = self.semaphore.clone().acquire_owned() => {
                permit.map_err(|_| LimitError::Closed)
            }
        };
        self.stats.waiting.fetch_sub(1, Ordering::SeqCst);
        let permit = result?;
        self.stats.inc_active();
        Ok(permit)
    }

    fn try_acquire(&self) -> Result<OwnedSemaphorePermit, LimitError> {
        match self.semaphore.clone().try_acquire_owned() {
            Ok(permit) => {
                self.stats.inc_active();
                Ok(permit)
            }
            Err(tokio::sync::TryAcquireError::NoPermits) => Err(LimitError::Full {
                resource: self.resource(),
                max: self.max,
            }),
            Err(tokio::sync::TryAcquireError::Closed) => Err(LimitError::Closed),
        }
    }

    fn resource(&self) -> LimitResource {
        self.resource_kind
    }
}

/// The three independent limiters of a Pack. Cloneable (shared `Arc`s);
/// permits handed out are RAII guards that release on drop.
#[derive(Clone)]
pub struct PackLimiters {
    limits: PackLimits,
    raptors: Arc<Slot>,
    contexts: Arc<Slot>,
    cdp: Arc<Slot>,
}

impl PackLimiters {
    /// Build from validated limits. Zero limits are rejected.
    pub fn new(limits: PackLimits) -> Result<Self, LimitError> {
        limits.validate()?;
        Ok(Self {
            limits,
            raptors: Arc::new(Slot::new(limits.max_raptors, LimitResource::Raptors)),
            contexts: Arc::new(Slot::new(limits.max_contexts, LimitResource::Contexts)),
            cdp: Arc::new(Slot::new(
                limits.max_cdp_inflight,
                LimitResource::CdpInflight,
            )),
        })
    }

    /// The limits this set was built from.
    #[must_use]
    pub fn limits(&self) -> PackLimits {
        self.limits
    }

    /// Occupancy snapshot (active/waiting/peak per resource).
    #[must_use]
    pub fn snapshot(&self) -> LimitSnapshot {
        LimitSnapshot {
            raptors: self.raptors.stats.snapshot(self.limits.max_raptors),
            contexts: self.contexts.stats.snapshot(self.limits.max_contexts),
            cdp_inflight: self.cdp.stats.snapshot(self.limits.max_cdp_inflight),
        }
    }

    /// Wait for a Raptor slot, honouring `cancel`. Held for the Raptor's
    /// whole lifetime.
    pub async fn acquire_raptor(
        &self,
        cancel: &CancellationToken,
    ) -> Result<RaptorPermit, LimitError> {
        let permit = self.raptors.acquire(cancel).await?;
        Ok(RaptorPermit {
            _permit: permit,
            stats: Arc::clone(&self.raptors.stats),
        })
    }

    /// Non-blocking Raptor slot attempt.
    pub fn try_acquire_raptor(&self) -> Result<RaptorPermit, LimitError> {
        Ok(RaptorPermit {
            _permit: self.raptors.try_acquire()?,
            stats: Arc::clone(&self.raptors.stats),
        })
    }

    /// Wait for a context/tab slot, honouring `cancel`.
    pub async fn acquire_context(
        &self,
        cancel: &CancellationToken,
    ) -> Result<ContextPermit, LimitError> {
        let permit = self.contexts.acquire(cancel).await?;
        Ok(ContextPermit {
            _permit: permit,
            stats: Arc::clone(&self.contexts.stats),
        })
    }

    /// Non-blocking context slot attempt.
    pub fn try_acquire_context(&self) -> Result<ContextPermit, LimitError> {
        Ok(ContextPermit {
            _permit: self.contexts.try_acquire()?,
            stats: Arc::clone(&self.contexts.stats),
        })
    }

    /// Wait for an in-flight CDP slot, honouring `cancel`.
    pub async fn acquire_cdp(&self, cancel: &CancellationToken) -> Result<CdpPermit, LimitError> {
        let permit = self.cdp.acquire(cancel).await?;
        Ok(CdpPermit {
            _permit: permit,
            stats: Arc::clone(&self.cdp.stats),
        })
    }

    /// Non-blocking CDP slot attempt.
    pub fn try_acquire_cdp(&self) -> Result<CdpPermit, LimitError> {
        Ok(CdpPermit {
            _permit: self.cdp.try_acquire()?,
            stats: Arc::clone(&self.cdp.stats),
        })
    }
}

macro_rules! permit_type {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        pub struct $name {
            // Held only for its Drop (releases the semaphore slot).
            _permit: OwnedSemaphorePermit,
            stats: Arc<ResourceStats>,
        }

        impl Drop for $name {
            fn drop(&mut self) {
                self.stats.dec_active();
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter
                    .debug_struct(stringify!($name))
                    .field("active", &self.stats.active.load(Ordering::SeqCst))
                    .finish()
            }
        }
    };
}

permit_type!(
    RaptorPermit,
    "RAII Raptor (process) slot. Dropping releases the semaphore permit."
);
permit_type!(
    ContextPermit,
    "RAII browser-context/tab slot. Dropping releases the semaphore permit."
);
permit_type!(
    CdpPermit,
    "RAII in-flight CDP slot. Dropping releases the semaphore permit."
);

#[cfg(test)]
mod tests {
    use super::*;

    fn token() -> CancellationToken {
        CancellationToken::new()
    }

    #[test]
    fn validate_rejects_zero_limits() {
        for limits in [
            PackLimits {
                max_raptors: 0,
                max_contexts: 1,
                max_cdp_inflight: 1,
            },
            PackLimits {
                max_raptors: 1,
                max_contexts: 0,
                max_cdp_inflight: 1,
            },
            PackLimits {
                max_raptors: 1,
                max_contexts: 1,
                max_cdp_inflight: 0,
            },
        ] {
            match limits.validate() {
                Err(LimitError::Invalid { value: 0, .. }) => {}
                other => panic!("expected Invalid(0), got {other:?}"),
            }
            assert!(PackLimiters::new(limits).is_err());
        }
        assert!(PackLimits::new().validate().is_ok());
    }

    #[tokio::test]
    async fn raii_releases_on_drop_and_try_is_typed() {
        let limiters = PackLimiters::new(PackLimits::new().with_max_raptors(2)).expect("limits");
        let first = limiters.try_acquire_raptor().expect("slot 1");
        let _second = limiters.try_acquire_raptor().expect("slot 2");
        match limiters.try_acquire_raptor() {
            Err(LimitError::Full {
                resource: LimitResource::Raptors,
                max: 2,
            }) => {}
            other => panic!("expected typed Full, got {other:?}"),
        }
        assert_eq!(limiters.snapshot().raptors.active, 2);
        assert_eq!(limiters.snapshot().raptors.peak, 2);
        drop(first);
        assert_eq!(limiters.snapshot().raptors.active, 1);
        let _third = limiters.try_acquire_raptor().expect("slot after drop");
        assert_eq!(limiters.snapshot().raptors.active, 2);
    }

    #[tokio::test]
    async fn resources_are_independent() {
        let limiters = PackLimiters::new(
            PackLimits::new()
                .with_max_raptors(1)
                .with_max_contexts(1)
                .with_max_cdp_inflight(1),
        )
        .expect("limits");
        let _raptor = limiters.try_acquire_raptor().expect("raptor");
        let _context = limiters.try_acquire_context().expect("context");
        let _cdp = limiters.try_acquire_cdp().expect("cdp unaffected");
        assert!(matches!(
            limiters.try_acquire_cdp().err(),
            Some(LimitError::Full {
                resource: LimitResource::CdpInflight,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn acquire_is_cancel_aware() {
        let limiters = PackLimiters::new(PackLimits::new().with_max_contexts(1)).expect("limits");
        let _held = limiters.try_acquire_context().expect("held");
        let cancel = token();
        let waiter = cancel.clone();
        let waiting = limiters.clone();
        let handle = tokio::spawn(async move {
            let result = waiting.acquire_context(&waiter).await;
            assert!(matches!(result, Err(LimitError::Cancelled)));
        });
        // Wait until the waiter is actually queued, then cancel it.
        while limiters.snapshot().contexts.waiting == 0 {
            tokio::task::yield_now().await;
        }
        cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("waiter finishes")
            .expect("waiter task ok");
        assert_eq!(limiters.snapshot().contexts.waiting, 0);
        assert_eq!(limiters.snapshot().contexts.active, 1);
    }

    #[tokio::test]
    async fn acquire_blocks_until_release_then_proceeds() {
        let limiters =
            PackLimiters::new(PackLimits::new().with_max_cdp_inflight(1)).expect("limits");
        let held = limiters.acquire_cdp(&token()).await.expect("first permit");
        let waiting = limiters.clone();
        let handle =
            tokio::spawn(async move { waiting.acquire_cdp(&CancellationToken::new()).await });
        while limiters.snapshot().cdp_inflight.waiting == 0 {
            tokio::task::yield_now().await;
        }
        drop(held);
        let permit = tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("waiter finishes")
            .expect("waiter task ok")
            .expect("permit after release");
        drop(permit);
        assert_eq!(limiters.snapshot().cdp_inflight.active, 0);
        assert_eq!(limiters.snapshot().cdp_inflight.peak, 1);
    }
}
