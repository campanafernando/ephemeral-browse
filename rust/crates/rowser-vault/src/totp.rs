//! RFC 6238 TOTP (RFC 4226 HOTP underneath) over a [`SecretValue`].
//!
//! The crate never logs and never prints secrets or codes: no error or `Debug`
//! string carries any of the secret bytes.

use std::collections::HashSet;

use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use thiserror::Error;
use zeroize::Zeroize;

use crate::secret::SecretValue;

/// Default TOTP time step, in seconds (RFC 6238).
pub const DEFAULT_STEP: u64 = 30;
/// Default code length, in digits (RFC 6238/4226).
pub const DEFAULT_DIGITS: u32 = 6;
/// Minimum accepted secret length: RFC 4226 requires at least 128 bits (16 bytes).
pub const MIN_SECRET_LEN: usize = 16;
/// Largest accepted verification skew, in steps, to bound work per check.
pub const MAX_SKEW_STEPS: u32 = 10;

const MIN_DIGITS: u32 = 6;
const MAX_DIGITS: u32 = 8;
const HMAC_MAX_LEN: usize = 64;

/// HMAC hash behind the TOTP code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Algorithm {
    /// HMAC-SHA-1, the interoperable default.
    #[default]
    Sha1,
    /// HMAC-SHA-256.
    Sha256,
    /// HMAC-SHA-512.
    Sha512,
}

/// Why a TOTP operation was rejected.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TotpError {
    /// No secret bytes at all.
    #[error("TOTP secret is empty")]
    EmptySecret,
    /// Secret shorter than the RFC 4226 minimum.
    #[error("TOTP secret too short: {len} bytes (minimum {min})")]
    SecretTooShort {
        /// Provided length.
        len: usize,
        /// Required minimum.
        min: usize,
    },
    /// `step` was zero.
    #[error("TOTP time step must be nonzero")]
    InvalidStep,
    /// `digits` outside 6..=8.
    #[error("TOTP digits must be between 6 and 8")]
    InvalidDigits,
    /// `skew_steps` above [`MAX_SKEW_STEPS`].
    #[error("TOTP skew must be at most {MAX_SKEW_STEPS} steps")]
    InvalidSkew,
    /// Negative Unix time.
    #[error("TOTP time must be a non-negative Unix timestamp")]
    InvalidTime,
    /// Code with the wrong length or non-digit bytes.
    #[error("TOTP code must be exactly {digits} decimal digits")]
    InvalidCode {
        /// Expected number of digits.
        digits: u32,
    },
    /// HMAC rejected the key (never happens for HMAC, kept for completeness).
    #[error("HMAC key rejected")]
    Hmac,
}

/// RFC 6238 TOTP for raw secret bytes at an injected Unix time.
///
/// Returns the zero-padded decimal code.
pub fn totp(
    secret: &[u8],
    time_unix: i64,
    step: u64,
    digits: u32,
    algorithm: Algorithm,
) -> Result<String, TotpError> {
    let counter = validate(secret, time_unix, step, digits, None)?;
    let code = hotp(secret, counter, digits, algorithm)?;
    Ok(render(code, digits))
}

/// RFC 6238 verification of `code` at an injected Unix time.
///
/// Accepts the current step and `skew_steps` steps before/after it.
pub fn verify(
    secret: &[u8],
    code: &str,
    time_unix: i64,
    step: u64,
    digits: u32,
    skew_steps: u32,
    algorithm: Algorithm,
) -> Result<bool, TotpError> {
    Ok(find_step(secret, code, time_unix, step, digits, skew_steps, algorithm)?.is_some())
}

/// A TOTP secret plus its parameters.
///
/// The secret stays inside a [`SecretValue`]: `Debug` prints it redacted.
#[derive(Debug)]
pub struct Totp {
    secret: SecretValue,
    step: u64,
    digits: u32,
    algorithm: Algorithm,
}

