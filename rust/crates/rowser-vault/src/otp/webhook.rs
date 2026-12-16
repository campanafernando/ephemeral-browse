//! HTTP webhook OTP source.
//!
//! One bounded GET/POST to a configured URL with a credential sent only in the
//! `Authorization` header (bearer or basic), then a strict extraction of a
//! 6–8 digit code from a configurable list of JSON fields (or, only when the
//! policy allows it, from the raw body). The answer body, the URL, the
//! credential and the code never reach an error, `Debug` or log: errors are
//! [`OtpError`] static labels, and the body is zeroized after extraction.
//!
//! Retry/backoff is bounded ([`OtpRetry`]) and only retries transport
//! unavailability and 5xx/429; a timeout or an auth refusal returns at once.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::Value;
use zeroize::{Zeroize, Zeroizing};

use super::{DEFAULT_OTP_TIMEOUT, OtpCode, OtpCredential, OtpError, OtpRetry, OtpSecretProvider, is_code_digits, validate_timeout};
use crate::secret::SecretValue;

/// Largest accepted webhook answer body.
pub const MAX_WEBHOOK_BODY_BYTES: u64 = 256 * 1024;
const MAX_URL_LEN: usize = 512;
const MAX_POLICY_FIELDS: usize = 8;
const MAX_FIELD_NAME_LEN: usize = 64;
const MAX_BASIC_USER_LEN: usize = 256;

/// HTTP method of the OTP webhook call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WebhookMethod {
    /// `GET` (no body), the usual read of an OTP endpoint.
    #[default]
    Get,
    /// `POST` with an empty body.
    Post,
}

/// How the credential is presented on the wire.
#[derive(Clone, PartialEq, Eq)]
pub enum WebhookAuth {
    /// `Authorization: Bearer <secret>`.
    Bearer,
    /// `Authorization: Basic base64(username:<secret>)`.
    Basic {
        /// Non-secret username; validated by [`WebhookAuth::basic`].
        username: String,
    },
}

impl WebhookAuth {
    /// A basic-auth scheme with a validated username (no `:`, no controls).
    pub fn basic(username: impl Into<String>) -> Result<Self, OtpError> {
        let username = username.into();
        if username.is_empty() || username.len() > MAX_BASIC_USER_LEN || username.chars().any(|ch| ch.is_control() || ch == ':') {
            return Err(OtpError::InvalidConfig("the OTP basic-auth username is invalid"));
        }
        Ok(Self::Basic { username })
    }
}

impl fmt::Debug for WebhookAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bearer => f.write_str("WebhookAuth::Bearer"),
            Self::Basic { .. } => f.write_str("WebhookAuth::Basic([redacted])"),
        }
    }
}

/// Which JSON fields may carry the code, and whether a raw-body scan is
/// allowed when no field matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePolicy {
    json_fields: Vec<String>,
    scan_body: bool,
}

impl CodePolicy {
    /// Fields are tried in order; each is 1–64 bytes of `[A-Za-z0-9_.-]` and at
    /// most 8 are accepted.
    pub fn new(fields: impl IntoIterator<Item = impl Into<String>>) -> Result<Self, OtpError> {
        let mut json_fields = Vec::new();
        for field in fields {
            let field = field.into();
            if field.is_empty()
                || field.len() > MAX_FIELD_NAME_LEN
                || !field.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
            {
                return Err(OtpError::InvalidConfig("the OTP JSON field name is invalid"));
            }
            if !json_fields.contains(&field) {
                json_fields.push(field);
            }
        }
        if json_fields.is_empty() || json_fields.len() > MAX_POLICY_FIELDS {
            return Err(OtpError::InvalidConfig("the OTP JSON field list must have 1 to 8 entries"));
        }
        Ok(Self { json_fields, scan_body: false })
    }

    /// The default policy: fields `code` then `otp`, no body scan.
    pub fn default_fields() -> Self {
        Self { json_fields: vec!["code".to_owned(), "otp".to_owned()], scan_body: false }
    }

    /// Also scan the raw body for one unambiguous code when no field matches.
    pub fn with_body_scan(mut self) -> Self {
        self.scan_body = true;
        self
    }

    /// Configured JSON field names, in try order.
    pub fn json_fields(&self) -> &[String] {
        &self.json_fields
    }

    /// Whether the raw body may be scanned.
    pub fn scans_body(&self) -> bool {
        self.scan_body
    }
}

