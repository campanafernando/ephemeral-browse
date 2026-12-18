//! The relay-served static `/ui/` shell: routes, exact headers, ETag/304, HEAD, the embedded table
//! and the gates that still apply. Raw loopback HTTP against a real relay; no Chrome.
//!
//! Runs twice: with a built `ui-dist/` (real embed) and without it (committed fallback). The
//! source-selection assertions derive the expected mode from the tree, so the same file passes in
//! both.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use browse_relay::paths::Paths;
use browse_relay::{RelayHandle, ServeOptions, start};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Independent copy of the exact CSP the shell must carry (FRONTEND-MINIMAL-TOUCH §5).
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-ui-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &Path) -> RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, browse_relay::tools()).await.expect("the test relay starts")
}

struct Raw {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Raw {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(header, _)| header.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("a JSON body")
    }

    /// The headers every response of the UI branch carries.
    fn assert_security_headers(&self, context: &str) {
        assert_eq!(self.header("content-security-policy"), Some(CSP), "{context}");
        assert_eq!(self.header("x-content-type-options"), Some("nosniff"), "{context}");
        assert_eq!(self.header("referrer-policy"), Some("no-referrer"), "{context}");
        assert_eq!(self.header("x-frame-options"), Some("DENY"), "{context}");
        assert!(self.header("set-cookie").is_none(), "{context}");
        assert!(self.header("content-encoding").is_none(), "{context}");
    }
}

/// One raw HTTP/1.1 request at `address:port`, `Connection: close`, headers verbatim (the caller
/// owns Host), optional body with its Content-Length. Returns status, headers and body.
async fn raw_to(address: IpAddr, port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Raw {
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut stream = TcpStream::connect(SocketAddr::new(address, port)).await.expect("the relay listens");
        let mut head = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        if let Some(body) = body {
            head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).await.expect("the request is written");
        if let Some(body) = body {
            stream.write_all(body).await.expect("the body is written");
        }
        let mut data = Vec::new();
        stream.read_to_end(&mut data).await.expect("the answer is read");
        parse(&data)
    })
    .await
    .expect("the relay answers in time")
}

fn parse(data: &[u8]) -> Raw {
    let split = data.windows(4).position(|window| window == b"\r\n\r\n").expect("a complete header block");
    let head = String::from_utf8_lossy(&data[..split]);
    let mut lines = head.split("\r\n");
    let status = lines.next().and_then(|line| line.split_whitespace().nth(1)).and_then(|status| status.parse().ok()).expect("a status line");
    let headers = lines.filter_map(|line| line.split_once(':').map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_string()))).collect();
    Raw { status, headers, body: data[split + 4..].to_vec() }
}

fn host(relay: &RelayHandle) -> String {
    format!("127.0.0.1:{}", relay.port())
}

async fn get(relay: &RelayHandle, path: &str) -> Raw {
    let host = host(relay);
    raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", path, &[("Host", &host)], None).await
}

async fn get_with(relay: &RelayHandle, path: &str, extra: &[(&str, &str)]) -> Raw {
    let host = host(relay);
    let mut headers: Vec<(&str, &str)> = vec![("Host", &host)];
    headers.extend_from_slice(extra);
    raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", path, &headers, None).await
}

async fn method(relay: &RelayHandle, verb: &str, path: &str, extra: &[(&str, &str)], body: Option<&[u8]>) -> Raw {
    let host = host(relay);
    let mut headers: Vec<(&str, &str)> = vec![("Host", &host)];
    headers.extend_from_slice(extra);
    raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), verb, path, &headers, body).await
}

/// The quoted strong ETag of `response`, checked to be `"<64 lowercase hex>"` (SHA-256).
fn etag_of(response: &Raw, context: &str) -> String {
    let etag = response.header("etag").unwrap_or_else(|| panic!("{context}: an ETag")).to_string();
    let hex = etag.strip_prefix('"').and_then(|tag| tag.strip_suffix('"')).unwrap_or_else(|| panic!("{context}: a quoted ETag ({etag})"));
    assert_eq!(hex.len(), 64, "{context}: {etag}");
    assert!(hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)), "{context}: {etag}");
    etag
}

