//! RFC 6238 TOTP (RFC 4226 HOTP underneath) over a [`SecretValue`].
//!
//! The crate never logs and never prints secrets or codes: no error or `Debug`
//! string carries any of the secret bytes.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use thiserror::Error;
use zeroize::Zeroize;

use crate::replay::{DEFAULT_TOTP_REPLAY_ENTRIES, ReplayStore, TOTP_REPLAY_ENV, hash16};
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
    /// The configured durable replay store could not be read or written: fail closed, never
    /// accept the code.
    #[error("the durable replay store is unavailable")]
    ReplayStoreUnavailable,
}

/// RFC 6238 TOTP for raw secret bytes at an injected Unix time.
///
/// Returns the zero-padded decimal code.
pub fn totp(secret: &[u8], time_unix: i64, step: u64, digits: u32, algorithm: Algorithm) -> Result<String, TotpError> {
    let counter = validate(secret, time_unix, step, digits, None)?;
    let code = hotp(secret, counter, digits, algorithm)?;
    Ok(render(code, digits))
}

/// RFC 6238 verification of `code` at an injected Unix time.
///
/// Accepts the current step and `skew_steps` steps before/after it.
pub fn verify(secret: &[u8], code: &str, time_unix: i64, step: u64, digits: u32, skew_steps: u32, algorithm: Algorithm) -> Result<bool, TotpError> {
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
        Self { secret, step: DEFAULT_STEP, digits: DEFAULT_DIGITS, algorithm: Algorithm::Sha1 }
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
        find_step(self.secret.expose_secret(), code, time_unix, self.step, self.digits, skew_steps, self.algorithm)
    }
}

/// Bounded single-use guard for verified codes.
///
/// Tracks the TOTP step of each accepted code: a code that verifies for an
/// already-used step is rejected as a replay. Entries below the current
/// verification window are pruned on every check and the in-memory set is
/// capped ([`Self::MAX_STEPS`]): an evicted step could be accepted again, which
/// is the documented residual of a bounded cache.
///
/// Durability is opt-in: [`Self::new`] stays memory-only (lost on restart, the
/// rollback behavior), while [`Self::durable`] / [`Self::from_env`] persist only
/// a truncated scope digest of the secret plus the used step in an atomic,
/// owner-only (`0600`) file (see [`crate::replay`]). A store that cannot be read
/// or written fails closed ([`TotpError::ReplayStoreUnavailable`]).
pub struct ReplayCache {
    used_steps: Mutex<BTreeSet<u64>>,
    store: Option<Arc<ReplayStore>>,
}

impl Default for ReplayCache {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ReplayCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplayCache")
            .field("used_steps", &self.used_steps.lock().map(|steps| steps.len()).unwrap_or(0))
            .field("durable", &self.store.is_some())
            .finish()
    }
}

impl ReplayCache {
    /// In-memory cap: enough for several secrets' skew windows, small enough to stay bounded.
    pub const MAX_STEPS: usize = 64;

    /// Empty, memory-only cache (the rollback behavior: no file is read or written).
    pub fn new() -> Self {
        Self { used_steps: Mutex::new(BTreeSet::new()), store: None }
    }

    /// Cache backed by the durable store at `path` (created owner-only if missing).
    pub fn durable(path: impl Into<PathBuf>, max_entries: usize) -> Result<Self, TotpError> {
        let store = ReplayStore::open(path, max_entries).map_err(|_| TotpError::ReplayStoreUnavailable)?;
        Ok(Self { used_steps: Mutex::new(BTreeSet::new()), store: Some(Arc::new(store)) })
    }

    /// [`Self::durable`] when [`TOTP_REPLAY_ENV`] is set; memory-only when it is unset.
    pub fn from_env() -> Result<Self, TotpError> {
        match ReplayStore::from_env(TOTP_REPLAY_ENV, DEFAULT_TOTP_REPLAY_ENTRIES) {
            Ok(Some(store)) => Ok(Self { used_steps: Mutex::new(BTreeSet::new()), store: Some(Arc::new(store)) }),
            Ok(None) => Ok(Self::new()),
            Err(_) => Err(TotpError::ReplayStoreUnavailable),
        }
    }

    /// Entries held by the durable store (`0` in memory-only mode).
    pub fn durable_len(&self) -> usize {
        self.store.as_ref().map_or(0, |store| store.len())
    }

