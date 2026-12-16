//! OTP resolution before a Flare (P5-07): mailbox/webhook sources, typed
//! errors and single-use codes.
//!
//! The contract is: try the configured OTP sources (webhook and/or IMAP) in
//! order, within one total deadline, **before** opening a Flare. A code that
//! resolves is burned in an in-memory single-use cache and is never handed back
//! as plain text: it travels inside [`OtpCode`] (a redacted, zeroizing
//! [`SecretValue`]), and no error, `Debug` or log carries the code, the
//! credential, the message body or a URL with credentials.
//!
//! Credentials are never inline strings: a source holds an [`OtpCredential`],
//! either a `vault://...` reference resolved by an injected
//! [`OtpSecretProvider`] or an already-resolved [`SecretValue`]. The provider
//! trait is the seam the relay's secret resolver plugs into; this crate never
//! reads an environment variable or a plaintext file.
//!
//! # Flare wiring
//!
//! [`OtpResolver::resolve_before_flare`] is the coordination API: it resolves an
//! OTP first and only calls the injected Flare hook (once) when no code could
//! be resolved, returning [`OtpResolution::NeedsFlare`] with a closed
//! [`FlareReason`]. The relay's `request_flare` tool
//! (`browse-relay/src/rowse.rs`, registered around `:2747`) would call this
//! before opening the Flare; that wiring is deliberately **not** done in this
//! lane (`rowse.rs` is owned elsewhere) and no tool surface changes here.
//!
//! # Durability
//!
//! The single-use cache is memory only by default ([`OTP_CACHE_DURABILITY`]): a process
//! restart forgets burned codes. [`OtpUseCache::durable`] / [`OtpUseCache::from_env`] opt into a
//! metadata-only durable store (truncated code digests in an atomic owner-only file, see
//! [`crate::replay`]); the relay owns the path and a store that cannot be read or written fails
//! closed.
//!
//! # Real mailbox
//!
//! No real mailbox is contacted: IMAP credentials are a human gate
//! (`handoff`) and the tests use fake transports/loopback servers. The IMAP
//! client speaks the protocol over an injected [`ImapTransport`]; the shipped
//! TCP transport is plaintext, so implicit TLS on port 993 needs a TLS adapter
//! injected by the caller (see [`imap`] docs) until the mailbox gate is opened.

pub mod imap;
pub mod imap_tls;
pub mod webhook;

use std::collections::VecDeque;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::replay::{OTP_REPLAY_ENV, ReplayStore};
use crate::secret::SecretValue;

pub use imap::{ImapClient, ImapConfig, ImapTransport, TcpImapTransport};
pub use imap_tls::{DEFAULT_IMAPS_PORT, TlsImapTransport};
pub use webhook::{CodePolicy, WebhookAuth, WebhookClient, WebhookConfig, WebhookMethod};

/// Default timeout of one OTP source call (webhook request or whole IMAP flow).
pub const DEFAULT_OTP_TIMEOUT: Duration = Duration::from_secs(10);
/// Accepted range for [`DEFAULT_OTP_TIMEOUT`]-style timeouts.
pub const MAX_OTP_TIMEOUT: Duration = Duration::from_secs(120);
/// Default total deadline shared by every source of one resolve.
pub const DEFAULT_TOTAL_DEADLINE: Duration = Duration::from_secs(30);
/// Largest accepted total deadline.
pub const MAX_TOTAL_DEADLINE: Duration = Duration::from_secs(300);
/// Smallest accepted OTP code, in digits.
pub const MIN_CODE_DIGITS: usize = 6;
/// Largest accepted OTP code, in digits.
pub const MAX_CODE_DIGITS: usize = 8;
/// Default number of burned codes kept by [`OtpUseCache`].
pub const DEFAULT_CACHE_ENTRIES: usize = 256;
/// Cap on [`OtpUseCache`] entries (bounded memory).
pub const MAX_CACHE_ENTRIES: usize = 4096;
/// Durability contract of the default single-use cache (no durable store configured): memory
/// only, lost on restart. A cache built with [`OtpUseCache::durable`] or [`OtpUseCache::from_env`]
/// additionally persists metadata-only digests (see [`crate::replay`]).
pub const OTP_CACHE_DURABILITY: &str = "memory-only-lost-on-process-restart";

