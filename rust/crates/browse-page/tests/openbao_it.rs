//! Real-OpenBao-lab integration tests for `fill_secret` (lane `openbao-it`).
//!
//! A test-only HTTP resolver (no product OpenBao client) talks KV v2 to the dev lab at
//! `127.0.0.1:18200`; the canary is a fresh fake path written through the lab API. When a
//! Chrome binary is available (`BROWSE_TEST_CHROME`, a Playwright install, or
//! `/tmp/opencode/chrome/<dir>/chrome`) the fill runs against a real headless page.
//!
//! The lab page is plain loopback HTTP, so the test `Browser` below mirrors the relay's
//! pair-binding semantics for that one exact loopback origin instead of the product
//! https/public-host allowlist (covered by `browse-relay` domain unit tests): the frame
//! origin must be the tab's allowed origin, and, once resolved, must be one of the
//! resolver-bound origins. Anything else refuses before the fill call.
//!
//! Env: `OPENBAO_ADDR` (default `http://127.0.0.1:18200`),
//! `OPENBAO_TOKEN_FILE` (required for a run; the value is never printed). The tests skip
//! when the file/lab is absent, so the public suite stays offline-safe.

mod support;

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use browse_core::testing::SingleTabBrowser;
use browse_core::{Browser, HandoffResult, TabDriver, TabId, TabInfo, TabOptions, TabState, ToolContext, ToolOutput};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CANARY: &str = "LAB-IT-Canary-9f3-intercept";
const FORM: &str = r#"<!doctype html><html><head><title>Login</title></head><body>
<main><h1>Sign in</h1><label>Password <input id="pw" type="password" name="pw"></label></main>
</body></html>"#;

// -- tiny HTTP/1.1 client for the lab (test-only; no HTTP dependency) ----------

fn lab_addr() -> String {
    std::env::var("OPENBAO_ADDR").unwrap_or_else(|_| "http://127.0.0.1:18200".to_string())
}

fn lab_token() -> Option<String> {
    let path = std::env::var("OPENBAO_TOKEN_FILE").ok()?;
    let text = std::fs::read_to_string(path).ok()?;
    let token = text.trim().to_string();
    (!token.is_empty()).then_some(token)
}

async fn lab_available() -> Option<String> {
    let token = lab_token()?;
    match http_request(&lab_addr(), "GET", "/v1/sys/health", None, None).await {
        Ok((200, _)) => Some(token),
        _ => None,
    }
}

fn decode_chunked(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = body;
    loop {
        let Some(line_end) = rest.windows(2).position(|w| w == b"\r\n") else { return out };
        let size_text = String::from_utf8_lossy(&rest[..line_end]);
        let Ok(size) = usize::from_str_radix(size_text.trim().split(';').next().unwrap_or(""), 16) else { return out };
        if size == 0 {
            return out;
        }
        let start = line_end + 2;
        let end = (start + size).min(rest.len());
        out.extend_from_slice(&rest[start..end]);
        let next = end + 2;
        if next > rest.len() {
            return out;
        }
        rest = &rest[next..];
    }
}

async fn http_request(base: &str, method: &str, path: &str, token: Option<&str>, body: Option<&Value>) -> Result<(u16, Value)> {
    let authority = base.strip_prefix("http://").ok_or_else(|| anyhow!("the lab address must be plain http"))?;
    let payload = body.map(|value| value.to_string()).unwrap_or_default();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: application/json\r\nConnection: close\r\n");
    if let Some(token) = token {
        request.push_str(&format!("X-Vault-Token: {token}\r\n"));
    }
    if body.is_some() {
        request.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", payload.len()));
    }
    request.push_str("\r\n");
    request.push_str(&payload);

    let exchange = async {
        let mut stream = tokio::net::TcpStream::connect(authority).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await?;
        Ok::<Vec<u8>, anyhow::Error>(raw)
    };
    let raw = tokio::time::timeout(Duration::from_secs(5), exchange).await.map_err(|_| anyhow!("the lab request timed out"))??;
    let text = String::from_utf8_lossy(&raw);
    let split = text.find("\r\n\r\n").map(|at| (at, 4)).or_else(|| text.find("\n\n").map(|at| (at, 2)));
    let Some((at, sep)) = split else { bail!("the lab answer had no header/body split") };
    let (head, body_text) = text.split_at(at);
    let body_text = &body_text[sep..];
    let status: u16 = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| anyhow!("the lab answer had no status"))?;
    let decoded = if head.to_lowercase().contains("transfer-encoding: chunked") {
        String::from_utf8_lossy(&decode_chunked(body_text.as_bytes())).into_owned()
    } else {
        body_text.to_string()
    };
    let parsed = serde_json::from_str(&decoded).unwrap_or(Value::Null);
    Ok((status, parsed))
}

