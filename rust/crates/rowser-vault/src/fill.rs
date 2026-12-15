//! Blind fill engine: resolve once, re-check the target, type without returning.
//!
//! The engine owns the guard order, mirroring `fill_secret`:
//! capability → target identity → resolve **once** → ref↔origin pair binding →
//! registry registration → TOCTOU re-check of frame/document generation and
//! origin on the element actually about to be filled → isolated-world insert.
//!
//! The host ([`BlindFillTarget`]) is the browser-specific half: it reads the
//! live identity, resolves the ref, re-checks the frame, registers the value for
//! output scrubbing and types it in the field's isolated world. The engine never
//! logs and its public result is only `[hidden: N characters]`; no error carries
//! the value.

use async_trait::async_trait;
use thiserror::Error;

use crate::capability::{CapabilityError, CapabilityExpect, CapabilityVerifier, RelayCapability};
use crate::lease::Operation;
use crate::secret::SecretValue;

/// Where a fill is going: the tab, the logical ref and the frame origin.
#[derive(Debug, Clone, Copy)]
pub struct FillRequest<'a> {
    /// Tab the field lives on.
    pub tab: &'a str,
    /// Logical secret ref (`vault://...`).
    pub secret_ref: &'a str,
    /// Frame origin in canonical `https://authority` form.
    pub origin: &'a str,
}

/// The target's live identity, captured before the resolve and compared again
/// before typing. `origin` is the normalized frame origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldIdentity {
    /// Tab the field lives on.
    pub tab: String,
    /// Frame id.
    pub frame: String,
    /// Document generation in that frame.
    pub generation: u64,
    /// Frame origin.
    pub origin: String,
}

/// Opaque handle to the element that was re-checked immediately before the
/// insert. Only the host that produced it can use it.
#[derive(Debug, Clone)]
pub struct FieldHandle {
    identity: FieldIdentity,
}

impl FieldHandle {
    /// The identity this handle was re-checked at.
    pub fn identity(&self) -> &FieldIdentity {
        &self.identity
    }
}

/// A resolved secret plus the exact origins it may be filled into.
pub struct ResolvedFillSecret {
    value: SecretValue,
    origins: Vec<String>,
}

impl ResolvedFillSecret {
    /// Builds a resolved secret; at least one origin is required.
    pub fn new(value: SecretValue, origins: Vec<String>) -> Result<Self, FillError> {
        if value.is_empty() {
            return Err(FillError::EmptySecret);
        }
        if origins.is_empty() {
            return Err(FillError::OriginNotBound);
        }
        Ok(Self { value, origins })
    }

    /// The secret, for the fill only.
    pub fn value(&self) -> &SecretValue {
        &self.value
    }

    /// The origins the ref is bound to.
    pub fn origins(&self) -> &[String] {
        &self.origins
    }
}

impl std::fmt::Debug for ResolvedFillSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedFillSecret").field("value", &self.value).field("origins", &self.origins).finish()
    }
}

/// Which capability path this fill runs. Every variant is explicit so a caller
/// can never silently drop a capability.
#[derive(Clone, Copy)]
pub enum CapabilityGate<'a> {
    /// In-crate HMAC capability, verified before any target read.
    Managed {
        /// Verifier holding the replay cache and leases.
        verifier: &'a CapabilityVerifier,
        /// The token to verify.
        token: &'a str,
    },
    /// Current relay path: the panel/relay verifies the opaque `v1` capability;
    /// this crate only checks its shape and carries it unchanged.
    RelayPassthrough {
        /// The legacy capability.
        capability: &'a str,
    },
    /// Legacy headerless path (capability off).
    Disabled,
}

/// The browser half of a blind fill. Implementations must:
/// - report the live frame/document generation and origin;
/// - resolve the ref exactly once per engine call;
/// - on `recheck`, re-read the frame and enforce the tab/frame allowlist,
///   returning the current identity (the engine compares it with the captured one);
/// - register the value in the tab's secret registry for output scrubbing;
/// - type the value in the field's **isolated world**, never returning it.
#[async_trait]
pub trait BlindFillTarget: Send + Sync {
    /// The live identity now.
    async fn identity(&self) -> Result<FieldIdentity, FillError>;

    /// Resolves the ref once. The returned origins are the ref's binding.
    async fn resolve(&self, reference: &str, origin: &str) -> Result<ResolvedFillSecret, FillError>;

    /// Re-checks the frame/document and the allowlist; returns the current identity.
    async fn recheck(&mut self, expected: &FieldIdentity) -> Result<FieldIdentity, FillError>;

    /// Registers the value in the tab's secret registry (scrub on output).
    async fn register_for_scrub(&self, tab: &str, value: &str) -> Result<(), FillError>;