const MAX_VAULT_REF_LEN: usize = 512;

/// Typed OTP failures. Every variant is a static label or unit variant: no
/// variant carries a credential, a URL, a code, a message body or a server
/// text, so `Display`/`Debug` are safe to log and to forward to a Flare reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OtpError {
    /// A local configuration value is invalid. The label is static.
    #[error("the OTP configuration is invalid: {0}")]
    InvalidConfig(&'static str),
    /// The source (or the total deadline) timed out.
    #[error("the OTP source timed out")]
    Timeout,
    /// The source could not be reached, or answered 5xx/429 after every attempt.
    #[error("the OTP source is unavailable")]
    Unavailable,
    /// The source refused the credentials (401/403, IMAP `NO`/`BAD` on login).
    #[error("the OTP source refused the credentials")]
    AuthRefused,
    /// The source answered with an unusable protocol exchange.
    #[error("the OTP source answered with an unusable protocol")]
    Protocol,
    /// No code was found in the source answer (or no source had one).
    #[error("the OTP source has no code")]
    NotFound,
    /// The answer parsed but is not usable. The label is static.
    #[error("the OTP answer is malformed: {0}")]
    Malformed(&'static str),
    /// The code was already burned by a previous resolve (single-use cache).
    #[error("the OTP code was already used")]
    Reused,
    /// The configured durable replay store could not be read or written: fail closed.
    #[error("the durable replay store is unavailable")]
    ReplayStoreUnavailable,
}

/// Why a Flare is needed. Closed set derived from [`OtpError`]; it never
/// carries a code, a credential or a server text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlareReason {
    /// No source had a code.
    NoCode,
    /// The total deadline (or a source timeout) was hit.
    Timeout,
    /// A source was unreachable or retried out.
    Unavailable,
    /// A source refused the credentials.
    AuthRefused,
    /// A source answered an unusable protocol exchange.
    Protocol,
    /// A source answer was malformed or ambiguous.
    Malformed,
    /// The only code found had already been used.
    Reused,
    /// The OTP path is locally misconfigured.
    Misconfigured,
}

impl FlareReason {
    /// Stable static label (audit/copy safe).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoCode => "no_code",
            Self::Timeout => "timeout",
            Self::Unavailable => "unavailable",
            Self::AuthRefused => "auth_refused",
            Self::Protocol => "protocol",
            Self::Malformed => "malformed",
            Self::Reused => "reused",
            Self::Misconfigured => "misconfigured",
        }
    }
}

impl fmt::Display for FlareReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<OtpError> for FlareReason {
    fn from(error: OtpError) -> Self {
        match error {
            OtpError::InvalidConfig(_) => Self::Misconfigured,
            OtpError::Timeout => Self::Timeout,
            OtpError::Unavailable => Self::Unavailable,
            OtpError::AuthRefused => Self::AuthRefused,
            OtpError::Protocol => Self::Protocol,
            OtpError::NotFound => Self::NoCode,
            OtpError::Malformed(_) => Self::Malformed,
            OtpError::Reused => Self::Reused,
            OtpError::ReplayStoreUnavailable => Self::Misconfigured,
        }
    }
}

impl From<&OtpError> for FlareReason {
    fn from(error: &OtpError) -> Self {
        Self::from(*error)
    }
}

/// A resolved one-time code: 6–8 decimal digits inside a zeroizing
/// [`SecretValue`]. No `Display`, no `Clone`, no public byte access; `Debug`
/// is redacted. A caller that must feed a fill engine can move it into a
/// [`SecretValue`] through [`OtpCode::into_secret_value`].
pub struct OtpCode(SecretValue);

impl OtpCode {
    /// Wraps a code, accepting only 6–8 ASCII digits.
    pub fn from_digits(digits: &[u8]) -> Result<Self, OtpError> {
        if !is_code_digits(digits) {
            return Err(OtpError::Malformed("the OTP code is not 6-8 decimal digits"));
        }
        Ok(Self(SecretValue::from(digits.to_vec())))
    }

