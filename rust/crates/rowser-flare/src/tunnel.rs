//! Ephemeral tunnel lifecycle for one Flare pause.
//!
//! [`Tunnel`] is the RAII owner: dropping it (resolve, timeout, resolver drop, handle drop or actor
//! shutdown) closes the shared flag that every [`TunnelHandle`] observes. Each tunnel also carries a
//! deadline so a supervisor can see how long it may live.
//!
//! RAII only runs while the process lives: a crash or a killed task leaves nothing to drop. Durable
//! expiry therefore needs an owner outside the paused actor. [`TunnelRegistry`] is that hook for a
//! supervisor in the same process: it tracks live tunnels by id, hands out handles and closes the ones
//! whose deadline passed when the supervisor calls [`TunnelRegistry::reap_expired`]. A reaper that
//! survives a process restart stays a supervisor/relay responsibility (see the phase 4 doc).
//!
//! No token, origin credential or page content is stored here: the origin is metadata.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;

/// RAII owner of one ephemeral tunnel. Dropping it closes every handle that shares it.
pub struct Tunnel {
    id: Option<u64>,
    registry: Option<Arc<TunnelRegistry>>,
    closed: Arc<AtomicBool>,
    origin: Arc<str>,
    deadline: Instant,
}

impl Tunnel {
    /// An unregistered tunnel that closes at `deadline`.
    pub fn new(origin: &str, ttl: Duration) -> Self {
        Self { id: None, registry: None, closed: Arc::new(AtomicBool::new(false)), origin: Arc::from(origin), deadline: Instant::now() + ttl }
    }

    /// A cloneable view for the human/supervisor side.
    pub fn handle(&self) -> TunnelHandle {
        TunnelHandle { closed: Arc::clone(&self.closed), origin: Arc::clone(&self.origin), deadline: self.deadline }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn deadline(&self) -> Instant {
        self.deadline
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        if let (Some(id), Some(registry)) = (self.id.take(), self.registry.take()) {
            registry.remove(id);
        }
    }
}

impl fmt::Debug for Tunnel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tunnel").field("origin", &self.origin).field("closed", &self.is_closed()).field("deadline", &self.deadline).finish()
    }
}

/// Shared view of a tunnel. `is_closed` flips when the owning [`Tunnel`] drops or a registry reaps it.
#[derive(Clone)]
pub struct TunnelHandle {
    closed: Arc<AtomicBool>,
    origin: Arc<str>,
    deadline: Instant,
}

impl TunnelHandle {
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// When the tunnel stops being valid, whether or not anything reaped it yet.
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    pub fn is_expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    pub fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
}

impl fmt::Debug for TunnelHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TunnelHandle").field("origin", &self.origin).field("closed", &self.is_closed()).field("deadline", &self.deadline).finish()
    }
}

struct RegistryEntry {
    closed: Arc<AtomicBool>,
    origin: Arc<str>,
    deadline: Instant,
}

#[derive(Default)]
struct RegistryInner {
    next_id: u64,
    live: HashMap<u64, RegistryEntry>,
}

/// Supervisor-side registry of live tunnels with a deadline.
///
/// The registry never spawns a task: the owner of the registry drives [`Self::reap_expired`].
/// Registering returns the [`Tunnel`] owner; when it drops the entry is removed.
#[derive(Default)]
pub struct TunnelRegistry {
    inner: Mutex<RegistryInner>,
}

impl TunnelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Track a tunnel that expires after `ttl`. The returned [`Tunnel`] stays the RAII owner.
    pub fn register(self: &Arc<Self>, origin: &str, ttl: Duration) -> Tunnel {
        let mut inner = self.lock();
        inner.next_id = inner.next_id.wrapping_add(1);
        let id = inner.next_id;
        let closed = Arc::new(AtomicBool::new(false));
        let deadline = Instant::now() + ttl;
        inner.live.insert(id, RegistryEntry { closed: Arc::clone(&closed), origin: Arc::from(origin), deadline });
        Tunnel { id: Some(id), registry: Some(Arc::clone(self)), closed, origin: Arc::from(origin), deadline }
    }

    /// Close and forget every tunnel whose deadline is at or before `now`.
    ///
    /// Returns a handle per reaped tunnel (already closed) so the supervisor can audit the expiry.
    pub fn reap_expired(&self, now: Instant) -> Vec<TunnelHandle> {
        let mut inner = self.lock();
        let expired: Vec<u64> = inner.live.iter().filter(|(_, entry)| entry.deadline <= now).map(|(id, _)| *id).collect();
        let mut reaped = Vec::with_capacity(expired.len());
        for id in expired {
            if let Some(entry) = inner.live.remove(&id) {
                entry.closed.store(true, Ordering::SeqCst);
                reaped.push(TunnelHandle { closed: entry.closed, origin: entry.origin, deadline: entry.deadline });
            }
        }
        reaped
    }

    /// Tunnels currently tracked (open or waiting to be reaped).
    pub fn live(&self) -> usize {
        self.lock().live.len()
    }

    fn remove(&self, id: u64) {
        self.lock().live.remove(&id);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, RegistryInner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl fmt::Debug for TunnelRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TunnelRegistry").field("live", &self.live()).finish()
    }
}