#[tokio::test]
async fn ui_redirects_to_the_trailing_slash() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    for verb in ["GET", "HEAD"] {
        let response = method(&relay, verb, "/ui", &[], None).await;
        assert_eq!(response.status, 308, "{verb}");
        assert_eq!(response.header("location"), Some("/ui/"), "{verb}");
        assert!(response.body.is_empty(), "{verb}");
        assert!(response.header("cache-control").is_none(), "{verb}: 308 cache policy stays as-is");
        assert!(response.header("etag").is_none(), "{verb}: 308 cache policy stays as-is");
        response.assert_security_headers(verb);
    }
    relay.stop();
}

#[tokio::test]
async fn ui_query_strings_keep_the_route_contract() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    let index = get(&relay, "/ui/").await;
    let etag = etag_of(&index, "/ui/");
    let queried = get(&relay, "/ui/?view=handoff").await;
    assert_eq!(queried.status, 200);
    assert_eq!(queried.body, index.body);
    assert_eq!(queried.header("etag"), Some(etag.as_str()));
    assert_eq!(queried.header("cache-control"), Some("no-cache"));
    queried.assert_security_headers("/ui/?view=handoff");

    let named = get(&relay, "/ui/index.html?cache=bust").await;
    assert_eq!(named.status, 200);
    assert_eq!(named.body, index.body);
    assert_eq!(named.header("etag"), Some(etag.as_str()));
    named.assert_security_headers("/ui/index.html?cache=bust");

    let redirect = get(&relay, "/ui?cache=bust").await;
    assert_eq!(redirect.status, 308);
    assert_eq!(redirect.header("location"), Some("/ui/"));
    redirect.assert_security_headers("/ui?cache=bust");

    let missing = get(&relay, "/ui/missing?cache=bust").await;
    assert_eq!(missing.status, 404);
    assert_eq!(missing.header("cache-control"), Some("no-store"));
    assert_eq!(missing.json(), json!({ "error": "Not found", "code": "not-found" }));
    missing.assert_security_headers("/ui/missing?cache=bust");
    relay.stop();
}

#[tokio::test]
async fn ui_serves_the_index_with_exact_headers() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;

    let index = get_with(&relay, "/ui/", &[("Accept-Encoding", "gzip")]).await;
    assert_eq!(index.status, 200);
    assert_eq!(index.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(index.header("cache-control"), Some("no-cache"));
    assert_eq!(index.header("content-length").and_then(|value| value.parse::<usize>().ok()), Some(index.body.len()));
    let etag = etag_of(&index, "/ui/");
    index.assert_security_headers("/ui/");
    let body = index.text();
    assert!(body.to_ascii_lowercase().starts_with("<!doctype html"), "{body}");

    // /ui/index.html is the same index file, exact-match: same bytes, same no-cache policy.
    let named = get(&relay, "/ui/index.html").await;
    assert_eq!(named.status, 200);
    assert_eq!(named.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(named.header("cache-control"), Some("no-cache"));
    assert_eq!(named.header("etag"), Some(etag.as_str()));
    assert_eq!(named.body, index.body);
    named.assert_security_headers("/ui/index.html");
    relay.stop();
}

#[tokio::test]
async fn ui_head_matches_get() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    let get_response = get(&relay, "/ui/").await;
    let head = method(&relay, "HEAD", "/ui/", &[], None).await;
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    assert_eq!(head.header("content-length").and_then(|value| value.parse::<usize>().ok()), Some(get_response.body.len()));
    for name in ["content-type", "cache-control", "etag", "content-security-policy", "x-content-type-options", "referrer-policy", "x-frame-options"] {
        assert_eq!(head.header(name), get_response.header(name), "{name}");
    }

    // HEAD with a matching If-None-Match is a header-only 304 like GET.
    let etag = etag_of(&get_response, "/ui/");
    let get_304 = get_with(&relay, "/ui/", &[("If-None-Match", &etag)]).await;
    assert_eq!(get_304.status, 304);
    assert!(get_304.body.is_empty());
    assert!(get_304.header("content-type").is_none());
    assert!(get_304.header("content-length").is_none());
    get_304.assert_security_headers("GET /ui/ 304");
    let head_304 = method(&relay, "HEAD", "/ui/", &[("If-None-Match", &etag)], None).await;
    assert_eq!(head_304.status, 304);
    assert!(head_304.body.is_empty());
    for name in ["cache-control", "etag", "content-security-policy", "x-content-type-options", "referrer-policy", "x-frame-options"] {
        assert_eq!(head_304.header(name), get_304.header(name), "{name}");
    }
    assert!(head_304.header("content-type").is_none());
    assert!(head_304.header("content-length").is_none());
    head_304.assert_security_headers("HEAD /ui/ 304");
    relay.stop();
}

