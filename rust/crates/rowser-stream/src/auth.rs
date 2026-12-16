//! Internal auth/2FA handoff engine (P0): closed [`ChallengeKind`] taxonomy, multi-step
//! [`AuthFlow`]/[`Step`] metadata, the internal [`FactorProvider`] abstraction with thin providers,
//! a static automatic-vs-handoff policy, closed success evidence and a single-use replay guard.
//!
//! Design invariants:
//! - Closed sets only: labels are stable ASCII snake_case; an unknown declared kind is refused
//!   (`StreamError::BadRequest`) instead of silently becoming `generic`.
//! - No secret/seed/code/value field exists in any type here. `vault_ref` is opaque metadata and
//!   its `Debug` is redacted; the replay cache stores only truncated SHA-256 digests and steps.
//! - The agent declares the challenge kind; the engine never infers a login kind from page text.
//! - Automatic execution requires an `Automatic` provider plus valid origin/tab/field-hash binding,
//!   capability, lease and registry quota; any doubt falls back to `handoff` ([`Selection::Handoff`]).
//! - Success is evidence-based and fail-closed: at least two distinct closed signals, never a
//!   re-read of the filled value.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Result, StreamError};

/// Closed taxonomy of what the page/challenge asks for. `generic` and `flare` are explicit legacy
/// fallbacks (always human); unknown labels are rejected on declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeKind {
    // Identity / first factor
    Password,
    Username,
    SsoRedirect,
    // Second factor — knowledge
    Totp,
    Hotp,
    RecoveryCode,
    // Second factor — possession / human device
    Passkey,
    SecurityKey,
    SmsOtp,
    EmailOtp,
    MagicLink,
    PushApproval,
    // Step-up / reinforcement
    SudoStepUp,
    DeviceVerification,
    Consent,
    TermsAcceptance,
    // Puzzle / anti-bot
    Captcha,
    Slider,
    PressHold,
    Interstitial,
    // Secret approval
    SecretFillApproval,
    TotpApproval,
    // Opaque / legacy
    #[serde(alias = "2fa")]
    Generic,
    /// Legacy internal label used by the unified Flare pause (`request_flare`); always human.
    Flare,
}

impl ChallengeKind {
    /// Every canonical label, in taxonomy order (schema enumeration / tests).
    pub const fn all() -> [Self; 24] {
        [
            Self::Password,
            Self::Username,
            Self::SsoRedirect,
            Self::Totp,
            Self::Hotp,
            Self::RecoveryCode,
            Self::Passkey,
            Self::SecurityKey,
            Self::SmsOtp,
            Self::EmailOtp,
            Self::MagicLink,
            Self::PushApproval,
            Self::SudoStepUp,
            Self::DeviceVerification,
            Self::Consent,
            Self::TermsAcceptance,
            Self::Captcha,
            Self::Slider,
            Self::PressHold,
            Self::Interstitial,
            Self::SecretFillApproval,
            Self::TotpApproval,
            Self::Generic,
            Self::Flare,
        ]
    }

    /// Stable wire/audit/journal label (closed ASCII).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Username => "username",
            Self::SsoRedirect => "sso_redirect",
            Self::Totp => "totp",
            Self::Hotp => "hotp",
            Self::RecoveryCode => "recovery_code",
            Self::Passkey => "passkey",
            Self::SecurityKey => "security_key",
            Self::SmsOtp => "sms_otp",
            Self::EmailOtp => "email_otp",
            Self::MagicLink => "magic_link",
            Self::PushApproval => "push_approval",
            Self::SudoStepUp => "sudo_step_up",
            Self::DeviceVerification => "device_verification",
            Self::Consent => "consent",
            Self::TermsAcceptance => "terms_acceptance",
            Self::Captcha => "captcha",
            Self::Slider => "slider",
            Self::PressHold => "press_hold",
            Self::Interstitial => "interstitial",
            Self::SecretFillApproval => "secret_fill_approval",
            Self::TotpApproval => "totp_approval",
            Self::Generic => "generic",
            Self::Flare => "flare",
        }
    }

    /// Parse a declared kind. Legacy `"2fa"` maps explicitly to `generic`; legacy `"flare"` is
    /// preserved; any other unknown value is refused (`BadRequest`), never silently generic.
    pub fn parse(value: &str) -> Result<Self> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(StreamError::BadRequest);
        }
        if trimmed == "2fa" {
            return Ok(Self::Generic);
        }
        trimmed.parse().map_err(|_| StreamError::BadRequest)
    }

    pub fn factor_class(self) -> FactorClass {
        match self {
            Self::Password | Self::Username | Self::SsoRedirect | Self::Totp | Self::Hotp | Self::RecoveryCode => FactorClass::Knowledge,
            Self::SmsOtp | Self::EmailOtp | Self::MagicLink => FactorClass::SoftPossession,
            Self::Passkey | Self::SecurityKey => FactorClass::HardPossession,
            Self::PushApproval => FactorClass::SoftPossession,
            Self::DeviceVerification | Self::Consent | Self::TermsAcceptance | Self::SecretFillApproval | Self::TotpApproval => FactorClass::Consent,
            Self::Captcha | Self::Slider | Self::PressHold | Self::Interstitial => FactorClass::Puzzle,
            Self::SudoStepUp | Self::Generic | Self::Flare => FactorClass::Knowledge,
        }
    }

    /// The human relay surface for a kind that must be handled by a person.
    pub fn relay_kind(self) -> RelayKind {
        match self {
            Self::Password | Self::Username | Self::SsoRedirect => RelayKind::Password,
            Self::SudoStepUp => RelayKind::SudoStepUp,
            Self::Totp | Self::Hotp => RelayKind::Totp,
            Self::RecoveryCode => RelayKind::RecoveryCode,
            Self::Passkey => RelayKind::Passkey,
            Self::SecurityKey => RelayKind::SecurityKey,
            Self::SmsOtp => RelayKind::SmsOtp,
            Self::EmailOtp | Self::MagicLink => RelayKind::EmailOtp,
            Self::PushApproval => RelayKind::PushApproval,
            Self::DeviceVerification => RelayKind::DeviceVerification,
            Self::Consent | Self::TermsAcceptance => RelayKind::Consent,
            Self::SecretFillApproval => RelayKind::SecretFillApproval,
            Self::TotpApproval => RelayKind::TotpApproval,
            Self::Captcha => RelayKind::Captcha,
            Self::Slider => RelayKind::Slider,
            Self::PressHold => RelayKind::PressHold,
            Self::Interstitial | Self::Flare | Self::Generic => RelayKind::Generic,
        }
    }
}

impl fmt::Display for ChallengeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ChallengeKind {
    type Err = ();

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Self::all().into_iter().find(|kind| kind.as_str() == value).ok_or(())
    }
}

/// Factor family (closed metadata; never carries a value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorClass {
    Knowledge,
    SoftPossession,
    HardPossession,
    Biometric,
    Consent,
    Puzzle,
}

