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

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use crate::rlog;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use serde_json::{Value, json};
use url::Url;

pub const URL_ENV: &str = "OPENCODE_BROWSER_SECRET_RESOLVER_URL";
pub const TOKEN_ENV: &str = "OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN";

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
}

impl HttpSecretResolver {
    pub fn new(url: impl Into<String>, bearer: Option<String>) -> Result<Self> {
        Self::with_timeout(url, bearer, DEFAULT_TIMEOUT)
    }

    pub fn with_timeout(url: impl Into<String>, bearer: Option<String>, timeout: Duration) -> Result<Self> {
        let url = url.into();
        let parsed = Url::parse(url.trim()).map_err(|_| anyhow!("the secret resolver URL is not a valid URL"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            bail!("the secret resolver URL scheme must be http or https");
        }
        // Plain http carries the bearer and the secret value unencrypted: loopback hosts only, https elsewhere.
        if parsed.scheme() == "http" && !is_loopback_host(&parsed) {
            bail!("a plain http secret resolver URL is only accepted for loopback hosts; use https for any other resolver");
        }
        if !parsed.host_str().is_some_and(|host| !host.is_empty()) {
            bail!("the secret resolver URL names no host");
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            bail!("the secret resolver URL must not carry credentials; use the bearer token env instead");
        }
        if parsed.fragment().is_some() {
            bail!("the secret resolver URL must not carry a fragment");
        }
        if timeout.is_zero() {
            bail!("the secret resolver timeout must be positive");
        }
        Ok(Self { url: url.trim().to_string(), bearer: bearer.filter(|token| !token.trim().is_empty()), timeout })
    }

    /// The resolver named by the environment, when both are set sanely. An unset URL is a clean None; a set but
    /// invalid URL is an error the caller logs and then leaves uninstalled (fills keep failing closed).
    pub fn from_env() -> Result<Option<Self>> {
        let url = match std::env::var(URL_ENV) {
            Ok(value) if !value.trim().is_empty() => value,
            _ => return Ok(None),
        };
        let bearer = std::env::var(TOKEN_ENV).ok().filter(|token| !token.trim().is_empty());
        Ok(Some(Self::new(url, bearer)?))
    }

    /// Installs the env-named resolver as the relay's secret resolver. Returns whether one was installed. At
    /// startup only; the slot stays unset (and fills refuse) when no URL is configured.
    pub(crate) fn install_from_env() -> bool {
        match Self::from_env() {
            Ok(Some(resolver)) => {
                let where_to = Url::parse(&resolver.url).map(|url| url.origin().ascii_serialization()).unwrap_or_default();
                crate::serve::set_secret_resolver(Arc::new(resolver));
                rlog!("secret_resolver.installed", url = where_to);
                true
            }
            Ok(None) => false,
            Err(error) => {
                rlog!("secret_resolver.invalid_url", error = error.to_string());
                false
            }
        }
    }

    fn resolve_blocking(url: String, bearer: Option<String>, timeout: Duration, reference: String, frame_origin: Option<String>) -> Result<(String, Vec<String>)> {
        let body = json!({ "ref": reference, "frame_origin": frame_origin }).to_string();
        let agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().new_agent();
        let mut request = agent.post(&url).header("content-type", "application/json");
        if let Some(token) = &bearer {
            request = request.header("authorization", format!("Bearer {token}"));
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
        parse_answer(&text)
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
    let raw_origins = parsed
        .get("origins")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("the secret resolver answer carried no origins, so nothing was filled"))?;
    if raw_origins.is_empty() {
        bail!("the secret resolver answer bound the secret to no origin, so nothing was filled");
    }
    let mut origins: Vec<String> = Vec::new();
    for raw in raw_origins {
        let Some(raw) = raw.as_str() else {
            bail!("the secret resolver answer carried a non-text origin, so nothing was filled");
        };
        let normalized = normalize_origin(raw).ok_or_else(|| anyhow!("the secret resolver answer carried an origin that is not a bare http(s) origin, so nothing was filled"))?;
        if !origins.contains(&normalized) {
            origins.push(normalized);
        }
    }
    Ok((value, origins))
}

/// A bare `scheme://authority` origin, normalized the way the relay's pair check normalizes frame origins. No
/// userinfo, path (beyond the empty one every URL has), query or fragment.
fn normalize_origin(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.query().is_some() || parsed.fragment().is_some() {
        return None;
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

#[async_trait]
impl SecretResolver for HttpSecretResolver {
    async fn resolve(&self, reference: &SecretRef) -> Result<ResolvedSecret> {
        self.resolve_in_context(reference, None).await
    }

    async fn resolve_in_context(&self, reference: &SecretRef, frame_origin: Option<&str>) -> Result<ResolvedSecret> {
        // The blocked call runs off the async runtime; the timeout inside it (and the caller's) is what bounds it.
        let url = self.url.clone();
        let bearer = self.bearer.clone();
        let timeout = self.timeout;
        let reference_text = reference.to_string();
        let frame_origin = frame_origin.map(str::to_string);
        let (value, origins) = tokio::task::spawn_blocking(move || Self::resolve_blocking(url, bearer, timeout, reference_text, frame_origin))
            .await
            .map_err(|_| anyhow!("the secret resolver call failed, so nothing was filled"))??;
        ResolvedSecret::new(SecretValue::new(value)?, origins)
    }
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
                        let wanted: usize = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .and_then(|value| value.trim().parse().ok())
                            .unwrap_or(0);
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
        for url in ["http://127.0.0.1:18741/resolve", "http://127.0.0.2/resolve", "http://localhost:18741/resolve", "http://LOCALHOST/resolve", "http://[::1]:18741/resolve"] {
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

        set(URL_ENV, Some("http://127.0.0.1:9000/resolve"));
        set(TOKEN_ENV, Some("test-bearer-env"));
        assert!(HttpSecretResolver::install_from_env(), "a valid URL installs the resolver");
        assert!(crate::serve::current_secret_resolver().is_some());

        set(URL_ENV, None);
        set(TOKEN_ENV, None);
        crate::serve::clear_secret_resolver();
        assert!(crate::serve::current_secret_resolver().is_none());
    }
}
