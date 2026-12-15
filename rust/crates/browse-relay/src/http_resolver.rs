//! A generic HTTP secret resolver: the public fork's only resolver.
//!
//! `OPENCODE_BROWSER_SECRET_RESOLVER_URL` (plus an optional bearer in
//! `OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN`) names a private sidecar. For a `vault://` ref the relay POSTs
//! `{"ref": "vault://<path>", "frame_origin": "https://app.example" | null}` and expects
//! `{"value": "...", "origins": ["https://app.example"]}` back. The sidecar owns whatever stands behind the ref
//! (a vault, a file, anything); this client knows no provider, and fails closed on every non-answer: non-200,
//! timeout, oversized or malformed body, missing/empty value, or an origin that is not a bare http(s) origin.
//! Error text never carries the response body. When the env var is unset nothing is installed and secret fills
//! refuse, exactly as before. A plain `http://` URL is accepted only for loopback hosts (the co-resident
//! adapter); any other resolver must be `https://`, because the bearer and the value ride this hop.
//!
//! Capability carriage (flagged off by default): with
//! `OPENCODE_BROWSER_CAPABILITY=1` the resolver first asks the panel mint
//! endpoint (`OPENCODE_BROWSER_CAPABILITY_MINT_URL`, bearer
//! `OPENCODE_BROWSER_CAPABILITY_MINT_TOKEN`) for a single-use capability bound
//! to `{ref, origin, tab, fh}`, then presents it to the adapter as the
//! `X-Secret-Capability: v1.<b64url(payload)>.<b64url(sig)>` header with the
//! body carrying `tab`/`fh` alongside `ref`/`frame_origin` (lane 02 wire
//! spec). One mint per resolve; the capability string is never logged and
//! never appears in an error. Flag off (the default): no mint call, no
//! header, legacy body -- byte-for-byte the pre-capability request.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::rlog;
use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use browse_core::secrets::{CAPABILITY_ENV, ResolvedSecret, SecretRef, SecretResolveContext, SecretResolver, SecretValue, capability_flag_on};
use serde_json::{Value, json};
use url::Url;

pub const URL_ENV: &str = "OPENCODE_BROWSER_SECRET_RESOLVER_URL";
pub const TOKEN_ENV: &str = "OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN";
pub const CAPABILITY_MINT_URL_ENV: &str = "OPENCODE_BROWSER_CAPABILITY_MINT_URL";
pub const CAPABILITY_MINT_TOKEN_ENV: &str = "OPENCODE_BROWSER_CAPABILITY_MINT_TOKEN";

/// Panel-mint carriage config. Off by default; `context` holds a `(tab, fh)`
/// preset for direct `resolve_in_context` callers (tests, builders). The
/// fill path passes its facts per call through the trait's
/// `resolve_with_context`, which takes precedence over any preset.
#[derive(Default)]
struct CapabilityConfig {
    enabled: bool,
    mint_url: Option<String>,
    mint_token: Option<String>,
    context: Arc<Mutex<Option<(String, String)>>>,
}