impl FactorClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Knowledge => "knowledge",
            Self::SoftPossession => "soft_possession",
            Self::HardPossession => "hard_possession",
            Self::Biometric => "biometric",
            Self::Consent => "consent",
            Self::Puzzle => "puzzle",
        }
    }
}

/// Closed set of human relay surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayKind {
    Password,
    SudoStepUp,
    Totp,
    RecoveryCode,
    Passkey,
    SecurityKey,
    SmsOtp,
    EmailOtp,
    PushApproval,
    DeviceVerification,
    Consent,
    SecretFillApproval,
    TotpApproval,
    Captcha,
    Slider,
    PressHold,
    Generic,
}

impl RelayKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::SudoStepUp => "sudo_step_up",
            Self::Totp => "totp",
            Self::RecoveryCode => "recovery_code",
            Self::Passkey => "passkey",
            Self::SecurityKey => "security_key",
            Self::SmsOtp => "sms_otp",
            Self::EmailOtp => "email_otp",
            Self::PushApproval => "push_approval",
            Self::DeviceVerification => "device_verification",
            Self::Consent => "consent",
            Self::SecretFillApproval => "secret_fill_approval",
            Self::TotpApproval => "totp_approval",
            Self::Captcha => "captcha",
            Self::Slider => "slider",
            Self::PressHold => "press_hold",
            Self::Generic => "generic",
        }
    }
}

/// Step lifecycle (metadata only; internal to the flow lease).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    #[default]
    Pending,
    AwaitingFactor,
    Verifying,
    Succeeded,
    Failed,
    Expired,
    Cancelled,
}

impl StepState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::AwaitingFactor => "awaiting_factor",
            Self::Verifying => "verifying",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Expired | Self::Cancelled)
    }
}

/// Flow lifecycle (metadata only; mirrors the lease plus step progress).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlowState {
    #[default]
    Detected,
    AwaitingFactor,
    Verifying,
    Succeeded,
    Failed,
    Expired,
    Cancelled,
}

impl FlowState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Detected => "detected",
            Self::AwaitingFactor => "awaiting_factor",
            Self::Verifying => "verifying",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Expired | Self::Cancelled)
    }
}

/// One step of an auth flow. Deliberately no seed/code/value/text/cookie field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub index: u32,
    pub kind: ChallengeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_class: Option<FactorClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_spec: Option<String>,
    pub state: StepState,
    #[serde(default)]
    pub started_unix: u64,
    #[serde(default)]
    pub deadline_unix: u64,
}

/// Multi-step auth flow metadata attached to one lease. One lease serves the whole flow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthFlow {
    pub flow_id: String,
    pub steps: Vec<Step>,
    pub active_step: u32,
    pub state: FlowState,
    pub created_unix: u64,
    pub deadline_unix: u64,
}

impl AuthFlow {
    pub fn active(&self) -> Option<&Step> {
        self.steps.get(self.active_step as usize)
    }

    pub fn active_mut(&mut self) -> Option<&mut Step> {
        self.steps.get_mut(self.active_step as usize)
    }
}

/// Closed success-evidence signals (never a field value, page text or code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuccessEvidence {
    LeftChallengeUrl,
    ChallengeElementGone,
    AuthenticatedMarker,
    NoFactorError,
}

impl SuccessEvidence {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LeftChallengeUrl => "left_challenge_url",
            Self::ChallengeElementGone => "challenge_element_gone",
            Self::AuthenticatedMarker => "authenticated_marker",
            Self::NoFactorError => "no_factor_error",
        }
    }
}

/// Closed provider availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderAvailability {
    Automatic,
    NeedsHuman,
    Unavailable,
}

/// Closed rejection reasons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    InvalidCode,
    RateLimited,
    Expired,
    TargetMismatch,
    CapabilityRefused,
    BindingMismatch,
    LeaseInactive,
    QuotaExceeded,
    SecretUnavailable,
    Replayed,
    ProviderError,
}

impl RejectReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidCode => "invalid_code",
            Self::RateLimited => "rate_limited",
            Self::Expired => "expired",
            Self::TargetMismatch => "target_mismatch",
            Self::CapabilityRefused => "capability_refused",
            Self::BindingMismatch => "binding_mismatch",
            Self::LeaseInactive => "lease_inactive",
            Self::QuotaExceeded => "quota_exceeded",
            Self::SecretUnavailable => "secret_unavailable",
            Self::Replayed => "replayed",
            Self::ProviderError => "provider_error",
        }
    }
}

/// Closed unavailability reasons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    NotConfigured,
    NoVaultRef,
    FeatureDisabled,
    NeedsHuman,
    OtpResolverUnavailable,
    CapabilityRefused,
    BindingMismatch,
    LeaseInactive,
    QuotaExceeded,
    RegistryUnavailable,
    EvidenceUnavailable,
}

impl UnavailableReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::NoVaultRef => "no_vault_ref",
            Self::FeatureDisabled => "feature_disabled",
            Self::NeedsHuman => "needs_human",
            Self::OtpResolverUnavailable => "otp_resolver_unavailable",
            Self::CapabilityRefused => "capability_refused",
            Self::BindingMismatch => "binding_mismatch",
            Self::LeaseInactive => "lease_inactive",
            Self::QuotaExceeded => "quota_exceeded",
            Self::RegistryUnavailable => "registry_unavailable",
            Self::EvidenceUnavailable => "evidence_unavailable",
        }
    }
}

/// Closed provider/factor outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactorOutcome {
    /// Applied; `evidence` carries at least two distinct closed signals (validated fail-closed).
    Applied {
        evidence: Vec<SuccessEvidence>,
    },
    NeedsHuman {
        relay: RelayKind,
    },
    Rejected {
        reason: RejectReason,
    },
    Unavailable {
        reason: UnavailableReason,
    },
    Expired,
}

impl FactorOutcome {
    /// Stable audit label (never carries a secret or page text).
    pub fn label(&self) -> &'static str {
        match self {
            Self::Applied { .. } => "factor_accepted",
            Self::NeedsHuman { .. } => "needs_human",
            Self::Rejected { .. } => "factor_rejected",
            Self::Unavailable { .. } => "factor_unavailable",
            Self::Expired => "factor_expired",
        }
    }
}

/// Closed factor-engine errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactorError {
    NoProvider,
    EvidenceInsufficient,
    EvidenceDuplicate,
    BindingMismatch,
    CapabilityRefused,
    LeaseInactive,
    QuotaExceeded,
    Replayed,
    UnsupportedKind,
}

impl FactorError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoProvider => "no_provider",
            Self::EvidenceInsufficient => "evidence_insufficient",
            Self::EvidenceDuplicate => "evidence_duplicate",
            Self::BindingMismatch => "binding_mismatch",
            Self::CapabilityRefused => "capability_refused",
            Self::LeaseInactive => "lease_inactive",
            Self::QuotaExceeded => "quota_exceeded",
            Self::Replayed => "replayed",
            Self::UnsupportedKind => "unsupported_kind",
        }
    }
}

impl fmt::Display for FactorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for FactorError {}

/// Closed provider identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    VaultTotp,
    RecoveryCode,
    VaultSecretFill,
    HumanRelay,
    OtpResolver,
}