    /// Types the value in the field's isolated world. Must not return it.
    async fn insert_isolated(&mut self, handle: &FieldHandle, value: &str) -> Result<(), FillError>;
}

/// The only public result of a fill: a marker with the character count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillOutcome {
    filled: String,
}

impl FillOutcome {
    /// The marker, `[hidden: N characters]`.
    pub fn filled(&self) -> &str {
        &self.filled
    }
}

impl std::fmt::Display for FillOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.filled)
    }
}

/// Fill failures. Static reasons only; no variant carries a value, token or URL.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FillError {
    /// The request fields are empty or malformed.
    #[error("the fill request is invalid: {0}")]
    InvalidRequest(&'static str),
    /// The frame origin is not an https origin.
    #[error("the target frame is not an https origin")]
    OriginNotHttps,
    /// The capability path refused.
    #[error("the secret capability was refused")]
    Capability(#[from] CapabilityError),
    /// The target identity does not match the request.
    #[error("the target does not match the requested tab or origin")]
    TargetMismatch,
    /// The target changed between resolve and fill (TOCTOU).
    #[error("the target changed while the secret was being resolved, so nothing was filled")]
    IdentityChanged,
    /// The ref is not bound to this origin.
    #[error("the secret is not bound to this origin, so nothing was filled")]
    OriginNotBound,
    /// The host could not read the target.
    #[error("the target could not be reached")]
    TargetUnavailable,
    /// The registry could not be updated.
    #[error("the secret registry could not be updated")]
    RegistryUnavailable,
    /// The host refused to type the value.
    #[error("the field could not be filled")]
    FillRefused,
    /// The resolved value is empty.
    #[error("the resolved secret is empty")]
    EmptySecret,
}

/// Runs one blind fill and returns only `[hidden: N characters]`.
pub async fn blind_fill<T: BlindFillTarget + ?Sized>(
    target: &mut T,
    request: &FillRequest<'_>,
    gate: CapabilityGate<'_>,
    now_unix: u64,
) -> Result<FillOutcome, FillError> {
    validate_request(request)?;
    match gate {
        CapabilityGate::Managed { verifier, token } => {
            verifier.verify_at(token, &CapabilityExpect::new(request.origin, request.secret_ref, Operation::Write), now_unix)?;
        }
        CapabilityGate::RelayPassthrough { capability } => {
            RelayCapability::parse(capability)?;
        }
        CapabilityGate::Disabled => {}
    }

    let before = target.identity().await?;
    if before.tab != request.tab || !same_origin(&before.origin, request.origin) {
        return Err(FillError::TargetMismatch);
    }

    // Exactly one resolve per call, even if the host retries internally.
    let resolved = target.resolve(request.secret_ref, request.origin).await?;
    if !resolved.origins.iter().any(|bound| same_origin(bound, request.origin)) {
        return Err(FillError::OriginNotBound);
    }

    // Register before the fill attempt: any later error text is scrubbed too.
    target.register_for_scrub(request.tab, resolved.value.expose_secret_as_str()?).await?;

    let current = target.recheck(&before).await?;
    if current != before || !same_origin(&current.origin, request.origin) {
        return Err(FillError::IdentityChanged);
    }
    let handle = FieldHandle { identity: current };

    target.insert_isolated(&handle, resolved.value.expose_secret_as_str()?).await?;
    Ok(FillOutcome { filled: format!("[hidden: {} characters]", resolved.value.chars()) })
}

fn validate_request(request: &FillRequest<'_>) -> Result<(), FillError> {
    if request.tab.trim().is_empty() || request.tab.chars().count() > 256 {
        return Err(FillError::InvalidRequest("tab"));
    }
    if !request.secret_ref.starts_with("vault://")
        || request.secret_ref.len() > 512
        || request.secret_ref.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(FillError::InvalidRequest("secret_ref"));
    }
    if !request.origin.starts_with("https://")
        || request.origin.len() > 256
        || request.origin.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(FillError::OriginNotHttps);
    }
    Ok(())
}

/// Origin comparison after the caller's normalization: lowercase, no trailing slash.
fn same_origin(left: &str, right: &str) -> bool {
    left.trim_end_matches('/').eq_ignore_ascii_case(right.trim_end_matches('/'))
}