impl Default for CodePolicy {
    fn default() -> Self {
        Self::default_fields()
    }
}

/// Webhook source configuration. The URL and the credential are held privately:
/// `Debug` prints a redacted URL and a redacted credential.
pub struct WebhookConfig {
    url: String,
    method: WebhookMethod,
    auth: WebhookAuth,
    credential: OtpCredential,
    timeout: Duration,
    retry: OtpRetry,
    policy: CodePolicy,
}

impl WebhookConfig {
    /// Validates the URL (`http(s)://authority[/path]`, no userinfo, no
    /// controls) and holds the credential.
    pub fn new(url: impl Into<String>, credential: OtpCredential) -> Result<Self, OtpError> {
        let url = url.into();
        validate_http_url(&url)?;
        Ok(Self {
            url,
            method: WebhookMethod::Get,
            auth: WebhookAuth::Bearer,
            credential,
            timeout: DEFAULT_OTP_TIMEOUT,
            retry: OtpRetry::default(),
            policy: CodePolicy::default(),
        })
    }

    /// Overrides the HTTP method.
    pub fn with_method(mut self, method: WebhookMethod) -> Self {
        self.method = method;
        self
    }

    /// Overrides the auth scheme.
    pub fn with_auth(mut self, auth: WebhookAuth) -> Self {
        self.auth = auth;
        self
    }

    /// Overrides the per-request timeout (1 ms..=120 s).
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, OtpError> {
        self.timeout = validate_timeout(timeout)?;
        Ok(self)
    }

    /// Overrides the retry policy.
    pub fn with_retry(mut self, retry: OtpRetry) -> Self {
        self.retry = retry;
        self
    }

    /// Overrides the code extraction policy.
    pub fn with_policy(mut self, policy: CodePolicy) -> Self {
        self.policy = policy;
        self
    }

    /// HTTP method.
    pub fn method(&self) -> WebhookMethod {
        self.method
    }

    /// Auth scheme (no credential).
    pub fn auth(&self) -> &WebhookAuth {
        &self.auth
    }

    /// Per-request timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Retry policy.
    pub fn retry(&self) -> OtpRetry {
        self.retry
    }

    /// Code extraction policy.
    pub fn policy(&self) -> &CodePolicy {
        &self.policy
    }
}

impl fmt::Debug for WebhookConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookConfig")
            .field("url", &"[redacted]")
            .field("method", &self.method)
            .field("auth", &self.auth)
            .field("credential", &self.credential)
            .field("timeout", &self.timeout)
            .field("retry", &self.retry)
            .field("policy", &self.policy)
            .finish()
    }
}

/// A webhook OTP client. The credential is resolved per call through the
/// injected provider (or copied from an inline [`SecretValue`]).
pub struct WebhookClient {
    config: WebhookConfig,
    provider: Arc<dyn OtpSecretProvider>,
    agent: ureq::Agent,
}

impl WebhookClient {
    /// Builds the client and its bounded HTTP agent (global timeout, no
    /// redirects, status codes handled by this module).
    pub fn new(config: WebhookConfig, provider: Arc<dyn OtpSecretProvider>) -> Result<Self, OtpError> {
        let agent = ureq::Agent::config_builder().timeout_global(Some(config.timeout)).max_redirects(0).http_status_as_error(false).build().new_agent();
        Ok(Self { config, provider, agent })
    }

