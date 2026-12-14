//! Zero-trust secret handling and RFC 6238 TOTP for the Rowser vault path.
//!
//! The crate is deliberately offline: it never talks to OpenBao, the relay or
//! the network. A caller resolves a secret elsewhere, wraps it in
//! [`SecretValue`], and asks this crate for a code or a verification.
//!
//! Clocks are injected: every time-dependent function takes `time_unix`, so the
//! caller (vault path or test) owns the clock instead of this crate reading it.
//!
//! Nothing here logs, and no `Debug`/`Display`/error string contains a secret or
//! a generated code.

#![forbid(unsafe_code)]

pub mod base32;
pub mod secret;
pub mod totp;

pub use base32::{Base32Error, decode_base32};
pub use secret::SecretValue;
pub use totp::{
    Algorithm, DEFAULT_DIGITS, DEFAULT_STEP, MAX_SKEW_STEPS, MIN_SECRET_LEN, ReplayCache, Totp, TotpError, totp, verify,
};