async fn kv_write(token: &str, path: &str, value: &str, origin: &str) -> Result<u16> {
    let body = json!({ "data": { "value": value, "origin": origin } });
    let (status, _) = http_request(&lab_addr(), "POST", &format!("/v1/kv/data/{path}"), Some(token), Some(&body)).await?;
    Ok(status)
}

// -- test-only resolver: KV v2 get -> value + bound origin ----------------------

struct OpenBaoResolver {
    token: String,
    calls: Arc<AtomicUsize>,
    delay: Duration,
}

impl OpenBaoResolver {
    fn new(token: &str) -> Self {
        Self { token: token.to_string(), calls: Arc::new(AtomicUsize::new(0)), delay: Duration::ZERO }
    }

    fn with_delay(token: &str, delay: Duration) -> Self {
        Self { token: token.to_string(), calls: Arc::new(AtomicUsize::new(0)), delay }
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl SecretResolver for OpenBaoResolver {
    async fn resolve(&self, reference: &SecretRef) -> Result<ResolvedSecret> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        let (status, body) = http_request(&lab_addr(), "GET", &format!("/v1/kv/data/{}", reference.path()), Some(&self.token), None).await?;
        if status != 200 {
            bail!("the vault read failed (status {status})");
        }
        let value = body
            .pointer("/data/data/value")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("the vault entry has no value field"))?;
        let origin = body
            .pointer("/data/data/origin")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("the vault entry has no origin field"))?;
        ResolvedSecret::new(SecretValue::new(value.to_string())?, vec![origin.to_string()])
    }
}

// -- test Browser over the real Chrome driver -----------------------------------

fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    if authority.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{authority}").to_lowercase())
}

enum Allowed {
    Page,
    Bogus,
}

type Checks = Arc<Mutex<Vec<(String, Vec<String>)>>>;

struct LabBrowser {
    inner: SingleTabBrowser,
    resolver: Option<Arc<dyn SecretResolver>>,
    allowed_origin: String,
    checks: Checks,
}

#[async_trait]
impl Browser for LabBrowser {
    async fn open_tab(&self, url: Option<&str>, options: &TabOptions) -> Result<TabInfo> {
        self.inner.open_tab(url, options).await
    }
    async fn tabs(&self) -> Result<Vec<TabInfo>> {
        self.inner.tabs().await
    }
    async fn close_tab(&self, tab: TabId) -> Result<()> {
        self.inner.close_tab(tab).await
    }
    async fn tab_driver(&self, tab: TabId) -> Result<Arc<dyn TabDriver>> {
        self.inner.tab_driver(tab).await
    }
    async fn state(&self, tab: TabId) -> Result<Arc<TabState>> {
        self.inner.state(tab).await
    }
    async fn handoff(&self, tab: TabId, message: &str) -> Result<HandoffResult> {
        self.inner.handoff(tab, message).await
    }
    async fn human_input(&self, tab: TabId) -> bool {
        self.inner.human_input(tab).await
    }
    async fn connected_locally(&self, tab: TabId) -> bool {
        self.inner.connected_locally(tab).await
    }
    async fn lab_enabled(&self, tab: TabId, lab: &str) -> bool {
        self.inner.lab_enabled(tab, lab).await
    }
    async fn read_only(&self, tab: TabId) -> bool {
        self.inner.read_only(tab).await
    }
    fn set_busy(&self, tab: TabId, key: &str, busy: bool) {
        self.inner.set_busy(tab, key, busy);
    }
    fn secret_resolver(&self) -> Option<Arc<dyn SecretResolver>> {
        self.resolver.clone()
    }
    async fn check_secret_target(&self, _tab: TabId, frame_url: &str, origins: &[String]) -> Result<()> {
        self.checks.lock().unwrap().push((frame_url.to_string(), origins.to_vec()));
        let frame_origin = origin_of(frame_url).ok_or_else(|| anyhow!("{frame_url} has no origin to check"))?;
        if frame_origin != self.allowed_origin {
            bail!("{frame_url} is not the tab's allowed origin");
        }
        if !origins.is_empty() && !origins.iter().any(|bound| origin_of(bound).as_deref() == Some(frame_origin.as_str())) {
            bail!("{frame_url} is not an origin this secret is bound to");
        }
        Ok(())
    }
}