impl ProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VaultTotp => "vault_totp",
            Self::RecoveryCode => "recovery_code",
            Self::VaultSecretFill => "vault_secret_fill",
            Self::HumanRelay => "human_relay",
            Self::OtpResolver => "otp_resolver",
        }
    }
}

/// Binding/scope facts for one factor decision (all booleans must hold for automatic execution).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FactorScope {
    pub origin: String,
    pub tab_id: String,
    pub field_hash: String,
    pub capability_valid: bool,
    pub lease_active: bool,
    pub quota_ok: bool,
    pub feature_enabled: bool,
    pub vault_ref_present: bool,
    pub otp_resolver_configured: bool,
}

impl FactorScope {
    /// True only when origin/tab/field-hash binding, capability, lease and registry quota all hold.
    pub fn binding_ok(&self) -> bool {
        !self.origin.is_empty() && !self.tab_id.is_empty() && !self.field_hash.is_empty() && self.capability_valid && self.lease_active && self.quota_ok
    }
}

/// Request metadata for one factor step. Deliberately no seed/code/value/text field.
#[derive(Clone, PartialEq, Eq)]
pub struct FactorRequest {
    pub flow_id: String,
    pub step_index: u32,
    pub kind: ChallengeKind,
    pub scope: FactorScope,
    pub target_spec: Option<String>,
    /// Opaque `vault://` reference metadata; redacted in Debug.
    pub vault_ref: Option<String>,
    pub timeout_secs: u64,
    /// Current Unix time (for step-window replay guard; never the code).
    pub now_unix: i64,
}

impl fmt::Debug for FactorRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FactorRequest")
            .field("flow_id", &self.flow_id)
            .field("step_index", &self.step_index)
            .field("kind", &self.kind)
            .field("scope", &self.scope)
            .field("target_spec", &self.target_spec.as_ref().map(|_| "[redacted]"))
            .field("vault_ref", &self.vault_ref.as_ref().map(|_| "[redacted]"))
            .field("timeout_secs", &self.timeout_secs)
            .field("now_unix", &self.now_unix)
            .finish()
    }
}

/// Thin backend seam: the relay wires the existing tools (`vault_totp`, vault fill, OTP resolver)
/// behind these methods; the stream crate defines the closed contract and never handles a secret.
#[async_trait]
pub trait FactorBackend: Send + Sync {
    async fn vault_totp(&self, request: &FactorRequest) -> FactorOutcome;
    async fn vault_fill(&self, request: &FactorRequest) -> FactorOutcome;
    async fn otp_resolve(&self, request: &FactorRequest) -> FactorOutcome;
}

/// Default backend: every automatic path is unavailable (policy falls back to handoff).
pub struct UnavailableBackend;

#[async_trait]
impl FactorBackend for UnavailableBackend {
    async fn vault_totp(&self, _request: &FactorRequest) -> FactorOutcome {
        FactorOutcome::Unavailable { reason: UnavailableReason::NotConfigured }
    }
    async fn vault_fill(&self, _request: &FactorRequest) -> FactorOutcome {
        FactorOutcome::Unavailable { reason: UnavailableReason::NotConfigured }
    }
    async fn otp_resolve(&self, _request: &FactorRequest) -> FactorOutcome {
        FactorOutcome::Unavailable { reason: UnavailableReason::OtpResolverUnavailable }
    }
}

/// Internal factor-provider trait (no public tool surface changes in P0).
#[async_trait]
pub trait FactorProvider: Send + Sync {
    fn provider(&self) -> ProviderKind;
    fn class(&self) -> FactorClass;
    fn supports(&self, kind: ChallengeKind) -> bool;
    fn availability(&self, request: &FactorRequest) -> ProviderAvailability;
    async fn prepare(&self, request: &FactorRequest) -> std::result::Result<PreparedFactor, FactorError>;
    async fn apply(&self, request: &FactorRequest, prepared: PreparedFactor) -> FactorOutcome;
}

/// Opaque prepared plan: provider/kind labels only, never a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedFactor {
    pub provider: ProviderKind,
    pub kind: ChallengeKind,
}

/// Shared binding gate used by every provider before returning `Automatic`.
fn automatic_gate(request: &FactorRequest) -> std::result::Result<(), UnavailableReason> {
    if !request.scope.lease_active {
        return Err(UnavailableReason::LeaseInactive);
    }
    if !request.scope.binding_ok() {
        return Err(UnavailableReason::BindingMismatch);
    }
    if !request.scope.capability_valid {
        return Err(UnavailableReason::CapabilityRefused);
    }
    if !request.scope.quota_ok {
        return Err(UnavailableReason::QuotaExceeded);
    }
    Ok(())
}

/// `VaultTotpProvider`: TOTP (6/30/SHA-1 default) from a vault seed through the existing
/// `vault_totp` path; requires Rowser flag, seed ref, origin/tab/fh/capability/lease/quota.
pub struct VaultTotpProvider {
    backend: std::sync::Arc<dyn FactorBackend>,
    replay: Arc<Mutex<ReplayCache>>,
}

impl VaultTotpProvider {
    pub fn new(backend: std::sync::Arc<dyn FactorBackend>) -> Self {
        Self::with_replay(backend, Arc::new(Mutex::new(ReplayCache::new())))
    }

    /// Builds the provider over a shared replay guard, so one relay keeps single-use state
    /// across factor calls instead of per call.
    pub fn with_replay(backend: std::sync::Arc<dyn FactorBackend>, replay: Arc<Mutex<ReplayCache>>) -> Self {
        Self { backend, replay }
    }

    /// The shared replay guard (clone to reuse it in another provider instance).
    pub fn replay_handle(&self) -> Arc<Mutex<ReplayCache>> {
        self.replay.clone()
    }

    pub fn replay_len(&self) -> usize {
        self.replay.lock().map(|cache| cache.len()).unwrap_or(0)
    }
}