impl Totp {
    /// Builds a SHA-1, 30 s, 6-digit TOTP from a secret.
    pub fn new(secret: SecretValue) -> Self {
        Self {
            secret,
            step: DEFAULT_STEP,
            digits: DEFAULT_DIGITS,
            algorithm: Algorithm::Sha1,
        }
    }

    /// Overrides the time step, digit count and hash.
    pub fn with_params(mut self, step: u64, digits: u32, algorithm: Algorithm) -> Self {
        self.step = step;
        self.digits = digits;
        self.algorithm = algorithm;
        self
    }

    /// Code for an injected Unix time.
    pub fn code_at(&self, time_unix: i64) -> Result<String, TotpError> {
        totp(self.secret.expose_secret(), time_unix, self.step, self.digits, self.algorithm)
    }

    /// Checks a code at an injected Unix time, accepting +/- `skew_steps`.
    pub fn verify_at(&self, code: &str, time_unix: i64, skew_steps: u32) -> Result<bool, TotpError> {
        Ok(self.find_step(code, time_unix, skew_steps)?.is_some())
    }

    fn find_step(&self, code: &str, time_unix: i64, skew_steps: u32) -> Result<Option<u64>, TotpError> {
        find_step(
            self.secret.expose_secret(),
            code,
            time_unix,
            self.step,
            self.digits,
            skew_steps,
            self.algorithm,
        )
    }
}

/// In-memory single-use guard for verified codes.
///
/// Tracks the TOTP step of each accepted code: a code that verifies for an
/// already-used step is rejected as a replay. Entries below the current
/// verification window are pruned on every check.
///
/// Prototype limitation: this is process memory, not a durable shared store.
/// Real single-use across restarts or replicas needs the vault/relay to own the
/// used-step record; this type only demonstrates the check.
#[derive(Debug, Default)]
pub struct ReplayCache {
    used_steps: HashSet<u64>,
}