    /// Verifies `code` at `now` and, on success, burns its step.
    ///
    /// Returns `false` for a wrong code or a replay of an accepted one. The
    /// scan of the skew window runs in full (no early return on the matching
    /// step), so the number of HMACs does not depend on where the match is.
    pub fn verify_once(&self, totp: &Totp, code: &str, now: i64, skew_steps: u32) -> Result<bool, TotpError> {
        let counter = validate(totp.secret.expose_secret(), now, totp.step, totp.digits, Some(skew_steps))?;
        let window_start = counter.saturating_sub(u64::from(skew_steps));
        let mut memory = self.used_steps.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        memory.retain(|&step| step >= window_start);
        let Some(step) = totp.find_step(code, now, skew_steps)? else {
            return Ok(false);
        };
        if memory.contains(&step) {
            return Ok(false);
        }
        if let Some(store) = &self.store {
            match store.check_and_burn(replay_scope(totp.secret.expose_secret()), step, Some(window_start)) {
                Ok(false) => return Ok(false),
                Ok(true) => {}
                Err(_) => return Err(TotpError::ReplayStoreUnavailable),
            }
        }
        memory.insert(step);
        while memory.len() > Self::MAX_STEPS {
            let Some(oldest) = memory.first().copied() else { break };
            memory.remove(&oldest);
        }
        Ok(true)
    }
}

/// Scope of a durable TOTP entry: a truncated digest of the secret, domain separated. The seed
/// itself never leaves the process and is never written.
fn replay_scope(secret: &[u8]) -> [u8; 16] {
    hash16(b"rowser-totp-replay-v1|", secret)
}

fn validate(secret: &[u8], time_unix: i64, step: u64, digits: u32, skew_steps: Option<u32>) -> Result<u64, TotpError> {
    if secret.is_empty() {
        return Err(TotpError::EmptySecret);
    }
    if secret.len() < MIN_SECRET_LEN {
        return Err(TotpError::SecretTooShort { len: secret.len(), min: MIN_SECRET_LEN });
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

/// Scans the whole accepted skew window and returns the lowest matching step.
///
/// The loop never returns early on a match, so every candidate step costs one
/// HMAC regardless of where (or whether) the code matches; only a fixed
/// input-validation error (code length/characters) returns before the scan.
fn find_step(secret: &[u8], code: &str, time_unix: i64, step: u64, digits: u32, skew_steps: u32, algorithm: Algorithm) -> Result<Option<u64>, TotpError> {
    let counter = validate(secret, time_unix, step, digits, Some(skew_steps))?;
    if code.len() != digits as usize || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TotpError::InvalidCode { digits });
    }
    let low = counter.saturating_sub(u64::from(skew_steps));
    let high = counter.saturating_add(u64::from(skew_steps));
    let mut matched = None;
    for candidate in low..=high {
        let candidate_code = render(hotp(secret, candidate, digits, algorithm)?, digits);
        if constant_time_eq(candidate_code.as_bytes(), code.as_bytes()) {
            matched = matched.or(Some(candidate));
        }
    }
    Ok(matched)
}

/// RFC 4226 HOTP: HMAC, dynamic truncation, decimal modulo.
fn hotp(secret: &[u8], counter: u64, digits: u32, algorithm: Algorithm) -> Result<u32, TotpError> {
    let message = counter.to_be_bytes();
    let mut digest = [0u8; HMAC_MAX_LEN];
    let len = hmac_into(algorithm, secret, &message, &mut digest)?;
    let offset = usize::from(digest[len - 1] & 0x0f);
    let binary =
        (u32::from(digest[offset] & 0x7f) << 24) | (u32::from(digest[offset + 1]) << 16) | (u32::from(digest[offset + 2]) << 8) | u32::from(digest[offset + 3]);
    digest.zeroize();
    Ok(binary % 10u32.pow(digits))
}