#[async_trait]
impl FactorProvider for VaultTotpProvider {
    fn provider(&self) -> ProviderKind {
        ProviderKind::VaultTotp
    }
    fn class(&self) -> FactorClass {
        FactorClass::Knowledge
    }
    fn supports(&self, kind: ChallengeKind) -> bool {
        kind == ChallengeKind::Totp
    }
    fn availability(&self, request: &FactorRequest) -> ProviderAvailability {
        if !self.supports(request.kind) {
            return ProviderAvailability::Unavailable;
        }
        if !request.scope.feature_enabled {
            return ProviderAvailability::Unavailable;
        }
        if !request.scope.vault_ref_present || request.vault_ref.is_none() {
            return ProviderAvailability::Unavailable;
        }
        match automatic_gate(request) {
            Ok(()) => ProviderAvailability::Automatic,
            Err(
                UnavailableReason::LeaseInactive | UnavailableReason::BindingMismatch | UnavailableReason::CapabilityRefused | UnavailableReason::QuotaExceeded,
            ) => ProviderAvailability::NeedsHuman,
            Err(_) => ProviderAvailability::Unavailable,
        }
    }
    async fn prepare(&self, request: &FactorRequest) -> std::result::Result<PreparedFactor, FactorError> {
        if !self.supports(request.kind) {
            return Err(FactorError::UnsupportedKind);
        }
        automatic_gate(request).map_err(|reason| match reason {
            UnavailableReason::LeaseInactive => FactorError::LeaseInactive,
            UnavailableReason::CapabilityRefused => FactorError::CapabilityRefused,
            UnavailableReason::QuotaExceeded => FactorError::QuotaExceeded,
            _ => FactorError::BindingMismatch,
        })?;
        if !request.scope.feature_enabled || !request.scope.vault_ref_present || request.vault_ref.is_none() {
            return Err(FactorError::NoProvider);
        }
        Ok(PreparedFactor { provider: self.provider(), kind: request.kind })
    }
    async fn apply(&self, request: &FactorRequest, _prepared: PreparedFactor) -> FactorOutcome {
        let key = request.vault_ref.as_deref().unwrap_or_default();
        let step = request.now_unix.max(0) as u64 / 30;
        {
            let Ok(cache) = self.replay.lock() else {
                return FactorOutcome::Unavailable { reason: UnavailableReason::RegistryUnavailable };
            };
            if cache.is_burned(key, step) {
                return FactorOutcome::Rejected { reason: RejectReason::Replayed };
            }
        }
        let mut outcome = enforce_evidence(self.backend.vault_totp(request).await);
        if let FactorOutcome::Applied { .. } = outcome {
            let Ok(mut cache) = self.replay.lock() else {
                return FactorOutcome::Unavailable { reason: UnavailableReason::RegistryUnavailable };
            };
            // The burn is the single-use gate: a concurrent duplicate that loses the race is
            // reported rejected even though the fill already ran.
            if !cache.burn(key, step) {
                outcome = FactorOutcome::Rejected { reason: RejectReason::Replayed };
            }
        }
        outcome
    }
}

/// Fail closed on an applied outcome without two distinct closed evidence signals: the backend's
/// claim never bypasses evidence validation (never re-reads the filled value).
fn enforce_evidence(outcome: FactorOutcome) -> FactorOutcome {
    if let FactorOutcome::Applied { .. } = &outcome
        && validate_outcome(&outcome).is_err()
    {
        return FactorOutcome::Rejected { reason: RejectReason::ProviderError };
    }
    outcome
}

/// `RecoveryCodeProvider`: single-use recovery code via blind vault fill; exposes only metadata.
/// Each recovery code ref is burned after one applied fill (single-use); a second use is rejected
/// as replayed (operator must supply/rotate the next code ref).
pub struct RecoveryCodeProvider {
    backend: std::sync::Arc<dyn FactorBackend>,
    replay: Arc<Mutex<ReplayCache>>,
}

impl RecoveryCodeProvider {
    pub fn new(backend: std::sync::Arc<dyn FactorBackend>) -> Self {
        Self::with_replay(backend, Arc::new(Mutex::new(ReplayCache::new())))
    }

    /// Builds the provider over a shared replay guard (single-use recovery refs survive across
    /// calls of one relay).
    pub fn with_replay(backend: std::sync::Arc<dyn FactorBackend>, replay: Arc<Mutex<ReplayCache>>) -> Self {
        Self { backend, replay }
    }

    /// The shared replay guard.
    pub fn replay_handle(&self) -> Arc<Mutex<ReplayCache>> {
        self.replay.clone()
    }

    pub fn replay_len(&self) -> usize {
        self.replay.lock().map(|cache| cache.len()).unwrap_or(0)
    }
}

#[async_trait]
impl FactorProvider for RecoveryCodeProvider {
    fn provider(&self) -> ProviderKind {
        ProviderKind::RecoveryCode
    }
    fn class(&self) -> FactorClass {
        FactorClass::Knowledge
    }
    fn supports(&self, kind: ChallengeKind) -> bool {
        kind == ChallengeKind::RecoveryCode
    }
    fn availability(&self, request: &FactorRequest) -> ProviderAvailability {
        if !self.supports(request.kind) {
            return ProviderAvailability::Unavailable;
        }
        if !request.scope.vault_ref_present || request.vault_ref.is_none() {
            return ProviderAvailability::Unavailable;
        }
        match automatic_gate(request) {
            Ok(()) => ProviderAvailability::Automatic,
            Err(_) => ProviderAvailability::NeedsHuman,
        }
    }
    async fn prepare(&self, request: &FactorRequest) -> std::result::Result<PreparedFactor, FactorError> {
        if !self.supports(request.kind) {
            return Err(FactorError::UnsupportedKind);
        }
        automatic_gate(request).map_err(|reason| match reason {
            UnavailableReason::LeaseInactive => FactorError::LeaseInactive,
            UnavailableReason::CapabilityRefused => FactorError::CapabilityRefused,
            UnavailableReason::QuotaExceeded => FactorError::QuotaExceeded,
            _ => FactorError::BindingMismatch,
        })?;
        if !request.scope.vault_ref_present || request.vault_ref.is_none() {
            return Err(FactorError::NoProvider);
        }
        Ok(PreparedFactor { provider: self.provider(), kind: request.kind })
    }
    async fn apply(&self, request: &FactorRequest, _prepared: PreparedFactor) -> FactorOutcome {
        let key = request.vault_ref.as_deref().unwrap_or_default();
        {
            let Ok(cache) = self.replay.lock() else {
                return FactorOutcome::Unavailable { reason: UnavailableReason::RegistryUnavailable };
            };
            if cache.is_burned(key, 0) {
                return FactorOutcome::Rejected { reason: RejectReason::Replayed };
            }
        }
        let mut outcome = enforce_evidence(self.backend.vault_fill(request).await);
        if let FactorOutcome::Applied { .. } = outcome {
            let Ok(mut cache) = self.replay.lock() else {
                return FactorOutcome::Unavailable { reason: UnavailableReason::RegistryUnavailable };
            };
            // One recovery-code ref is single use: the loser of a concurrent race is rejected.
            if !cache.burn(key, 0) {
                outcome = FactorOutcome::Rejected { reason: RejectReason::Replayed };
            }
        }
        outcome
    }
}

/// `VaultSecretFillProvider`: password/username/sudo step-up via existing blind fill.
pub struct VaultSecretFillProvider {
    backend: std::sync::Arc<dyn FactorBackend>,
}

impl VaultSecretFillProvider {
    pub fn new(backend: std::sync::Arc<dyn FactorBackend>) -> Self {
        Self { backend }
    }
}