/// Whether a parsed URL's host is loopback: `localhost`, any 127.0.0.0/8 address, or `::1`.
fn is_loopback_host(parsed: &Url) -> bool {
    use url::Host;
    match parsed.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BODY: u64 = 64 * 1024;

pub struct HttpSecretResolver {
    url: String,
    bearer: Option<String>,
    timeout: Duration,
    capability: CapabilityConfig,
}

/// Trims and validates an http(s) hop URL: scheme http/https, plain http on
/// loopback hosts only (the bearer rides this hop), a host, and no embedded
/// credentials or fragment. Shared by the resolver URL and the mint URL.
fn validate_hop_url(raw: &str, what: &str) -> Result<String> {
    let parsed = Url::parse(raw.trim()).map_err(|_| anyhow!("the {what} is not a valid URL"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("the {what} scheme must be http or https");
    }
    // Plain http carries the bearer and the secret value unencrypted: loopback hosts only, https elsewhere.
    if parsed.scheme() == "http" && !is_loopback_host(&parsed) {
        bail!("a plain http {what} is only accepted for loopback hosts; use https otherwise");
    }
    if !parsed.host_str().is_some_and(|host| !host.is_empty()) {
        bail!("the {what} names no host");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("the {what} must not carry credentials; use the bearer token env instead");
    }
    if parsed.fragment().is_some() {
        bail!("the {what} must not carry a fragment");
    }
    Ok(raw.trim().to_string())
}

impl HttpSecretResolver {
    pub fn new(url: impl Into<String>, bearer: Option<String>) -> Result<Self> {
        Self::with_timeout(url, bearer, DEFAULT_TIMEOUT)
    }

    pub fn with_timeout(url: impl Into<String>, bearer: Option<String>, timeout: Duration) -> Result<Self> {
        let url = validate_hop_url(&url.into(), "secret resolver URL")?;
        if timeout.is_zero() {
            bail!("the secret resolver timeout must be positive");
        }
        Ok(Self { url, bearer: bearer.filter(|token| !token.trim().is_empty()), timeout, capability: CapabilityConfig::default() })
    }

    /// Enables capability carriage against the panel mint endpoint. The mint
    /// URL obeys the same hop rules as the resolver URL (https, or http on
    /// loopback). The mint token is the panel internal Bearer.
    pub fn with_capability_mint(mut self, mint_url: impl Into<String>, mint_token: Option<String>) -> Result<Self> {
        self.capability.mint_url = Some(validate_hop_url(&mint_url.into(), "capability mint URL")?);
        self.capability.mint_token = mint_token.filter(|token| !token.trim().is_empty());
        self.capability.enabled = true;
        Ok(self)
    }

    /// Binds the `(tab, fh)` field facts for direct `resolve_in_context`
    /// callers (tests, builders). `fill_secret` does not use this: it passes
    /// the live facts per call via the trait's `resolve_with_context`, so
    /// concurrent fills never share mutable context. The preset applies to
    /// every direct resolve while bound.
    pub fn with_capability_context(self, tab: impl Into<String>, fh: impl Into<String>) -> Self {
        *self.capability.context.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((tab.into(), fh.into()));
        self
    }

    pub fn capability_enabled(&self) -> bool {
        self.capability.enabled
    }

    /// The resolver named by the environment, when both are set sanely. An unset URL is a clean None; a set but
    /// invalid URL is an error the caller logs and then leaves uninstalled (fills keep failing closed).
    pub fn from_env() -> Result<Option<Self>> {
        let url = match std::env::var(URL_ENV) {
            Ok(value) if !value.trim().is_empty() => value,
            _ => return Ok(None),
        };
        let bearer = std::env::var(TOKEN_ENV).ok().filter(|token| !token.trim().is_empty());
        let mut resolver = Self::new(url, bearer)?;
        if capability_flag_on(std::env::var(CAPABILITY_ENV).ok().as_deref()) {
            let mint_url = std::env::var(CAPABILITY_MINT_URL_ENV)
                .ok()
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| anyhow!("OPENCODE_BROWSER_CAPABILITY is on but the capability mint URL is not configured"))?;
            let mint_token = std::env::var(CAPABILITY_MINT_TOKEN_ENV).ok().filter(|token| !token.trim().is_empty());
            resolver = resolver.with_capability_mint(mint_url, mint_token)?;
        }
        Ok(Some(resolver))
    }

    /// Installs the env-named resolver as the relay's secret resolver. Returns whether one was installed. At
    /// startup only; the slot stays unset (and fills refuse) when no URL is configured.
    pub(crate) fn install_from_env() -> bool {
        match Self::from_env() {
            Ok(Some(resolver)) => {
                let where_to = browse_core::origin::origin_of(&resolver.url, browse_core::origin::OriginOptions::default()).unwrap_or_default();
                crate::serve::set_secret_resolver(Arc::new(resolver));
                rlog!("secret_resolver.installed", url = where_to);
                true
            }
            Ok(None) => false,
            Err(error) => {
                crate::serve::set_secret_resolver_error(error.to_string());
                rlog!("secret_resolver.invalid_url", error = error.to_string());
                false
            }
        }
    }

    fn resolve_blocking(
        url: String,
        bearer: Option<String>,
        timeout: Duration,
        reference: String,
        frame_origin: Option<String>,
        mint: Option<(String, Option<String>)>,
        capability_ctx: Option<(String, String)>,
    ) -> Result<(String, Vec<String>, Option<String>)> {
        // Capability carriage: one mint per resolve, before the adapter call,
        // bound to this ref/origin/tab/fh. The mint answer (a credential for
        // <=120 s) is never logged and never appears in an error.
        let mut capability_header: Option<String> = None;
        let mut jti_hash: Option<String> = None;
        if let Some((tab, fh)) = &capability_ctx {
            let (mint_url, mint_token) =
                mint.ok_or_else(|| anyhow!("secret capability is enabled but no mint endpoint is configured, so nothing was filled"))?;
            let origin = frame_origin.clone().ok_or_else(|| anyhow!("secret capability needs a frame origin to bind, so nothing was filled"))?;
            // The mint failure is typed: the fill classifies it as a capability refusal without reading text.
            let capability = Self::mint_blocking(mint_url, mint_token, timeout, &reference, &origin, tab, fh)
                .map_err(|_| anyhow::Error::new(browse_core::secrets::SecretResolveError::CapabilityRefused))?;
            // Correlation only: the payload's `jti` becomes its 16-hex hash; the raw jti and the
            // capability itself stay out of every record, log, error and Debug.
            jti_hash = capability_jti_hash(&capability);
            capability_header = Some(capability);
        }
        let mut body_value = json!({ "ref": reference, "frame_origin": frame_origin });
        if let Some((tab, fh)) = &capability_ctx {
            body_value["tab"] = json!(tab);
            body_value["fh"] = json!(fh);
        }
        let body = body_value.to_string();
        let agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().new_agent();
        let mut request = agent.post(&url).header("content-type", "application/json");
        if let Some(token) = &bearer {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if let Some(capability) = &capability_header {
            request = request.header("x-secret-capability", capability);
        }
        let mut response = match request.send(body) {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(status)) => bail!("the secret resolver answered status {status}, so nothing was filled"),
            Err(_) => bail!("the secret resolver could not be reached, so nothing was filled"),
        };
        if response.status() != 200 {
            bail!("the secret resolver answered status {}, so nothing was filled", response.status());
        }
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|_| anyhow!("the secret resolver answer was not readable text, so nothing was filled"))?;
        parse_answer(&text).map(|(value, origins)| (value, origins, jti_hash))
    }

    /// Asks the panel mint endpoint for one capability. Any non-answer fails
    /// closed with a generic refusal; the capability is validated as a
    /// `v1.` token of bounded length and never echoed into an error.
    fn mint_blocking(mint_url: String, mint_token: Option<String>, timeout: Duration, reference: &str, origin: &str, tab: &str, fh: &str) -> Result<String> {
        let body = json!({ "ref": reference, "origin": origin, "tab": tab, "fh": fh }).to_string();
        let agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().new_agent();
        let mut request = agent.post(&mint_url).header("content-type", "application/json");
        if let Some(token) = &mint_token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let mut response = match request.send(body) {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(status)) => bail!("the capability mint refused with status {status}, so nothing was filled"),
            Err(_) => bail!("the capability mint could not be reached, so nothing was filled"),
        };
        if response.status() != 200 {
            bail!("the capability mint answered status {}, so nothing was filled", response.status());
        }
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|_| anyhow!("the capability mint answer was not readable text, so nothing was filled"))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|_| anyhow!("the capability mint answer was not JSON, so nothing was filled"))?;
        let capability = parsed
            .get("capability")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("the capability mint answer carried no capability, so nothing was filled"))?;
        if capability.len() > 2048 || !capability.starts_with("v1.") || capability.chars().any(|ch| ch.is_control() || ch == ' ') {
            bail!("the capability mint answer was malformed, so nothing was filled");
        }
        Ok(capability.to_string())
    }
}