#[tokio::test]
async fn ui_index_revalidates() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    let index = get(&relay, "/ui/").await;
    let etag = etag_of(&index, "/ui/");

    for value in [etag.clone(), format!("W/{etag}"), "*".to_string(), format!("\"junk\", {etag}")] {
        let response = get_with(&relay, "/ui/", &[("If-None-Match", &value)]).await;
        assert_eq!(response.status, 304, "{value}");
        assert!(response.body.is_empty(), "{value}");
        assert_eq!(response.header("etag"), Some(etag.as_str()), "{value}");
        assert_eq!(response.header("cache-control"), Some("no-cache"), "{value}");
        assert!(response.header("content-length").is_none(), "{value}");
        response.assert_security_headers(&value);
    }

    // Every If-None-Match line is considered, not just the first.
    let host = host(&relay);
    let two_lines =
        raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", "/ui/", &[("Host", &host), ("If-None-Match", "\"junk\""), ("If-None-Match", &etag)], None)
            .await;
    assert_eq!(two_lines.status, 304);

    let stale = get_with(&relay, "/ui/", &[("If-None-Match", "\"stale\"")]).await;
    assert_eq!(stale.status, 200);
    assert_eq!(stale.body, index.body);
    relay.stop();
}

#[tokio::test]
async fn ui_embed_matches_the_tree() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    let index = get(&relay, "/ui/").await;
    let body = index.text();
    let fallback = body.contains("data-ui-fallback=\"1\"");
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui-dist/index.html").exists();
    assert_eq!(fallback, !built, "the served index must match ui-dist presence (fallback={fallback}, ui-dist={built})");
    if fallback {
        assert!(body.contains("bun run build:ui"), "the fallback says how to build the UI: {body}");
        let missing = get(&relay, "/ui/assets/x.js").await;
        assert_eq!(missing.status, 404);
        relay.stop();
        return;
    }
    let assets = asset_paths(&body);
    assert!(!assets.is_empty(), "a built index references its assets: {body}");
    for path in assets {
        let asset = get(&relay, &path).await;
        assert_eq!(asset.status, 200, "{path}");
        assert_eq!(asset.header("content-type"), Some(mime(&path)), "{path}");
        assert_eq!(asset.header("cache-control"), Some("public, max-age=31536000, immutable"), "{path}");
        let etag = etag_of(&asset, &path);
        let cached = get_with(&relay, &path, &[("If-None-Match", &etag)]).await;
        assert_eq!(cached.status, 304, "{path}");
        assert!(cached.body.is_empty(), "{path}");
        assert_eq!(cached.header("cache-control"), Some("public, max-age=31536000, immutable"), "{path}");
        assert_eq!(cached.header("etag"), Some(etag.as_str()), "{path}");
        assert!(cached.header("content-type").is_none(), "{path}");
        assert!(cached.header("content-length").is_none(), "{path}");
        cached.assert_security_headers(&path);
        let queried = get(&relay, &format!("{path}?v=1")).await;
        assert_eq!(queried.status, 200, "{path}?v=1");
        assert_eq!(queried.body, asset.body, "{path}?v=1");
        assert_eq!(queried.header("etag"), Some(etag.as_str()), "{path}?v=1");
        let head_asset = method(&relay, "HEAD", &path, &[], None).await;
        assert_eq!(head_asset.status, 200, "{path}");
        assert!(head_asset.body.is_empty(), "{path}");
        assert_eq!(head_asset.header("content-length").and_then(|value| value.parse::<usize>().ok()), Some(asset.body.len()), "{path}");
        for name in ["content-type", "cache-control", "etag", "content-security-policy", "x-content-type-options", "referrer-policy", "x-frame-options"] {
            assert_eq!(head_asset.header(name), asset.header(name), "{path} {name}");
        }
        let head_cached = method(&relay, "HEAD", &path, &[("If-None-Match", &etag)], None).await;
        assert_eq!(head_cached.status, 304, "{path}");
        assert!(head_cached.body.is_empty(), "{path}");
        assert_eq!(head_cached.header("etag"), Some(etag.as_str()), "{path}");
        head_cached.assert_security_headers(&path);
        asset.assert_security_headers(&path);
    }
    // An allowlisted extension that is not embedded still misses: the table is the allowlist.
    let unknown = get(&relay, "/ui/assets/not-there-000000.js").await;
    assert_eq!(unknown.status, 404);
    relay.stop();
}

