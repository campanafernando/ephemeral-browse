//! OpenBao KV v2 reader.
//!
//! A typed, allowlisted HTTP(S) client for one OpenBao KV v2 mount:
//! `GET <base>/v1/<mount>/data/<path>` with `X-Vault-Token` sent only on the
//! wire (never in a log, `Debug` or error). The JSON answer is read as
//! `data.data.<key>` and the requested value is moved into a [`SecretValue`];
//! every other string in the answer is zeroized before the body is dropped.
//!
//! There is no fallback: when the vault is unreachable, forbidden or missing
//! the key, the call fails with a typed [`OpenBaoError`] and never reads an
//! environment variable or a plaintext file. The base URL origin must be in the
//! caller's allowlist before any connection is attempted, and redirects are
//! disabled so the token cannot be replayed to another host.
//!
//! TLS is provided by `ureq`/`rustls` with the platform verifier (the same
//! stack the relay already uses); tests exercise the plain-HTTP loopback path.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

use crate::secret::SecretValue;

/// Default per-request timeout (connect + read).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// Default number of attempts (the first try plus retries).
pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;
/// Default first backoff; doubled per failed attempt up to [`MAX_BACKOFF`].
pub const DEFAULT_BACKOFF: Duration = Duration::from_millis(200);
/// Cap on a single backoff.
pub const MAX_BACKOFF: Duration = Duration::from_secs(5);
/// Largest accepted answer body.
pub const MAX_BODY_BYTES: u64 = 1024 * 1024;
/// Largest accepted ref path, in bytes.
const MAX_REF_LEN: usize = 512;
/// Largest accepted key name, in bytes.
const MAX_KEY_LEN: usize = 256;

/// Typed vault failures. No variant carries the token, a URL with credentials
/// or a secret value; `Display` and `Debug` are safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OpenBaoError {
    /// The vault could not be reached, timed out, or answered 5xx/429 after every attempt.
    #[error("the vault is unavailable")]
    VaultUnavailable,
    /// The base origin is not allowlisted, or the vault answered 403.
    #[error("the vault refused the request")]
    Forbidden,
    /// The mount/path or the requested key does not exist (404 or absent key).
    #[error("the vault has no such secret")]
    NotFound,
    /// A malformed local input or an unexpected vault answer. The reason is a static label.
    #[error("the vault answer was not usable: {0}")]
    BadResponse(&'static str),
}

impl OpenBaoError {
    /// Whether another attempt could plausibly succeed (network/timeout/5xx).
    pub fn retryable(self) -> bool {
        matches!(self, Self::VaultUnavailable)
    }
}

/// Retry and backoff knobs. Deterministic: the delay before attempt `n + 1` is
/// `base * 2^(n - 1)` capped at `max_backoff`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    max_attempts: u32,
    base_backoff: Duration,
    max_backoff: Duration,
}

impl RetryPolicy {
    /// A policy with at least one attempt and a non-decreasing capped backoff.
    pub fn new(max_attempts: u32, base_backoff: Duration, max_backoff: Duration) -> Result<Self, OpenBaoError> {
        if max_attempts == 0 || max_attempts > 10 {
            return Err(OpenBaoError::BadResponse("retry attempts must be between 1 and 10"));
        }
        if base_backoff > max_backoff || max_backoff > MAX_BACKOFF {
            return Err(OpenBaoError::BadResponse("retry backoff is out of range"));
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
        let scaled = self.base_backoff.saturating_mul(1u32 << shift);
        scaled.min(self.max_backoff)
    }
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self { max_attempts: DEFAULT_MAX_ATTEMPTS, base_backoff: DEFAULT_BACKOFF, max_backoff: MAX_BACKOFF }
    }
}

/// One OpenBao mount: validated base URL, allowlisted origin and retry policy.
/// The token lives on the client, never here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenBaoConfig {
    base_url: String,
    origin: String,
    allowed_origins: Vec<String>,
    timeout: Duration,
    retry: RetryPolicy,
}