struct LabHarness {
    _chrome: support::Chrome,
    _connection: Arc<support::Connection>,
    tab: Arc<support::TabCdp>,
    ctx: ToolContext,
    tools: Vec<Arc<dyn browse_core::Tool>>,
    server: support::Server,
    page_origin: String,
    _files: support::TempDir,
    checks: Checks,
}

impl LabHarness {
    async fn start(resolver: Option<Arc<dyn SecretResolver>>, allowed: Allowed) -> Option<LabHarness> {
        let server = support::Server::start().await;
        let page_origin = format!("http://127.0.0.1:{}", server.port);
        let allowed_origin = match allowed {
            Allowed::Page => page_origin.clone(),
            Allowed::Bogus => "http://127.0.0.1:1".to_string(),
        };
        let chrome = support::launch().await?;
        let connection = support::Connection::connect(&chrome.ws).await;
        let tab = support::TabCdp::open(&connection).await;
        let files = support::TempDir::new("lab-files");
        let state = Arc::new(TabState::default());
        let driver: Arc<dyn TabDriver> = browse_cdp::CdpTabDriver::new(tab.clone());
        let inner = SingleTabBrowser::new(driver).with_human(false).with_state(state);
        let checks = Arc::new(Mutex::new(Vec::new()));
        let browser = LabBrowser { inner, resolver, allowed_origin, checks: checks.clone() };
        let ctx = ToolContext { browser: Arc::new(browser), file_roots: vec![files.0.clone()] };
        Some(LabHarness { _chrome: chrome, _connection: connection, tab, ctx, tools: browse_page::tools(), server, page_origin, _files: files, checks })
    }

    async fn call(&self, name: &str, mut args: Value) -> ToolOutput {
        let tool = self.tools.iter().find(|t| t.spec().name == name).unwrap_or_else(|| panic!("no tool {name}"));
        if let Some(map) = args.as_object_mut()
            && !map.contains_key("tab") {
                map.insert("tab".into(), json!(1));
            }
        tool.call(self.ctx.clone(), args).await.unwrap()
    }

    async fn ok(&self, name: &str, args: Value) -> String {
        let output = self.call(name, args.clone()).await;
        let text = support::text_of(&output);
        assert!(!output.is_error, "{name} {args} failed: {text}");
        text
    }

    /// The field's real value, read over raw CDP so the assertion bypasses tool scrubbing.
    async fn raw_field_value(&self, id: &str) -> String {
        use browse_cdp::Cdp;
        let result = self
            .tab
            .send(
                "Runtime.evaluate",
                json!({ "expression": format!("document.getElementById('{id}').value"), "returnByValue": true }),
                None,
            )
            .await
            .expect("raw CDP evaluate");
        result.pointer("/result/value").and_then(Value::as_str).unwrap_or_default().to_string()
    }
}

macro_rules! lab_harness {
    ($resolver:expr, $allowed:expr) => {
        match LabHarness::start($resolver, $allowed).await {
            Some(h) => h,
            None => {
                eprintln!("no Chromium found; skipping the real-page fill");
                return;
            }
        }
    };
}

fn output_text(output: &ToolOutput) -> String {
    let mut text = support::text_of(output);
    if let Some(structured) = &output.structured_content {
        text.push_str(&serde_json::to_string(structured).unwrap());
    }
    text
}

