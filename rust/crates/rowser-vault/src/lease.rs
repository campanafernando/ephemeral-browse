//! Scoped, expiring leases for capability-bound secret operations.
//!
//! A lease is granted with a scope ([`LeaseScope`]) and a TTL, can be renewed,
//! released by its owner, or revoked by an administrator. Capability
//! verification asks the registry whether the bound lease is still active and
//! whether its scope permits the requested [`Operation`]; a lease that was
//! revoked, released or expired denies.
//!
//! Lease ids are opaque bearer handles: `Debug` redacts them and the registry
//! never logs them. They are not secret values, but they are not printed either.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::time::Duration;

use thiserror::Error;
use zeroize::Zeroizing;

/// Longest accepted lease TTL.
pub const MAX_LEASE_TTL: Duration = Duration::from_secs(3600);
/// Default lease TTL when a caller asks for [`LeaseRegistry::grant_default`].
pub const DEFAULT_LEASE_TTL: Duration = Duration::from_secs(60);
const LEASE_ID_BYTES: usize = 16;
const DEFAULT_MAX_LEASES: usize = 1024;

/// What a lease holder may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseScope {
    /// Read-only operations.
    Read,
    /// Write operations (a fill is a write).
    Write,
    /// Both.
    All,
}

impl LeaseScope {
    /// Whether this scope permits `operation`.
    pub fn permits(self, operation: Operation) -> bool {
        matches!((self, operation), (Self::All, _) | (Self::Read, Operation::Read) | (Self::Write, Operation::Write))
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::All => "all",
        }
    }
}

/// The operation a capability authorizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    /// Read a secret.
    Read,
    /// Write/fill a secret into a page.
    Write,
}

/// Why a lease operation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LeaseError {
    /// TTL outside `1s..=MAX_LEASE_TTL`.
    #[error("lease ttl is out of range")]
    TtlOutOfRange,
    /// No lease with this id is known (released or never granted).
    #[error("lease is unknown")]
    Unknown,
    /// The lease expired.
    #[error("lease has expired")]
    Expired,
    /// The lease was revoked.
    #[error("lease was revoked")]
    Revoked,
    /// The scope does not permit the operation.
    #[error("lease scope does not permit this operation")]
    ScopeDenied,
    /// The registry is at capacity.
    #[error("lease registry is full")]
    Full,
}

#[derive(Clone)]
enum LeaseState {
    Active { scope: LeaseScope, exp_unix: u64 },
    Revoked { exp_unix: u64 },
}

/// A granted lease. `Debug` redacts the id.
pub struct Lease {
    id: Zeroizing<String>,
    scope: LeaseScope,
    exp_unix: u64,
}

impl Lease {
    /// The opaque lease id (a bearer handle: send it only to the capability issuer).
    pub fn id(&self) -> &str {
        self.id.as_str()
    }

    /// Granted scope.
    pub fn scope(&self) -> LeaseScope {
        self.scope
    }

    /// Expiry as a Unix timestamp.
    pub fn expires_at(&self) -> u64 {
        self.exp_unix
    }
}

impl fmt::Debug for Lease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lease")
            .field("id", &"[redacted]")
            .field("scope", &self.scope)
            .field("exp_unix", &self.exp_unix)
            .finish()
    }
}

/// Active and revoked leases, keyed by opaque id. Thread-safe; every check is
/// one lock, so a concurrent revoke cannot slip between "is active" and "use".
pub struct LeaseRegistry {
    inner: Mutex<HashMap<String, LeaseState>>,
    max_entries: usize,
}