    /// Number of digits (never the digits themselves).
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Always false for a valid code; kept for the `len` lint contract.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Moves the code into an opaque [`SecretValue`] for a blind fill path.
    pub fn into_secret_value(self) -> SecretValue {
        self.0
    }

    /// Crate-private read for hashing only (never re-exported as text).
    fn bytes(&self) -> &[u8] {
        self.0.expose_secret()
    }
}

impl fmt::Debug for OtpCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OtpCode([redacted])")
    }
}

/// Resolves a `vault://...` reference to secret bytes. The relay's resolver is
/// the real implementation; tests inject fakes. The trait never logs and its
/// errors are [`OtpError`] (static labels only).
#[async_trait]
pub trait OtpSecretProvider: Send + Sync {
    /// Resolves one reference. The implementation owns redaction of its own
    /// transport errors.
    async fn resolve(&self, reference: &str) -> Result<SecretValue, OtpError>;
}

/// Where an OTP source credential comes from: a `vault://` reference resolved
/// by an injected provider, or an already-resolved value. `Debug` never shows
/// either.
pub enum OtpCredential {
    /// Logical reference (`vault://mount/path`), validated at construction.
    VaultRef(String),
    /// Resolved secret bytes.
    Value(SecretValue),
}

impl OtpCredential {
    /// A validated `vault://mount/path` reference.
    pub fn vault_ref(reference: impl Into<String>) -> Result<Self, OtpError> {
        let reference = reference.into();
        validate_vault_ref(&reference)?;
        Ok(Self::VaultRef(reference))
    }

    /// An already resolved, non-empty secret.
    pub fn value(secret: SecretValue) -> Result<Self, OtpError> {
        if secret.is_empty() {
            return Err(OtpError::InvalidConfig("the OTP credential is empty"));
        }
        Ok(Self::Value(secret))
    }

    /// Resolves the credential at use time. The returned copy is zeroized on
    /// drop by [`SecretValue`].
    pub(crate) async fn resolve(&self, provider: &dyn OtpSecretProvider) -> Result<SecretValue, OtpError> {
        let secret = match self {
            Self::VaultRef(reference) => provider.resolve(reference).await?,
            Self::Value(secret) => SecretValue::from(secret.expose_secret().to_vec()),
        };
        if secret.is_empty() {
            return Err(OtpError::Unavailable);
        }
        Ok(secret)
    }
}

impl fmt::Debug for OtpCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VaultRef(_) => f.write_str("OtpCredential::VaultRef([redacted])"),
            Self::Value(_) => f.write_str("OtpCredential::Value([redacted])"),
        }
    }
}

/// Bounded retry/backoff for one OTP source: `base * 2^(n-1)` capped at
/// `max_backoff`, at most `max_attempts` attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtpRetry {
    max_attempts: u32,
    base_backoff: Duration,
    max_backoff: Duration,
}

impl OtpRetry {
    /// Validates a policy: 1–10 attempts and a capped, monotone backoff.
    pub fn new(max_attempts: u32, base_backoff: Duration, max_backoff: Duration) -> Result<Self, OtpError> {
        if max_attempts == 0 || max_attempts > 10 {
            return Err(OtpError::InvalidConfig("the OTP retry attempts must be between 1 and 10"));
        }
        if base_backoff > max_backoff || max_backoff > Duration::from_secs(5) {
            return Err(OtpError::InvalidConfig("the OTP retry backoff is out of range"));
        }
        Ok(Self { max_attempts, base_backoff, max_backoff })
    }

    /// Attempts per call, including the first.
    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    /// Delay after failed attempt `attempt` (1-based).
    pub fn backoff_after(&self, attempt: u32) -> Duration {
        let shift = attempt.saturating_sub(1).min(16);
        self.base_backoff.saturating_mul(1u32 << shift).min(self.max_backoff)
    }
}

impl Default for OtpRetry {
    fn default() -> Self {
        Self { max_attempts: 3, base_backoff: Duration::from_millis(200), max_backoff: Duration::from_secs(5) }
    }
}