impl OpenBaoConfig {
    /// Validates `base_url` (`http(s)://authority[/prefix]`, no userinfo, query
    /// or fragment) and the allowlisted origins (`scheme://authority`).
    pub fn new(base_url: impl Into<String>, allowed_origins: impl IntoIterator<Item = impl Into<String>>) -> Result<Self, OpenBaoError> {
        let (base_url, origin) = split_base_url(&base_url.into())?;
        let mut allowed = Vec::new();
        for raw in allowed_origins {
            allowed.push(normalize_origin(&raw.into())?);
        }
        Ok(Self { base_url, origin, allowed_origins: allowed, timeout: DEFAULT_TIMEOUT, retry: RetryPolicy::default() })
    }

    /// Per-request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, OpenBaoError> {
        if timeout.is_zero() || timeout > Duration::from_secs(120) {
            return Err(OpenBaoError::BadResponse("timeout is out of range"));
        }
        self.timeout = timeout;
        Ok(self)
    }

    /// Retry policy.
    pub fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// Normalized `scheme://authority` of the base URL.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// Per-request timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Retry policy.
    pub fn retry(&self) -> RetryPolicy {
        self.retry
    }
}

/// A KV v2 client. `Debug` never prints the token.
pub struct OpenBaoClient {
    config: OpenBaoConfig,
    token: SecretValue,
    agent: ureq::Agent,
}

impl OpenBaoClient {
    /// Builds a client. `token` is a header-safe UTF-8 bearer token, held in a
    /// zeroizing [`SecretValue`] for the client's lifetime.
    pub fn new(config: OpenBaoConfig, token: SecretValue) -> Result<Self, OpenBaoError> {
        let token_text = std::str::from_utf8(token.expose_secret()).map_err(|_| OpenBaoError::BadResponse("the vault token is not valid UTF-8"))?;
        if token_text.is_empty() {
            return Err(OpenBaoError::BadResponse("the vault token is empty"));
        }
        if token_text.chars().any(|ch| ch.is_control() || ch == ' ') {
            return Err(OpenBaoError::BadResponse("the vault token is not a header-safe value"));
        }
        let agent = ureq::Agent::config_builder().timeout_global(Some(config.timeout)).max_redirects(0).http_status_as_error(false).build().new_agent();
        Ok(Self { config, token, agent })
    }

    /// The configured base origin (no credential by construction).
    pub fn origin(&self) -> &str {
        self.config.origin()
    }