/// Every `/ui/assets/...` token in the index (src/href/...), deduplicated.
fn asset_paths(index: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut rest = index;
    while let Some(start) = rest.find("/ui/assets/") {
        rest = &rest[start..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))).unwrap_or(rest.len());
        paths.push(rest[..end].to_string());
        rest = &rest[end..];
    }
    paths.sort();
    paths.dedup();
    paths
}

fn mime(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        other => panic!("unexpected asset extension {other:?} in {path}"),
    }
}

#[tokio::test]
async fn ui_misses_are_json_404() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    for path in [
        "/ui/missing",
        "/ui/assets/nope.js",
        "/ui//index.html",
        "/ui/index.html/",
        "/ui/../Cargo.toml",
        "/ui/%2e%2e/Cargo.toml",
        "/ui/..%2fCargo.toml",
        "/ui/\\..\\Cargo.toml",
        "/ui/assets/..%2f..%2fCargo.toml",
        "/ui/assets/",
        "/ui//",
    ] {
        let response = get(&relay, path).await;
        assert_eq!(response.status, 404, "{path}");
        assert_eq!(response.header("content-type"), Some("application/json"), "{path}");
        assert_eq!(response.header("cache-control"), Some("no-store"), "{path}");
        assert_eq!(response.json(), json!({ "error": "Not found", "code": "not-found" }), "{path}");
        response.assert_security_headers(path);
    }
    let head = method(&relay, "HEAD", "/ui/missing", &[], None).await;
    assert_eq!(head.status, 404);
    assert!(head.body.is_empty());
    let get_missing = get(&relay, "/ui/missing").await;
    for name in ["content-type", "cache-control", "content-security-policy", "x-content-type-options", "referrer-policy", "x-frame-options"] {
        assert_eq!(head.header(name), get_missing.header(name), "HEAD 404 {name}");
    }
    head.assert_security_headers("HEAD 404");
    relay.stop();
}

#[tokio::test]
async fn ui_other_methods_keep_the_bearer_gate() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    let token = format!("Bearer {}", relay.token());
    for verb in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
        for path in ["/ui", "/ui/", "/ui/assets/x.js"] {
            let refused = method(&relay, verb, path, &[], if verb == "POST" { Some(b"") } else { None }).await;
            assert_eq!(refused.status, 401, "{verb} {path}");
            assert_eq!(refused.json(), json!({ "error": "Missing or invalid browse relay token", "code": "unauthorized" }), "{verb} {path}");
            let authorized = method(&relay, verb, path, &[("Authorization", &token)], if verb == "POST" { Some(b"") } else { None }).await;
            assert_eq!(authorized.status, 404, "{verb} {path}");
            assert_eq!(authorized.json(), json!({ "error": "Not found", "code": "not-found" }), "{verb} {path}");
        }
    }
    relay.stop();
}