impl SecretValue {
    /// UTF-8 view of the value for the fill call. Invalid bytes are refused
    /// rather than replaced: a page must never receive a mangled secret.
    fn expose_secret_as_str(&self) -> Result<&str, FillError> {
        std::str::from_utf8(self.expose_secret()).map_err(|_| FillError::FillRefused)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;
    use crate::capability::{CapabilityIssuer, CapabilityKey};
    use crate::lease::{LeaseRegistry, LeaseScope};
    use zeroize::Zeroizing;

    const CANARY: &str = "CANARY-p@ss w0rd";
    const REF: &str = "vault://team/app/password";
    const ORIGIN: &str = "https://app.example";

    #[derive(Default)]
    struct Recorded {
        inserts: Vec<String>,
        registered: Vec<String>,
        isolated_inserts: usize,
    }

    struct FakeTarget {
        before: FieldIdentity,
        after: Mutex<Option<FieldIdentity>>,
        origins: Vec<String>,
        recorded: Mutex<Recorded>,
        resolve_calls: AtomicUsize,
        insert_fails: bool,
    }

    impl FakeTarget {
        fn new() -> Self {
            Self {
                before: FieldIdentity { tab: "tab-1".into(), frame: "main".into(), generation: 7, origin: ORIGIN.into() },
                after: Mutex::new(None),
                origins: vec![ORIGIN.to_string()],
                recorded: Mutex::new(Recorded::default()),
                resolve_calls: AtomicUsize::new(0),
                insert_fails: false,
            }
        }

        fn flip_to(&self, identity: FieldIdentity) {
            *self.after.lock().unwrap() = Some(identity);
        }

        fn resolve_calls(&self) -> usize {
            self.resolve_calls.load(Ordering::SeqCst)
        }

        fn recorded(&self) -> (Vec<String>, Vec<String>, usize) {
            let recorded = self.recorded.lock().unwrap();
            (recorded.inserts.clone(), recorded.registered.clone(), recorded.isolated_inserts)
        }
    }

    #[async_trait]
    impl BlindFillTarget for FakeTarget {
        async fn identity(&self) -> Result<FieldIdentity, FillError> {
            Ok(self.before.clone())
        }

        async fn resolve(&self, reference: &str, origin: &str) -> Result<ResolvedFillSecret, FillError> {
            assert_eq!(reference, REF);
            assert_eq!(origin, ORIGIN);
            self.resolve_calls.fetch_add(1, Ordering::SeqCst);
            ResolvedFillSecret::new(SecretValue::from(CANARY), self.origins.clone())
        }

        async fn recheck(&mut self, expected: &FieldIdentity) -> Result<FieldIdentity, FillError> {
            assert_eq!(expected, &self.before);
            Ok(self.after.lock().unwrap().clone().unwrap_or_else(|| self.before.clone()))
        }

        async fn register_for_scrub(&self, _tab: &str, value: &str) -> Result<(), FillError> {
            self.recorded.lock().unwrap().registered.push(value.to_string());
            Ok(())
        }

        async fn insert_isolated(&mut self, handle: &FieldHandle, value: &str) -> Result<(), FillError> {
            assert_eq!(handle.identity(), &self.before);
            if self.insert_fails {
                return Err(FillError::FillRefused);
            }
            let mut recorded = self.recorded.lock().unwrap();
            recorded.inserts.push(value.to_string());
            recorded.isolated_inserts += 1;
            Ok(())
        }
    }

    fn request() -> FillRequest<'static> {
        FillRequest { tab: "tab-1", secret_ref: REF, origin: ORIGIN }
    }

    fn capability_pair() -> (CapabilityVerifier, Zeroizing<String>) {
        let leases = std::sync::Arc::new(LeaseRegistry::new());
        let lease = leases.grant(LeaseScope::All, Duration::from_secs(60), 100).unwrap();
        let issuer = CapabilityIssuer::new(std::sync::Arc::new(CapabilityKey::from_bytes([3u8; 32])), Duration::from_secs(30)).unwrap();
        let verifier = issuer.verifier(leases);
        let issued = issuer.mint_at(&CapabilityExpect::new(ORIGIN, REF, Operation::Write), lease.id(), 100).unwrap();
        (verifier, Zeroizing::new(issued.token().to_string()))
    }

    #[tokio::test]
    async fn blind_fill_resolves_once_fills_isolated_and_returns_only_a_marker() {
        let mut target = FakeTarget::new();
        let outcome = blind_fill(&mut target, &request(), CapabilityGate::Disabled, 100).await.unwrap();
        let expected = format!("[hidden: {} characters]", CANARY.chars().count());
        assert_eq!(outcome.filled(), expected);
        let shown = format!("{outcome} {outcome:?}");
        assert!(!shown.contains(CANARY), "{shown}");
        assert_eq!(target.resolve_calls(), 1);
        let (inserts, registered, isolated) = target.recorded();
        assert_eq!(inserts, vec![CANARY.to_string()]);
        assert_eq!(registered, vec![CANARY.to_string()]);
        assert_eq!(isolated, 1, "the insert must go through the isolated-world method");
    }