#[async_trait]
impl FactorProvider for VaultSecretFillProvider {
    fn provider(&self) -> ProviderKind {
        ProviderKind::VaultSecretFill
    }
    fn class(&self) -> FactorClass {
        FactorClass::Knowledge
    }
    fn supports(&self, kind: ChallengeKind) -> bool {
        matches!(kind, ChallengeKind::Password | ChallengeKind::Username | ChallengeKind::SudoStepUp)
    }
    fn availability(&self, request: &FactorRequest) -> ProviderAvailability {
        if !self.supports(request.kind) {
            return ProviderAvailability::Unavailable;
        }
        if !request.scope.vault_ref_present || request.vault_ref.is_none() {
            return ProviderAvailability::Unavailable;
        }
        match automatic_gate(request) {
            Ok(()) => ProviderAvailability::Automatic,
            Err(_) => ProviderAvailability::NeedsHuman,
        }
    }
    async fn prepare(&self, request: &FactorRequest) -> std::result::Result<PreparedFactor, FactorError> {
        if !self.supports(request.kind) {
            return Err(FactorError::UnsupportedKind);
        }
        automatic_gate(request).map_err(|reason| match reason {
            UnavailableReason::LeaseInactive => FactorError::LeaseInactive,
            UnavailableReason::CapabilityRefused => FactorError::CapabilityRefused,
            UnavailableReason::QuotaExceeded => FactorError::QuotaExceeded,
            _ => FactorError::BindingMismatch,
        })?;
        if !request.scope.vault_ref_present || request.vault_ref.is_none() {
            return Err(FactorError::NoProvider);
        }
        Ok(PreparedFactor { provider: self.provider(), kind: request.kind })
    }
    async fn apply(&self, request: &FactorRequest, _prepared: PreparedFactor) -> FactorOutcome {
        enforce_evidence(self.backend.vault_fill(request).await)
    }
}

/// `OtpResolverProvider`: e-mail/magic-link OTP via the crate-level OTP resolver wiring when
/// configured; without a configured resolver/mailbox it always hands off.
pub struct OtpResolverProvider {
    backend: std::sync::Arc<dyn FactorBackend>,
}

impl OtpResolverProvider {
    pub fn new(backend: std::sync::Arc<dyn FactorBackend>) -> Self {
        Self { backend }
    }
}

#[async_trait]
impl FactorProvider for OtpResolverProvider {
    fn provider(&self) -> ProviderKind {
        ProviderKind::OtpResolver
    }
    fn class(&self) -> FactorClass {
        FactorClass::SoftPossession
    }
    fn supports(&self, kind: ChallengeKind) -> bool {
        matches!(kind, ChallengeKind::EmailOtp | ChallengeKind::MagicLink)
    }
    fn availability(&self, request: &FactorRequest) -> ProviderAvailability {
        if !self.supports(request.kind) {
            return ProviderAvailability::Unavailable;
        }
        if !request.scope.otp_resolver_configured {
            return ProviderAvailability::NeedsHuman;
        }
        match automatic_gate(request) {
            Ok(()) => ProviderAvailability::Automatic,
            Err(_) => ProviderAvailability::NeedsHuman,
        }
    }
    async fn prepare(&self, request: &FactorRequest) -> std::result::Result<PreparedFactor, FactorError> {
        if !self.supports(request.kind) {
            return Err(FactorError::UnsupportedKind);
        }
        if !request.scope.otp_resolver_configured {
            return Err(FactorError::NoProvider);
        }
        automatic_gate(request).map_err(|reason| match reason {
            UnavailableReason::LeaseInactive => FactorError::LeaseInactive,
            UnavailableReason::CapabilityRefused => FactorError::CapabilityRefused,
            UnavailableReason::QuotaExceeded => FactorError::QuotaExceeded,
            _ => FactorError::BindingMismatch,
        })?;
        Ok(PreparedFactor { provider: self.provider(), kind: request.kind })
    }
    async fn apply(&self, request: &FactorRequest, _prepared: PreparedFactor) -> FactorOutcome {
        enforce_evidence(self.backend.otp_resolve(request).await)
    }
}

/// `HumanRelayProvider`: passkey/security key/SMS/push/device verification/consent/puzzle/etc.
/// Never automatic on the remote host; always routes to the human surface.
pub struct HumanRelayProvider;

#[async_trait]
impl FactorProvider for HumanRelayProvider {
    fn provider(&self) -> ProviderKind {
        ProviderKind::HumanRelay
    }
    fn class(&self) -> FactorClass {
        FactorClass::Puzzle
    }
    fn supports(&self, _kind: ChallengeKind) -> bool {
        true
    }
    fn availability(&self, _request: &FactorRequest) -> ProviderAvailability {
        ProviderAvailability::NeedsHuman
    }
    async fn prepare(&self, request: &FactorRequest) -> std::result::Result<PreparedFactor, FactorError> {
        Ok(PreparedFactor { provider: self.provider(), kind: request.kind })
    }
    async fn apply(&self, request: &FactorRequest, _prepared: PreparedFactor) -> FactorOutcome {
        FactorOutcome::NeedsHuman { relay: request.kind.relay_kind() }
    }
}

/// Static default policy per kind (operator-configured policy is P1; page never configures it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticPolicy {
    pub kind: ChallengeKind,
    /// Preferred automatic provider, or `HumanRelay` when the default is a human handoff.
    pub provider: ProviderKind,
    /// Whether an automatic path is even considered when all bindings/quota hold.
    pub automatic_allowed: bool,
}

/// Static policy table: automatic only for vault fill/TOTP/recovery/sudo/OTP resolver with every
/// binding fact present; human relay for possession/passkey/SMS/push/device/consent/puzzles/generic.
pub fn static_policy(kind: ChallengeKind) -> StaticPolicy {
    let (provider, automatic_allowed) = match kind {
        ChallengeKind::Password | ChallengeKind::Username | ChallengeKind::SudoStepUp => (ProviderKind::VaultSecretFill, true),
        ChallengeKind::Totp => (ProviderKind::VaultTotp, true),
        ChallengeKind::RecoveryCode => (ProviderKind::RecoveryCode, true),
        ChallengeKind::EmailOtp | ChallengeKind::MagicLink => (ProviderKind::OtpResolver, true),
        ChallengeKind::Hotp
        | ChallengeKind::Passkey
        | ChallengeKind::SecurityKey
        | ChallengeKind::SmsOtp
        | ChallengeKind::PushApproval
        | ChallengeKind::DeviceVerification
        | ChallengeKind::Consent
        | ChallengeKind::TermsAcceptance
        | ChallengeKind::SecretFillApproval
        | ChallengeKind::TotpApproval
        | ChallengeKind::Captcha
        | ChallengeKind::Slider
        | ChallengeKind::PressHold
        | ChallengeKind::Interstitial
        | ChallengeKind::SsoRedirect
        | ChallengeKind::Generic
        | ChallengeKind::Flare => (ProviderKind::HumanRelay, false),
    };
    StaticPolicy { kind, provider, automatic_allowed }
}

/// Static selection result: either one automatic provider or a human handoff with a closed reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Automatic { provider: ProviderKind, kind: ChallengeKind },
    Handoff { relay: RelayKind, reason: HandoffReason },
}

/// Closed reasons a kind falls back to handoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffReason {
    PolicyHumanOnly,
    ProviderNeedsHuman,
    ProviderUnavailable,
    BindingMissing,
    FeatureDisabled,
    NoProviderRegistered,
}