    /// Reads one string key from a KV v2 ref (`vault://mount/path` or
    /// `mount/path`). The origin allowlist is checked before any connection.
    pub async fn read_kv(&self, reference: &str, key: &str) -> Result<SecretValue, OpenBaoError> {
        // Fail closed on the origin allowlist before parsing anything else.
        if !self.config.allowed_origins.iter().any(|allowed| allowed == &self.config.origin) {
            return Err(OpenBaoError::Forbidden);
        }
        let (mount, path) = parse_kv_reference(reference)?;
        if key.is_empty() || key.len() > MAX_KEY_LEN || key.chars().any(char::is_control) {
            return Err(OpenBaoError::BadResponse("the KV key name is invalid"));
        }
        let url = format!("{}/v1/{mount}/data/{path}", self.config.base_url);
        let retry = self.config.retry;
        let mut attempt = 1;
        loop {
            match self.request_once(&url).await {
                Ok((status, body)) => match classify_status(status) {
                    StatusClass::Success => return parse_kv_answer(&body, key),
                    StatusClass::Forbidden => return Err(OpenBaoError::Forbidden),
                    StatusClass::NotFound => return Err(OpenBaoError::NotFound),
                    StatusClass::Retryable if attempt < retry.max_attempts() => {
                        tokio::time::sleep(retry.backoff_after(attempt)).await;
                        attempt += 1;
                    }
                    StatusClass::Retryable => return Err(OpenBaoError::VaultUnavailable),
                    StatusClass::Bad => return Err(OpenBaoError::BadResponse("unexpected status")),
                },
                Err(error) if error.retryable() && attempt < retry.max_attempts() => {
                    tokio::time::sleep(retry.backoff_after(attempt)).await;
                    attempt += 1;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// Reads one KV key as text, for callers that must hand the value to a
    /// text-shaped secret type (the relay's `SecretResolver`). The conversion
    /// happens inside this crate, where `expose_secret` is visible: the
    /// [`SecretValue`] from [`Self::read_kv`] is dropped (and zeroized) as
    /// soon as the `String` is built, and a non-UTF-8 value is a typed
    /// [`OpenBaoError::BadResponse`], never a lossy coercion. The returned
    /// `String` is the caller's to move into its zeroizing container and
    /// drop; it is never logged here.
    pub async fn read_kv_text(&self, reference: &str, key: &str) -> Result<String, OpenBaoError> {
        let secret = self.read_kv(reference, key).await?;
        std::str::from_utf8(secret.expose_secret()).map(str::to_owned).map_err(|_| OpenBaoError::BadResponse("the KV value is not UTF-8"))
    }

    /// One HTTP attempt. The token is copied into a zeroizing buffer for the
    /// blocking call and wiped when it returns.
    async fn request_once(&self, url: &str) -> Result<(u16, Zeroizing<Vec<u8>>), OpenBaoError> {
        let token = Zeroizing::new(
            std::str::from_utf8(self.token.expose_secret()).map_err(|_| OpenBaoError::BadResponse("the vault token is not valid UTF-8"))?.to_owned(),
        );
        let agent = self.agent.clone();
        let url = url.to_owned();
        tokio::task::spawn_blocking(move || {
            let mut response = agent.get(&url).header("X-Vault-Token", token.as_str()).call().map_err(map_transport_error)?;
            let status = response.status().as_u16();
            let body = response.body_mut().with_config().limit(MAX_BODY_BYTES).read_to_vec().map_err(|_| OpenBaoError::VaultUnavailable)?;
            Ok((status, Zeroizing::new(body)))
        })
        .await
        .map_err(|_| OpenBaoError::VaultUnavailable)?
    }
}

impl fmt::Debug for OpenBaoClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenBaoClient").field("config", &self.config).field("token", &"[redacted]").finish()
    }
}

fn map_transport_error(_: ureq::Error) -> OpenBaoError {
    // The ureq error can carry the URL and IO details; it is dropped here so
    // nothing reaches our error values.
    OpenBaoError::VaultUnavailable
}

enum StatusClass {
    Success,
    Forbidden,
    NotFound,
    Retryable,
    Bad,
}

fn classify_status(status: u16) -> StatusClass {
    match status {
        200..=299 => StatusClass::Success,
        403 => StatusClass::Forbidden,
        404 => StatusClass::NotFound,
        408 | 425 | 429 | 500..=599 => StatusClass::Retryable,
        _ => StatusClass::Bad,
    }
}

#[derive(Deserialize)]
struct KvEnvelope {
    data: KvData,
}

#[derive(Deserialize)]
struct KvData {
    #[serde(default)]
    data: serde_json::Map<String, Value>,
}

/// `data.data.<key>`, moved into a zeroizing value; every other string in the
/// answer is wiped. A missing or non-string key is refused, never coerced.
fn parse_kv_answer(body: &[u8], key: &str) -> Result<SecretValue, OpenBaoError> {
    let mut envelope: KvEnvelope = serde_json::from_slice(body).map_err(|_| OpenBaoError::BadResponse("the answer is not KV v2 JSON"))?;
    let value = envelope.data.data.remove(key).ok_or(OpenBaoError::NotFound)?;
    for leftover in envelope.data.data.values_mut() {
        zeroize_json(leftover);
    }
    match value {
        Value::String(text) => Ok(SecretValue::from(text)),
        _ => Err(OpenBaoError::BadResponse("the KV key is not a string secret")),
    }
}

fn zeroize_json(value: &mut Value) {
    match value {
        Value::String(text) => text.zeroize(),
        Value::Array(items) => items.iter_mut().for_each(zeroize_json),
        Value::Object(map) => map.values_mut().for_each(zeroize_json),
        _ => {}
    }
}

/// Splits a base URL into the request prefix and its normalized origin.
fn split_base_url(raw: &str) -> Result<(String, String), OpenBaoError> {
    let raw = raw.trim();
    let bad = OpenBaoError::BadResponse("the vault base URL must be http(s)://authority[/prefix] without userinfo, query or fragment");
    if raw.is_empty() || raw.len() > 512 || raw.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(bad);
    }
    let (scheme, rest) = if let Some(rest) = raw.strip_prefix("http://") {
        ("http", rest)
    } else if let Some(rest) = raw.strip_prefix("https://") {
        ("https", rest)
    } else {
        return Err(bad);
    };
    if rest.contains('?') || rest.contains('#') || rest.contains('@') || rest.contains('\\') {
        return Err(bad);
    }
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.chars().any(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, ':' | '.' | '-' | '[' | ']' | '_'))) {
        return Err(bad);
    }
    let path = path.trim_end_matches('/');
    if path.split('/').any(|segment| segment == ".." || segment == ".") {
        return Err(bad);
    }
    let authority = authority.to_ascii_lowercase();
    let origin = origin_of(scheme, &authority);
    Ok((format!("{scheme}://{authority}{path}"), origin))
}

