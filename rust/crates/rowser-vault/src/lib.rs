//! Zero-trust secret handling for the Rowser vault path: redacting
//! [`SecretValue`]s, RFC 6238 TOTP, an OpenBao KV v2 reader, single-use
//! capabilities with leases and a blind-fill engine.
//!
//! Every network or page interaction is injected: the OpenBao client takes an
//! already validated base URL, token and retry policy; the blind fill takes a
//! target implementation and a capability gate. Nothing here logs, and no
//! `Debug`/`Display`/error string contains a secret, a token or a value.
//!
//! Clocks are injected into mint/verify/fill operations, so the caller owns the
//! clock instead of this crate reading it.

#![forbid(unsafe_code)]

pub mod audit;
pub mod base32;
pub mod capability;
pub mod fill;
pub mod lease;
pub mod openbao;
pub mod otp;
pub mod registry;
pub mod replay;
pub mod secret;
pub mod totp;

pub use audit::{AUDIT_HASH_HEX_LEN, AuditError, VaultAuditEvent, VaultAuditReason, VaultAuditRecord, jti_hash, tab_ref_hash};
pub use base32::{Base32Error, decode_base32};
pub use capability::{
    CapabilityBind, CapabilityError, CapabilityExpect, CapabilityIssuer, CapabilityKey, CapabilityVerifier, IssuedCapability, RelayCapability,
    VerifiedCapability,
};
pub use fill::{BlindFillTarget, CapabilityGate, FieldHandle, FieldIdentity, FillError, FillOutcome, FillRequest, ResolvedFillSecret, blind_fill};
pub use lease::{Lease, LeaseError, LeaseRegistry, LeaseScope, Operation};
pub use openbao::{OpenBaoClient, OpenBaoConfig, OpenBaoError, RetryPolicy};
pub use otp::{
    CodePolicy, DEFAULT_CACHE_ENTRIES, DEFAULT_IMAPS_PORT, DEFAULT_OTP_TIMEOUT, DEFAULT_TOTAL_DEADLINE, FlareReason, ImapClient, ImapConfig, ImapTransport,
    MAX_CACHE_ENTRIES, MAX_CODE_DIGITS, MAX_OTP_TIMEOUT, MAX_TOTAL_DEADLINE, MIN_CODE_DIGITS, OTP_CACHE_DURABILITY, OtpCode, OtpCredential, OtpError,
    OtpResolution, OtpResolver, OtpRetry, OtpSecretProvider, OtpSource, OtpSourceKind, OtpUseCache, TcpImapTransport, TlsImapTransport, WebhookAuth,
    WebhookClient, WebhookConfig, WebhookMethod,
};
pub use registry::{MAX_ENTRIES_PER_TAB, MAX_SCOPES, REGISTRY_DURABILITY, REGISTRY_REDACTED, RegistryError, ScopedSecretRegistry};
pub use replay::{DEFAULT_TOTP_REPLAY_ENTRIES, MAX_STORE_BYTES, MAX_STORE_ENTRIES, OTP_REPLAY_ENV, ReplayStore, ReplayStoreError, TOTP_REPLAY_ENV};
pub use secret::SecretValue;
pub use totp::{Algorithm, DEFAULT_DIGITS, DEFAULT_STEP, MAX_SKEW_STEPS, MIN_SECRET_LEN, ReplayCache, Totp, TotpError, totp, verify};