impl HandoffReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PolicyHumanOnly => "policy_human_only",
            Self::ProviderNeedsHuman => "provider_needs_human",
            Self::ProviderUnavailable => "provider_unavailable",
            Self::BindingMissing => "binding_missing",
            Self::FeatureDisabled => "feature_disabled",
            Self::NoProviderRegistered => "no_provider_registered",
        }
    }
}

/// Evaluate the static policy against registered providers and the request scope. Any doubt or
/// missing binding goes to `Handoff` (never automatic).
pub fn select_factor(providers: &[&dyn FactorProvider], request: &FactorRequest) -> Selection {
    let policy = static_policy(request.kind);
    if !policy.automatic_allowed || policy.provider == ProviderKind::HumanRelay {
        return Selection::Handoff { relay: request.kind.relay_kind(), reason: HandoffReason::PolicyHumanOnly };
    }
    if !request.scope.binding_ok() {
        return Selection::Handoff { relay: request.kind.relay_kind(), reason: HandoffReason::BindingMissing };
    }
    let Some(provider) = providers.iter().find(|provider| provider.provider() == policy.provider && provider.supports(request.kind)) else {
        return Selection::Handoff { relay: request.kind.relay_kind(), reason: HandoffReason::NoProviderRegistered };
    };
    match provider.availability(request) {
        ProviderAvailability::Automatic => Selection::Automatic { provider: provider.provider(), kind: request.kind },
        ProviderAvailability::NeedsHuman => Selection::Handoff { relay: request.kind.relay_kind(), reason: HandoffReason::ProviderNeedsHuman },
        ProviderAvailability::Unavailable => Selection::Handoff { relay: request.kind.relay_kind(), reason: HandoffReason::ProviderUnavailable },
    }
}

/// Validate applied evidence: at least two distinct closed signals; fail closed otherwise.
pub fn validate_evidence(evidence: &[SuccessEvidence]) -> std::result::Result<(), FactorError> {
    let mut unique: Vec<SuccessEvidence> = Vec::new();
    for signal in evidence {
        if !unique.contains(signal) {
            unique.push(*signal);
        }
    }
    if unique.len() >= 2 {
        Ok(())
    } else if evidence.len() > 1 && unique.len() == 1 {
        Err(FactorError::EvidenceDuplicate)
    } else {
        Err(FactorError::EvidenceInsufficient)
    }
}

/// Validate an outcome: an `Applied` outcome without two distinct signals is refused closed.
pub fn validate_outcome(outcome: &FactorOutcome) -> std::result::Result<(), FactorError> {
    match outcome {
        FactorOutcome::Applied { evidence } => validate_evidence(evidence),
        FactorOutcome::NeedsHuman { .. } | FactorOutcome::Rejected { .. } | FactorOutcome::Unavailable { .. } | FactorOutcome::Expired => Ok(()),
    }
}

/// In-memory single-use guard for factor steps (TOTP 30 s window / step index). Stores only
/// truncated SHA-256 digests of the opaque key plus the step counter, bounded; durability across
/// restarts is explicitly P1 (same contract as `rowser-vault::ReplayCache`).
#[derive(Debug, Default)]
pub struct ReplayCache {
    used: HashMap<String, VecDeque<u64>>,
    entries: usize,
}

impl ReplayCache {
    pub const MAX_ENTRIES: usize = 1024;
    pub const MAX_STEPS_PER_KEY: usize = 4;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    /// True when this key/step was already burned.
    pub fn is_burned(&self, key: &str, step: u64) -> bool {
        self.used.get(&digest_key(key)).is_some_and(|steps| steps.contains(&step))
    }

    /// Burn one key/step; returns false if it was already burned (idempotent refusal).
    pub fn burn(&mut self, key: &str, step: u64) -> bool {
        let hashed = digest_key(key);
        let steps = self.used.entry(hashed).or_default();
        if steps.contains(&step) {
            return false;
        }
        if steps.len() >= Self::MAX_STEPS_PER_KEY {
            steps.pop_front();
        }
        steps.push_back(step);
        self.entries = self.used.values().map(VecDeque::len).sum();
        while self.entries > Self::MAX_ENTRIES {
            let Some(oldest_key) = self.used.iter().min_by_key(|(_, steps)| steps.front().copied().unwrap_or(u64::MAX)).map(|(key, _)| key.clone()) else {
                break;
            };
            if let Some(steps) = self.used.get_mut(&oldest_key) {
                steps.pop_front();
                if steps.is_empty() {
                    self.used.remove(&oldest_key);
                }
            }
            self.entries = self.used.values().map(VecDeque::len).sum();
        }
        true
    }
}