/// Bounded single-use guard for resolved OTP codes.
///
/// Stores only truncated SHA-256 digests of the codes (domain separated), never
/// the codes themselves. Bounded FIFO: the oldest digest is evicted when the
/// capacity is reached, so an evicted code could be accepted again (documented
/// residual). `Debug` prints counts only.
///
/// Durability is opt-in: [`Self::new`] stays memory-only, while [`Self::durable`]
/// / [`Self::from_env`] also persist each burned digest in an atomic, owner-only
/// (`0600`) file (see [`crate::replay`]); a store that cannot be read or written
/// fails closed ([`OtpError::ReplayStoreUnavailable`]).
pub struct OtpUseCache {
    used: Mutex<VecDeque<[u8; 16]>>,
    max_entries: usize,
    store: Option<Arc<ReplayStore>>,
}

impl OtpUseCache {
    /// A cache holding at most `max_entries` digests (1..=[`MAX_CACHE_ENTRIES`]).
    pub fn new(max_entries: usize) -> Result<Self, OtpError> {
        Self::build(max_entries, None)
    }

    /// A cache that also persists burned digests in the durable store at `path`.
    pub fn durable(path: impl Into<PathBuf>, max_entries: usize) -> Result<Self, OtpError> {
        validate_capacity(max_entries)?;
        let store = ReplayStore::open(path, max_entries).map_err(|_| OtpError::ReplayStoreUnavailable)?;
        Self::build(max_entries, Some(Arc::new(store)))
    }

    /// [`Self::durable`] when [`OTP_REPLAY_ENV`] names a path; memory-only when it is unset.
    pub fn from_env(max_entries: usize) -> Result<Self, OtpError> {
        validate_capacity(max_entries)?;
        let store = ReplayStore::from_env(OTP_REPLAY_ENV, max_entries).map_err(|_| OtpError::ReplayStoreUnavailable)?;
        Self::build(max_entries, store.map(Arc::new))
    }

    fn build(max_entries: usize, store: Option<Arc<ReplayStore>>) -> Result<Self, OtpError> {
        validate_capacity(max_entries)?;
        Ok(Self { used: Mutex::new(VecDeque::new()), max_entries, store })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<[u8; 16]>> {
        self.used.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Entries held by the durable store (`0` in memory-only mode).
    pub fn durable_len(&self) -> usize {
        self.store.as_ref().map_or(0, |store| store.len())
    }

    /// Burns `code`; a code already burned is refused as [`OtpError::Reused`].
    pub fn check_and_burn(&self, code: &OtpCode) -> Result<(), OtpError> {
        let digest = code_digest(code);
        if let Some(store) = &self.store {
            match store.check_and_burn(digest, 0, None) {
                Ok(true) => {}
                Ok(false) => return Err(OtpError::Reused),
                Err(_) => return Err(OtpError::ReplayStoreUnavailable),
            }
        }
        let mut used = self.lock();
        if used.contains(&digest) {
            return Err(OtpError::Reused);
        }
        if used.len() >= self.max_entries {
            used.pop_front();
        }
        used.push_back(digest);
        Ok(())
    }

    /// Number of burned digests held.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether nothing was burned yet.
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Forgets every burned digest (the durable store, when configured, is left untouched).
    pub fn clear(&self) {
        self.lock().clear();
    }
}

impl Default for OtpUseCache {
    fn default() -> Self {
        Self { used: Mutex::new(VecDeque::new()), max_entries: DEFAULT_CACHE_ENTRIES, store: None }
    }
}

impl fmt::Debug for OtpUseCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OtpUseCache").field("used", &self.lock().len()).field("max_entries", &self.max_entries).field("durable", &self.store.is_some()).finish()
    }
}

/// Which kind of source an [`OtpSource`] is (static label for audit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtpSourceKind {
    /// HTTP webhook.
    Webhook,
    /// IMAP mailbox.
    Imap,
}

impl OtpSourceKind {
    /// Stable static label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Webhook => "webhook",
            Self::Imap => "imap",
        }
    }
}

/// One configured OTP source. Order in [`OtpResolver`] is the try order.
pub enum OtpSource {
    /// HTTP webhook source.
    Webhook(WebhookClient),
    /// IMAP mailbox source.
    Imap(ImapClient),
}