impl Default for LeaseRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LeaseRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self { inner: Mutex::new(HashMap::new()), max_entries: DEFAULT_MAX_LEASES }
    }

    /// Cap tracked leases (active plus revoke tombstones). A grant past the cap
    /// fails closed with [`LeaseError::Full`].
    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = max_entries.max(1);
        self
    }

    /// Grants a lease with the default TTL.
    pub fn grant_default(&self, scope: LeaseScope, now_unix: u64) -> Result<Lease, LeaseError> {
        self.grant(scope, DEFAULT_LEASE_TTL, now_unix)
    }

    /// Grants a lease for `ttl`, expiring at `now_unix + ttl`.
    pub fn grant(&self, scope: LeaseScope, ttl: Duration, now_unix: u64) -> Result<Lease, LeaseError> {
        validate_ttl(ttl)?;
        let id = random_lease_id();
        let exp_unix = now_unix.saturating_add(ttl.as_secs());
        let mut inner = self.lock();
        purge_expired(&mut inner, now_unix);
        if inner.len() >= self.max_entries {
            return Err(LeaseError::Full);
        }
        inner.insert(id.clone(), LeaseState::Active { scope, exp_unix });
        Ok(Lease { id: Zeroizing::new(id), scope, exp_unix })
    }

    /// Extends an active lease by `ttl` from `now_unix`. Returns the new expiry.
    pub fn renew(&self, lease: &Lease, ttl: Duration, now_unix: u64) -> Result<u64, LeaseError> {
        validate_ttl(ttl)?;
        let exp_unix = now_unix.saturating_add(ttl.as_secs());
        let mut inner = self.lock();
        purge_expired(&mut inner, now_unix);
        match inner.get_mut(lease.id.as_str()) {
            Some(LeaseState::Active { exp_unix: current, .. }) => {
                *current = exp_unix;
                Ok(exp_unix)
            }
            Some(LeaseState::Revoked { .. }) => Err(LeaseError::Revoked),
            None => Err(LeaseError::Unknown),
        }
    }

    /// Owner-initiated release: the lease is forgotten and later checks deny.
    pub fn release(&self, lease: &Lease) -> bool {
        self.lock().remove(lease.id.as_str()).is_some()
    }

    /// Administrator revocation: keeps a tombstone until expiry so the refusal is
    /// [`LeaseError::Revoked`], not an ambiguous unknown id.
    pub fn revoke(&self, lease_id: &str, now_unix: u64) -> bool {
        let mut inner = self.lock();
        purge_expired(&mut inner, now_unix);
        match inner.get(lease_id).cloned() {
            Some(LeaseState::Active { exp_unix, .. }) => {
                inner.insert(lease_id.to_string(), LeaseState::Revoked { exp_unix });
                true
            }
            Some(LeaseState::Revoked { .. }) | None => false,
        }
    }

    /// Checks that the lease is active, unexpired and permits `operation`.
    pub fn check(&self, lease_id: &str, operation: Operation, now_unix: u64) -> Result<LeaseScope, LeaseError> {
        let mut inner = self.lock();
        // Look the lease up before purging so an expired lease reports `Expired`
        // rather than disappearing into an ambiguous `Unknown`.
        let found = inner.get(lease_id).cloned();
        purge_expired(&mut inner, now_unix);
        match found {
            Some(LeaseState::Active { scope, exp_unix }) => {
                if exp_unix <= now_unix {
                    return Err(LeaseError::Expired);
                }
                if !scope.permits(operation) {
                    return Err(LeaseError::ScopeDenied);
                }
                Ok(scope)
            }
            Some(LeaseState::Revoked { exp_unix }) if exp_unix > now_unix => Err(LeaseError::Revoked),
            Some(LeaseState::Revoked { .. }) | None => Err(LeaseError::Unknown),
        }
    }

    /// Tracked leases (diagnostics only; no ids).
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether the registry tracks nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, LeaseState>> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl fmt::Debug for LeaseRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LeaseRegistry").field("entries", &self.len()).field("max_entries", &self.max_entries).finish()
    }
}

fn validate_ttl(ttl: Duration) -> Result<(), LeaseError> {
    if ttl.is_zero() || ttl > MAX_LEASE_TTL {
        return Err(LeaseError::TtlOutOfRange);
    }
    Ok(())
}