    /// Fetches one fresh code. Never returns the body, the credential or the
    /// URL; the code travels in [`OtpCode`].
    pub async fn fetch_code(&mut self) -> Result<OtpCode, OtpError> {
        let credential = self.config.credential.resolve(self.provider.as_ref()).await?;
        let retry = self.config.retry;
        let mut attempt = 1;
        loop {
            match self.request_once(&credential).await {
                Ok((status, body)) => match classify_status(status) {
                    StatusClass::Success => return parse_code(&body, &self.config.policy),
                    StatusClass::AuthRefused => return Err(OtpError::AuthRefused),
                    StatusClass::NotFound => return Err(OtpError::NotFound),
                    StatusClass::Retryable if attempt < retry.max_attempts() => {
                        tokio::time::sleep(retry.backoff_after(attempt)).await;
                        attempt += 1;
                    }
                    StatusClass::Retryable => return Err(OtpError::Unavailable),
                    StatusClass::Bad => return Err(OtpError::Protocol),
                },
                Err(OtpError::Unavailable) if attempt < retry.max_attempts() => {
                    tokio::time::sleep(retry.backoff_after(attempt)).await;
                    attempt += 1;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// One HTTP attempt, blocking inside `spawn_blocking`. The authorization
    /// header is zeroized after the call and the body is returned zeroizing.
    async fn request_once(&self, credential: &SecretValue) -> Result<(u16, Zeroizing<Vec<u8>>), OtpError> {
        let header = self.authorization_header(credential)?;
        let agent = self.agent.clone();
        let url = self.config.url.clone();
        let method = self.config.method;
        tokio::task::spawn_blocking(move || {
            let mut response = match method {
                WebhookMethod::Get => agent.get(&url).header("Authorization", header.as_str()).call(),
                WebhookMethod::Post => agent.post(&url).header("Authorization", header.as_str()).send_empty(),
            }
            .map_err(map_transport_error)?;
            let status = response.status().as_u16();
            let body = response.body_mut().with_config().limit(MAX_WEBHOOK_BODY_BYTES).read_to_vec().map_err(|_| OtpError::Unavailable)?;
            Ok((status, Zeroizing::new(body)))
        })
        .await
        .map_err(|_| OtpError::Unavailable)?
    }

    fn authorization_header(&self, credential: &SecretValue) -> Result<Zeroizing<String>, OtpError> {
        let secret = std::str::from_utf8(credential.expose_secret()).map_err(|_| OtpError::InvalidConfig("the OTP credential is not valid UTF-8"))?;
        match &self.config.auth {
            WebhookAuth::Bearer => {
                if secret.is_empty() || !secret.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
                    return Err(OtpError::InvalidConfig("the OTP credential is not a header-safe bearer token"));
                }
                Ok(Zeroizing::new(format!("Bearer {secret}")))
            }
            WebhookAuth::Basic { username } => {
                let mut joined = Zeroizing::new(format!("{username}:"));
                joined.push_str(secret);
                let encoded = Zeroizing::new(BASE64.encode(joined.as_bytes()));
                Ok(Zeroizing::new(format!("Basic {}", encoded.as_str())))
            }
        }
    }
}

impl fmt::Debug for WebhookClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookClient").field("config", &self.config).field("provider", &"[redacted]").finish()
    }
}

fn validate_http_url(raw: &str) -> Result<(), OtpError> {
    let bad = OtpError::InvalidConfig("the OTP URL must be http(s)://authority[/path] without userinfo");
    if raw.is_empty() || raw.len() > MAX_URL_LEN || raw.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(bad);
    }
    let rest = raw.strip_prefix("http://").or_else(|| raw.strip_prefix("https://")).ok_or(bad)?;
    if rest.is_empty() || rest.starts_with('/') {
        return Err(bad);
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return Err(bad);
    }
    Ok(())
}

fn map_transport_error(error: ureq::Error) -> OtpError {
    // The ureq error can carry the URL and IO details; it is dropped here.
    match error {
        ureq::Error::Timeout(_) => OtpError::Timeout,
        _ => OtpError::Unavailable,
    }
}

enum StatusClass {
    Success,
    AuthRefused,
    NotFound,
    Retryable,
    Bad,
}

fn classify_status(status: u16) -> StatusClass {
    match status {
        200..=299 => StatusClass::Success,
        401 | 403 => StatusClass::AuthRefused,
        404 => StatusClass::NotFound,
        408 | 425 | 429 | 500..=599 => StatusClass::Retryable,
        _ => StatusClass::Bad,
    }
}

/// Strict extraction from a webhook answer: configured JSON fields first,
/// raw-body scan only when the policy allows it. Zero or one distinct
/// candidate; more than one is [`OtpError::Malformed`] (never a guess).
fn parse_code(body: &[u8], policy: &CodePolicy) -> Result<OtpCode, OtpError> {
    let parsed = serde_json::from_slice::<Value>(body);
    let mut value = match parsed {
        Ok(value) => value,
        Err(_) => {
            if policy.scans_body() {
                return super::extract_code_from_text(body);
            }
            return Err(OtpError::Malformed("the OTP answer is not JSON"));
        }
    };
    let mut candidates: Vec<Vec<u8>> = Vec::new();
    collect_candidates(&value, policy.json_fields(), &mut candidates);
    zeroize_json(&mut value);
    match candidates.len() {
        0 => {
            if policy.scans_body() {
                super::extract_code_from_text(body)
            } else {
                Err(OtpError::NotFound)
            }
        }
        1 => OtpCode::from_digits(&candidates[0]),
        _ => Err(OtpError::Malformed("the OTP answer has more than one candidate code")),
    }
}