impl OtpSource {
    /// Kind label.
    pub fn kind(&self) -> OtpSourceKind {
        match self {
            Self::Webhook(_) => OtpSourceKind::Webhook,
            Self::Imap(_) => OtpSourceKind::Imap,
        }
    }

    async fn fetch_code(&mut self) -> Result<OtpCode, OtpError> {
        match self {
            Self::Webhook(client) => client.fetch_code().await,
            Self::Imap(client) => client.fetch_code().await,
        }
    }
}

impl fmt::Debug for OtpSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Webhook(client) => f.debug_tuple("OtpSource::Webhook").field(client).finish(),
            Self::Imap(client) => f.debug_tuple("OtpSource::Imap").field(client).finish(),
        }
    }
}

/// What a resolve did: a code, or the decision to open a Flare.
pub enum OtpResolution {
    /// A fresh code resolved; the Flare hook was **not** called.
    Otp(OtpCode),
    /// No code resolved; the Flare hook was called once with this reason.
    NeedsFlare {
        /// Closed reason (no code, credential or server text).
        reason: FlareReason,
    },
}

impl fmt::Debug for OtpResolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Otp(code) => f.debug_tuple("OtpResolution::Otp").field(code).finish(),
            Self::NeedsFlare { reason } => f.debug_struct("OtpResolution::NeedsFlare").field("reason", reason).finish(),
        }
    }
}

/// Tries OTP sources in order within one total deadline, then decides whether
/// a Flare is needed.
pub struct OtpResolver {
    sources: Vec<OtpSource>,
    deadline: Duration,
    cache: OtpUseCache,
}

impl OtpResolver {
    /// Builds a resolver. `sources` may be empty (resolve reports
    /// [`OtpError::NotFound`]); `deadline` is the total budget of one resolve.
    pub fn new(sources: Vec<OtpSource>, deadline: Duration, cache: OtpUseCache) -> Result<Self, OtpError> {
        if deadline.is_zero() || deadline > MAX_TOTAL_DEADLINE {
            return Err(OtpError::InvalidConfig("the OTP total deadline must be between 1 ms and 300 s"));
        }
        Ok(Self { sources, deadline, cache })
    }

    /// Total deadline shared by all sources of one resolve.
    pub fn deadline(&self) -> Duration {
        self.deadline
    }

    /// The single-use cache (shared across resolves of this resolver).
    pub fn cache(&self) -> &OtpUseCache {
        &self.cache
    }

    /// Resolves one fresh code, trying sources in order within the total
    /// deadline. Errors: the first non-`NotFound` source error, `Timeout` when
    /// the deadline is hit, or `NotFound` when no source had a code.
    pub async fn resolve(&mut self) -> Result<OtpCode, OtpError> {
        let deadline = tokio::time::Instant::now() + self.deadline;
        let mut remembered: Option<OtpError> = None;
        let mut timed_out = false;
        for source in &mut self.sources {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                timed_out = true;
                break;
            }
            match tokio::time::timeout(remaining, source.fetch_code()).await {
                Err(_) => {
                    timed_out = true;
                    break;
                }
                Ok(Err(OtpError::NotFound)) => {}
                Ok(Err(error)) => {
                    remembered.get_or_insert(error);
                }
                Ok(Ok(code)) => match self.cache.check_and_burn(&code) {
                    Ok(()) => return Ok(code),
                    Err(reused) => {
                        remembered.get_or_insert(reused);
                    }
                },
            }
        }
        if timed_out {
            return Err(OtpError::Timeout);
        }
        Err(remembered.unwrap_or(OtpError::NotFound))
    }

    /// Resolves an OTP before a Flare: on success returns the code and never
    /// calls `open_flare`; on failure calls it exactly once and returns
    /// [`OtpResolution::NeedsFlare`] with the closed reason.
    pub async fn resolve_before_flare<F>(&mut self, open_flare: F) -> OtpResolution
    where
        F: FnOnce(FlareReason),
    {
        match self.resolve().await {
            Ok(code) => OtpResolution::Otp(code),
            Err(error) => {
                let reason = FlareReason::from(error);
                open_flare(reason);
                OtpResolution::NeedsFlare { reason }
            }
        }
    }
}

