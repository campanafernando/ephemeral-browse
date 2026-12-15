//! Single-use HMAC-SHA256 capabilities bound to an origin, a secret ref, an
//! operation and a lease.
//!
//! Wire format: `cap1.<payload-base64url>.<mac-base64url>`, where the payload is
//! the canonical JSON of [`CapabilityBind`] and the MAC is HMAC-SHA256 over
//! `b"rowser-vault-capability-v1" || payload`. Verification checks the
//! signature, the bind fields, the expiry, the lease (active, unexpired, scope
//! permits the operation) and only then spends the `jti` in the replay cache.
//!
//! Capabilities are bearer credentials: [`IssuedCapability`]'s `Debug` is
//! redacted, the token buffer is zeroized on drop, and [`CapabilityKey`]
//! zeroizes itself when the last owner goes away.
//!
//! The legacy relay wire shape (`v1.<payload>.<mac>`, minted by the panel) is
//! still carriage-compatible through [`RelayCapability`], which only validates
//! its shape: its MAC is verified by the panel/relay path, exactly as today.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

use crate::lease::{LeaseError, LeaseRegistry, LeaseScope, Operation};

/// Version prefix on every managed capability.
pub const CAPABILITY_PREFIX: &str = "cap1";
/// Default capability lifetime.
pub const DEFAULT_CAPABILITY_TTL: Duration = Duration::from_secs(60);
/// Capabilities are never valid for longer than this, even if a caller asks.
pub const MAX_CAPABILITY_TTL: Duration = Duration::from_secs(300);
/// Domain separation: the same key never MACs another protocol's payload.
const MAC_CONTEXT: &[u8] = b"rowser-vault-capability-v1";
const KEY_LEN: usize = 32;
const MAC_LEN: usize = 32;
const JTI_LEN: usize = 16;
const MAX_TOKEN_LEN: usize = 2048;
const MAX_PAYLOAD_LEN: usize = 1024;
const MAX_FIELD_LEN: usize = 256;
const DEFAULT_MAX_REPLAY_ENTRIES: usize = 10_000;

type HmacSha256 = Hmac<Sha256>;

/// What a capability is bound to. Every field is compared on verification.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityBind {
    origin: String,
    secret_ref: String,
    operation: Operation,
    lease_id: String,
    exp_unix: u64,
    jti: String,
}

impl fmt::Debug for CapabilityBind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CapabilityBind")
            .field("origin", &self.origin)
            .field("secret_ref", &self.secret_ref)
            .field("operation", &self.operation)
            .field("lease", &"[redacted]")
            .field("exp_unix", &self.exp_unix)
            .field("jti", &"[redacted]")
            .finish()
    }
}

impl CapabilityBind {
    /// Frame origin in canonical `scheme://authority` form.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// Logical secret ref (`vault://...` or the path form) this capability authorizes.
    pub fn secret_ref(&self) -> &str {
        &self.secret_ref
    }

    /// Authorized operation.
    pub fn operation(&self) -> Operation {
        self.operation
    }

    /// Expiry as a Unix timestamp.
    pub fn expires_at(&self) -> u64 {
        self.exp_unix
    }

    /// Truncated SHA-256 of the `jti`, for audit lines (P5-10). The raw
    /// `jti` stays private; only this hash may reach a log.
    pub fn jti_hash(&self) -> String {
        crate::audit::jti_hash(&self.jti)
    }
}

/// The binding a verifier expects. Fields are compared byte-for-byte; normalize
/// origins and refs before calling.
#[derive(Debug, Clone, Copy)]
pub struct CapabilityExpect<'a> {
    /// Frame origin.
    pub origin: &'a str,
    /// Logical secret ref.
    pub secret_ref: &'a str,
    /// Operation the caller is about to perform.
    pub operation: Operation,
}

impl<'a> CapabilityExpect<'a> {
    /// Builds an expectation.
    pub fn new(origin: &'a str, secret_ref: &'a str, operation: Operation) -> Self {
        Self { origin, secret_ref, operation }
    }
}

/// 32-byte HMAC key. `Debug` never prints the bytes; the buffer is zeroized on drop.
pub struct CapabilityKey([u8; KEY_LEN]);

impl Zeroize for CapabilityKey {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for CapabilityKey {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl CapabilityKey {
    /// A fresh key from the system random source.
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        getrandom::fill(&mut bytes).expect("the system random source failed");
        Self(bytes)
    }