/// Normalizes `scheme://authority` (no path, userinfo, query or fragment).
fn normalize_origin(raw: &str) -> Result<String, OpenBaoError> {
    let raw = raw.trim();
    let bad = OpenBaoError::BadResponse("an allowed origin must be scheme://authority");
    if raw.is_empty() || raw.len() > 256 || raw.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(bad);
    }
    let (scheme, rest) = if let Some(rest) = raw.strip_prefix("http://") {
        ("http", rest)
    } else if let Some(rest) = raw.strip_prefix("https://") {
        ("https", rest)
    } else {
        return Err(bad);
    };
    if rest.is_empty() || rest.contains('/') || rest.contains('?') || rest.contains('#') || rest.contains('@') || rest.contains('\\') {
        return Err(bad);
    }
    Ok(origin_of(scheme, &rest.to_ascii_lowercase()))
}

fn origin_of(scheme: &str, authority: &str) -> String {
    let authority = match (scheme, authority.strip_suffix(":80")) {
        ("http", Some(stripped)) => stripped,
        (_, _) => authority,
    };
    let authority = match (scheme, authority.strip_suffix(":443")) {
        ("https", Some(stripped)) => stripped,
        (_, _) => authority,
    };
    format!("{scheme}://{authority}")
}

/// `vault://mount/path` or `mount/path` → `(mount, path)`. Only plain segments:
/// no escapes, query, fragment, empty, `.` or `..` segments.
fn parse_kv_reference(raw: &str) -> Result<(String, String), OpenBaoError> {
    let raw = raw.trim();
    let raw = raw.strip_prefix("vault://").unwrap_or(raw);
    let bad = OpenBaoError::BadResponse("the secret ref must be mount/path with plain segments");
    if raw.is_empty() || raw.len() > MAX_REF_LEN || raw.starts_with('/') || raw.ends_with('/') {
        return Err(bad);
    }
    if !raw.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/')) {
        return Err(bad);
    }
    let segments: Vec<&str> = raw.split('/').collect();
    if segments.len() < 2 || segments.iter().any(|segment| segment.is_empty() || *segment == "." || *segment == "..") {
        return Err(bad);
    }
    Ok((segments[0].to_string(), segments[1..].join("/")))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::time::Instant;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::*;

    const TOKEN: &str = "test-token-not-a-real-secret";
    const CANARY: &str = "CANARY-openbao-value";

    enum Reply {
        Http { status: u16, body: String },
        Close,
        Delay { delay: Duration, status: u16, body: String },
    }

    struct FakeVault {
        url: String,
        requests: Arc<Mutex<Vec<String>>>,
        task: JoinHandle<()>,
    }

    impl FakeVault {
        async fn start(replies: Vec<Reply>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let recorded = requests.clone();
            let task = tokio::spawn(async move {
                let mut index = 0usize;
                loop {
                    let Ok((mut stream, _)) = listener.accept().await else { return };
                    let mut buffer = Vec::new();
                    let mut chunk = [0u8; 1024];
                    while let Ok(read) = stream.read(&mut chunk).await {
                        if read == 0 {
                            break;
                        }
                        buffer.extend_from_slice(&chunk[..read]);
                        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                            break;
                        }
                        if buffer.len() > 64 * 1024 {
                            break;
                        }
                    }
                    recorded.lock().unwrap().push(format!("{}", String::from_utf8_lossy(&buffer)));
                    let reply = replies.get(index).or_else(|| replies.last());
                    index += 1;
                    match reply {
                        Some(Reply::Http { status, body }) => {
                            let _ = write_response(&mut stream, *status, body).await;
                        }
                        Some(Reply::Delay { delay, status, body }) => {
                            tokio::time::sleep(*delay).await;
                            let _ = write_response(&mut stream, *status, body).await;
                        }
                        Some(Reply::Close) | None => {}
                    }
                }
            });
            Self { url, requests, task }
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Drop for FakeVault {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    async fn write_response(stream: &mut tokio::net::TcpStream, status: u16, body: &str) -> std::io::Result<()> {
        let reason = match status {
            200 => "OK",
            403 => "Forbidden",
            404 => "Not Found",
            500 => "Internal Server Error",
            _ => "Status",
        };
        let response =
            format!("HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        stream.write_all(response.as_bytes()).await?;
        stream.flush().await
    }

    fn kv_body(key: &str, value: &str) -> String {
        format!(r#"{{"request_id":"r","data":{{"data":{{"{key}":"{value}"}},"metadata":{{"version":1}}}}}}"#)
    }

    fn test_client(url: &str, allowed: &[&str], retry: RetryPolicy, timeout: Duration) -> OpenBaoClient {
        let config = OpenBaoConfig::new(url, allowed.iter().copied()).unwrap().with_timeout(timeout).unwrap().with_retry(retry);
        OpenBaoClient::new(config, SecretValue::from(TOKEN)).unwrap()
    }

    #[tokio::test]
    async fn openbao_kv_v2_success_reads_data_data_key() {
        let vault = FakeVault::start(vec![Reply::Http { status: 200, body: kv_body("password", CANARY) }]).await;
        let client = test_client(&vault.url, &[&vault.url], RetryPolicy::default(), Duration::from_secs(2));
        let secret = client.read_kv("vault://team/app/password", "password").await.unwrap();
        assert_eq!(secret.len(), CANARY.len());
        assert_eq!(format!("{secret:?}"), "SecretValue([redacted])");
        let requests = vault.requests();
        assert_eq!(requests.len(), 1);
        let request = requests[0].to_lowercase();
        assert!(request.starts_with("get /v1/team/data/app/password http/1.1"), "{request}");
        assert!(request.contains(&format!("x-vault-token: {TOKEN}")), "{request}");
    }

    #[tokio::test]
    async fn openbao_origin_outside_the_allowlist_is_forbidden_before_any_network() {
        let vault = FakeVault::start(vec![Reply::Http { status: 200, body: kv_body("password", CANARY) }]).await;
        let client = test_client(&vault.url, &["https://vault.example"], RetryPolicy::default(), Duration::from_secs(2));
        let error = client.read_kv("team/app/password", "password").await.unwrap_err();
        assert_eq!(error, OpenBaoError::Forbidden);
        assert!(vault.requests().is_empty(), "no request may be sent when the origin is not allowlisted");
    }

    #[tokio::test]
    async fn openbao_403_is_forbidden_and_404_is_not_found() {
        let vault = FakeVault::start(vec![Reply::Http { status: 403, body: "{}".into() }]).await;
        let client = test_client(&vault.url, &[&vault.url], RetryPolicy::default(), Duration::from_secs(2));
        assert_eq!(client.read_kv("team/app/password", "password").await.unwrap_err(), OpenBaoError::Forbidden);

        let vault = FakeVault::start(vec![Reply::Http { status: 404, body: "{}".into() }]).await;
        let client = test_client(&vault.url, &[&vault.url], RetryPolicy::default(), Duration::from_secs(2));
        assert_eq!(client.read_kv("team/app/password", "password").await.unwrap_err(), OpenBaoError::NotFound);

        let vault = FakeVault::start(vec![Reply::Http { status: 200, body: kv_body("other", CANARY) }]).await;
        let client = test_client(&vault.url, &[&vault.url], RetryPolicy::default(), Duration::from_secs(2));
        assert_eq!(client.read_kv("team/app/password", "password").await.unwrap_err(), OpenBaoError::NotFound);
    }

    #[tokio::test]
    async fn openbao_timeout_is_unavailable_and_never_leaks_the_token_or_value() {
        let vault = FakeVault::start(vec![Reply::Delay { delay: Duration::from_secs(2), status: 200, body: kv_body("password", CANARY) }]).await;
        let client = test_client(
            &vault.url,
            &[&vault.url],
            RetryPolicy::new(1, Duration::from_millis(1), Duration::from_millis(1)).unwrap(),
            Duration::from_millis(100),
        );
        let error = client.read_kv("team/app/password", "password").await.unwrap_err();
        assert_eq!(error, OpenBaoError::VaultUnavailable);
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(TOKEN), "{shown}");
        assert!(!shown.contains(CANARY), "{shown}");
        let debug = format!("{client:?}");
        assert!(!debug.contains(TOKEN), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
    }

    #[tokio::test]
    async fn openbao_retries_with_backoff_and_then_succeeds() {
        let vault = FakeVault::start(vec![
            Reply::Http { status: 500, body: "{}".into() },
            Reply::Close,
            Reply::Http { status: 200, body: kv_body("password", CANARY) },
        ])
        .await;
        let retry = RetryPolicy::new(3, Duration::from_millis(20), Duration::from_millis(50)).unwrap();
        let client = test_client(&vault.url, &[&vault.url], retry, Duration::from_secs(2));
        let started = Instant::now();
        let secret = client.read_kv("team/app/password", "password").await.unwrap();
        assert_eq!(secret.len(), CANARY.len());
        assert!(started.elapsed() >= Duration::from_millis(20), "backoff must be waited out");
        assert_eq!(vault.requests().len(), 3);
        assert_eq!(retry.backoff_after(1), Duration::from_millis(20));
        assert_eq!(retry.backoff_after(2), Duration::from_millis(40));
        assert_eq!(retry.backoff_after(3), Duration::from_millis(50));
    }

    #[tokio::test]
    async fn openbao_never_falls_back_to_env_or_plaintext() {
        // A 404 stays a typed NotFound: nothing here reads VAULT_TOKEN/OPENBAO_*
        // or a plaintext file (there is no env access in the client at all).
        let vault = FakeVault::start(vec![Reply::Http { status: 404, body: "{}".into() }]).await;
        let client = test_client(&vault.url, &[&vault.url], RetryPolicy::default(), Duration::from_secs(2));
        assert_eq!(client.read_kv("team/app/password", "password").await.unwrap_err(), OpenBaoError::NotFound);
    }

    #[test]
    fn openbao_urls_and_refs_are_validated_without_echoing_them() {
        let error = OpenBaoConfig::new("http://user:password@127.0.0.1:8200", ["http://127.0.0.1:8200"]).unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("user:password"), "{shown}");
        assert!(!shown.contains("password@"), "{shown}");
        assert!(!shown.contains('@'), "{shown}");
        assert_eq!(error, OpenBaoError::BadResponse("the vault base URL must be http(s)://authority[/prefix] without userinfo, query or fragment"));

        assert!(OpenBaoConfig::new("https://vault.example/prefix/", ["https://vault.example"]).is_ok());
        assert!(OpenBaoConfig::new("http://127.0.0.1:8200", ["http://127.0.0.1:8200"]).is_ok());
        assert!(OpenBaoConfig::new("http://127.0.0.1:8200", ["http://127.0.0.1:8200/"]).is_err());
        assert!(OpenBaoConfig::new("http://127.0.0.1:8200", ["http://127.0.0.1:8200/path"]).is_err());

        for raw in ["", "vault://", "vault://../pii/x", "vault://kv//data//x", "vault://kv/x?y=1", "vault://kv/x#y", r"vault://kv\x", "vault://kv/x%2e%2e"] {
            assert!(parse_kv_reference(raw).is_err(), "{raw:?} must refuse");
        }
        assert_eq!(parse_kv_reference("vault://team/app/password").unwrap(), ("team".to_string(), "app/password".to_string()));
        assert_eq!(parse_kv_reference("team/app").unwrap(), ("team".to_string(), "app".to_string()));
    }

    #[test]
    fn openbao_retry_policy_is_bounded() {
        assert!(RetryPolicy::new(0, Duration::ZERO, Duration::ZERO).is_err());
        assert!(RetryPolicy::new(11, Duration::ZERO, Duration::ZERO).is_err());
        assert!(RetryPolicy::new(2, Duration::from_secs(2), Duration::from_secs(1)).is_err());
        assert_eq!(RetryPolicy::default().max_attempts(), DEFAULT_MAX_ATTEMPTS);
    }
}