impl fmt::Debug for OtpResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kinds: Vec<&str> = self.sources.iter().map(|source| source.kind().as_str()).collect();
        f.debug_struct("OtpResolver").field("sources", &kinds).field("deadline", &self.deadline).field("cache", &self.cache).finish()
    }
}

impl Default for OtpResolver {
    fn default() -> Self {
        Self { sources: Vec::new(), deadline: DEFAULT_TOTAL_DEADLINE, cache: OtpUseCache::default() }
    }
}

/// Shared extractor: scans `text` for maximal ASCII digit runs and accepts
/// exactly one distinct 6–8 digit candidate. Zero candidates →
/// [`OtpError::NotFound`]; more than one distinct → [`OtpError::Malformed`]
/// (never guesses). Longer runs (dates, ids) are not candidates.
pub(crate) fn extract_code_from_text(text: &[u8]) -> Result<OtpCode, OtpError> {
    let mut candidates: Vec<&[u8]> = Vec::new();
    let mut index = 0;
    while index < text.len() {
        if text[index].is_ascii_digit() {
            let start = index;
            while index < text.len() && text[index].is_ascii_digit() {
                index += 1;
            }
            let run = &text[start..index];
            if (MIN_CODE_DIGITS..=MAX_CODE_DIGITS).contains(&run.len()) && !candidates.contains(&run) {
                candidates.push(run);
            }
        } else {
            index += 1;
        }
    }
    match candidates.len() {
        0 => Err(OtpError::NotFound),
        1 => OtpCode::from_digits(candidates[0]),
        _ => Err(OtpError::Malformed("the text has more than one candidate code")),
    }
}

/// Strict 6–8 ASCII digits.
pub(crate) fn is_code_digits(digits: &[u8]) -> bool {
    (MIN_CODE_DIGITS..=MAX_CODE_DIGITS).contains(&digits.len()) && digits.iter().all(u8::is_ascii_digit)
}

fn code_digest(code: &OtpCode) -> [u8; 16] {
    let mut hasher = Sha256::new();
    hasher.update(b"otp-use-v1|");
    hasher.update(code.bytes());
    let digest = hasher.finalize();
    let mut truncated = [0u8; 16];
    truncated.copy_from_slice(&digest[..16]);
    truncated
}

/// Bounded cache sizes only (`1..=MAX_CACHE_ENTRIES`), shared by every constructor.
fn validate_capacity(max_entries: usize) -> Result<(), OtpError> {
    if max_entries == 0 || max_entries > MAX_CACHE_ENTRIES {
        return Err(OtpError::InvalidConfig("the OTP cache size is out of range"));
    }
    Ok(())
}

pub(crate) fn validate_timeout(timeout: Duration) -> Result<Duration, OtpError> {
    if timeout.is_zero() || timeout > MAX_OTP_TIMEOUT {
        return Err(OtpError::InvalidConfig("the OTP timeout must be between 1 ms and 120 s"));
    }
    Ok(timeout)
}