fn purge_expired(leases: &mut HashMap<String, LeaseState>, now_unix: u64) {
    leases.retain(|_, state| match state {
        LeaseState::Active { exp_unix, .. } | LeaseState::Revoked { exp_unix } => *exp_unix > now_unix,
    });
}

fn random_lease_id() -> String {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut bytes = [0u8; LEASE_ID_BYTES];
    getrandom::fill(&mut bytes).expect("the system random source failed");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Lease scope names, for audit lines that must not carry ids.
pub fn scope_name(scope: LeaseScope) -> &'static str {
    scope.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lease_scope_permits_only_its_operations() {
        assert!(LeaseScope::Read.permits(Operation::Read));
        assert!(!LeaseScope::Read.permits(Operation::Write));
        assert!(LeaseScope::Write.permits(Operation::Write));
        assert!(!LeaseScope::Write.permits(Operation::Read));
        assert!(LeaseScope::All.permits(Operation::Read));
        assert!(LeaseScope::All.permits(Operation::Write));
    }

    #[test]
    fn lease_grant_check_expire_and_debug_redaction() {
        let registry = LeaseRegistry::new();
        let lease = registry.grant(LeaseScope::Write, Duration::from_secs(30), 100).unwrap();
        let id = lease.id().to_string();
        assert!(!format!("{lease:?}").contains(&id), "{lease:?}");
        assert_eq!(registry.check(&id, Operation::Write, 101).unwrap(), LeaseScope::Write);
        assert_eq!(registry.check(&id, Operation::Read, 101).unwrap_err(), LeaseError::ScopeDenied);
        assert_eq!(registry.check(&id, Operation::Write, 130).unwrap_err(), LeaseError::Expired);
        assert!(registry.is_empty(), "an expired lease is purged");
    }

    #[test]
    fn lease_renew_extends_and_release_denies() {
        let registry = LeaseRegistry::new();
        let lease = registry.grant(LeaseScope::All, Duration::from_secs(10), 100).unwrap();
        assert_eq!(registry.renew(&lease, Duration::from_secs(60), 105).unwrap(), 165);
        assert_eq!(registry.check(lease.id(), Operation::Read, 160).unwrap(), LeaseScope::All);
        assert!(registry.release(&lease));
        assert_eq!(registry.check(lease.id(), Operation::Read, 160).unwrap_err(), LeaseError::Unknown);
        assert!(!registry.release(&lease));
    }

    #[test]
    fn lease_revoke_is_a_tombstone_until_expiry() {
        let registry = LeaseRegistry::new();
        let lease = registry.grant(LeaseScope::Write, Duration::from_secs(30), 100).unwrap();
        assert!(registry.revoke(lease.id(), 110));
        assert_eq!(registry.check(lease.id(), Operation::Write, 111).unwrap_err(), LeaseError::Revoked);
        assert_eq!(registry.renew(&lease, Duration::from_secs(30), 111).unwrap_err(), LeaseError::Revoked);
        assert!(!registry.revoke(lease.id(), 111), "already revoked");
        assert_eq!(registry.check(lease.id(), Operation::Write, 200).unwrap_err(), LeaseError::Unknown);
    }

    #[test]
    fn lease_ttl_and_capacity_are_bounded() {
        let registry = LeaseRegistry::new().with_max_entries(1);
        assert_eq!(registry.grant(LeaseScope::Read, Duration::ZERO, 0).unwrap_err(), LeaseError::TtlOutOfRange);
        assert_eq!(registry.grant(LeaseScope::Read, MAX_LEASE_TTL + Duration::from_secs(1), 0).unwrap_err(), LeaseError::TtlOutOfRange);
        assert!(registry.grant(LeaseScope::Read, Duration::from_secs(1), 0).is_ok());
        assert_eq!(registry.grant(LeaseScope::Read, Duration::from_secs(1), 0).unwrap_err(), LeaseError::Full);
    }
}