    /// A key from fixed bytes (tests, or a key loaded by the deployment).
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for CapabilityKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CapabilityKey([redacted])")
    }
}

/// Mints capabilities for one key. `ttl` is validated once, at construction.
pub struct CapabilityIssuer {
    key: Arc<CapabilityKey>,
    ttl: Duration,
}

impl CapabilityIssuer {
    /// An issuer with a TTL in `1s..=MAX_CAPABILITY_TTL`.
    pub fn new(key: Arc<CapabilityKey>, ttl: Duration) -> Result<Self, CapabilityError> {
        if ttl < Duration::from_secs(1) || ttl > MAX_CAPABILITY_TTL {
            return Err(CapabilityError::TtlOutOfRange { max_seconds: MAX_CAPABILITY_TTL.as_secs() });
        }
        Ok(Self { key, ttl })
    }

    /// The configured TTL.
    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// A verifier sharing this issuer's key and `leases`. Keep one verifier for
    /// the process lifetime: the replay cache lives in it.
    pub fn verifier(&self, leases: Arc<LeaseRegistry>) -> CapabilityVerifier {
        CapabilityVerifier::new(Arc::clone(&self.key), leases)
    }

    /// Mints at the current wall clock.
    pub fn mint_now(&self, expect: &CapabilityExpect<'_>, lease_id: &str) -> Result<IssuedCapability, CapabilityError> {
        self.mint_at(expect, lease_id, unix_now())
    }

    /// Mints as of `now_unix`; tests use this instead of sleeping.
    pub fn mint_at(&self, expect: &CapabilityExpect<'_>, lease_id: &str, now_unix: u64) -> Result<IssuedCapability, CapabilityError> {
        let bind = CapabilityBind {
            origin: expect.origin.to_owned(),
            secret_ref: expect.secret_ref.to_owned(),
            operation: expect.operation,
            lease_id: lease_id.to_owned(),
            exp_unix: now_unix.saturating_add(self.ttl.as_secs()),
            jti: random_jti(),
        };
        if let Some(field) = bind_problem(&bind) {
            return Err(CapabilityError::InvalidBind(field));
        }
        let payload = serde_json::to_vec(&bind).expect("a CapabilityBind always serializes");
        if payload.len() > MAX_PAYLOAD_LEN {
            return Err(CapabilityError::InvalidBind("payload"));
        }
        let mac = sign(self.key.as_bytes(), &payload);
        let token = format!("{CAPABILITY_PREFIX}.{}.{}", URL_SAFE_NO_PAD.encode(&payload), URL_SAFE_NO_PAD.encode(mac));
        Ok(IssuedCapability { token: Zeroizing::new(token), bind })
    }
}

/// A minted capability plus its bind. Never log it: the token is the credential.
pub struct IssuedCapability {
    token: Zeroizing<String>,
    bind: CapabilityBind,
}

impl IssuedCapability {
    /// The wire token.
    pub fn token(&self) -> &str {
        self.token.as_str()
    }

    /// The bind it carries.
    pub fn bind(&self) -> &CapabilityBind {
        &self.bind
    }

    /// Truncated SHA-256 of the minted `jti`, for the audit line (P5-10).
    pub fn jti_hash(&self) -> String {
        self.bind.jti_hash()
    }
}

impl fmt::Debug for IssuedCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedCapability").field("token", &"[redacted]").field("bind", &"[redacted]").finish()
    }
}

/// A capability that passed every check, with the lease scope it used.
pub struct VerifiedCapability {
    bind: CapabilityBind,
    lease_scope: LeaseScope,
}

impl VerifiedCapability {
    /// The verified bind.
    pub fn bind(&self) -> &CapabilityBind {
        &self.bind
    }

    /// Scope of the lease at verification time.
    pub fn lease_scope(&self) -> LeaseScope {
        self.lease_scope
    }

    /// Truncated SHA-256 of the verified `jti`, for the audit line (P5-10).
    pub fn jti_hash(&self) -> String {
        self.bind.jti_hash()
    }
}

impl fmt::Debug for VerifiedCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedCapability")
            .field("origin", &self.bind.origin)
            .field("secret_ref", &self.bind.secret_ref)
            .field("operation", &self.bind.operation)
            .field("lease", &"[redacted]")
            .field("exp_unix", &self.bind.exp_unix)
            .field("jti", &"[redacted]")
            .finish()
    }
}