impl ReplayCache {
    /// Empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Verifies `code` at `now` and, on success, burns its step.
    ///
    /// Returns `false` for a wrong code or a replay of an accepted one.
    pub fn verify_once(&mut self, totp: &Totp, code: &str, now: i64, skew_steps: u32) -> Result<bool, TotpError> {
        let counter = validate(totp.secret.expose_secret(), now, totp.step, totp.digits, Some(skew_steps))?;
        let window_start = counter.saturating_sub(u64::from(skew_steps));
        self.used_steps.retain(|&step| step >= window_start);
        match totp.find_step(code, now, skew_steps)? {
            Some(step) if !self.used_steps.contains(&step) => {
                self.used_steps.insert(step);
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

fn validate(
    secret: &[u8],
    time_unix: i64,
    step: u64,
    digits: u32,
    skew_steps: Option<u32>,
) -> Result<u64, TotpError> {
    if secret.is_empty() {
        return Err(TotpError::EmptySecret);
    }
    if secret.len() < MIN_SECRET_LEN {
        return Err(TotpError::SecretTooShort {
            len: secret.len(),
            min: MIN_SECRET_LEN,
        });
    }
    if step == 0 {
        return Err(TotpError::InvalidStep);
    }
    if !(MIN_DIGITS..=MAX_DIGITS).contains(&digits) {
        return Err(TotpError::InvalidDigits);
    }
    if skew_steps.is_some_and(|skew| skew > MAX_SKEW_STEPS) {
        return Err(TotpError::InvalidSkew);
    }
    if time_unix < 0 {
        return Err(TotpError::InvalidTime);
    }
    Ok(time_unix as u64 / step)
}

fn find_step(
    secret: &[u8],
    code: &str,
    time_unix: i64,
    step: u64,
    digits: u32,
    skew_steps: u32,
    algorithm: Algorithm,
) -> Result<Option<u64>, TotpError> {
    let counter = validate(secret, time_unix, step, digits, Some(skew_steps))?;
    if code.len() != digits as usize || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TotpError::InvalidCode { digits });
    }
    let low = counter.saturating_sub(u64::from(skew_steps));
    let high = counter.saturating_add(u64::from(skew_steps));
    for candidate in low..=high {
        let candidate_code = render(hotp(secret, candidate, digits, algorithm)?, digits);
        if constant_time_eq(candidate_code.as_bytes(), code.as_bytes()) {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

/// RFC 4226 HOTP: HMAC, dynamic truncation, decimal modulo.
fn hotp(secret: &[u8], counter: u64, digits: u32, algorithm: Algorithm) -> Result<u32, TotpError> {
    let message = counter.to_be_bytes();
    let mut digest = [0u8; HMAC_MAX_LEN];
    let len = hmac_into(algorithm, secret, &message, &mut digest)?;
    let offset = usize::from(digest[len - 1] & 0x0f);
    let binary = (u32::from(digest[offset] & 0x7f) << 24)
        | (u32::from(digest[offset + 1]) << 16)
        | (u32::from(digest[offset + 2]) << 8)
        | u32::from(digest[offset + 3]);
    digest.zeroize();
    Ok(binary % 10u32.pow(digits))
}

fn hmac_into(
    algorithm: Algorithm,
    key: &[u8],
    message: &[u8],
    out: &mut [u8; HMAC_MAX_LEN],
) -> Result<usize, TotpError> {
    match algorithm {
        Algorithm::Sha1 => {
            let mut mac = Hmac::<Sha1>::new_from_slice(key).map_err(|_| TotpError::Hmac)?;
            mac.update(message);
            let mut tag = mac.finalize().into_bytes();
            out[..tag.len()].copy_from_slice(&tag);
            tag[..].zeroize();
            Ok(tag.len())
        }
        Algorithm::Sha256 => {
            let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| TotpError::Hmac)?;
            mac.update(message);
            let mut tag = mac.finalize().into_bytes();
            out[..tag.len()].copy_from_slice(&tag);
            tag[..].zeroize();
            Ok(tag.len())
        }
        Algorithm::Sha512 => {
            let mut mac = Hmac::<Sha512>::new_from_slice(key).map_err(|_| TotpError::Hmac)?;
            mac.update(message);
            let mut tag = mac.finalize().into_bytes();
            out[..tag.len()].copy_from_slice(&tag);
            tag[..].zeroize();
            Ok(tag.len())
        }
    }
}

fn render(code: u32, digits: u32) -> String {
    format!("{code:0width$}", width = digits as usize)
}

/// Compares equal-length byte slices without data-dependent branches over bytes.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::{
        Algorithm, DEFAULT_DIGITS, DEFAULT_STEP, MAX_SKEW_STEPS, MIN_SECRET_LEN, ReplayCache, Totp, TotpError, totp, verify,
    };
    use crate::base32::decode_base32;
    use crate::secret::SecretValue;

    const SEED_SHA1: &[u8] = b"12345678901234567890";

    #[test]
    fn six_digit_code_is_the_eight_digit_code_modulo_a_million() {
        let eight = totp(SEED_SHA1, 59, 30, 8, Algorithm::Sha1).unwrap();
        let six = totp(SEED_SHA1, 59, 30, 6, Algorithm::Sha1).unwrap();
        assert_eq!(eight, "94287082");
        assert_eq!(six, "287082");
    }

    #[test]
    fn code_is_zero_padded() {
        // 6 digits at T=59 is 287082; find no padding case? Just assert the width contract.
        for time in [59, 1_111_111_109, 1_111_111_111, 1_234_567_890, 2_000_000_000] {
            let code = totp(SEED_SHA1, time, DEFAULT_STEP, DEFAULT_DIGITS, Algorithm::Sha1).unwrap();
            assert_eq!(code.len(), 6);
            assert!(code.bytes().all(|byte| byte.is_ascii_digit()));
        }
    }

    #[test]
    fn verify_accepts_current_step_and_skew() {
        let time = 1_111_111_109;
        let code = totp(SEED_SHA1, time, 30, 8, Algorithm::Sha1).unwrap();
        assert!(verify(SEED_SHA1, &code, time, 30, 8, 0, Algorithm::Sha1).unwrap());
        // One step late: needs skew 1.
        assert!(!verify(SEED_SHA1, &code, time + 30, 30, 8, 0, Algorithm::Sha1).unwrap());
        assert!(verify(SEED_SHA1, &code, time + 30, 30, 8, 1, Algorithm::Sha1).unwrap());
        // Two steps late: needs skew 2.
        assert!(!verify(SEED_SHA1, &code, time + 60, 30, 8, 1, Algorithm::Sha1).unwrap());
        assert!(verify(SEED_SHA1, &code, time + 60, 30, 8, 2, Algorithm::Sha1).unwrap());
    }

    #[test]
    fn rejects_bad_inputs() {
        assert_eq!(
            totp(b"", 59, 30, 6, Algorithm::Sha1).unwrap_err(),
            TotpError::EmptySecret
        );
        let short = [0u8; MIN_SECRET_LEN - 1];
        assert_eq!(
            totp(&short, 59, 30, 6, Algorithm::Sha1).unwrap_err(),
            TotpError::SecretTooShort {
                len: MIN_SECRET_LEN - 1,
                min: MIN_SECRET_LEN
            }
        );
        assert_eq!(
            totp(SEED_SHA1, -1, 30, 6, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidTime
        );
        assert_eq!(
            totp(SEED_SHA1, 59, 0, 6, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidStep
        );
        assert_eq!(
            totp(SEED_SHA1, 59, 30, 5, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidDigits
        );
        assert_eq!(
            totp(SEED_SHA1, 59, 30, 9, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidDigits
        );
        assert_eq!(
            verify(SEED_SHA1, "1234567", 59, 30, 8, 0, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidCode { digits: 8 }
        );
        assert_eq!(
            verify(SEED_SHA1, "abcdef", 59, 30, 6, 0, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidCode { digits: 6 }
        );
        assert_eq!(
            verify(SEED_SHA1, "287082", 59, 30, 6, MAX_SKEW_STEPS + 1, Algorithm::Sha1).unwrap_err(),
            TotpError::InvalidSkew
        );
    }

    #[test]
    fn base32_secret_round_trip() {
        // Base32 of the RFC 6238 SHA-1 seed "12345678901234567890".
        let secret = decode_base32("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
        let totp = Totp::new(secret);
        assert_eq!(totp.code_at(59).unwrap(), "287082");
    }

    #[test]
    fn totp_debug_does_not_leak_the_secret() {
        let totp = Totp::new(SecretValue::from("hunter2-super-secret-value"));
        let debug = format!("{totp:?}");
        assert!(debug.contains("[redacted]"));
        assert!(!debug.contains("hunter2"));
    }

    #[test]
    fn replay_cache_rejects_a_second_use() {
        let mut clock = 1_111_111_109;
        let totp = Totp::new(SecretValue::from(SEED_SHA1));
        let mut cache = ReplayCache::new();
        let code = totp.code_at(clock).unwrap();

        assert!(cache.verify_once(&totp, &code, clock, 1).unwrap());
        // Same code, same step: replay.
        assert!(!cache.verify_once(&totp, &code, clock, 1).unwrap());
        // Old code is still a replay even from the next step within skew.
        clock += 30;
        assert!(!cache.verify_once(&totp, &code, clock, 1).unwrap());
        // A fresh code for the new step is accepted.
        let fresh = totp.code_at(clock).unwrap();
        assert!(cache.verify_once(&totp, &fresh, clock, 1).unwrap());
        // Wrong code is rejected and burns nothing.
        assert!(!cache.verify_once(&totp, "000000", clock, 1).unwrap());
    }
}
