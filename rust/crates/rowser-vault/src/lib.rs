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

pub mod base32;
pub mod capability;
pub mod fill;
pub mod lease;
pub mod openbao;
pub mod secret;
pub mod totp;

pub use base32::{Base32Error, decode_base32};
pub use capability::{
    CapabilityBind, CapabilityError, CapabilityExpect, CapabilityIssuer, CapabilityKey, CapabilityVerifier, IssuedCapability, RelayCapability,
    VerifiedCapability,
};
pub use fill::{BlindFillTarget, CapabilityGate, FieldHandle, FieldIdentity, FillError, FillOutcome, FillRequest, ResolvedFillSecret, blind_fill};
pub use lease::{Lease, LeaseError, LeaseRegistry, LeaseScope, Operation};
pub use openbao::{OpenBaoClient, OpenBaoConfig, OpenBaoError, RetryPolicy};
pub use secret::SecretValue;
pub use totp::{
    Algorithm, DEFAULT_DIGITS, DEFAULT_STEP, MAX_SKEW_STEPS, MIN_SECRET_LEN, ReplayCache, Totp, TotpError, totp, verify,
};