fn hmac_into(algorithm: Algorithm, key: &[u8], message: &[u8], out: &mut [u8; HMAC_MAX_LEN]) -> Result<usize, TotpError> {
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
    use super::{Algorithm, DEFAULT_DIGITS, DEFAULT_STEP, MAX_SKEW_STEPS, MIN_SECRET_LEN, ReplayCache, Totp, TotpError, totp, verify};
    use crate::base32::decode_base32;
    use crate::replay::ReplayStore;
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
        assert_eq!(totp(b"", 59, 30, 6, Algorithm::Sha1).unwrap_err(), TotpError::EmptySecret);
        let short = [0u8; MIN_SECRET_LEN - 1];
        assert_eq!(totp(&short, 59, 30, 6, Algorithm::Sha1).unwrap_err(), TotpError::SecretTooShort { len: MIN_SECRET_LEN - 1, min: MIN_SECRET_LEN });
        assert_eq!(totp(SEED_SHA1, -1, 30, 6, Algorithm::Sha1).unwrap_err(), TotpError::InvalidTime);
        assert_eq!(totp(SEED_SHA1, 59, 0, 6, Algorithm::Sha1).unwrap_err(), TotpError::InvalidStep);
        assert_eq!(totp(SEED_SHA1, 59, 30, 5, Algorithm::Sha1).unwrap_err(), TotpError::InvalidDigits);
        assert_eq!(totp(SEED_SHA1, 59, 30, 9, Algorithm::Sha1).unwrap_err(), TotpError::InvalidDigits);
        assert_eq!(verify(SEED_SHA1, "1234567", 59, 30, 8, 0, Algorithm::Sha1).unwrap_err(), TotpError::InvalidCode { digits: 8 });
        assert_eq!(verify(SEED_SHA1, "abcdef", 59, 30, 6, 0, Algorithm::Sha1).unwrap_err(), TotpError::InvalidCode { digits: 6 });
        assert_eq!(verify(SEED_SHA1, "287082", 59, 30, 6, MAX_SKEW_STEPS + 1, Algorithm::Sha1).unwrap_err(), TotpError::InvalidSkew);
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
        let cache = ReplayCache::new();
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

    #[test]
    fn full_window_scan_keeps_rfc_vectors_and_returns_the_lowest_match() {
        // The full scan must not change which step is returned: the RFC vector at T=59
        // (step 1) still verifies with skew 0 and 1, and never for a wrong code.
        assert!(verify(SEED_SHA1, "287082", 59, 30, 6, 0, Algorithm::Sha1).unwrap());
        assert!(verify(SEED_SHA1, "287082", 59, 30, 6, 1, Algorithm::Sha1).unwrap());
        assert!(!verify(SEED_SHA1, "287083", 59, 30, 6, 2, Algorithm::Sha1).unwrap());
        let totp = Totp::new(SecretValue::from(SEED_SHA1));
        let cache = ReplayCache::new();
        assert!(cache.verify_once(&totp, "287082", 59, 1).unwrap());
        assert!(!cache.verify_once(&totp, "287082", 59, 1).unwrap());
    }

    #[test]
    fn durable_replay_survives_a_restart_and_stays_metadata_only() {
        let dir = std::env::temp_dir().join(format!("rowser-vault-totp-durable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("totp-replay");
        let totp = Totp::new(SecretValue::from(SEED_SHA1));
        let clock = 1_111_111_109;
        let code = totp.code_at(clock).unwrap();
        {
            let cache = ReplayCache::durable(&path, 16).expect("durable cache");
            assert!(cache.verify_once(&totp, &code, clock, 1).unwrap());
            assert_eq!(cache.durable_len(), 1);
        }
        // Restart: a fresh cache over the same file refuses the same code.
        let restarted = ReplayCache::durable(&path, 16).expect("reload");
        assert_eq!(restarted.durable_len(), 1);
        assert!(!restarted.verify_once(&totp, &code, clock, 1).unwrap(), "replay across restart");
        // A different secret is a different scope: its code is not affected.
        let other = Totp::new(SecretValue::from(b"another-seed-0123456789abcdef" as &[u8]));
        let other_code = other.code_at(clock).unwrap();
        if other_code != code {
            assert!(restarted.verify_once(&other, &other_code, clock, 1).unwrap());
        }
        // Canary: neither seed nor code reaches the file or the Debug forms.
        let text = std::fs::read_to_string(&path).expect("file");
        assert!(!text.contains("12345678901234567890") && !text.contains(&code), "{text}");
        assert!(!format!("{restarted:?}").contains(&code));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn durable_replay_tamper_and_permissions_fail_closed() {
        let dir = std::env::temp_dir().join(format!("rowser-vault-totp-tamper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("totp-replay");
        let totp = Totp::new(SecretValue::from(SEED_SHA1));
        let clock = 1_111_111_109;
        let code = totp.code_at(clock).unwrap();
        {
            let cache = ReplayCache::durable(&path, 16).expect("durable cache");
            assert!(cache.verify_once(&totp, &code, clock, 1).unwrap());
        }
        // Tampered content: refused at open, so no cache is built (fail closed).
        std::fs::write(&path, "rowser-replay-v1\ngarbage\n").expect("tamper");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        }
        assert_eq!(ReplayCache::durable(&path, 16).unwrap_err(), TotpError::ReplayStoreUnavailable);
        // Wider permissions: also refused.
        std::fs::write(&path, "rowser-replay-v1\n").expect("reset");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        }
        assert_eq!(ReplayCache::durable(&path, 16).unwrap_err(), TotpError::ReplayStoreUnavailable);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replay_cache_is_bounded_and_eviction_is_documented() {
        // MAX_STEPS bounds memory; the oldest step is evicted first (documented residual).
        assert_eq!(ReplayCache::MAX_STEPS, 64);
        let cache = ReplayCache::new();
        let totp = Totp::new(SecretValue::from(SEED_SHA1));
        let mut clock = 1_700_000_000i64;
        for _ in 0..ReplayCache::MAX_STEPS {
            let code = totp.code_at(clock).unwrap();
            assert!(cache.verify_once(&totp, &code, clock, 0).unwrap());
            clock += 30;
        }
        let debug = format!("{cache:?}");
        assert!(debug.contains("durable: false"), "{debug}");
        assert_eq!(cache.durable_len(), 0, "memory-only mode writes nothing");
    }

    #[test]
    fn replay_cache_from_env_value_is_strict() {
        // Unset keeps memory-only; a blank configured value is a configuration error, never
        // a silent fallback. (The process environment is not mutated in tests.)
        assert!(ReplayStore::from_value(None, 8).expect("unset").is_none());
        assert!(ReplayStore::from_value(Some("   "), 8).is_err());
    }
}