// -- the lab on its own -----------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn openbao_kv_roundtrip_resolves_the_canary_with_its_exact_origin() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    assert_eq!(kv_write(&token, "browser/lab-it-kv", CANARY, "https://lab.example").await.unwrap(), 200);

    let resolver = OpenBaoResolver::new(&token);
    let reference = SecretRef::parse("vault://browser/lab-it-kv").unwrap();
    let resolved = resolver.resolve(&reference).await.unwrap();
    assert_eq!(resolved.value().expose(), CANARY);
    assert_eq!(resolved.origins(), ["https://lab.example"]);
    assert_eq!(resolver.call_count(), 1);
    assert!(!format!("{resolved:?}").contains(CANARY), "Debug must not print the canary");
    assert!(!format!("{}", resolved.value()).contains(CANARY), "Display must not print the canary");

    // Wrong token and missing path both fail closed (no value, no origin).
    assert!(OpenBaoResolver::new("not-the-lab-token").resolve(&reference).await.is_err());
    let missing = SecretRef::parse("vault://browser/lab-it-missing").unwrap();
    assert!(resolver.resolve(&missing).await.is_err());
}

// -- real Chrome fills --------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_from_openbao_into_a_real_page() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let resolver = Arc::new(OpenBaoResolver::new(&token));
    let h = lab_harness!(Some(resolver.clone()), Allowed::Page);
    assert_eq!(kv_write(&token, "browser/lab-it", CANARY, &h.page_origin).await.unwrap(), 200);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;

    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(!output.is_error, "{text}");
    assert!(text.contains("vault://browser/lab-it"), "{text}");
    assert!(text.contains(&format!("[hidden: {} characters]", CANARY.chars().count())), "{text}");
    assert!(!text.contains(CANARY), "the canary reached fill_secret output: {text}");
    assert_eq!(resolver.call_count(), 1);
    assert_eq!(h.raw_field_value("pw").await, CANARY, "the real field received the lab canary");
    assert!(h.checks.lock().unwrap().iter().any(|(_, origins)| origins == std::slice::from_ref(&h.page_origin)), "the pair check ran with the bound origin");

    let snapshot = h.ok("snapshot", json!({})).await;
    assert!(!snapshot.contains(CANARY), "the canary reached snapshot text: {snapshot}");
    // G02: eval on a tab with a registered secret refuses in either world (no scrubbed read-back any more).
    let eval = h.call("eval", json!({ "expression": "(el) => el.value", "selector": "#pw" })).await;
    let eval_text = output_text(&eval);
    assert!(eval.is_error && eval_text.contains("eval is refused on a tab where fill_secret filled a secret"), "eval must refuse after a fill: {eval_text}");
    assert!(!eval_text.contains(CANARY), "the canary reached eval output: {eval_text}");
}