#[tokio::test]
async fn ui_respects_host_and_fetch_site() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    let host = host(&relay);

    let bad_host = raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", "/ui/", &[("Host", "evil.example")], None).await;
    assert_eq!(bad_host.status, 403);
    assert_eq!(bad_host.json(), json!({ "error": "Invalid Host header" }));
    let bad_port = raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", "/ui/", &[("Host", "127.0.0.1:1")], None).await;
    assert_eq!(bad_port.status, 403);
    let missing_host = raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", "/ui/", &[], None).await;
    assert_eq!(missing_host.status, 403);
    assert_eq!(missing_host.json(), json!({ "error": "Invalid Host header" }));

    let cross_site = raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", "/ui/", &[("Host", &host), ("Sec-Fetch-Site", "cross-site")], None).await;
    assert_eq!(cross_site.status, 403);
    assert_eq!(cross_site.json(), json!({ "error": "Cross-origin browser requests are not allowed" }));
    for allowed in ["same-origin", "none"] {
        let response = raw_to(IpAddr::V4(Ipv4Addr::LOCALHOST), relay.port(), "GET", "/ui/", &[("Host", &host), ("Sec-Fetch-Site", allowed)], None).await;
        assert_eq!(response.status, 200, "{allowed}");
    }

    // The locality gate that runs before the UI branch keeps its meaning.
    assert!(browse_relay::origins::is_local_peer(&"127.0.0.1:1234".parse().expect("a socket address")));
    assert!(browse_relay::origins::is_local_peer(&"[::1]:1234".parse().expect("a socket address")));
    assert!(!browse_relay::origins::is_local_peer(&"192.0.2.1:1234".parse().expect("a socket address")));
    relay.stop();
}

#[tokio::test]
async fn ui_does_not_shadow_existing_routes() {
    let scratch = Scratch(scratch_dir());
    let relay = start_relay(&scratch.0).await;
    // / and /version stay JSON probes; the trailing-slash tolerance of existing routes is intact.
    for path in ["/", "/version", "/version/"] {
        let response = get(&relay, path).await;
        assert_eq!(response.status, 200, "{path}");
        assert_eq!(response.header("content-type"), Some("application/json"), "{path}");
        let body = response.json();
        assert!(body.get("version").is_some(), "{path}: {body}");
        assert!(body.get("extensionProtocol").is_some(), "{path}: {body}");
    }
    let unauthorized = get(&relay, "/tools").await;
    assert_eq!(unauthorized.status, 401);
    let token = format!("Bearer {}", relay.token());
    let tools = get_with(&relay, "/tools", &[("Authorization", &token)]).await;
    assert_eq!(tools.status, 200);
    let nothing = get(&relay, "/nothing").await;
    assert_eq!(nothing.status, 401);
    let nothing = get_with(&relay, "/nothing", &[("Authorization", &token)]).await;
    assert_eq!(nothing.status, 404);
    assert_eq!(nothing.json(), json!({ "error": "Not found", "code": "not-found" }));
    // The UI predicate is case-sensitive and exact: /Uix is just an unknown gated route.
    let upper = get(&relay, "/Uix").await;
    assert_eq!(upper.status, 401);
    relay.stop();
}

/// This host's non-loopback IPv4, when it has one.
fn non_loopback_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("10.255.255.255:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !address.is_loopback() && !address.is_unspecified() => Some(address),
        _ => None,
    }
}

#[tokio::test]
async fn non_loopback_peers_keep_the_remote_404() {
    let Some(address) = non_loopback_ipv4() else { return };
    let scratch = Scratch(scratch_dir());
    std::fs::create_dir_all(scratch.0.join("browse")).expect("the scratch config directory");
    std::fs::write(scratch.0.join("browse/config.json"), br#"{"hostname":"0.0.0.0"}"#).expect("the relay config");
    let relay = start_relay(&scratch.0).await;
    if TcpStream::connect(SocketAddr::new(IpAddr::V4(address), relay.port())).await.is_err() {
        return; // No route to this host's own non-loopback address in this environment.
    }
    for path in ["/ui/", "/ui", "/version"] {
        let remote = raw_to(IpAddr::V4(address), relay.port(), "GET", path, &[("Host", "127.0.0.1")], None).await;
        assert_eq!(remote.status, 404, "{path}");
        assert_eq!(remote.json(), json!({}), "{path}");
    }
    relay.stop();
}

/// The build script's allowlist checks run as unit tests too (hidden paths, pairing case, symlink walk).
#[path = "../build.rs"]
mod build_script;