fn parse_answer(text: &str) -> Result<(String, Vec<String>)> {
    let parsed: Value = serde_json::from_str(text).map_err(|_| anyhow!("the secret resolver answer was not JSON, so nothing was filled"))?;
    let value = parsed
        .get("value")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("the secret resolver answer carried no value, so nothing was filled"))?
        .to_string();
    let raw_origins =
        parsed.get("origins").and_then(Value::as_array).ok_or_else(|| anyhow!("the secret resolver answer carried no origins, so nothing was filled"))?;
    if raw_origins.is_empty() {
        bail!("the secret resolver answer bound the secret to no origin, so nothing was filled");
    }
    let mut origins: Vec<String> = Vec::new();
    for raw in raw_origins {
        let Some(raw) = raw.as_str() else {
            bail!("the secret resolver answer carried a non-text origin, so nothing was filled");
        };
        let normalized = normalize_origin(raw)
            .ok_or_else(|| anyhow!("the secret resolver answer carried an origin that is not a bare http(s) origin, so nothing was filled"))?;
        if !origins.contains(&normalized) {
            origins.push(normalized);
        }
    }
    Ok((value, origins))
}

/// A bare `scheme://authority` origin, normalized the way the relay's pair check normalizes frame origins. No
/// userinfo, path (beyond the empty one every URL has), query or fragment. Shared core normalizer (ORIGIN-DUP),
/// this caller's flags pinned by `normalize_origin_matches_pinned_table`.
fn normalize_origin(raw: &str) -> Option<String> {
    browse_core::origin::origin_of(
        raw,
        browse_core::origin::OriginOptions {
            scheme: browse_core::origin::OriginScheme::HttpHttps,
            userinfo: browse_core::origin::Userinfo::Reject,
            bare: true,
            ..Default::default()
        },
    )
}

#[async_trait]
impl SecretResolver for HttpSecretResolver {
    async fn resolve(&self, reference: &SecretRef) -> Result<ResolvedSecret> {
        self.resolve_in_context(reference, None).await
    }

    fn supports_capability_context(&self) -> bool {
        // Support means a mint endpoint is configured: the per-call context
        // can only be carried when this resolver will actually mint with it.
        self.capability.enabled
    }