/// The full private path: `fill_secret` -> the public `HttpSecretResolver` -> the private adapter sidecar ->
/// the real lab. Skips unless `OPENCODE_BROWSER_SECRET_RESOLVER_URL` names a running adapter (the adapter holds
/// the lab token; this test never sees it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_through_http_resolver_adapter_and_lab_into_a_real_page() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let Some(url) = std::env::var("OPENCODE_BROWSER_SECRET_RESOLVER_URL").ok().filter(|url| !url.trim().is_empty()) else {
        eprintln!("no secret resolver adapter configured; skipping");
        return;
    };
    let bearer = std::env::var("OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN").ok().filter(|token| !token.trim().is_empty());
    let resolver: Arc<dyn SecretResolver> = Arc::new(browse_relay::http_resolver::HttpSecretResolver::new(url, bearer).unwrap());
    let h = lab_harness!(Some(resolver), Allowed::Page);
    assert_eq!(kv_write(&token, "browser/lab-it-http", CANARY, &h.page_origin).await.unwrap(), 200);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;

    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-http", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(!output.is_error, "{text}");
    assert!(text.contains("vault://browser/lab-it-http"), "{text}");
    assert!(text.contains(&format!("[hidden: {} characters]", CANARY.chars().count())), "{text}");
    assert!(!text.contains(CANARY), "the canary reached fill_secret output: {text}");
    assert_eq!(h.raw_field_value("pw").await, CANARY, "the real field received the canary through the HTTP resolver");
    assert!(h.checks.lock().unwrap().iter().any(|(_, origins)| origins == std::slice::from_ref(&h.page_origin)), "the pair check ran with the bound origin");

    let snapshot = h.ok("snapshot", json!({})).await;
    assert!(!snapshot.contains(CANARY), "the canary reached snapshot text: {snapshot}");
    let eval = h.call("eval", json!({ "expression": "(el) => el.value", "selector": "#pw" })).await;
    let eval_text = output_text(&eval);
    assert!(eval.is_error && eval_text.contains("eval is refused on a tab where fill_secret filled a secret"), "eval must refuse after a fill: {eval_text}");
    assert!(!eval_text.contains(CANARY), "the canary reached eval output: {eval_text}");

    // A ref bound to another origin refuses on the pair binding: the earlier fill stays, nothing new lands.
    assert_eq!(kv_write(&token, "browser/lab-it-http-pair", CANARY, "https://app.example").await.unwrap(), 200);
    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-http-pair", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(output.is_error, "{text}");
    // The adapter refuses first (the frame origin is not among the ref's bound origins), so the relay never
    // receives a value to pair-check: the failure surfaces as a failed resolve, still with nothing filled.
    assert!(text.contains("could not resolve"), "{text}");
    assert!(!text.contains(CANARY), "{text}");
    assert_eq!(h.raw_field_value("pw").await, CANARY, "the earlier fill is untouched; the refused one added nothing");
}