    #[tokio::test]
    async fn blind_fill_refuses_when_the_frame_changes_between_resolve_and_fill() {
        let mut target = FakeTarget::new();
        target.flip_to(FieldIdentity { generation: 8, ..target.before.clone() });
        let error = blind_fill(&mut target, &request(), CapabilityGate::Disabled, 100).await.unwrap_err();
        assert_eq!(error, FillError::IdentityChanged);
        assert!(!format!("{error} {error:?}").contains(CANARY));
        assert_eq!(target.resolve_calls(), 1);
        assert_eq!(target.recorded().0.len(), 0, "nothing may be typed after the flip");
    }

    #[tokio::test]
    async fn blind_fill_refuses_when_the_origin_changes_between_resolve_and_fill() {
        let mut target = FakeTarget::new();
        target.flip_to(FieldIdentity { origin: "https://evil.example".into(), ..target.before.clone() });
        let error = blind_fill(&mut target, &request(), CapabilityGate::Disabled, 100).await.unwrap_err();
        assert_eq!(error, FillError::IdentityChanged);
        assert_eq!(target.recorded().0.len(), 0);
    }

    #[tokio::test]
    async fn blind_fill_refuses_an_origin_the_ref_is_not_bound_to() {
        let mut target = FakeTarget::new();
        target.origins = vec!["https://other.example".to_string()];
        let error = blind_fill(&mut target, &request(), CapabilityGate::Disabled, 100).await.unwrap_err();
        assert_eq!(error, FillError::OriginNotBound);
        assert_eq!(target.resolve_calls(), 1);
        assert_eq!(target.recorded().0.len(), 0);
    }

    #[tokio::test]
    async fn blind_fill_without_a_capability_is_refused_before_resolve() {
        let mut target = FakeTarget::new();
        let (verifier, _) = capability_pair();
        let error = blind_fill(&mut target, &request(), CapabilityGate::Managed { verifier: &verifier, token: "" }, 100).await.unwrap_err();
        assert!(matches!(error, FillError::Capability(CapabilityError::Missing)), "{error:?}");
        assert_eq!(target.resolve_calls(), 0);
    }

    #[tokio::test]
    async fn blind_fill_replay_is_refused_before_the_second_resolve() {
        let mut target = FakeTarget::new();
        let (verifier, token) = capability_pair();
        let gate = || CapabilityGate::Managed { verifier: &verifier, token: token.as_str() };
        blind_fill(&mut target, &request(), gate(), 100).await.unwrap();
        let error = blind_fill(&mut target, &request(), gate(), 100).await.unwrap_err();
        assert!(matches!(error, FillError::Capability(CapabilityError::Replayed)), "{error:?}");
        assert_eq!(target.resolve_calls(), 1);
    }

    #[tokio::test]
    async fn blind_fill_legacy_passthrough_only_checks_the_shape() {
        let mut target = FakeTarget::new();
        blind_fill(&mut target, &request(), CapabilityGate::RelayPassthrough { capability: "v1.dGVzdC1wYXlsb2Fk.dGVzdC1zaWc" }, 100).await.unwrap();
        let mut target = FakeTarget::new();
        let error = blind_fill(&mut target, &request(), CapabilityGate::RelayPassthrough { capability: "not-a-capability" }, 100).await.unwrap_err();
        assert!(matches!(error, FillError::Capability(CapabilityError::Malformed(_))), "{error:?}");
        assert_eq!(target.resolve_calls(), 0);
    }

    #[tokio::test]
    async fn blind_fill_insert_failure_never_carries_the_canary() {
        let mut target = FakeTarget::new();
        target.insert_fails = true;
        let error = blind_fill(&mut target, &request(), CapabilityGate::Disabled, 100).await.unwrap_err();
        assert_eq!(error, FillError::FillRefused);
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(CANARY), "{shown}");
        let (inserts, registered, _) = target.recorded();
        assert!(inserts.is_empty());
        assert_eq!(registered, vec![CANARY.to_string()], "the value is registered for scrubbing before the attempt");
    }

    #[tokio::test]
    async fn blind_fill_refuses_non_https_origins_and_bad_requests() {
        let mut target = FakeTarget::new();
        let mut req = request();
        req.origin = "http://app.example";
        assert_eq!(blind_fill(&mut target, &req, CapabilityGate::Disabled, 100).await.unwrap_err(), FillError::OriginNotHttps);
        let mut req = request();
        req.secret_ref = "https://team/app/password";
        assert!(matches!(blind_fill(&mut target, &req, CapabilityGate::Disabled, 100).await.unwrap_err(), FillError::InvalidRequest("secret_ref")));
        assert_eq!(target.resolve_calls(), 0);
    }
}