/// Verifies capabilities once. The replay cache keeps spent `jti`s until they
/// expire; expired entries are purged on every verification. A full cache fails
/// closed instead of evicting a spent `jti`.
pub struct CapabilityVerifier {
    key: Arc<CapabilityKey>,
    leases: Arc<LeaseRegistry>,
    seen: Mutex<HashMap<String, u64>>,
    max_entries: usize,
}

impl CapabilityVerifier {
    /// A verifier for `key` whose capabilities must bind an active lease in `leases`.
    pub fn new(key: Arc<CapabilityKey>, leases: Arc<LeaseRegistry>) -> Self {
        Self { key, leases, seen: Mutex::new(HashMap::new()), max_entries: DEFAULT_MAX_REPLAY_ENTRIES }
    }

    /// Caps the replay cache; a verification that would overflow it fails with
    /// [`CapabilityError::ReplayCacheFull`].
    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = max_entries.max(1);
        self
    }

    /// Verifies at the current wall clock.
    pub fn verify(&self, token: &str, expect: &CapabilityExpect<'_>) -> Result<VerifiedCapability, CapabilityError> {
        self.verify_at(token, expect, unix_now())
    }

    /// Verifies signature, bind, expiry, lease and replay at `now_unix`; on
    /// success the `jti` is spent exactly once.
    pub fn verify_at(&self, token: &str, expect: &CapabilityExpect<'_>, now_unix: u64) -> Result<VerifiedCapability, CapabilityError> {
        if token.trim().is_empty() {
            return Err(CapabilityError::Missing);
        }
        let (payload, mac) = split_token(token)?;
        let mut hmac = HmacSha256::new_from_slice(self.key.as_bytes()).expect("HMAC takes any key length");
        hmac.update(MAC_CONTEXT);
        hmac.update(&payload);
        hmac.verify_slice(&mac).map_err(|_| CapabilityError::BadSignature)?;

        let bind: CapabilityBind = serde_json::from_slice(&payload).map_err(|_| CapabilityError::Malformed("payload is not a capability bind"))?;
        if let Some(field) = bind_problem(&bind) {
            return Err(CapabilityError::Malformed(field));
        }
        if bind.exp_unix <= now_unix {
            return Err(CapabilityError::Expired);
        }
        if bind.origin != expect.origin {
            return Err(CapabilityError::WrongBind { field: "origin" });
        }
        if bind.secret_ref != expect.secret_ref {
            return Err(CapabilityError::WrongBind { field: "secret_ref" });
        }
        if bind.operation != expect.operation {
            return Err(CapabilityError::WrongBind { field: "operation" });
        }
        let lease_scope = self.leases.check(&bind.lease_id, bind.operation, now_unix).map_err(map_lease_error)?;

        let mut seen = self.seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        seen.retain(|_, exp| *exp > now_unix);
        if seen.contains_key(&bind.jti) {
            return Err(CapabilityError::Replayed);
        }
        if seen.len() >= self.max_entries {
            return Err(CapabilityError::ReplayCacheFull);
        }
        seen.insert(bind.jti.clone(), bind.exp_unix);
        Ok(VerifiedCapability { bind, lease_scope })
    }

    /// Spent, unexpired capabilities tracked (diagnostics only; no values).
    pub fn replay_cache_len(&self) -> usize {
        self.seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).len()
    }
}

impl fmt::Debug for CapabilityVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CapabilityVerifier")
            .field("key", &"[redacted]")
            .field("leases", &self.leases)
            .field("replay_entries", &self.replay_cache_len())
            .finish()
    }
}

/// The current relay capability shape (`v1.<payload>.<mac>`), carried as-is.
/// This crate only validates the shape: the panel/relay path still verifies it,
/// so behaviour is byte-for-byte the current one.
pub struct RelayCapability(Zeroizing<String>);

impl RelayCapability {
    /// Validates the legacy shape (prefix, size, no control/space), nothing else.
    pub fn parse(raw: &str) -> Result<Self, CapabilityError> {
        if raw.len() > MAX_TOKEN_LEN || !raw.starts_with("v1.") || raw.chars().any(|ch| ch.is_control() || ch == ' ') {
            return Err(CapabilityError::Malformed("legacy relay capability"));
        }
        Ok(Self(Zeroizing::new(raw.to_owned())))
    }