pub(crate) fn validate_vault_ref(reference: &str) -> Result<(), OtpError> {
    let bad = OtpError::InvalidConfig("the OTP credential ref must be vault://mount/path with plain segments");
    let Some(rest) = reference.strip_prefix("vault://") else {
        return Err(bad);
    };
    if rest.is_empty() || reference.len() > MAX_VAULT_REF_LEN || rest.starts_with('/') || rest.ends_with('/') {
        return Err(bad);
    }
    if !rest.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/')) {
        return Err(bad);
    }
    if rest.split('/').count() < 2 || rest.split('/').any(|segment| segment.is_empty() || segment == "." || segment == "..") {
        return Err(bad);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{FlareReason, OtpCode, OtpCredential, OtpError, OtpRetry, OtpUseCache, extract_code_from_text, validate_timeout, validate_vault_ref};
    use crate::secret::SecretValue;

    const CODE: &[u8] = b"123456";

    #[test]
    fn otp_code_accepts_six_to_eight_digits_and_never_shows_them() {
        for digits in [&b"123456"[..], b"1234567", b"12345678"] {
            let code = OtpCode::from_digits(digits).unwrap();
            assert_eq!(code.len(), digits.len());
            assert!(!code.is_empty());
            let debug = format!("{code:?}");
            assert_eq!(debug, "OtpCode([redacted])");
        }
        for bad in [&b""[..], b"12345", b"123456789", b"12345a", b"12 345"] {
            assert!(OtpCode::from_digits(bad).is_err(), "{bad:?}");
        }
        let secret = OtpCode::from_digits(CODE).unwrap().into_secret_value();
        assert_eq!(secret.len(), 6);
        assert_eq!(format!("{secret:?}"), "SecretValue([redacted])");
    }

    #[test]
    fn otp_text_extraction_is_strict_and_never_guesses() {
        let code = extract_code_from_text(b"Your code is 123456. It expires in 10 minutes.").unwrap();
        assert_eq!(code.len(), 6);
        assert_eq!(extract_code_from_text(b"no code here").unwrap_err(), OtpError::NotFound);
        // A longer digit run is not a 6-8 digit candidate.
        assert_eq!(extract_code_from_text(b"order 12345678901").unwrap_err(), OtpError::NotFound);
        // Two distinct candidates: refuse instead of guessing.
        assert!(matches!(extract_code_from_text(b"123456 or 654321").unwrap_err(), OtpError::Malformed(_)));
        // The same candidate twice is one candidate.
        assert!(extract_code_from_text(b"123456 ... 123456").is_ok());
    }

    #[test]
    fn otp_cache_burns_once_and_stays_bounded() {
        let cache = OtpUseCache::new(2).unwrap();
        let first = OtpCode::from_digits(b"111111").unwrap();
        let second = OtpCode::from_digits(b"222222").unwrap();
        let third = OtpCode::from_digits(b"333333").unwrap();
        assert!(cache.check_and_burn(&first).is_ok());
        assert_eq!(cache.check_and_burn(&first).unwrap_err(), OtpError::Reused);
        assert!(cache.check_and_burn(&second).is_ok());
        assert_eq!(cache.len(), 2);
        // Third evicts the oldest digest; the newest still refuses.
        assert!(cache.check_and_burn(&third).is_ok());
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.check_and_burn(&third).unwrap_err(), OtpError::Reused);
        let debug = format!("{cache:?}");
        assert!(!debug.contains("111111") && !debug.contains("222222") && !debug.contains("333333"), "{debug}");
        assert!(debug.contains("used: 2"), "{debug}");
        cache.clear();
        assert!(cache.is_empty());
        assert!(OtpUseCache::new(0).is_err());
        assert!(OtpUseCache::new(super::MAX_CACHE_ENTRIES + 1).is_err());
    }

    #[test]
    fn otp_cache_durable_survives_restart_and_fails_closed_on_tamper() {
        let dir = std::env::temp_dir().join(format!("rowser-vault-otp-durable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("otp-replay");
        let code = OtpCode::from_digits(b"314159").expect("code");
        {
            let cache = OtpUseCache::durable(&path, 4).expect("durable cache");
            cache.check_and_burn(&code).expect("fresh");
            assert_eq!(cache.durable_len(), 1);
        }
        // Restart: the burned digest is reloaded and the same code is refused.
        let restarted = OtpUseCache::durable(&path, 4).expect("reload");
        let again = OtpCode::from_digits(b"314159").expect("code");
        assert_eq!(restarted.check_and_burn(&again).unwrap_err(), OtpError::Reused);
        // Canary: the code is never written, only its truncated digest.
        let text = std::fs::read_to_string(&path).expect("file");
        assert!(!text.contains("314159"), "{text}");
        assert!(!format!("{restarted:?}").contains("314159"));
        // Tampered content and wider permissions fail closed at construction.
        std::fs::write(&path, "rowser-replay-v1\ntampered\n").expect("tamper");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        }
        assert_eq!(OtpUseCache::durable(&path, 4).unwrap_err(), OtpError::ReplayStoreUnavailable);
        std::fs::write(&path, "rowser-replay-v1\n").expect("reset");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).expect("chmod");
        }
        assert_eq!(OtpUseCache::durable(&path, 4).unwrap_err(), OtpError::ReplayStoreUnavailable);
        // Capacity is validated before any file is opened.
        assert!(matches!(OtpUseCache::durable(&path, 0), Err(OtpError::InvalidConfig(_))));
        assert_eq!(OtpUseCache::durable(&path, super::MAX_CACHE_ENTRIES + 1).unwrap_err(), OtpError::InvalidConfig("the OTP cache size is out of range"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn otp_retry_policy_is_bounded_and_doubles() {
        let retry = OtpRetry::new(3, Duration::from_millis(20), Duration::from_millis(50)).unwrap();
        assert_eq!(retry.backoff_after(1), Duration::from_millis(20));
        assert_eq!(retry.backoff_after(2), Duration::from_millis(40));
        assert_eq!(retry.backoff_after(3), Duration::from_millis(50));
        assert_eq!(retry.backoff_after(9), Duration::from_millis(50));
        assert!(OtpRetry::new(0, Duration::ZERO, Duration::ZERO).is_err());
        assert!(OtpRetry::new(11, Duration::ZERO, Duration::ZERO).is_err());
        assert!(OtpRetry::new(2, Duration::from_secs(2), Duration::from_secs(1)).is_err());
        assert!(OtpRetry::new(2, Duration::ZERO, Duration::from_secs(6)).is_err());
        assert_eq!(OtpRetry::default().max_attempts(), 3);
    }

    #[test]
    fn otp_credential_refs_and_timeouts_are_validated_without_echo() {
        for good in ["vault://browser/mail/imap", "vault://team/app/password"] {
            assert!(validate_vault_ref(good).is_ok(), "{good}");
            assert!(OtpCredential::vault_ref(good).is_ok());
        }
        for bad in ["vault://", "vault:///x", "vault://a/", "vault://a//b", "vault://a/../b", "vault://a/b?x=1", "vault://a/b#x", "env://a/b", "vault://a b/c"]
        {
            let reference = format!("vault://canary{bad}");
            let error = OtpCredential::vault_ref(reference).unwrap_err();
            assert_eq!(error, OtpError::InvalidConfig("the OTP credential ref must be vault://mount/path with plain segments"));
            let shown = format!("{error} {error:?}");
            assert!(!shown.contains("canary"), "{bad} -> {shown}");
        }
        assert!(OtpCredential::vault_ref("").is_err());
        assert!(OtpCredential::value(SecretValue::from("")).is_err());
        assert!(OtpCredential::value(SecretValue::from("canary-value")).is_ok());
        let debug = format!("{:?} {:?}", OtpCredential::vault_ref("vault://a/b").unwrap(), OtpCredential::value(SecretValue::from("canary-value")).unwrap());
        assert!(!debug.contains("vault://") && !debug.contains("canary-value"), "{debug}");

        assert!(validate_timeout(Duration::from_millis(1)).is_ok());
        assert!(validate_timeout(Duration::ZERO).is_err());
        assert!(validate_timeout(super::MAX_OTP_TIMEOUT + Duration::from_millis(1)).is_err());
    }

    #[test]
    fn otp_errors_map_to_closed_flare_reasons() {
        let cases = [
            (OtpError::InvalidConfig("x"), FlareReason::Misconfigured),
            (OtpError::Timeout, FlareReason::Timeout),
            (OtpError::Unavailable, FlareReason::Unavailable),
            (OtpError::AuthRefused, FlareReason::AuthRefused),
            (OtpError::Protocol, FlareReason::Protocol),
            (OtpError::NotFound, FlareReason::NoCode),
            (OtpError::Malformed("x"), FlareReason::Malformed),
            (OtpError::Reused, FlareReason::Reused),
            (OtpError::ReplayStoreUnavailable, FlareReason::Misconfigured),
        ];
        for (error, reason) in cases {
            assert_eq!(FlareReason::from(error), reason);
            assert_eq!(FlareReason::from(&error), reason);
            assert_eq!(reason.to_string(), reason.as_str());
        }
        assert_eq!(FlareReason::NoCode.as_str(), "no_code");
    }
}