    async fn resolve_with_context(&self, reference: &SecretRef, frame_origin: Option<&str>, context: Option<&SecretResolveContext>) -> Result<ResolvedSecret> {
        match context {
            // Per-fill facts from `fill_secret`: mint with exactly these,
            // ahead of any preset bound for direct callers.
            Some(ctx) => self.resolve_inner(reference, frame_origin, Some((ctx.tab.clone(), ctx.field_hash.clone()))).await,
            None => self.resolve_in_context(reference, frame_origin).await,
        }
    }

    async fn resolve_in_context(&self, reference: &SecretRef, frame_origin: Option<&str>) -> Result<ResolvedSecret> {
        // Capability on but no bound tab/field context: fail closed before any
        // network call. Direct callers bind facts via `with_capability_context`;
        // `fill_secret` arrives through `resolve_with_context` instead.
        // Silently going headerless would defeat the flag. Flag off:
        // `capability_ctx` stays None and the request is the legacy shape.
        let capability_ctx = if self.capability.enabled {
            let ctx = self.capability.context.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
            match ctx {
                Some(ctx) => Some(ctx),
                None => bail!("secret capability is enabled but no tab or field context is bound, so nothing was filled"),
            }
        } else {
            None
        };
        self.resolve_inner(reference, frame_origin, capability_ctx).await
    }
}

impl HttpSecretResolver {
    /// One resolve with an already-decided capability context: `Some` mints
    /// and carries header/body facts (failing closed when no mint endpoint
    /// is configured), `None` is the legacy headerless shape.
    async fn resolve_inner(&self, reference: &SecretRef, frame_origin: Option<&str>, capability_ctx: Option<(String, String)>) -> Result<ResolvedSecret> {
        // The blocked call runs off the async runtime; the timeout inside it (and the caller's) is what bounds it.
        let url = self.url.clone();
        let bearer = self.bearer.clone();
        let timeout = self.timeout;
        let mint = self.capability.mint_url.clone().map(|mint_url| (mint_url, self.capability.mint_token.clone()));
        let reference_text = reference.to_string();
        let frame_origin = frame_origin.map(str::to_string);
        let (value, origins, jti_hash) =
            tokio::task::spawn_blocking(move || Self::resolve_blocking(url, bearer, timeout, reference_text, frame_origin, mint, capability_ctx))
                .await
                .map_err(|_| anyhow!("the secret resolver call failed, so nothing was filled"))??;
        ResolvedSecret::new(SecretValue::new(value)?, origins)?.with_jti_hash(jti_hash.as_deref())
    }
}