/// Capability carriage row (lanes 03+04): `fill_secret` with
/// `OPENCODE_BROWSER_CAPABILITY=1` -> live `{tab, fh}` from the resolved
/// element -> `HttpSecretResolver` -> panel mint -> adapter header. No
/// preset context is bound: the only source of `tab`/`fh` is the live fill
/// path. The mint/adapter pair here is a recording fake (the signature is
/// not verified -- the real adapter matrix proves that in lane 02); what
/// this row proves is the carriage: exactly one mint per fill, the
/// `X-Secret-Capability` header and body `tab`/`fh` reach the adapter, the
/// fill lands, and a differently-attributed field mints a different `fh`.
/// Needs Chrome only (no OpenBao lab): the fake adapter serves the canary.
/// Runs under `--test-threads=1` (it owns the capability env var).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_with_capability_carriage_into_a_real_page() {
    async fn spawn_recording_server<F>(responder: F) -> (String, Arc<Mutex<Vec<String>>>)
    where
        F: Fn(&str) -> String + Send + Sync + 'static,
    {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let responder = Arc::new(responder);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                let recorded = recorded.clone();
                let responder = responder.clone();
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut chunk = [0u8; 4096];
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
                    let wanted: usize = head.lines().find_map(|line| line.strip_prefix("content-length:")).and_then(|value| value.trim().parse().ok()).unwrap_or(0);
                    while raw.len() < header_end + wanted {
                        match socket.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => raw.extend_from_slice(&chunk[..n]),
                        }
                    }
                    let request = String::from_utf8_lossy(&raw).into_owned();
                    recorded.lock().unwrap().push(request.clone());
                    let _ = socket.write_all(responder(&request).as_bytes()).await;
                });
            }
        });
        (format!("http://127.0.0.1:{port}/"), requests)
    }

    fn http_ok(body: &str) -> String {
        format!("HTTP/1.1 200 X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())
    }

    // Fake mint + fake adapter first; the adapter's bound origin is filled
    // into a shared slot once the harness (which owns the page server port)
    // is up, before any fill happens.
    let bound_origin = Arc::new(Mutex::new(String::new()));
    let (mint_url, mint_requests) = spawn_recording_server(|_| http_ok(r#"{"capability":"v1.dGVzdA.dGVzdA","expires_at":4102444800}"#)).await;
    let adapter_origin = bound_origin.clone();
    let (adapter_url, adapter_requests) = spawn_recording_server(move |_| {
        let origin = adapter_origin.lock().unwrap().clone();
        http_ok(&json!({ "value": CANARY, "origins": [origin] }).to_string())
    })
    .await;

    let resolver: Arc<dyn SecretResolver> = Arc::new(
        browse_relay::http_resolver::HttpSecretResolver::new(adapter_url, None)
            .unwrap()
            .with_capability_mint(mint_url.clone(), None)
            .unwrap(),
    );
    let h = lab_harness!(Some(resolver), Allowed::Page);
    *bound_origin.lock().unwrap() = h.page_origin.clone();

    // Flag on for the fills only; restored immediately after so no other row
    // in this binary ever sees it. (Edition 2024: env mutation is unsafe.)
    let previous_flag = std::env::var("OPENCODE_BROWSER_CAPABILITY").ok();
    let set_flag = |value: &str| unsafe { std::env::set_var("OPENCODE_BROWSER_CAPABILITY", value) };
    let restore_flag = |previous: &Option<String>| unsafe {
        match previous {
            Some(value) => std::env::set_var("OPENCODE_BROWSER_CAPABILITY", value),
            None => std::env::remove_var("OPENCODE_BROWSER_CAPABILITY"),
        }
    };

    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;
    set_flag("1");
    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-capability", "selector": "#pw" })).await;
    restore_flag(&previous_flag);
    let text = output_text(&output);
    assert!(!output.is_error, "{text}");
    assert!(!text.contains(CANARY), "the canary reached fill_secret output: {text}");
    assert_eq!(h.raw_field_value("pw").await, CANARY, "the real field received the canary through the capability carriage");

    let mint_seen = mint_requests.lock().unwrap().clone();
    assert_eq!(mint_seen.len(), 1, "exactly one mint for one fill_secret");
    let mint_body: Value = serde_json::from_str(mint_seen[0].split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(mint_body["ref"], "vault://browser/lab-it-capability");
    assert_eq!(mint_body["origin"], h.page_origin);
    assert_eq!(mint_body["tab"], "1", "the live tab crosses the trait: {}", mint_seen[0]);
    let fh = mint_body["fh"].as_str().expect("mint request carries fh");
    assert_eq!(fh.len(), 16, "live field hash is 16 hex: {fh}");
    assert!(fh.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()), "live field hash is lowercase hex: {fh}");
    assert_ne!(fh, "0123456789abcdef", "the fh is computed live, not a preset");

    let adapter_seen = adapter_requests.lock().unwrap().clone();
    assert_eq!(adapter_seen.len(), 1);
    let request = &adapter_seen[0];
    assert!(request.to_lowercase().contains("x-secret-capability: v1.dgvzda.dgvzda"), "capability header missing: {request}");
    let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body["tab"], "1");
    assert_eq!(body["fh"], fh, "the adapter body carries the same live fh the mint bound");
    assert_eq!(body["frame_origin"], h.page_origin);

    // A differently-attributed field (different name/id/autocomplete) mints a different live fh:
    // the hash really comes from the resolved element's attributes, never the selector or a constant.
    let other_form = r#"<!doctype html><html><head><title>Login</title></head><body><main><h1>Sign in</h1><label>Password <input id="pw2" type="password" name="pw2" autocomplete="current-password"></label></main></body></html>"#;
    let url2 = h.server.page("/login2", other_form);
    h.ok("navigate", json!({ "url": url2 })).await;
    set_flag("1");
    let output2 = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-capability", "selector": "#pw2" })).await;
    restore_flag(&previous_flag);
    let text2 = output_text(&output2);
    assert!(!output2.is_error, "{text2}");
    assert_eq!(h.raw_field_value("pw2").await, CANARY);
    let mint_seen2 = mint_requests.lock().unwrap().clone();
    assert_eq!(mint_seen2.len(), 2, "exactly one mint for the second fill as well");
    let mint_body2: Value = serde_json::from_str(mint_seen2[1].split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(mint_body2["tab"], "1");
    let fh2 = mint_body2["fh"].as_str().expect("second mint carries fh");
    assert_eq!(fh2.len(), 16);
    assert_ne!(fh2, fh, "a different field attributes to a different live fh");
    let adapter_seen2 = adapter_requests.lock().unwrap().clone();
    assert_eq!(adapter_seen2.len(), 2);
    let body2: Value = serde_json::from_str(adapter_seen2[1].split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body2["fh"], fh2);
    assert_eq!(body2["tab"], "1");
}

/// With the adapter URL set but no sidecar answering, the HTTP resolver fails closed and nothing is filled.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_through_a_dead_http_resolver_fails_closed() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        port
    };
    let resolver: Arc<dyn SecretResolver> = Arc::new(
        browse_relay::http_resolver::HttpSecretResolver::with_timeout(format!("http://127.0.0.1:{port}/resolve"), None, Duration::from_secs(2)).unwrap(),
    );
    let h = lab_harness!(Some(resolver), Allowed::Page);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;
    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-http", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(output.is_error, "{text}");
    assert!(text.contains("could not resolve"), "{text}");
    assert!(!text.contains(CANARY), "{text}");
    assert_eq!(h.raw_field_value("pw").await, "", "nothing was filled when the resolver sidecar was dead");
    let _ = token;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_refuses_a_ref_bound_to_another_origin_before_filling() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let resolver = Arc::new(OpenBaoResolver::new(&token));
    let h = lab_harness!(Some(resolver.clone()), Allowed::Page);
    assert_eq!(kv_write(&token, "browser/lab-it-pair", CANARY, "https://app.example").await.unwrap(), 200);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;

    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-pair", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(output.is_error, "{text}");
    assert!(text.contains("bound to"), "{text}");
    assert!(!text.contains(CANARY), "{text}");
    assert_eq!(resolver.call_count(), 1, "resolved once, then refused on the pair binding");
    assert_eq!(h.raw_field_value("pw").await, "", "nothing was filled on a pair mismatch");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_refuses_an_unallowed_frame_before_resolving() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let resolver = Arc::new(OpenBaoResolver::new(&token));
    let h = lab_harness!(Some(resolver.clone()), Allowed::Bogus);
    assert_eq!(kv_write(&token, "browser/lab-it-allow", CANARY, &h.page_origin).await.unwrap(), 200);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;

    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-allow", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(output.is_error, "{text}");
    assert_eq!(resolver.call_count(), 0, "a refused frame must not dispense the secret");
    assert_eq!(h.raw_field_value("pw").await, "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_resolver_error_fails_closed() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let resolver = Arc::new(OpenBaoResolver::new("not-the-lab-token"));
    let h = lab_harness!(Some(resolver.clone()), Allowed::Page);
    assert_eq!(kv_write(&token, "browser/lab-it-error", CANARY, &h.page_origin).await.unwrap(), 200);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;

    let output = h.call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-error", "selector": "#pw" })).await;
    let text = output_text(&output);
    assert!(output.is_error, "{text}");
    assert!(text.contains("could not resolve"), "{text}");
    assert!(!text.contains(CANARY), "{text}");
    assert_eq!(resolver.call_count(), 1);
    assert_eq!(h.raw_field_value("pw").await, "", "nothing was filled when the resolver failed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fill_secret_resolver_timeout_fails_closed() {
    let Some(token) = lab_available().await else {
        eprintln!("openbao lab unavailable; skipping");
        return;
    };
    let resolver = Arc::new(OpenBaoResolver::with_delay(&token, Duration::from_secs(3)));
    let h = lab_harness!(Some(resolver.clone()), Allowed::Page);
    assert_eq!(kv_write(&token, "browser/lab-it-timeout", CANARY, &h.page_origin).await.unwrap(), 200);
    let url = h.server.page("/login", FORM);
    h.ok("navigate", json!({ "url": url })).await;

    let output = h
        .call("fill_secret", json!({ "secret_ref": "vault://browser/lab-it-timeout", "selector": "#pw", "timeout": 200 }))
        .await;
    let text = output_text(&output);
    assert!(output.is_error, "{text}");
    assert!(text.contains("timed out"), "{text}");
    assert!(!text.contains(CANARY), "{text}");
    assert_eq!(resolver.call_count(), 1);
    assert_eq!(h.raw_field_value("pw").await, "", "nothing was filled when the resolver timed out");
}