fn collect_candidates(value: &Value, fields: &[String], out: &mut Vec<Vec<u8>>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                if fields.iter().any(|field| field == key) {
                    collect_codes(item, out);
                }
                collect_candidates(item, fields, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_candidates(item, fields, out)),
        _ => {}
    }
}

fn collect_codes(value: &Value, out: &mut Vec<Vec<u8>>) {
    match value {
        Value::String(text) => {
            let bytes = text.as_bytes();
            if is_code_digits(bytes) && !out.iter().any(|held| held == bytes) {
                out.push(bytes.to_vec());
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_codes(item, out)),
        _ => {}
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

#[cfg(test)]
mod tests {
    use super::{CodePolicy, WebhookAuth, WebhookConfig, WebhookMethod, parse_code, validate_http_url};
    use crate::otp::{OtpCredential, OtpError};
    use crate::secret::SecretValue;

    #[test]
    fn otp_webhook_urls_and_policies_are_validated_without_echo() {
        for good in ["http://127.0.0.1:8080/otp", "https://mail.example/otp?box=1"] {
            assert!(validate_http_url(good).is_ok(), "{good}");
        }
        for bad in ["", "ftp://x/y", "http://", "http:///path", "http://user:pass@host/x", "http://ho st/x"] {
            assert!(validate_http_url(bad).is_err(), "{bad}");
        }
        assert!(CodePolicy::new(["code", "otp"]).is_ok());
        assert!(CodePolicy::new(["code", "code"]).unwrap().json_fields().len() == 1);
        assert!(CodePolicy::new(Vec::<String>::new()).is_err());
        assert!(CodePolicy::new(["bad field"]).is_err());
        assert!(CodePolicy::new(["a".repeat(65)]).is_err());
        assert!(CodePolicy::new((0..9).map(|index| format!("f{index}"))).is_err());
        assert!(!CodePolicy::default_fields().scans_body());
        assert!(CodePolicy::default_fields().with_body_scan().scans_body());

        assert!(WebhookAuth::basic("user").is_ok());
        assert!(WebhookAuth::basic("").is_err());
        assert!(WebhookAuth::basic("user:name").is_err());
        assert!(WebhookAuth::basic("user\nname").is_err());
    }

    #[test]
    fn otp_webhook_code_extraction_is_strict_and_redacted() {
        let policy = CodePolicy::default();
        let code = parse_code(br#"{"code":"123456"}"#, &policy).unwrap();
        assert_eq!(code.len(), 6);
        assert_eq!(format!("{code:?}"), "OtpCode([redacted])");
        assert!(parse_code(br#"{"otp":"654321"}"#, &policy).is_ok());
        assert!(parse_code(br#"{"nested":{"otp":"654321"}}"#, &policy).is_ok());
        assert!(parse_code(br#"{"code":["123456"]}"#, &policy).is_ok());
        assert!(parse_code(br#"{"code":123456}"#, &policy).is_err());
        assert_eq!(parse_code(br#"{"other":"123456"}"#, &policy).unwrap_err(), OtpError::NotFound);
        assert!(matches!(parse_code(br#"{"code":"123456","otp":"654321"}"#, &policy).unwrap_err(), OtpError::Malformed(_)));
        assert!(matches!(parse_code(b"not json", &policy).unwrap_err(), OtpError::Malformed(_)));
        let scan_policy = policy.clone().with_body_scan();
        assert!(parse_code(b"your code is 123456", &scan_policy).is_ok());
        assert_eq!(parse_code(b"no code", &scan_policy).unwrap_err(), OtpError::NotFound);
    }

    #[test]
    fn otp_webhook_config_debug_hides_url_and_credential() {
        let config = WebhookConfig::new(
            "https://mail.example/otp?token=canary-url-token",
            OtpCredential::value(SecretValue::from("canary-webhook-credential")).unwrap(),
        )
        .unwrap()
        .with_method(WebhookMethod::Post)
        .with_auth(WebhookAuth::basic("canary-user").unwrap());
        assert_eq!(config.method(), WebhookMethod::Post);
        let debug = format!("{config:?}");
        assert!(!debug.contains("canary-url-token") && !debug.contains("canary-webhook-credential") && !debug.contains("canary-user"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
    }
}