    /// The opaque capability to forward to the relay.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for RelayCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RelayCapability([redacted])")
    }
}

fn map_lease_error(error: LeaseError) -> CapabilityError {
    match error {
        LeaseError::TtlOutOfRange | LeaseError::Full => CapabilityError::LeaseUnknown,
        LeaseError::Unknown => CapabilityError::LeaseUnknown,
        LeaseError::Expired => CapabilityError::LeaseExpired,
        LeaseError::Revoked => CapabilityError::LeaseRevoked,
        LeaseError::ScopeDenied => CapabilityError::LeaseScopeDenied,
    }
}

/// Capability failures. No variant carries the token, a key or a secret value.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CapabilityError {
    /// No capability was supplied where one is required.
    #[error("a secret capability is required")]
    Missing,
    /// The token shape is wrong.
    #[error("the secret capability is malformed: {0}")]
    Malformed(&'static str),
    /// The MAC did not match.
    #[error("the secret capability signature is invalid")]
    BadSignature,
    /// The capability expired.
    #[error("the secret capability has expired")]
    Expired,
    /// A bound field differs from what the caller expected.
    #[error("the secret capability is bound to a different {field}")]
    WrongBind {
        /// Field name.
        field: &'static str,
    },
    /// The `jti` was already spent.
    #[error("the secret capability was already used")]
    Replayed,
    /// The replay cache is at capacity.
    #[error("the secret capability replay cache is full")]
    ReplayCacheFull,
    /// The bound lease is not known.
    #[error("the capability lease is unknown")]
    LeaseUnknown,
    /// The bound lease expired.
    #[error("the capability lease has expired")]
    LeaseExpired,
    /// The bound lease was revoked.
    #[error("the capability lease was revoked")]
    LeaseRevoked,
    /// The lease scope does not permit the operation.
    #[error("the capability lease does not permit this operation")]
    LeaseScopeDenied,
    /// The configured TTL is out of range.
    #[error("the capability ttl must be between 1 and {max_seconds} seconds")]
    TtlOutOfRange {
        /// Maximum accepted TTL.
        max_seconds: u64,
    },
    /// A bind field is empty or too long.
    #[error("a capability bind field is invalid: {0}")]
    InvalidBind(&'static str),
}

/// Current Unix time in whole seconds.
pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

fn sign(key: &[u8], payload: &[u8]) -> [u8; MAC_LEN] {
    let mut hmac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    hmac.update(MAC_CONTEXT);
    hmac.update(payload);
    hmac.finalize().into_bytes().into()
}

fn random_jti() -> String {
    let mut bytes = [0u8; JTI_LEN];
    getrandom::fill(&mut bytes).expect("the system random source failed");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// `Some(field)` when a bind field is empty or too long.
fn bind_problem(bind: &CapabilityBind) -> Option<&'static str> {
    for (field, value) in [("origin", &bind.origin), ("secret_ref", &bind.secret_ref), ("lease_id", &bind.lease_id), ("jti", &bind.jti)] {
        if value.is_empty() || value.chars().count() > MAX_FIELD_LEN {
            return Some(field);
        }
    }
    None
}

fn split_token(token: &str) -> Result<(Vec<u8>, Vec<u8>), CapabilityError> {
    if token.len() > MAX_TOKEN_LEN {
        return Err(CapabilityError::Malformed("token is too long"));
    }
    let mut parts = token.split('.');
    let prefix = parts.next().unwrap_or_default();
    let payload_part = parts.next().ok_or(CapabilityError::Malformed("token needs three dot-separated parts"))?;
    let mac_part = parts.next().ok_or(CapabilityError::Malformed("token needs three dot-separated parts"))?;
    if parts.next().is_some() {
        return Err(CapabilityError::Malformed("token needs three dot-separated parts"));
    }
    if prefix != CAPABILITY_PREFIX {
        return Err(CapabilityError::Malformed("unknown token version"));
    }
    if payload_part.is_empty() || mac_part.is_empty() {
        return Err(CapabilityError::Malformed("token parts must not be empty"));
    }
    let payload = URL_SAFE_NO_PAD.decode(payload_part).map_err(|_| CapabilityError::Malformed("payload is not base64url"))?;
    let mac = URL_SAFE_NO_PAD.decode(mac_part).map_err(|_| CapabilityError::Malformed("mac is not base64url"))?;
    if payload.is_empty() || payload.len() > MAX_PAYLOAD_LEN {
        return Err(CapabilityError::Malformed("payload has the wrong size"));
    }
    if mac.len() != MAC_LEN {
        return Err(CapabilityError::Malformed("mac has the wrong size"));
    }
    Ok((payload, mac))
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::thread;

    use super::*;

    const ORIGIN: &str = "https://app.example";
    const REF: &str = "vault://team/app/password";

    fn issuer_and_leases() -> (CapabilityIssuer, Arc<LeaseRegistry>) {
        let issuer = CapabilityIssuer::new(Arc::new(CapabilityKey::from_bytes([7u8; 32])), Duration::from_secs(30)).unwrap();
        (issuer, Arc::new(LeaseRegistry::new()))
    }

    fn expect<'a>(origin: &'a str, reference: &'a str, operation: Operation) -> CapabilityExpect<'a> {
        CapabilityExpect::new(origin, reference, operation)
    }

    #[test]
    fn capability_mints_and_verifies_a_bound_single_use_token() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::Write, Duration::from_secs(60), 100).unwrap();
        let verifier = issuer.verifier(Arc::clone(&leases));
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Write), lease.id(), 100).unwrap();
        assert!(!format!("{issued:?}").contains(issued.token()));
        assert!(!format!("{issued:?}").contains(lease.id()));
        let bind_debug = format!("{:?}", issued.bind());
        assert!(!bind_debug.contains(lease.id()), "{bind_debug}");
        assert!(!bind_debug.contains(&issued.bind().jti), "{bind_debug}");
        let verified = verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Write), 101).unwrap();
        assert_eq!(verified.bind().origin(), ORIGIN);
        assert_eq!(verified.bind().secret_ref(), REF);
        assert_eq!(verified.bind().operation(), Operation::Write);
        assert_eq!(verified.lease_scope(), LeaseScope::Write);
        assert_eq!(verifier.replay_cache_len(), 1);
    }

    #[test]
    fn capability_without_a_token_is_refused() {
        let (issuer, leases) = issuer_and_leases();
        let verifier = issuer.verifier(leases);
        assert_eq!(verifier.verify_at("", &expect(ORIGIN, REF, Operation::Read), 100).unwrap_err(), CapabilityError::Missing);
        assert_eq!(verifier.verify_at("   ", &expect(ORIGIN, REF, Operation::Read), 100).unwrap_err(), CapabilityError::Missing);
    }

    #[test]
    fn capability_replay_is_refused() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let verifier = issuer.verifier(leases);
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        assert!(verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Read), 101).is_ok());
        assert_eq!(verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Read), 101).unwrap_err(), CapabilityError::Replayed);
    }

    #[test]
    fn capability_concurrent_replay_lets_exactly_one_thread_win() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let verifier = Arc::new(issuer.verifier(leases));
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let verifier = Arc::clone(&verifier);
            let barrier = Arc::clone(&barrier);
            let token = Zeroizing::new(issued.token().to_string());
            handles.push(thread::spawn(move || {
                barrier.wait();
                verifier.verify_at(token.as_str(), &expect(ORIGIN, REF, Operation::Read), 101)
            }));
        }
        let results: Vec<_> = handles.into_iter().map(|handle| handle.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1, "{results:?}");
        assert_eq!(results.iter().filter(|result| matches!(result, Err(CapabilityError::Replayed))).count(), 1, "{results:?}");
    }

    #[test]
    fn capability_wrong_origin_ref_and_operation_are_refused() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let verifier = issuer.verifier(leases);
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        assert_eq!(
            verifier.verify_at(issued.token(), &expect("https://evil.example", REF, Operation::Read), 101).unwrap_err(),
            CapabilityError::WrongBind { field: "origin" }
        );
        assert_eq!(
            verifier.verify_at(issued.token(), &expect(ORIGIN, "vault://team/app/other", Operation::Read), 101).unwrap_err(),
            CapabilityError::WrongBind { field: "secret_ref" }
        );
        assert_eq!(
            verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Write), 101).unwrap_err(),
            CapabilityError::WrongBind { field: "operation" }
        );
    }

    #[test]
    fn capability_expiry_is_refused() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(600), 100).unwrap();
        let verifier = issuer.verifier(leases);
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        assert_eq!(verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Read), 130).unwrap_err(), CapabilityError::Expired);
    }

    #[test]
    fn capability_lease_scope_is_enforced() {
        let (issuer, leases) = issuer_and_leases();
        let write_lease = leases.grant(LeaseScope::Write, Duration::from_secs(60), 100).unwrap();
        let read_lease = leases.grant(LeaseScope::Read, Duration::from_secs(60), 100).unwrap();
        let all_lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let verifier = issuer.verifier(Arc::clone(&leases));

        let write_cap = issuer.mint_at(&expect(ORIGIN, REF, Operation::Write), write_lease.id(), 100).unwrap();
        assert!(verifier.verify_at(write_cap.token(), &expect(ORIGIN, REF, Operation::Write), 101).is_ok());

        let read_on_write = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), write_lease.id(), 100).unwrap();
        assert_eq!(verifier.verify_at(read_on_write.token(), &expect(ORIGIN, REF, Operation::Read), 101).unwrap_err(), CapabilityError::LeaseScopeDenied);

        let write_on_read = issuer.mint_at(&expect(ORIGIN, REF, Operation::Write), read_lease.id(), 100).unwrap();
        assert_eq!(verifier.verify_at(write_on_read.token(), &expect(ORIGIN, REF, Operation::Write), 101).unwrap_err(), CapabilityError::LeaseScopeDenied);

        for operation in [Operation::Read, Operation::Write] {
            let cap = issuer.mint_at(&expect(ORIGIN, REF, operation), all_lease.id(), 100).unwrap();
            assert!(verifier.verify_at(cap.token(), &expect(ORIGIN, REF, operation), 101).is_ok());
        }
    }

    #[test]
    fn capability_revoked_and_released_leases_are_refused() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let verifier = issuer.verifier(Arc::clone(&leases));
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        assert!(leases.revoke(lease.id(), 101));
        assert_eq!(verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Read), 102).unwrap_err(), CapabilityError::LeaseRevoked);

        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        assert!(leases.release(&lease));
        assert_eq!(verifier.verify_at(issued.token(), &expect(ORIGIN, REF, Operation::Read), 102).unwrap_err(), CapabilityError::LeaseUnknown);
    }

    #[test]
    fn capability_tampering_and_shape_errors_are_refused() {
        let (issuer, leases) = issuer_and_leases();
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let verifier = issuer.verifier(leases);
        let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), lease.id(), 100).unwrap();
        let mut tampered = issued.token().as_bytes().to_vec();
        let last = tampered.len() - 1;
        tampered[last] = if tampered[last] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(tampered).unwrap();
        assert!(matches!(
            verifier.verify_at(&tampered, &expect(ORIGIN, REF, Operation::Read), 101).unwrap_err(),
            CapabilityError::BadSignature | CapabilityError::Malformed(_)
        ));
        assert!(matches!(verifier.verify_at("cap1.not-base64.zzz", &expect(ORIGIN, REF, Operation::Read), 101).unwrap_err(), CapabilityError::Malformed(_)));
        assert!(matches!(verifier.verify_at("v1.a.b", &expect(ORIGIN, REF, Operation::Read), 101).unwrap_err(), CapabilityError::Malformed(_)));
    }

    #[test]
    fn capability_ttl_is_bounded() {
        let key = Arc::new(CapabilityKey::generate());
        assert!(CapabilityIssuer::new(key.clone(), Duration::ZERO).is_err());
        assert!(CapabilityIssuer::new(key.clone(), MAX_CAPABILITY_TTL + Duration::from_secs(1)).is_err());
        assert!(CapabilityIssuer::new(key, Duration::from_secs(30)).is_ok());
    }

    #[test]
    fn capability_debug_and_legacy_passthrough_are_redacted() {
        let key = CapabilityKey::generate();
        assert_eq!(format!("{key:?}"), "CapabilityKey([redacted])");
        let legacy = RelayCapability::parse("v1.dGVzdC1wYXlsb2Fk.dGVzdC1zaWc").unwrap();
        assert_eq!(legacy.as_str(), "v1.dGVzdC1wYXlsb2Fk.dGVzdC1zaWc");
        assert_eq!(format!("{legacy:?}"), "RelayCapability([redacted])");
        assert!(RelayCapability::parse("").is_err());
        assert!(RelayCapability::parse("v2.a.b").is_err());
        assert!(RelayCapability::parse("v1.a b").is_err());
    }
}