/// The `jti` correlation hash of a minted capability `v1.<payload>.<mac>`: the payload is
/// base64url JSON, and the hash is computed only when it decodes, parses and carries a non-empty
/// string `jti`. Anything absent or malformed yields None (never invented, never an error), and
/// the raw `jti`, capability or token is never returned, logged or put into an error.
fn capability_jti_hash(capability: &str) -> Option<String> {
    use base64::Engine as _;
    let payload = capability.strip_prefix("v1.")?.split('.').next()?;
    if payload.is_empty() {
        return None;
    }
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let parsed: Value = serde_json::from_slice(&decoded).ok()?;
    let jti = parsed.get("jti")?.as_str().filter(|jti| !jti.is_empty())?;
    Some(rowser_vault::jti_hash(jti))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    struct FakeServer {
        url: String,
        requests: Arc<Mutex<Vec<String>>>,
        task: tokio::task::JoinHandle<()>,
    }

    impl FakeServer {
        async fn start<F>(responder: F) -> Self
        where
            F: Fn(&str) -> String + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let recorded = requests.clone();
            let responder = Arc::new(responder);
            let task = tokio::spawn(async move {
                loop {
                    let Ok((mut socket, _)) = listener.accept().await else { return };
                    let recorded = recorded.clone();
                    let responder = responder.clone();
                    tokio::spawn(async move {
                        let mut raw = Vec::new();
                        let mut chunk = [0u8; 4096];
                        // Read headers, then exactly Content-Length more bytes; the client then waits for us.
                        let mut header_end = None;
                        while header_end.is_none() {
                            match socket.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => {
                                    raw.extend_from_slice(&chunk[..n]);
                                    header_end = raw.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4);
                                }
                            }
                        }
                        let header_end = header_end.unwrap();
                        let head = String::from_utf8_lossy(&raw[..header_end]).to_lowercase();
                        let wanted: usize =
                            head.lines().find_map(|line| line.strip_prefix("content-length:")).and_then(|value| value.trim().parse().ok()).unwrap_or(0);
                        while raw.len() < header_end + wanted {
                            match socket.read(&mut chunk).await {
                                Ok(0) | Err(_) => break,
                                Ok(n) => raw.extend_from_slice(&chunk[..n]),
                            }
                        }
                        let request = String::from_utf8_lossy(&raw).into_owned();
                        recorded.lock().unwrap().push(request.clone());
                        if request.contains("/slow") {
                            tokio::time::sleep(Duration::from_secs(3)).await;
                        }
                        let _ = socket.write_all(responder(&request).as_bytes()).await;
                    });
                }
            });
            Self { url: format!("http://127.0.0.1:{port}/resolve"), requests, task }
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Drop for FakeServer {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    fn http_response(status: u16, body: &str) -> String {
        format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())
    }

    fn ok_body() -> String {
        json!({ "value": "fake-canary-value", "origins": ["https://App.Example:443"] }).to_string()
    }

    #[test]
    fn normalize_origin_matches_pinned_table() {
        // Equivalence pin (ORIGIN-DUP): bare http(s) origins only — no userinfo/query/fragment/path,
        // default port dropped (Url origin).
        let cases: &[(&str, Option<&str>)] = &[
            ("https://App.Example:443", Some("https://app.example")),
            ("http://localhost:3000", Some("http://localhost:3000")),
            ("https://app.example/", Some("https://app.example")),
            ("https://app.example/x", None),
            ("https://app.example?x=1", None),
            ("https://app.example#f", None),
            ("https://user@app.example", None),
            ("ftp://app.example", None),
            ("app.example", None),
        ];
        for (url, expected) in cases {
            assert_eq!(normalize_origin(url).as_deref(), *expected, "{url:?}");
        }
    }

    #[tokio::test]
    async fn a_200_answer_resolves_and_the_request_carries_ref_origin_and_bearer() {
        let server = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(server.url.clone(), Some("test-bearer-1".into())).unwrap();
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let resolved = resolver.resolve_in_context(&reference, Some("https://app.example")).await.unwrap();
        assert_eq!(resolved.value().expose(), "fake-canary-value");
        assert_eq!(resolved.origins(), ["https://app.example"], "origins are normalized");
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert!(request.starts_with("POST /resolve"), "{request}");
        assert!(request.to_lowercase().contains("authorization: bearer test-bearer-1"), "{request}");
        let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["ref"], "vault://team/app/password");
        assert_eq!(body["frame_origin"], "https://app.example");
    }

    #[tokio::test]
    async fn without_a_bearer_no_authorization_is_sent_and_frame_origin_may_be_null() {
        let server = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(server.url.clone(), None).unwrap();
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        resolver.resolve(&reference).await.unwrap();
        let request = server.requests()[0].clone();
        assert!(!request.to_lowercase().contains("authorization:"), "{request}");
        let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert!(body["frame_origin"].is_null(), "{body}");
    }

    #[tokio::test]
    async fn every_non_answer_fails_closed_without_carrying_the_body() {
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let cases: Vec<(String, String)> = vec![
            ("status 500".into(), http_response(500, "CANARY-IN-ERROR-BODY")),
            ("status 404".into(), http_response(404, "{}")),
            ("not json".into(), http_response(200, "CANARY-IN-ERROR-BODY")),
            ("no value".into(), http_response(200, &json!({ "origins": ["https://app.example"] }).to_string())),
            ("empty value".into(), http_response(200, &json!({ "value": "", "origins": ["https://app.example"] }).to_string())),
            ("no origins".into(), http_response(200, &json!({ "value": "v" }).to_string())),
            ("empty origins".into(), http_response(200, &json!({ "value": "v", "origins": [] }).to_string())),
            ("origin with path".into(), http_response(200, &json!({ "value": "v", "origins": ["https://app.example/login"] }).to_string())),
            ("origin with userinfo".into(), http_response(200, &json!({ "value": "v", "origins": ["https://user@app.example"] }).to_string())),
            ("non-http origin".into(), http_response(200, &json!({ "value": "v", "origins": ["ftp://app.example"] }).to_string())),
        ];
        for (label, response) in cases {
            let server = FakeServer::start({
                let response = response.clone();
                move |_| response.clone()
            })
            .await;
            let resolver = HttpSecretResolver::new(server.url.clone(), None).unwrap();
            let error = resolver.resolve(&reference).await.unwrap_err();
            assert!(!format!("{error:#}").contains("CANARY-IN-ERROR-BODY"), "{label}: error leaked the body: {error:#}");
            assert!(!format!("{error:#}").contains("\"value\""), "{label}: {error:#}");
        }
    }

    #[tokio::test]
    async fn a_slow_resolver_times_out_closed() {
        let server = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let slow_url = server.url.replace("/resolve", "/slow");
        let resolver = HttpSecretResolver::with_timeout(slow_url, None, Duration::from_millis(250)).unwrap();
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let started = std::time::Instant::now();
        assert!(resolver.resolve(&reference).await.is_err());
        assert!(started.elapsed() < Duration::from_secs(2), "the call must respect its own timeout");
    }

    #[tokio::test]
    async fn an_unreachable_resolver_fails_closed() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let resolver = HttpSecretResolver::with_timeout(format!("http://127.0.0.1:{port}/resolve"), None, Duration::from_secs(2)).unwrap();
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        assert!(resolver.resolve(&reference).await.is_err());
    }

    #[test]
    fn invalid_resolver_urls_are_refused_at_construction() {
        for url in ["", "not a url", "ftp://127.0.0.1/resolve", "http://?q=1", "http://user:pass@127.0.0.1/resolve", "http://127.0.0.1/resolve#frag"] {
            assert!(HttpSecretResolver::new(url, None).is_err(), "{url}");
        }
        assert!(HttpSecretResolver::new("http://127.0.0.1:9000/resolve", None).is_ok());
        assert!(HttpSecretResolver::new("https://resolver.internal/resolve", Some("t".into())).is_ok());
    }

    #[test]
    fn plain_http_resolver_urls_are_loopback_only() {
        // The bearer and the resolved value ride this hop unencrypted over http: non-loopback http refuses at
        // construction, https anywhere is fine, and loopback http (the co-resident adapter) stays accepted.
        for url in [
            "http://railway.internal/resolve",
            "http://resolver.internal:9000/resolve",
            "http://10.0.0.5/resolve",
            "http://192.168.1.10/resolve",
            "http://169.254.169.254/resolve",
            "http://adapter.example/resolve",
            "http://[fe80::1]/resolve",
        ] {
            assert!(HttpSecretResolver::new(url, None).is_err(), "{url} must refuse");
        }
        for url in [
            "http://127.0.0.1:18741/resolve",
            "http://127.0.0.2/resolve",
            "http://localhost:18741/resolve",
            "http://LOCALHOST/resolve",
            "http://[::1]:18741/resolve",
        ] {
            assert!(HttpSecretResolver::new(url, None).is_ok(), "{url} must accept");
        }
        assert!(HttpSecretResolver::new("https://railway.internal/resolve", Some("t".into())).is_ok());
        assert!(HttpSecretResolver::new("https://adapter.example/resolve", None).is_ok());
    }

    #[test]
    fn env_installs_only_when_the_url_is_set() {
        // One test owns these env vars; the rest of the suite never reads them. Edition 2024 makes env mutation
        // unsafe because another thread could be reading concurrently; this test is the only reader/writer.
        fn set(var: &str, value: Option<&str>) {
            unsafe {
                match value {
                    Some(value) => std::env::set_var(var, value),
                    None => std::env::remove_var(var),
                }
            }
        }
        set(URL_ENV, None);
        set(TOKEN_ENV, None);
        crate::serve::clear_secret_resolver();
        assert!(!HttpSecretResolver::install_from_env(), "unset URL installs nothing");
        assert!(crate::serve::current_secret_resolver().is_none());

        set(URL_ENV, Some("ftp://127.0.0.1/resolve"));
        assert!(!HttpSecretResolver::install_from_env(), "an invalid URL installs nothing");
        assert!(crate::serve::current_secret_resolver().is_none(), "fills keep failing closed");

        // A set but incomplete capability config is recorded, so a fill refusal can name the real cause
        // (the mint URL) instead of saying no resolver was configured (CAP-MINT-MSG).
        set(URL_ENV, Some("http://127.0.0.1:9000/resolve"));
        set(CAPABILITY_ENV, Some("1"));
        set(CAPABILITY_MINT_URL_ENV, None);
        assert!(!HttpSecretResolver::install_from_env(), "capability on without a mint URL installs nothing");
        assert!(crate::serve::current_secret_resolver().is_none());
        let error = crate::serve::secret_resolver_error().unwrap();
        assert!(error.contains("capability mint URL is not configured"), "{error}");
        set(CAPABILITY_MINT_URL_ENV, Some("http://127.0.0.1:9001/mint"));
        assert!(HttpSecretResolver::install_from_env(), "with the mint URL the resolver installs");
        assert!(crate::serve::secret_resolver_error().is_none(), "a successful install clears the recorded error");
        set(CAPABILITY_ENV, None);
        set(CAPABILITY_MINT_URL_ENV, None);

        set(URL_ENV, Some("http://127.0.0.1:9000/resolve"));
        set(TOKEN_ENV, Some("test-bearer-env"));
        assert!(HttpSecretResolver::install_from_env(), "a valid URL installs the resolver");
        assert!(crate::serve::current_secret_resolver().is_some());

        set(URL_ENV, None);
        set(TOKEN_ENV, None);
        crate::serve::clear_secret_resolver();
        assert!(crate::serve::current_secret_resolver().is_none());
    }

    // -- capability carriage ----------------------------------------------------

    const CAPABILITY: &str = "v1.dGVzdC1wYXlsb2Fk.dGVzdC1zaWc";

    #[tokio::test]
    async fn capability_on_mints_once_and_carries_header_with_tab_and_fh() {
        let mint = FakeServer::start(|_| http_response(200, &json!({ "capability": CAPABILITY, "expires_at": 1893456000 }).to_string())).await;
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), Some("adapter-bearer".into()))
            .unwrap()
            .with_capability_mint(mint.url.clone(), Some("mint-token".into()))
            .unwrap()
            .with_capability_context("tab-7", "0123456789abcdef");
        assert!(resolver.capability_enabled());
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let resolved = resolver.resolve_in_context(&reference, Some("https://app.example")).await.unwrap();
        assert_eq!(resolved.value().expose(), "fake-canary-value");

        let mint_requests = mint.requests();
        assert_eq!(mint_requests.len(), 1, "one mint per resolve");
        assert!(mint_requests[0].to_lowercase().contains("authorization: bearer mint-token"), "{}", mint_requests[0]);
        let mint_body: Value = serde_json::from_str(mint_requests[0].split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(mint_body["ref"], "vault://team/app/password");
        assert_eq!(mint_body["origin"], "https://app.example");
        assert_eq!(mint_body["tab"], "tab-7");
        assert_eq!(mint_body["fh"], "0123456789abcdef");

        let adapter_requests = adapter.requests();
        assert_eq!(adapter_requests.len(), 1);
        let request = &adapter_requests[0];
        assert!(request.to_lowercase().contains(&format!("x-secret-capability: {}", CAPABILITY.to_lowercase())), "header missing: {request}");
        assert!(request.to_lowercase().contains("authorization: bearer adapter-bearer"), "{request}");
        let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["ref"], "vault://team/app/password");
        assert_eq!(body["frame_origin"], "https://app.example");
        assert_eq!(body["tab"], "tab-7");
        assert_eq!(body["fh"], "0123456789abcdef");
    }

    #[tokio::test]
    async fn capability_on_without_context_fails_closed_before_any_call() {
        let mint = FakeServer::start(|_| http_response(200, &json!({ "capability": CAPABILITY }).to_string())).await;
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), None).unwrap().with_capability_mint(mint.url.clone(), None).unwrap();
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let error = resolver.resolve_in_context(&reference, Some("https://app.example")).await.unwrap_err();
        assert!(!format!("{error:#}").contains(CAPABILITY), "{error:#}");
        assert!(mint.requests().is_empty(), "no mint without a bound context");
        assert!(adapter.requests().is_empty(), "no adapter call without a capability");
    }

    #[tokio::test]
    async fn capability_mint_refusal_fails_closed_without_an_adapter_call() {
        let mint = FakeServer::start(|_| http_response(403, "{\"error\":\"capability_refused\"}")).await;
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), None)
            .unwrap()
            .with_capability_mint(mint.url.clone(), None)
            .unwrap()
            .with_capability_context("tab-7", "0123456789abcdef");
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let error = resolver.resolve_in_context(&reference, Some("https://app.example")).await.unwrap_err();
        assert!(format!("{error:#}").contains("capability"), "{error:#}");
        assert!(!format!("{error:#}").contains(CAPABILITY), "{error:#}");
        assert_eq!(
            error.downcast_ref::<browse_core::secrets::SecretResolveError>(),
            Some(&browse_core::secrets::SecretResolveError::CapabilityRefused),
            "the mint failure is typed so the fill classifies it without reading text"
        );
        assert_eq!(mint.requests().len(), 1);
        assert!(adapter.requests().is_empty(), "a refused mint must not reach the adapter");
    }

    #[tokio::test]
    async fn legacy_path_sends_no_capability_header_and_no_tab_fh() {
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), None).unwrap();
        assert!(!resolver.capability_enabled(), "capability is off by default");
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        resolver.resolve_in_context(&reference, Some("https://app.example")).await.unwrap();
        let request = adapter.requests()[0].clone();
        assert!(!request.to_lowercase().contains("x-secret-capability"), "{request}");
        let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert!(body.get("tab").is_none() && body.get("fh").is_none(), "legacy body carries neither: {body}");
    }

    #[tokio::test]
    async fn per_call_context_mints_once_and_overrides_any_preset() {
        let mint = FakeServer::start(|_| http_response(200, &json!({ "capability": CAPABILITY, "expires_at": 1893456000 }).to_string())).await;
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), None)
            .unwrap()
            .with_capability_mint(mint.url.clone(), None)
            .unwrap()
            .with_capability_context("preset-tab", "presetpresetpreset");
        assert!(resolver.supports_capability_context(), "a mint-configured resolver supports the per-call context");
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let context = SecretResolveContext { tab: "tab-9".into(), field_hash: "89abcdef01234567".into() };
        resolver.resolve_with_context(&reference, Some("https://app.example"), Some(&context)).await.unwrap();

        let mint_requests = mint.requests();
        assert_eq!(mint_requests.len(), 1, "one mint per resolve");
        let mint_body: Value = serde_json::from_str(mint_requests[0].split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(mint_body["tab"], "tab-9", "the per-call facts win over the preset");
        assert_eq!(mint_body["fh"], "89abcdef01234567");

        let adapter_requests = adapter.requests();
        assert_eq!(adapter_requests.len(), 1);
        let request = &adapter_requests[0];
        assert!(request.to_lowercase().contains(&format!("x-secret-capability: {}", CAPABILITY.to_lowercase())), "header missing: {request}");
        let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["tab"], "tab-9");
        assert_eq!(body["fh"], "89abcdef01234567");
    }

    #[tokio::test]
    async fn per_call_context_without_a_mint_fails_closed_before_any_call() {
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), None).unwrap();
        assert!(!resolver.supports_capability_context(), "no mint configured, no capability support");
        assert!(!resolver.capability_enabled());
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let context = SecretResolveContext { tab: "tab-9".into(), field_hash: "89abcdef01234567".into() };
        let error = resolver.resolve_with_context(&reference, Some("https://app.example"), Some(&context)).await.unwrap_err();
        assert!(!format!("{error:#}").contains(CAPABILITY), "{error:#}");
        assert!(adapter.requests().is_empty(), "a context that cannot be minted never reaches the adapter");
    }

    #[test]
    fn capability_jti_hash_reads_only_the_mint_payload_never_the_capability() {
        use base64::Engine as _;
        const JTI: &str = "s3cr3t-jti-canary-value";
        let encode = |value: &Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value.to_string());
        let capability = format!("v1.{}.bWFj", encode(&json!({ "jti": JTI, "exp": 1893456000 })));
        let hash = capability_jti_hash(&capability).expect("a payload with a jti hashes");
        assert_eq!(hash, rowser_vault::jti_hash(JTI));
        assert_eq!(hash.len(), 16);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let shown = format!("{hash:?}");
        assert!(!shown.contains(JTI));
        assert!(!shown.contains(&capability));

        // Absent/malformed payloads are omitted, never invented and never an error.
        assert!(capability_jti_hash("v2.abc.def").is_none(), "not a v1 capability");
        assert!(capability_jti_hash("v1.%%%.mac").is_none(), "not base64url");
        assert!(capability_jti_hash(&format!("v1.{}.mac", encode(&json!({ "sub": "x" })))).is_none(), "no jti");
        assert!(capability_jti_hash(&format!("v1.{}.mac", encode(&json!({ "jti": "" })))).is_none(), "empty jti");
        assert!(capability_jti_hash(&format!("v1.{}.mac", encode(&json!({ "jti": 7 })))).is_none(), "non-string jti");
        assert!(capability_jti_hash(&format!("v1.{}.mac", encode(&json!("not an object")))).is_none(), "payload is not an object");
    }

    #[tokio::test]
    async fn minted_capability_jti_reaches_the_resolved_secret_as_hash_only() {
        use base64::Engine as _;
        const JTI: &str = "CANARY-jti-in-the-mint-payload";
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json!({ "jti": JTI }).to_string());
        let capability = format!("v1.{payload}.c2ln");
        let mint_answer = json!({ "capability": capability }).to_string();
        let mint = FakeServer::start(move |_| http_response(200, &mint_answer)).await;
        let adapter = FakeServer::start(|_| http_response(200, &ok_body())).await;
        let resolver = HttpSecretResolver::new(adapter.url.clone(), None).unwrap().with_capability_mint(mint.url.clone(), None).unwrap();
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let context = SecretResolveContext { tab: "tab-9".into(), field_hash: "89abcdef01234567".into() };
        let resolved = resolver.resolve_with_context(&reference, Some("https://app.example"), Some(&context)).await.unwrap();
        assert_eq!(resolved.jti_hash(), Some(rowser_vault::jti_hash(JTI).as_str()));
        // The capability and the raw jti never reach Debug (the value stays redacted too).
        let debug = format!("{resolved:?}");
        assert!(!debug.contains(JTI), "{debug}");
        assert!(!debug.contains(&capability), "{debug}");
        assert!(!debug.contains("fake-canary-value"), "{debug}");
    }

    #[test]
    fn capability_flag_parsing_defaults_off() {
        for off in [None, Some(""), Some("off"), Some("0"), Some("no"), Some("2")] {
            assert!(!capability_flag_on(off), "{off:?} must be off");
        }
        for on in [Some("1"), Some("true"), Some("TRUE"), Some(" yes ")] {
            assert!(capability_flag_on(on), "{on:?} must be on");
        }
    }
}