/// Truncated SHA-256 digest used by the replay cache; the raw key/ref never persists in memory
/// beyond the caller's request and never appears in Debug/audit.
fn digest_key(key: &str) -> String {
    let digest = Sha256::digest(format!("rowser-factor-step-v1|{key}").as_bytes());
    digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// Closed B10 sensitive-window rule for TOTP code fills: capture is refused for at most 30 s or
/// until submit/navigation. Pure helper shared with the page/stream gate tests.
pub const SENSITIVE_TOTP_TTL_MAX_MS: u64 = 30_000;

/// Clamp a requested sensitive window to `<= 30 s` (zero means the maximum window).
pub fn clamp_sensitive_ttl_ms(requested_ms: u64) -> u64 {
    if requested_ms == 0 { SENSITIVE_TOTP_TTL_MAX_MS } else { requested_ms.min(SENSITIVE_TOTP_TTL_MAX_MS) }
}

/// Whether a sensitive fill window is still active at `now_ms` (deadline `until_ms`).
pub fn sensitive_window_active(until_ms: u64, now_ms: u64) -> bool {
    now_ms < until_ms
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn challenge_kind_closed_labels_legacy_compat_and_unknown_refused() {
        assert_eq!(ChallengeKind::all().len(), 24);
        assert_eq!(ChallengeKind::parse("totp").unwrap(), ChallengeKind::Totp);
        assert_eq!(ChallengeKind::parse("generic").unwrap(), ChallengeKind::Generic);
        assert_eq!(ChallengeKind::parse("2fa").unwrap(), ChallengeKind::Generic, "legacy alias maps explicitly to generic");
        assert_eq!(ChallengeKind::parse("flare").unwrap(), ChallengeKind::Flare, "legacy unified flare label preserved");
        assert_eq!(ChallengeKind::parse("not-a-kind").unwrap_err(), StreamError::BadRequest);
        assert_eq!(ChallengeKind::parse("").unwrap_err(), StreamError::BadRequest);
        // Every canonical label round-trips through serde and parse.
        for kind in ChallengeKind::all() {
            let encoded = serde_json::to_string(&kind).unwrap();
            assert_eq!(encoded, format!("\"{}\"", kind.as_str()));
            let decoded: ChallengeKind = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, kind);
            assert_eq!(ChallengeKind::parse(kind.as_str()).unwrap(), kind);
        }
        // Unknown serde value is refused, not silently generic.
        assert!(serde_json::from_str::<ChallengeKind>("\"login_magic\"").is_err());
        // Lease/flow schema fields serialize closed labels only.
        let step = Step {
            index: 0,
            kind: ChallengeKind::Totp,
            provider_class: Some(FactorClass::Knowledge),
            target_spec: Some("#otp".into()),
            state: StepState::Pending,
            started_unix: 10,
            deadline_unix: 70,
        };
        let json = serde_json::to_string(&step).unwrap();
        assert!(json.contains("\"kind\":\"totp\""), "{json}");
        assert!(!json.contains("seed") && !json.contains("code"));
    }

    #[test]
    fn static_policy_automatic_only_with_every_binding_else_handoff() {
        let backend: Arc<dyn FactorBackend> = Arc::new(UnavailableBackend);
        let totp = VaultTotpProvider::new(backend.clone());
        let recovery = RecoveryCodeProvider::new(backend.clone());
        let fill = VaultSecretFillProvider::new(backend.clone());
        let otp = OtpResolverProvider::new(backend.clone());
        let human = HumanRelayProvider;
        let providers: Vec<&dyn FactorProvider> = vec![&totp, &recovery, &fill, &otp, &human];

        let full_scope = FactorScope {
            origin: "https://github.com".into(),
            tab_id: "12".into(),
            field_hash: "fh-1234".into(),
            capability_valid: true,
            lease_active: true,
            quota_ok: true,
            feature_enabled: true,
            vault_ref_present: true,
            otp_resolver_configured: true,
        };
        let req = |kind: ChallengeKind, scope: FactorScope, vault_ref: Option<&str>| FactorRequest {
            flow_id: "flow-1".into(),
            step_index: 0,
            kind,
            scope,
            target_spec: Some("#field".into()),
            vault_ref: vault_ref.map(str::to_string),
            timeout_secs: 60,
            now_unix: 1111111109,
        };

        // With all bindings: password/totp/recovery/email_otp are automatic.
        assert_eq!(
            select_factor(&providers, &req(ChallengeKind::Password, full_scope.clone(), Some("vault://a/password"))),
            Selection::Automatic { provider: ProviderKind::VaultSecretFill, kind: ChallengeKind::Password }
        );
        assert_eq!(
            select_factor(&providers, &req(ChallengeKind::Totp, full_scope.clone(), Some("vault://a/totp_secret"))),
            Selection::Automatic { provider: ProviderKind::VaultTotp, kind: ChallengeKind::Totp }
        );
        assert_eq!(
            select_factor(&providers, &req(ChallengeKind::RecoveryCode, full_scope.clone(), Some("vault://a/recovery_code_1"))),
            Selection::Automatic { provider: ProviderKind::RecoveryCode, kind: ChallengeKind::RecoveryCode }
        );
        assert_eq!(
            select_factor(&providers, &req(ChallengeKind::EmailOtp, full_scope.clone(), None)),
            Selection::Automatic { provider: ProviderKind::OtpResolver, kind: ChallengeKind::EmailOtp }
        );

        // Any missing binding/capability/lease/quota -> handoff, never automatic.
        for mutate in [
            |scope: &mut FactorScope| scope.capability_valid = false,
            |scope: &mut FactorScope| scope.lease_active = false,
            |scope: &mut FactorScope| scope.quota_ok = false,
            |scope: &mut FactorScope| scope.field_hash.clear(),
            |scope: &mut FactorScope| scope.origin.clear(),
            |scope: &mut FactorScope| scope.tab_id.clear(),
        ] {
            let mut scope = full_scope.clone();
            mutate(&mut scope);
            let selection = select_factor(&providers, &req(ChallengeKind::Totp, scope, Some("vault://a/totp_secret")));
            assert!(matches!(selection, Selection::Handoff { .. }), "doubt must hand off: {selection:?}");
        }

        // Feature flag off or missing seed ref -> handoff.
        let mut scope = full_scope.clone();
        scope.feature_enabled = false;
        assert!(matches!(select_factor(&providers, &req(ChallengeKind::Totp, scope, Some("vault://a/totp_secret"))), Selection::Handoff { .. }));
        assert!(matches!(select_factor(&providers, &req(ChallengeKind::Totp, full_scope.clone(), None)), Selection::Handoff { .. }));

        // Possession/passkey/SMS/push/device/consent/puzzles/generic/hotp are always human.
        for kind in [
            ChallengeKind::Passkey,
            ChallengeKind::SecurityKey,
            ChallengeKind::SmsOtp,
            ChallengeKind::PushApproval,
            ChallengeKind::DeviceVerification,
            ChallengeKind::Consent,
            ChallengeKind::TermsAcceptance,
            ChallengeKind::Captcha,
            ChallengeKind::Slider,
            ChallengeKind::PressHold,
            ChallengeKind::Interstitial,
            ChallengeKind::Generic,
            ChallengeKind::Hotp,
            ChallengeKind::SsoRedirect,
            ChallengeKind::Flare,
        ] {
            let selection = select_factor(&providers, &req(kind, full_scope.clone(), Some("vault://a/x")));
            assert!(matches!(selection, Selection::Handoff { reason: HandoffReason::PolicyHumanOnly, .. }), "{kind:?}: {selection:?}");
        }
        // No provider registered -> handoff.
        let none: Vec<&dyn FactorProvider> = vec![];
        assert!(matches!(select_factor(&none, &req(ChallengeKind::Totp, full_scope.clone(), Some("vault://a/totp_secret"))), Selection::Handoff { .. }));
        // OTP resolver unconfigured -> handoff.
        let mut scope = full_scope.clone();
        scope.otp_resolver_configured = false;
        assert!(matches!(
            select_factor(&providers, &req(ChallengeKind::EmailOtp, scope, None)),
            Selection::Handoff { reason: HandoffReason::ProviderNeedsHuman, .. }
        ));
        // Human relay outcome is always NeedsHuman with the closed relay kind.
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let outcome = runtime.block_on(
            human.apply(&req(ChallengeKind::Passkey, full_scope, None), PreparedFactor { provider: ProviderKind::HumanRelay, kind: ChallengeKind::Passkey }),
        );
        assert_eq!(outcome, FactorOutcome::NeedsHuman { relay: RelayKind::Passkey });
        assert_eq!(outcome.label(), "needs_human");
    }

    #[test]
    fn probe_debug_redacts_vault_ref_and_tokens_never_serializable() {
        let request = FactorRequest {
            flow_id: "flow-1".into(),
            step_index: 1,
            kind: ChallengeKind::Totp,
            scope: FactorScope::default(),
            target_spec: Some("#otp".into()),
            vault_ref: Some("vault://team/app/totp_secret".into()),
            timeout_secs: 60,
            now_unix: 59,
        };
        let debug = format!("{request:?}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(!debug.contains("vault://team/app/totp_secret"), "{debug}");
        assert!(!debug.contains("totp_secret"), "{debug}");
        // Replay cache stores only a truncated digest, never the ref/key.
        let mut cache = ReplayCache::new();
        assert!(cache.burn("vault://team/app/totp_secret", 3));
        assert!(!cache.burn("vault://team/app/totp_secret", 3));
        assert!(cache.is_burned("vault://team/app/totp_secret", 3));
        assert!(!cache.is_burned("vault://team/app/totp_secret", 4));
        let debug = format!("{cache:?}");
        assert!(!debug.contains("totp_secret"), "{debug}");
        assert!(!debug.contains("rowser-factor-step-v1"));
    }

    struct FakeBackend {
        evidence: Vec<SuccessEvidence>,
        calls: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl FactorBackend for FakeBackend {
        async fn vault_totp(&self, _request: &FactorRequest) -> FactorOutcome {
            self.calls.lock().unwrap().push("vault_totp".into());
            FactorOutcome::Applied { evidence: self.evidence.clone() }
        }
        async fn vault_fill(&self, _request: &FactorRequest) -> FactorOutcome {
            self.calls.lock().unwrap().push("vault_fill".into());
            FactorOutcome::Applied { evidence: self.evidence.clone() }
        }
        async fn otp_resolve(&self, _request: &FactorRequest) -> FactorOutcome {
            self.calls.lock().unwrap().push("otp_resolve".into());
            FactorOutcome::Applied { evidence: self.evidence.clone() }
        }
    }

    #[tokio::test]
    async fn vault_totp_provider_applies_evidence_and_burns_replay_step() {
        let backend =
            Arc::new(FakeBackend { evidence: vec![SuccessEvidence::LeftChallengeUrl, SuccessEvidence::ChallengeElementGone], calls: Mutex::new(Vec::new()) });
        let provider = VaultTotpProvider::new(backend.clone());
        let scope = FactorScope {
            origin: "https://github.com".into(),
            tab_id: "7".into(),
            field_hash: "fh".into(),
            capability_valid: true,
            lease_active: true,
            quota_ok: true,
            feature_enabled: true,
            vault_ref_present: true,
            otp_resolver_configured: false,
        };
        let request = FactorRequest {
            flow_id: "flow-1".into(),
            step_index: 1,
            kind: ChallengeKind::Totp,
            scope,
            target_spec: Some("#otp".into()),
            vault_ref: Some("vault://team/github/totp_secret".into()),
            timeout_secs: 60,
            now_unix: 59,
        };
        let prepared = provider.prepare(&request).await.expect("prepares");
        let outcome = provider.apply(&request, prepared).await;
        assert!(matches!(outcome, FactorOutcome::Applied { .. }));
        validate_outcome(&outcome).expect("two distinct signals");
        assert_eq!(provider.replay_len(), 1);
        // Same 30 s step is single-use; next step is allowed.
        let prepared = provider.prepare(&request).await.expect("prepares");
        assert_eq!(provider.apply(&request, prepared).await, FactorOutcome::Rejected { reason: RejectReason::Replayed });
        let next = FactorRequest { now_unix: 89, ..request.clone() };
        let prepared = provider.prepare(&next).await.expect("prepares");
        assert!(matches!(provider.apply(&next, prepared).await, FactorOutcome::Applied { .. }));
        assert_eq!(*backend.calls.lock().unwrap(), vec!["vault_totp".to_string(), "vault_totp".to_string()]);
    }

    #[tokio::test]
    async fn recovery_code_is_single_use_and_bad_evidence_fails_closed() {
        let backend =
            Arc::new(FakeBackend { evidence: vec![SuccessEvidence::LeftChallengeUrl, SuccessEvidence::ChallengeElementGone], calls: Mutex::new(Vec::new()) });
        let recovery = RecoveryCodeProvider::new(backend.clone());
        let scope = FactorScope {
            origin: "https://github.com".into(),
            tab_id: "7".into(),
            field_hash: "fh".into(),
            capability_valid: true,
            lease_active: true,
            quota_ok: true,
            feature_enabled: true,
            vault_ref_present: true,
            otp_resolver_configured: false,
        };
        let request = FactorRequest {
            flow_id: "flow-1".into(),
            step_index: 0,
            kind: ChallengeKind::RecoveryCode,
            scope: scope.clone(),
            target_spec: Some("#recovery".into()),
            vault_ref: Some("vault://team/github/recovery_code_1".into()),
            timeout_secs: 60,
            now_unix: 59,
        };
        let prepared = recovery.prepare(&request).await.expect("prepares");
        assert!(matches!(recovery.apply(&request, prepared).await, FactorOutcome::Applied { .. }));
        let prepared = recovery.prepare(&request).await.expect("prepares");
        assert_eq!(recovery.apply(&request, prepared).await, FactorOutcome::Rejected { reason: RejectReason::Replayed }, "recovery code ref is single-use");
        assert_eq!(recovery.replay_len(), 1);
        let next = FactorRequest { vault_ref: Some("vault://team/github/recovery_code_2".into()), ..request.clone() };
        let prepared = recovery.prepare(&next).await.expect("prepares");
        assert!(matches!(recovery.apply(&next, prepared).await, FactorOutcome::Applied { .. }));

        // Backend returns an applied outcome with <2 distinct signals -> fail closed (no burn).
        let weak = Arc::new(FakeBackend { evidence: vec![SuccessEvidence::LeftChallengeUrl], calls: Mutex::new(Vec::new()) });
        let totp = VaultTotpProvider::new(weak);
        let totp_request = FactorRequest { kind: ChallengeKind::Totp, step_index: 1, vault_ref: Some("vault://team/github/totp_secret".into()), ..request };
        let prepared = totp.prepare(&totp_request).await.expect("prepares");
        assert_eq!(totp.apply(&totp_request, prepared).await, FactorOutcome::Rejected { reason: RejectReason::ProviderError });
        assert_eq!(totp.replay_len(), 0, "invalid evidence never burns the step");
    }

    #[test]
    fn evidence_requires_two_distinct_closed_signals() {
        assert!(validate_evidence(&[]).is_err());
        assert_eq!(validate_evidence(&[SuccessEvidence::LeftChallengeUrl]), Err(FactorError::EvidenceInsufficient));
        assert_eq!(validate_evidence(&[SuccessEvidence::LeftChallengeUrl, SuccessEvidence::LeftChallengeUrl]), Err(FactorError::EvidenceDuplicate));
        validate_evidence(&[SuccessEvidence::LeftChallengeUrl, SuccessEvidence::AuthenticatedMarker]).expect("two distinct signals");
        let outcome = FactorOutcome::Applied { evidence: vec![SuccessEvidence::NoFactorError] };
        assert_eq!(validate_outcome(&outcome), Err(FactorError::EvidenceInsufficient));
        assert_eq!(
            FactorOutcome::Applied { evidence: vec![SuccessEvidence::LeftChallengeUrl, SuccessEvidence::ChallengeElementGone] }.label(),
            "factor_accepted"
        );
    }

    #[test]
    fn b10_sensitive_window_ttl_is_clamped_to_30s() {
        assert_eq!(clamp_sensitive_ttl_ms(0), 30_000);
        assert_eq!(clamp_sensitive_ttl_ms(5_000), 5_000);
        assert_eq!(clamp_sensitive_ttl_ms(120_000), 30_000);
        assert!(sensitive_window_active(1_000, 999));
        assert!(!sensitive_window_active(1_000, 1_000));
        assert!(!sensitive_window_active(1_000, 1_001));
    }
}
