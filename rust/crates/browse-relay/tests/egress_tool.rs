//! Egress/leak measurement through the real tool path (`spawn_raptor` → `launch_raptor` → Flank).
//!
//! `browse-cdp/tests/flank_hardening.rs` proves the Chrome capabilities over raw browser-level CDP
//! (407 via `Fetch.handleAuthRequests`, HTTPS `CONNECT`, SOCKS5, bypass, distinct egress IPs). This
//! file measures what the *integrated driver* actually does with the same Flank, honestly:
//!
//! 1. The Flank proxy really carries the Raptor's HTTP egress: two Raptors behind two loopback
//!    proxies bound to 127.0.0.1/127.0.0.2 reach the echo origin with distinct peer IPs.
//! 2. `proxyBypassList` is honored: a bypassed host is served directly and never reaches the proxy,
//!    while the same host goes through the proxy without the bypass entry (127.0.0.2 is outside
//!    Chrome's implicit loopback bypass, unlike 127.0.0.1).
//! 3. A proxy that answers `407 Proxy Authentication Required` is challenged, but without
//!    `flank.proxyRef` the driver only passes `--proxy-server`: no credential is armed, so the page
//!    never loads. Userinfo in the proxy string is measured too, and never echoed by `spawn_raptor`.
//! 4. HTTPS goes through the proxy as a `CONNECT`; the tunneled page cannot load because the
//!    Raptor's Chrome is not launched with `--ignore-certificate-errors` and the fixture cert is
//!    self-signed (documented limitation, no trusted cert is available to the test).
//! 6. Authenticated 407 **via the tool** (`flank.proxy` + `flank.proxyRef`): the relay resolves the
//!    credential through its secret resolver (a fake in-test resolver serving canary credentials), the
//!    Raptor driver answers `Fetch.authRequired` (source `Proxy`) — the HTTP page loads through the
//!    authenticating proxy, and an HTTPS `CONNECT` is challenged, retried with `Proxy-Authorization`
//!    and tunnelled (bytes flow; the page still cannot load over the self-signed stub, see 4).
//!    Bad refs, inline credentials, userinfo+proxyRef, a missing resolver, a malformed credential and a
//!    wrong origin binding all refuse **before** any Raptor launches, and no output/error ever carries
//!    the canary credential.
//! 5. WebRTC does not follow the HTTP proxy: with the HTTP egress on 127.0.0.2, ICE gathering
//!    against a local STUN fixture still reports 127.0.0.1 (UDP goes direct). DNS is measured from
//!    the proxy's point of view: a hostname that cannot resolve locally (`origin.test`) loads only
//!    because the proxy resolves it.
//!
//! Skipped only when no Chrome is configured (`OPENCODE_BROWSER_CHROME` or the container Chrome);
//! with `OPENCODE_BROWSER_CHROME` set a failed launch fails the test. Never touches the user's
//! browser, profile or the live relay.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, bail, ensure};
use async_trait::async_trait;
use base64::Engine;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const SCENARIO_LIMIT: Duration = Duration::from_secs(240);

const PROXY_USER: &str = "egress-user";
const PROXY_PASS: &str = "egress-pass";

const PROXY_HTML: &str = "<!doctype html><html><head><title>proxy-page</title></head><body>proxied-ok</body></html>";

// ---------------------------------------------------------------------------
// Harness

fn chrome_available() -> bool {
    if std::env::var_os("OPENCODE_BROWSER_CHROME").is_some() {
        return true;
    }
    if Path::new(CONTAINER_CHROME).is_file() {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| ["google-chrome", "chromium", "chromium-browser", "chrome"].iter().any(|name| dir.join(name).is_file()))
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-egress-tool-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
}

fn text_of(output: &ToolOutput) -> String {
    output
        .content
        .iter()
        .filter_map(|content| match content {
            Content::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn relay_call(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<ToolOutput> {
    call_tool(relay, ToolCallRequest { name: name.to_string(), arguments }, None)
        .await
        .map_err(|(status, message)| anyhow!("the relay refused {name}: {status} {message}"))
}

async fn call_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let text = call_text(relay, name, arguments).await?;
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

/// Asserts no Raptor driver is registered in the relay (a refused spawn launched nothing).
async fn ensure_no_drivers(relay: &Arc<Relay>) -> anyhow::Result<()> {
    ensure!(relay.st().drivers.is_empty(), "a refused proxyRef spawn left a driver registered");
    Ok(())
}

/// Calls a tool that must fail and returns what the caller saw.
async fn call_err_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match relay_call(relay, name, arguments).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(output.is_error, "{name} was expected to fail, but it returned: {text}");
            Ok(text)
        }
        Err(error) => Ok(error.to_string()),
    }
}

fn record(spawned: &Mutex<Vec<i64>>, tab: i64) {
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
}

/// Records the tab of a successful spawn, so a later panic still lets the scenario cleanup run.
fn record_spawn(spawned: &Mutex<Vec<i64>>, spawned_value: &Value) {
    if let Some(tab) = spawned_value["tab"].as_i64() {
        record(spawned, tab);
    }
}

async fn eval(relay: &Arc<Relay>, tab: i64, expression: &str) -> anyhow::Result<Value> {
    call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": expression })).await
}

async fn body_text(relay: &Arc<Relay>, tab: i64) -> anyhow::Result<String> {
    match eval(relay, tab, "document.body ? document.body.innerText : ''").await? {
        Value::String(text) => Ok(text),
        other => Err(anyhow!("non-string body: {other}")),
    }
}

/// Polls the page body until it contains `needle` (Chrome commits asynchronously after spawn).
async fn poll_body_contains(relay: &Arc<Relay>, tab: i64, needle: &str, timeout: Duration) -> anyhow::Result<String> {
    let deadline = Instant::now() + timeout;
    loop {
        match body_text(relay, tab).await {
            Ok(text) if text.contains(needle) => return Ok(text),
            Ok(text) => {
                ensure!(Instant::now() < deadline, "body never contained {needle:?}; last body: {text:?}");
            }
            Err(error) => {
                ensure!(Instant::now() < deadline, "body read kept failing: {error}");
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

// ---------------------------------------------------------------------------
// Loopback fixtures (no test-only dependency)

/// Reads one HTTP head (through `\r\n\r\n`); returns it plus any bytes read past the head.
async fn read_head(socket: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read = match tokio::time::timeout(Duration::from_secs(10), socket.read(&mut chunk)).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return None,
            Ok(Ok(read)) => read,
        };
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            let end = index + 4;
            let head = String::from_utf8_lossy(&buffer[..end]).to_string();
            return Some((head, buffer[end..].to_vec()));
        }
        if buffer.len() > 64 * 1024 {
            return None;
        }
    }
}

/// One-page HTTP origin bound to `ip`; returns its port.
fn serve_origin(ip: &str, body: &'static str) -> u16 {
    let listener = std::net::TcpListener::bind(format!("{ip}:0")).expect("the origin binds");
    let port = listener.local_addr().expect("the origin address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
                let (status, page) = if path == "/" { ("200 OK", body) } else { ("404 Not Found", "<!doctype html><html><body>no</body></html>") };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    port
}

/// Loopback HTTP origin that reports the peer IP it sees, to measure proxy egress.
fn serve_peer_echo(ip: &str) -> u16 {
    let listener = std::net::TcpListener::bind(format!("{ip}:0")).expect("the echo origin binds");
    let port = listener.local_addr().expect("the echo address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let peer = stream.peer_addr().map(|addr| addr.ip().to_string()).unwrap_or_default();
                let mut buffer = [0u8; 2048];
                let _ = stream.read(&mut buffer);
                let body = format!("<!doctype html><html><body>peer={peer}</body></html>");
                let response = format!("HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    port
}

/// The host's non-loopback IPv4 (route lookup only, no packet is sent). Chrome's implicit bypass
/// covers localhost/127.0.0.1/[::1] but not this address, so it is a real bypass-list target.
fn local_ipv4() -> Ipv4Addr {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").expect("a UDP socket for the route lookup");
    socket.connect("192.0.2.1:9").expect("a route lookup needs no traffic");
    match socket.local_addr().expect("the route's source address").ip() {
        IpAddr::V4(address) => address,
        IpAddr::V6(_) => panic!("expected an IPv4 source address"),
    }
}

#[derive(Clone, Debug)]
struct ProxyEntry {
    method: String,
    host: String,
    auth: Option<String>,
    auth_ok: bool,
    /// Bytes relayed client→upstream inside an established CONNECT tunnel (0 until the tunnel ran).
    tunnel_to_upstream: u64,
    /// Bytes relayed upstream→client inside an established CONNECT tunnel.
    tunnel_from_upstream: u64,
}

#[derive(Clone, Default)]
struct ProxyLog {
    entries: Arc<Mutex<Vec<ProxyEntry>>>,
}

impl ProxyLog {
    fn entries(&self) -> Vec<ProxyEntry> {
        self.entries.lock().unwrap().clone()
    }

    fn count_host(&self, host: &str) -> usize {
        self.entries().iter().filter(|entry| entry.host == host).count()
    }

    fn hosts(&self) -> Vec<String> {
        self.entries().into_iter().map(|entry| entry.host).collect()
    }
}

#[derive(Clone)]
struct ProxyOptions {
    credentials: Option<(&'static str, &'static str)>,
    /// Where relayed plain-HTTP requests and CONNECT tunnels go; `None` serves `page_body`
    /// for plain requests and uses the CONNECT authority for tunnels.
    backend: Option<SocketAddr>,
    /// Source IP bound before connecting upstream (egress measurement).
    egress: Option<IpAddr>,
    page_body: &'static str,
}

impl Default for ProxyOptions {
    fn default() -> Self {
        Self { credentials: None, backend: None, egress: None, page_body: PROXY_HTML }
    }
}

/// `host[:port]` of a request target, absolute URL or CONNECT authority.
fn target_host(target: &str) -> String {
    let without_scheme = target.split_once("://").map(|(_, rest)| rest).unwrap_or(target);
    let authority = without_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map(|(_, host)| host).unwrap_or(authority);
    if let Some(rest) = authority.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest).to_string();
    }
    authority.split(':').next().unwrap_or("").to_string()
}

fn basic_auth(user: &str, pass: &str) -> String {
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}")))
}

async fn connect_upstream(addr: SocketAddr, egress: Option<IpAddr>) -> Option<TcpStream> {
    match egress {
        Some(ip) => {
            let socket = tokio::net::TcpSocket::new_v4().ok()?;
            socket.bind(SocketAddr::new(ip, 0)).ok()?;
            match tokio::time::timeout(Duration::from_secs(10), socket.connect(addr)).await {
                Ok(Ok(stream)) => Some(stream),
                _ => None,
            }
        }
        None => tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(addr)).await.ok()?.ok(),
    }
}

/// Loopback HTTP proxy fixture: optional Basic proxy auth (407 until it arrives), optional upstream
/// relay/tunnel, optional egress bind. Records every request line + its auth verdict.
async fn start_http_proxy(options: ProxyOptions) -> (u16, ProxyLog) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = ProxyLog::default();
    let options = Arc::new(options);
    let seen = log.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let options = options.clone();
            let seen = seen.clone();
            tokio::spawn(async move { handle_http_proxy(socket, options, seen).await });
        }
    });
    (port, log)
}

async fn handle_http_proxy(mut socket: TcpStream, options: Arc<ProxyOptions>, log: ProxyLog) {
    let Some((head, rest)) = read_head(&mut socket).await else { return };
    let line = head.lines().next().unwrap_or("").to_string();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let auth = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("proxy-authorization").then(|| value.trim().to_string())
    });
    let expected = options.credentials.map(|(user, pass)| basic_auth(user, pass));
    let auth_ok = match &expected {
        Some(expected) => auth.as_deref() == Some(expected.as_str()),
        None => true,
    };
    let entry_index = {
        let mut entries = log.entries.lock().unwrap();
        entries.push(ProxyEntry {
            method: method.clone(),
            host: target_host(&target),
            auth: auth.clone(),
            auth_ok,
            tunnel_to_upstream: 0,
            tunnel_from_upstream: 0,
        });
        entries.len() - 1
    };
    if !auth_ok {
        let challenge =
            "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"egress\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = socket.write_all(challenge.as_bytes()).await;
        return;
    }
    if method == "CONNECT" {
        let addr = match options.backend {
            Some(addr) => addr,
            None => match target.parse::<SocketAddr>() {
                Ok(addr) => addr,
                Err(_) => {
                    let _ = socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
                    return;
                }
            },
        };
        let Some(mut upstream) = connect_upstream(addr, options.egress).await else {
            let _ = socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
            return;
        };
        let _ = socket.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
        if !rest.is_empty() {
            let _ = upstream.write_all(&rest).await;
        }
        if let Ok((to_upstream, from_upstream)) = tokio::io::copy_bidirectional(&mut socket, &mut upstream).await
            && let Some(entry) = log.entries.lock().unwrap().get_mut(entry_index)
        {
            entry.tunnel_to_upstream = to_upstream;
            entry.tunnel_from_upstream = from_upstream;
        }
    } else if let Some(backend) = options.backend {
        let Some(mut upstream) = connect_upstream(backend, options.egress).await else {
            let _ = socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
            return;
        };
        let forwarded = format!("GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", target_host(&target));
        let _ = upstream.write_all(forwarded.as_bytes()).await;
        let _ = upstream.write_all(&rest).await;
        let _ = tokio::io::copy(&mut upstream, &mut socket).await;
    } else {
        let body = options.page_body;
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = socket.write_all(response.as_bytes()).await;
    }
}

/// Minimal STUN (RFC 5389) binding server on `ip`: answers with `XOR-MAPPED-ADDRESS` of the peer, so
/// the page learns which UDP source address it used. Returns its port.
async fn start_stun(ip: IpAddr) -> u16 {
    let socket = tokio::net::UdpSocket::bind(SocketAddr::new(ip, 0)).await.expect("the STUN fixture binds");
    let port = socket.local_addr().expect("the STUN address").port();
    tokio::spawn(async move {
        let mut buffer = [0u8; 1024];
        loop {
            let Ok((read, peer)) = socket.recv_from(&mut buffer).await else { break };
            if read < 20 || u16::from_be_bytes([buffer[0], buffer[1]]) != 0x0001 || buffer[4..8] != [0x21, 0x12, 0xA4, 0x42] {
                continue;
            }
            let transaction = &buffer[8..20];
            let IpAddr::V4(address) = peer.ip() else { continue };
            let mut response = Vec::with_capacity(32);
            response.extend_from_slice(&0x0101u16.to_be_bytes()); // binding success response
            response.extend_from_slice(&12u16.to_be_bytes()); // one 12-byte attribute
            response.extend_from_slice(&0x2112A442u32.to_be_bytes());
            response.extend_from_slice(transaction);
            response.extend_from_slice(&0x0020u16.to_be_bytes()); // XOR-MAPPED-ADDRESS
            response.extend_from_slice(&8u16.to_be_bytes());
            response.push(0);
            response.push(0x01); // IPv4
            response.extend_from_slice(&(peer.port() ^ 0x2112).to_be_bytes());
            let octets = address.octets();
            let cookie = 0x2112A442u32.to_be_bytes();
            for (index, octet) in octets.iter().enumerate() {
                response.push(octet ^ cookie[index]);
            }
            let _ = socket.send_to(&response, peer).await;
        }
    });
    port
}

/// JS that gathers ICE candidates with and without a STUN server and resolves both lists.
fn webrtc_probe(stun_port: u16) -> String {
    format!(
        "Promise.all([
            new Promise((resolve) => {{
                const pc = new RTCPeerConnection({{ iceServers: [] }});
                const found = [];
                pc.onicecandidate = (event) => {{ if (event.candidate) found.push(event.candidate.candidate); else resolve(found); }};
                pc.createDataChannel('host');
                pc.createOffer().then((offer) => pc.setLocalDescription(offer));
                setTimeout(() => resolve(found), 8000);
            }}),
            new Promise((resolve) => {{
                const pc = new RTCPeerConnection({{ iceServers: [{{ urls: 'stun:127.0.0.1:{stun_port}' }}] }});
                const found = [];
                pc.onicecandidate = (event) => {{ if (event.candidate) found.push(event.candidate.candidate); else resolve(found); }};
                pc.createDataChannel('stun');
                pc.createOffer().then((offer) => pc.setLocalDescription(offer));
                setTimeout(() => resolve(found), 8000);
            }})
        ]).then(([host, stun]) => ({{ host, stun }}))"
    )
}

// ---------------------------------------------------------------------------
// Scenarios

#[expect(clippy::too_many_arguments, reason = "one scenario needs both proxies, echo/direct/STUN ports and the relay")]
async fn scenario_egress_bypass_webrtc(
    relay: &Arc<Relay>,
    spawned: &Mutex<Vec<i64>>,
    direct_ip: Ipv4Addr,
    direct_port: u16,
    stun_port: u16,
    proxy_a_port: u16,
    proxy_b_port: u16,
    log_a: &ProxyLog,
    log_b: &ProxyLog,
) -> anyhow::Result<()> {
    let direct = format!("http://{direct_ip}:{direct_port}");
    let loopback = format!("http://127.0.0.1:{direct_port}");
    let loopback_2 = format!("http://127.0.0.2:{direct_port}");
    let origin = "http://origin.test";
    let proxy_a = format!("http://127.0.0.1:{proxy_a_port}");

    // Raptor A: proxy A (egress 127.0.0.1) plus an explicit bypass for the direct origin.
    let a = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/"),
            "id": "r-egress-a",
            "allowedOrigins": [origin, direct, loopback, loopback_2],
            "flank": { "proxy": proxy_a, "proxyBypassList": direct_ip.to_string() },
        }),
    )
    .await
    .context("Raptor A spawns behind proxy A")?;
    record_spawn(spawned, &a);
    let tab_a = a["tab"].as_i64().context("Raptor A returns a tab")?;
    ensure!(a["flank"]["proxy"] == "configured", "the proxy is only reported as configured: {a}");
    ensure!(!a.to_string().contains(&proxy_a), "spawn_raptor echoed the proxy value: {a}");
    ensure!(!a.to_string().contains(PROXY_PASS), "spawn_raptor echoed a credential: {a}");
    let body_a = poll_body_contains(relay, tab_a, "peer=", Duration::from_secs(20)).await?;
    ensure!(body_a.contains("peer=127.0.0.1"), "Raptor A egress must be proxy A's 127.0.0.1: {body_a:?}");

    // Raptor B: proxy B (egress 127.0.0.2), no bypass entry.
    let b = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/"),
            "id": "r-egress-b",
            "allowedOrigins": [origin, direct, loopback, loopback_2],
            "flank": { "proxy": format!("http://127.0.0.1:{proxy_b_port}") },
        }),
    )
    .await
    .context("Raptor B spawns behind proxy B")?;
    record_spawn(spawned, &b);
    let tab_b = b["tab"].as_i64().context("Raptor B returns a tab")?;
    let body_b = poll_body_contains(relay, tab_b, "peer=", Duration::from_secs(20)).await?;
    ensure!(body_b.contains("peer=127.0.0.2"), "Raptor B egress must be proxy B's 127.0.0.2: {body_b:?}");
    ensure!(body_a != body_b, "the two Raptors must not share an egress IP: {body_a:?} vs {body_b:?}");

    // DNS is resolved by the proxy: `origin.test` has no local DNS entry, yet it loaded, and the
    // proxy log saw the hostname (not a resolved IP).
    ensure!(log_b.hosts().iter().any(|host| host == "origin.test"), "the proxy must see the hostname, not a pre-resolved IP: {:?}", log_b.hosts());

    // Bypass: 127.0.0.2 is outside Chrome's implicit loopback bypass. With the explicit entry the
    // origin answers directly and proxy A never sees it; without the entry the proxy serves it.
    call_json(relay, "navigate", json!({ "tab": tab_a, "url": direct })).await.context("the bypassed host navigates directly")?;
    let direct_body = poll_body_contains(relay, tab_a, "direct-origin-ok", Duration::from_secs(20)).await?;
    ensure!(direct_body.contains("direct-origin-ok"), "the bypassed host must be served by the origin: {direct_body:?}");
    ensure!(log_a.count_host(&direct_ip.to_string()) == 0, "a bypassed host reached proxy A: {:?}", log_a.entries());

    call_json(relay, "navigate", json!({ "tab": tab_b, "url": direct })).await.context("the non-bypassed host navigates through the proxy")?;
    let host = direct_ip.to_string();
    let deadline = Instant::now() + Duration::from_secs(20);
    while log_b.count_host(&host) == 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    ensure!(log_b.count_host(&host) >= 1, "the non-bypassed host never reached proxy B: {:?}", log_b.entries());

    // Chrome implicitly bypasses loopback: 127.0.0.1 is direct even without a bypass entry, which
    // is why the explicit-bypass measurement above uses the host's real IPv4 instead.
    call_json(relay, "navigate", json!({ "tab": tab_b, "url": loopback })).await.context("the loopback host navigates directly")?;
    let loopback_body = poll_body_contains(relay, tab_b, "direct-origin-ok", Duration::from_secs(20)).await?;
    ensure!(loopback_body.contains("direct-origin-ok"), "loopback must be served directly: {loopback_body:?}");
    ensure!(log_b.count_host("127.0.0.1") == 0, "loopback reached proxy B instead of the implicit bypass: {:?}", log_b.entries());

    // The whole 127.0.0.0/8 is implicitly bypassed (not only 127.0.0.1): 127.0.0.2 is direct too.
    call_json(relay, "navigate", json!({ "tab": tab_b, "url": loopback_2 })).await.context("127.0.0.2 navigates directly")?;
    let loopback_2_body = poll_body_contains(relay, tab_b, "direct-origin-ok", Duration::from_secs(20)).await?;
    ensure!(loopback_2_body.contains("direct-origin-ok"), "127.0.0.2 must be served directly: {loopback_2_body:?}");
    ensure!(log_b.count_host("127.0.0.2") == 0, "127.0.0.2 reached proxy B instead of the implicit bypass: {:?}", log_b.entries());

    // WebRTC: the HTTP egress of Raptor B is 127.0.0.2, but ICE gathering against the local STUN
    // fixture reports the direct UDP source 127.0.0.1: WebRTC does not follow the HTTP proxy.
    let candidates = eval(relay, tab_b, &webrtc_probe(stun_port)).await.context("ICE gathering runs in the page")?;
    let host = candidates["host"].as_array().cloned().unwrap_or_default();
    let stun = candidates["stun"].as_array().cloned().unwrap_or_default();
    eprintln!("WebRTC host candidates={host:?}");
    eprintln!("WebRTC STUN candidates={stun:?}");
    ensure!(!stun.is_empty(), "STUN gathering produced no candidate: {candidates}");
    let stun_text = stun.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
    ensure!(stun_text.contains("127.0.0.1"), "STUN must reveal the direct 127.0.0.1 UDP source (not the proxy egress): {stun_text}");
    ensure!(!stun_text.contains("127.0.0.2"), "STUN candidates must not carry the proxy egress: {stun_text}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spawn_raptor_proxy_egress_is_distinct_bypass_is_honored_and_webrtc_does_not_follow_the_proxy() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let echo_port = serve_peer_echo("127.0.0.1");
    let direct_ip = local_ipv4();
    // Bound on every interface: the bypass entry targets the host's real IPv4, while 127.0.0.1 is
    // reached directly through Chrome's implicit loopback bypass.
    let direct_port = serve_origin("0.0.0.0", "<!doctype html><html><head><title>direct</title></head><body>direct-origin-ok</body></html>");
    let stun_port = start_stun(IpAddr::V4(Ipv4Addr::LOCALHOST)).await;
    let echo = SocketAddr::from((Ipv4Addr::LOCALHOST, echo_port));
    let (proxy_a, log_a) =
        start_http_proxy(ProxyOptions { backend: Some(echo), egress: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)), ..ProxyOptions::default() }).await;
    let (proxy_b, log_b) =
        start_http_proxy(ProxyOptions { backend: Some(echo), egress: Some(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))), ..ProxyOptions::default() }).await;
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let spawned = Mutex::new(Vec::new());

    let outcome = tokio::time::timeout(
        SCENARIO_LIMIT,
        scenario_egress_bypass_webrtc(&relay, &spawned, direct_ip, direct_port, stun_port, proxy_a, proxy_b, &log_a, &log_b),
    )
    .await;

    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the egress scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spawn_raptor_proxy_auth_407_is_challenged_but_not_answered_by_the_tool_path() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let (proxy_port, proxy) =
        start_http_proxy(ProxyOptions { credentials: Some((PROXY_USER, PROXY_PASS)), page_body: PROXY_HTML, ..ProxyOptions::default() }).await;
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let spawned = Mutex::new(Vec::new());
    let origin = "http://origin.test";

    let outcome: Result<anyhow::Result<()>, _> = tokio::time::timeout(SCENARIO_LIMIT, async {
        // 1. Plain proxy: the proxy challenges with 407, and the driver has no Fetch auth handler,
        // so the page never receives the proxied body.
        let attempt = relay_call(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-egress-407",
                "allowedOrigins": [origin],
                "flank": { "proxy": format!("http://127.0.0.1:{proxy_port}") },
            }),
        )
        .await;
        let (tab, output) = match attempt {
            Ok(output) => {
                let text = text_of(&output);
                if output.is_error {
                    (None, text)
                } else {
                    let spawned_value: Value = serde_json::from_str(&text).with_context(|| format!("spawn_raptor returned non-JSON: {text}"))?;
                    record_spawn(&spawned, &spawned_value);
                    (spawned_value["tab"].as_i64(), text)
                }
            }
            Err(error) => (None, error.to_string()),
        };
        ensure!(proxy.entries().iter().any(|entry| !entry.auth_ok), "the proxy never issued the 407 challenge: {:?}", proxy.entries());
        if let Some(tab) = tab {
            let body = body_text(&relay, tab).await?;
            eprintln!("407 page body={body:?}");
            ensure!(!body.contains("proxied-ok"), "the driver must not answer 407 by itself: {body:?}");
            let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
        }
        eprintln!("407 spawn output={output:?}");

        // 2. Userinfo in the proxy string: measured behavior of `--proxy-server` with credentials.
        // Whatever Chrome does, the credential never appears in the tool output.
        let userinfo = format!("http://{PROXY_USER}:{PROXY_PASS}@127.0.0.1:{proxy_port}");
        let attempt = relay_call(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-egress-userinfo",
                "allowedOrigins": [origin],
                "flank": { "proxy": userinfo },
            }),
        )
        .await;
        let output = match attempt {
            Ok(output) => text_of(&output),
            Err(error) => error.to_string(),
        };
        eprintln!("userinfo spawn output={output:?}");
        ensure!(!output.contains(PROXY_PASS), "spawn_raptor leaked the proxy password: {output}");
        ensure!(!output.contains(&format!("{PROXY_USER}@")), "spawn_raptor leaked the proxy userinfo: {output}");
        if let Ok(spawned_value) = serde_json::from_str::<Value>(&output)
            && let Some(tab) = spawned_value["tab"].as_i64()
        {
            record_spawn(&spawned, &spawned_value);
            ensure!(spawned_value["flank"]["proxy"] == "configured", "the proxy is only reported as configured: {spawned_value}");
            let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
        }
        // Chrome is not expected to send userinfo as Proxy-Authorization; if it ever does, it must be
        // the exact Basic value (measure it, don't assume).
        let saw_userinfo_auth = proxy.entries().iter().any(|entry| entry.auth.as_deref() == Some(basic_auth(PROXY_USER, PROXY_PASS).as_str()));
        eprintln!("proxy saw userinfo-derived Proxy-Authorization={saw_userinfo_auth}");
        Ok(())
    })
    .await;

    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the proxy-auth scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spawn_raptor_https_goes_through_the_proxy_as_connect() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    // A plain TCP listener stands in for the TLS origin: the CONNECT is recorded before the
    // handshake can fail (the Raptor has no --ignore-certificate-errors and no trusted cert fixture).
    let tls_port = serve_origin("127.0.0.2", "<!doctype html><html><body>never reached over TLS</body></html>");
    let (proxy_port, proxy) = start_http_proxy(ProxyOptions::default()).await;
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let spawned = Mutex::new(Vec::new());
    let origin = format!("https://127.0.0.2:{tls_port}");

    let outcome: Result<anyhow::Result<()>, _> = tokio::time::timeout(SCENARIO_LIMIT, async {
        let attempt = relay_call(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-egress-connect",
                "allowedOrigins": [origin],
                // `<-loopback>` subtracts Chrome's implicit localhost bypass so the loopback TLS
                // origin really goes through the proxy.
                "flank": { "proxy": format!("http://127.0.0.1:{proxy_port}"), "proxyBypassList": "<-loopback>" },
            }),
        )
        .await;
        let output = match attempt {
            Ok(output) => text_of(&output),
            Err(error) => error.to_string(),
        };
        eprintln!("https spawn output={output:?}");
        if let Ok(spawned_value) = serde_json::from_str::<Value>(&output)
            && spawned_value["tab"].as_i64().is_some()
        {
            record_spawn(&spawned, &spawned_value);
        }
        let entries = proxy.entries();
        let connects: Vec<&ProxyEntry> = entries.iter().filter(|entry| entry.method == "CONNECT" && entry.host == "127.0.0.2").collect();
        eprintln!("CONNECT entries={connects:?}");
        ensure!(!connects.is_empty(), "HTTPS never reached the proxy as CONNECT: {:?}", proxy.entries());
        Ok(())
    })
    .await;

    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the CONNECT scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

// ---------------------------------------------------------------------------
// Authenticated 407 via the tool path (flank.proxyRef)
// ---------------------------------------------------------------------------

/// The origin a `flank.proxyRef` credential must be bound to (pinned here against the relay contract).
const PROXY_REF_ORIGIN: &str = "https://proxy.invalid";

/// In-test secret resolver: canary credentials only, never printed. `test/proxy` is the plain
/// `user:pass` form, `test/proxy-json` the JSON form (same canary pair `PROXY_USER`/`PROXY_PASS`),
/// `test/badproxy` a malformed canary (must refuse generically), `test/wrongorigin` a good credential
/// bound to the wrong origin (must refuse). Any other ref fails closed.
struct FakeProxyResolver;

#[async_trait]
impl SecretResolver for FakeProxyResolver {
    async fn resolve(&self, reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
        let plain = || format!("{PROXY_USER}:{PROXY_PASS}");
        let (value, origins) = match reference.path() {
            "test/proxy" => (plain(), vec![PROXY_REF_ORIGIN.to_string()]),
            "test/proxy-json" => (json!({ "username": PROXY_USER, "password": PROXY_PASS }).to_string(), vec![PROXY_REF_ORIGIN.to_string()]),
            "test/badproxy" => ("CANARY-no-colon-value".to_string(), vec![PROXY_REF_ORIGIN.to_string()]),
            "test/wrongorigin" => (plain(), vec!["https://app.example".to_string()]),
            _ => bail!("the test resolver does not know this ref"),
        };
        ResolvedSecret::new(SecretValue::new(value)?, origins)
    }

    async fn resolve_in_context(&self, reference: &SecretRef, frame_origin: Option<&str>) -> anyhow::Result<ResolvedSecret> {
        // The relay must resolve a proxy credential against the synthetic proxy origin, never a page origin.
        ensure!(frame_origin == Some(PROXY_REF_ORIGIN), "proxyRef must resolve in the proxy origin context");
        self.resolve(reference).await
    }
}

/// Installs the fake resolver for this test and clears the process slot on drop (success or panic).
struct ResolverGuard;

impl ResolverGuard {
    fn install() -> Self {
        browse_relay::set_secret_resolver(Arc::new(FakeProxyResolver));
        Self
    }
}

impl Drop for ResolverGuard {
    fn drop(&mut self) {
        browse_relay::clear_secret_resolver();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spawn_raptor_with_proxy_ref_answers_http_407_and_refuses_bad_refs_before_spawn() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let (proxy_port, proxy) =
        start_http_proxy(ProxyOptions { credentials: Some((PROXY_USER, PROXY_PASS)), page_body: PROXY_HTML, ..ProxyOptions::default() }).await;
    // A plain TCP stub stands in for the TLS origin (see the CONNECT scenario above): the tunnel is the
    // measurement; the page over it cannot load (self-signed/no trusted cert in the Raptor launch).
    let tls_stub_port = serve_origin("127.0.0.2", "<!doctype html><html><body>never reached over TLS</body></html>");
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let _resolver = ResolverGuard::install();
    let spawned = Mutex::new(Vec::new());
    let origin = "http://origin.test";
    let proxy_url = format!("http://127.0.0.1:{proxy_port}");
    let expected_auth = basic_auth(PROXY_USER, PROXY_PASS);

    let outcome: Result<anyhow::Result<()>, _> = tokio::time::timeout(SCENARIO_LIMIT, async {
        // -- Refusals before any launch: zero drivers, canary nowhere. --

        // proxyRef without a proxy.
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-no-proxy", "flank": { "proxyRef": "vault://test/proxy" } }),
        )
        .await?;
        ensure!(error.contains("needs flank.proxy"), "{error}");
        ensure_no_drivers(&relay).await?;

        // A ref that is not a vault:// ref.
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-bad-ref", "flank": { "proxy": proxy_url, "proxyRef": "http://127.0.0.1/proxy" } }),
        )
        .await?;
        ensure!(error.contains("vault://"), "{error}");
        ensure_no_drivers(&relay).await?;

        // Inline credentials in arguments are refused generically (the supplied value is never echoed).
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-inline", "flank": { "proxy": proxy_url, "password": "CANARY-inline-pass" } }),
        )
        .await?;
        ensure!(error.contains("never from tool arguments"), "{error}");
        ensure!(!error.contains("CANARY-inline-pass"), "the inline value was echoed: {error}");
        ensure_no_drivers(&relay).await?;

        // Proxy userinfo + proxyRef together are ambiguous and refuse without echoing the userinfo.
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-userinfo-ref", "flank": { "proxy": format!("http://{PROXY_USER}:{PROXY_PASS}@127.0.0.1:{proxy_port}"), "proxyRef": "vault://test/proxy" } }),
        )
        .await?;
        ensure!(error.contains("userinfo"), "{error}");
        ensure!(!error.contains(PROXY_PASS), "the userinfo password was echoed: {error}");
        ensure_no_drivers(&relay).await?;

        // The resolver's credential is malformed (no colon): generic refusal, canary never echoed.
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-bad-cred", "flank": { "proxy": proxy_url, "proxyRef": "vault://test/badproxy" } }),
        )
        .await?;
        ensure!(error.contains("did not resolve to a proxy credential"), "{error}");
        ensure!(!error.contains("CANARY-no-colon-value"), "the malformed credential was echoed: {error}");
        ensure_no_drivers(&relay).await?;

        // The credential is bound to a page origin, not the proxy origin: refused before launch.
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-wrong-origin", "flank": { "proxy": proxy_url, "proxyRef": "vault://test/wrongorigin" } }),
        )
        .await?;
        ensure!(error.contains("not bound to https://proxy.invalid"), "{error}");
        ensure_no_drivers(&relay).await?;

        // No resolver configured at all: clear ref, refuse, and the proxy never sees a request.
        browse_relay::clear_secret_resolver();
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-no-resolver", "flank": { "proxy": proxy_url, "proxyRef": "vault://test/proxy" } }),
        )
        .await?;
        ensure!(error.contains("no secret resolver is configured"), "{error}");
        ensure!(!error.contains(PROXY_PASS), "the canary was echoed: {error}");
        ensure_no_drivers(&relay).await?;
        ensure!(proxy.entries().is_empty(), "a refused spawn reached the proxy: {:?}", proxy.entries());
        browse_relay::set_secret_resolver(Arc::new(FakeProxyResolver));

        // -- HTTP 407 answered via the tool: the page loads only through the authenticated proxy. --
        let spawned_value = call_json(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-proxy-auth-http",
                "allowedOrigins": [origin],
                "flank": { "proxy": proxy_url, "proxyRef": "vault://test/proxy" },
            }),
        )
        .await
        .context("spawn_raptor with proxy+proxyRef")?;
        record_spawn(&spawned, &spawned_value);
        let tab = spawned_value["tab"].as_i64().context("the authenticated spawn returns a tab")?;
        ensure!(spawned_value["flank"]["proxy"] == "configured", "the proxy is only reported as configured: {spawned_value}");
        let printed = spawned_value.to_string();
        ensure!(!printed.contains(PROXY_PASS) && !printed.contains(PROXY_USER), "the credential leaked into the output: {printed}");
        ensure!(!printed.contains("proxyRef") && !printed.contains("vault://"), "the ref leaked into the output: {printed}");
        let body = poll_body_contains(&relay, tab, "proxied-ok", Duration::from_secs(30)).await?;
        ensure!(body.contains("proxied-ok"), "HTTP page must load through the 407-authenticated proxy: {body:?}");
        let entries = proxy.entries();
        ensure!(entries.iter().any(|entry| !entry.auth_ok), "the proxy never issued the 407 challenge: {entries:?}");
        ensure!(
            entries.iter().any(|entry| entry.auth_ok && entry.auth.as_deref() == Some(expected_auth.as_str())),
            "the proxy never saw the expected Proxy-Authorization: {entries:?}"
        );
        call_json(&relay, "destroy_raptor", json!({ "tab": tab })).await?;
        ensure!(relay.st().drivers.is_empty(), "the authenticated Raptor leaked after destroy");

        // The JSON credential form (`{"username","password"}`) resolves the same way.
        let spawned_value = call_json(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-proxy-auth-json",
                "allowedOrigins": [origin],
                "flank": { "proxy": proxy_url, "proxyRef": "vault://test/proxy-json" },
            }),
        )
        .await
        .context("spawn_raptor with a JSON proxyRef credential")?;
        record_spawn(&spawned, &spawned_value);
        let tab = spawned_value["tab"].as_i64().context("the JSON-form spawn returns a tab")?;
        ensure!(!spawned_value.to_string().contains(PROXY_PASS), "the credential leaked into the output: {spawned_value}");
        poll_body_contains(&relay, tab, "proxied-ok", Duration::from_secs(30)).await?;
        call_json(&relay, "destroy_raptor", json!({ "tab": tab })).await?;

        // -- HTTPS CONNECT 407 answered via the tool: challenged, retried with auth, tunnelled. --
        // The tunneled page cannot load (self-signed stub, no --ignore-certificate-errors in the Raptor
        // launch), so spawn may report the navigation failure; the measurement is at the proxy: a 407
        // CONNECT, an authenticated retry, and TLS ClientHello bytes flowing through the tunnel.
        let https_origin = format!("https://127.0.0.2:{tls_stub_port}");
        let attempt = relay_call(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{https_origin}/"),
                "id": "r-proxy-auth-connect",
                "allowedOrigins": [https_origin],
                "flank": { "proxy": proxy_url, "proxyBypassList": "<-loopback>", "proxyRef": "vault://test/proxy" },
            }),
        )
        .await;
        let printed = match attempt {
            Ok(output) => {
                let text = text_of(&output);
                if !output.is_error
                    && let Ok(value) = serde_json::from_str::<Value>(&text)
                {
                    record_spawn(&spawned, &value);
                }
                text
            }
            Err(error) => error.to_string(),
        };
        eprintln!("https proxyRef spawn output={printed:?}");
        ensure!(!printed.contains(PROXY_PASS) && !printed.contains(PROXY_USER), "the credential leaked into the output: {printed}");

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let connects: Vec<ProxyEntry> = proxy
                .entries()
                .into_iter()
                .filter(|entry| entry.method == "CONNECT" && entry.host == "127.0.0.2" && entry.auth_ok)
                .collect();
            if connects.iter().any(|entry| entry.tunnel_to_upstream > 0) {
                break;
            }
            ensure!(Instant::now() < deadline, "no authenticated CONNECT tunnelled bytes: {:?}", proxy.entries());
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let entries = proxy.entries();
        let connects: Vec<&ProxyEntry> = entries.iter().filter(|entry| entry.method == "CONNECT" && entry.host == "127.0.0.2").collect();
        // Redacted summary only: the Proxy-Authorization value itself never reaches a log line.
        eprintln!(
            "authenticated CONNECT entries={:?}",
            connects
                .iter()
                .map(|entry| (entry.method.as_str(), entry.host.as_str(), entry.auth_ok, entry.tunnel_to_upstream, entry.tunnel_from_upstream))
                .collect::<Vec<_>>()
        );
        ensure!(connects.iter().any(|entry| !entry.auth_ok), "CONNECT was never challenged with 407: {connects:?}");
        ensure!(
            connects.iter().any(|entry| entry.auth.as_deref() == Some(expected_auth.as_str())),
            "CONNECT was never retried with the expected Proxy-Authorization: {connects:?}"
        );
        ensure!(
            connects.iter().any(|entry| entry.tunnel_to_upstream > 0),
            "the authenticated CONNECT never tunnelled client bytes (no TLS ClientHello): {connects:?}"
        );
        Ok(())
    })
    .await;

    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    drop(_resolver);
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the proxyRef scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

// ---------------------------------------------------------------------------
// Trusted-cert fixture: a real HTTPS page through the authenticated CONNECT
// ---------------------------------------------------------------------------
//
// The CONNECT scenarios above prove the tunnel but not the page: the stub origin has no trusted
// certificate and the Raptor launch never carries `--ignore-certificate-errors`. This fixture
// generates its own certificate in the test scratch dir (`openssl`), pins exactly that
// certificate's SPKI (SHA-256) through a wrapper executable named by `OPENCODE_BROWSER_CHROME`,
// and proves the HTTPS page really loads (`cert-ok`) through the 407-authenticated CONNECT.
//
// Honest scope: the pin is a narrow, test-only trust override for one leaf key, not a publicly
// trusted certificate, and not the broad `--ignore-certificate-errors`. The wrapper exists only
// in the scratch dir of this test; production launches are untouched. The scenario runs in a
// child process of this same test binary because edition 2024 only lets a process set
// `OPENCODE_BROWSER_CHROME` for the child it spawns.
#[cfg(unix)]
mod tls_pin {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Child, Command, Stdio};

    use sha2::{Digest, Sha256};

    /// Set in the child process: the scratch dir with `cert.pem`, `key.pem` and `cert-ok.html`.
    const TLS_PROBE_ENV: &str = "BROWSE_EGRESS_TLS_PROBE";
    /// The full test path, for the child re-run (`--exact` needs the module-qualified name).
    const TEST_NAME: &str = "tls_pin::spawn_raptor_https_page_loads_through_the_authenticated_connect_with_a_pinned_cert";

    struct KillChild(Child);

    impl Drop for KillChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn openssl(args: &[&str]) -> Vec<u8> {
        let output = Command::new("openssl").args(args).output().unwrap_or_else(|error| panic!("openssl {args:?} runs: {error}"));
        assert!(output.status.success(), "openssl {args:?} failed: {}", String::from_utf8_lossy(&output.stderr));
        output.stdout
    }

    /// `openssl` with `input` on stdin (the PEM public key comes from `openssl x509 -pubkey`).
    fn openssl_stdin(args: &[&str], input: &[u8]) -> Vec<u8> {
        let mut child = Command::new("openssl")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("openssl {args:?} spawns: {error}"));
        child.stdin.take().expect("openssl stdin").write_all(input).expect("the PEM key is written");
        let output = child.wait_with_output().expect("openssl finishes");
        assert!(output.status.success(), "openssl {args:?} failed: {}", String::from_utf8_lossy(&output.stderr));
        output.stdout
    }

    fn path_str(path: &Path) -> &str {
        path.to_str().expect("the scratch path is UTF-8")
    }

    /// The real Chromium/Chrome executable (never the pinning wrapper).
    fn chrome_binary() -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
            let path = PathBuf::from(path);
            // In the parent process this is the real browser; the child only runs the scenario.
            if path.is_file() && std::env::var_os(TLS_PROBE_ENV).is_none() {
                return Some(path);
            }
        }
        if Path::new(CONTAINER_CHROME).is_file() {
            return Some(PathBuf::from(CONTAINER_CHROME));
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .find_map(|dir| ["google-chrome", "chromium", "chromium-browser", "chrome"].iter().map(|name| dir.join(name)).find(|candidate| candidate.is_file()))
    }

    /// Base64 SHA-256 of the certificate's SubjectPublicKeyInfo, the value
    /// `--ignore-certificate-errors-spki-list` pins.
    fn spki_pin(cert: &Path) -> String {
        let public_pem = openssl(&["x509", "-in", path_str(cert), "-pubkey", "-noout"]);
        let spki = openssl_stdin(&["pkey", "-pubin", "-outform", "der"], &public_pem);
        base64::engine::general_purpose::STANDARD.encode(Sha256::digest(&spki))
    }

    fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.2:0").expect("a free port on 127.0.0.2");
        listener.local_addr().expect("the bound address").port()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn spawn_raptor_https_page_loads_through_the_authenticated_connect_with_a_pinned_cert() {
        // Child role: the pinning wrapper is `OPENCODE_BROWSER_CHROME`; run the real scenario.
        if let Some(root) = std::env::var_os(TLS_PROBE_ENV) {
            run_pinned_https_scenario(PathBuf::from(root)).await;
            return;
        }
        if !chrome_available() {
            eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
            return;
        }
        // `openssl req -addext` (the SAN) needs OpenSSL >= 1.1.1; LibreSSL and friends print a
        // different version banner and would fail the fixture generation.
        let Ok(openssl_version) = Command::new("openssl").arg("version").output() else {
            eprintln!("skipping: no openssl CLI for the certificate fixture");
            return;
        };
        if !String::from_utf8_lossy(&openssl_version.stdout).starts_with("OpenSSL") {
            eprintln!("skipping: the openssl CLI is not OpenSSL, so `req -addext` may be unsupported");
            return;
        }
        let Some(chrome) = chrome_binary() else {
            eprintln!("skipping: no real Chromium/Chrome executable for the wrapper");
            return;
        };
        let root = scratch_dir();
        std::fs::create_dir_all(&root).expect("the scratch directory is created");
        let _scratch = Scratch(root.clone());
        let cert = root.join("cert.pem");
        let key = root.join("key.pem");
        openssl(&[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-keyout",
            path_str(&key),
            "-out",
            path_str(&cert),
            "-days",
            "1",
            "-nodes",
            "-subj",
            "/CN=127.0.0.2",
            "-addext",
            "subjectAltName=IP:127.0.0.2",
        ]);
        std::fs::write(root.join("cert-ok.html"), "<!doctype html><html><head><title>tls-fixture</title></head><body>cert-ok</body></html>")
            .expect("the TLS page fixture is written");
        let spki = spki_pin(&cert);
        let wrapper = root.join("chrome-spki-pin");
        std::fs::write(&wrapper, format!("#!/bin/sh\nexec '{}' --ignore-certificate-errors-spki-list={spki} \"$@\"\n", chrome.display()))
            .expect("the pinning wrapper is written");
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).expect("the wrapper is executable");

        let output = Command::new(std::env::current_exe().expect("the test binary path"))
            .arg("--exact")
            .arg(TEST_NAME)
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env(TLS_PROBE_ENV, &root)
            .env("OPENCODE_BROWSER_CHROME", &wrapper)
            .output()
            .expect("re-running this test binary");
        let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(output.status.success(), "the pinned-cert probe failed:\n{combined}");
        assert!(combined.contains("1 passed"), "the pinned-cert probe ran:\n{combined}");
    }

    async fn run_pinned_https_scenario(root: PathBuf) {
        let cert = root.join("cert.pem");
        let key = root.join("key.pem");
        let port = free_port();
        let server = Command::new("openssl")
            .args(["s_server", "-accept", &format!("127.0.0.2:{port}"), "-cert", path_str(&cert), "-key", path_str(&key), "-WWW", "-quiet"])
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the TLS origin starts");
        let _server = KillChild(server);
        // The origin binds asynchronously: wait until it accepts connections before the Raptor does.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match std::net::TcpStream::connect(("127.0.0.2", port)) {
                Ok(_) => break,
                Err(error) => {
                    assert!(Instant::now() < deadline, "the TLS origin never accepted on 127.0.0.2:{port}: {error}");
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }

        let relay_root = scratch_dir();
        std::fs::create_dir_all(&relay_root).expect("the relay scratch directory is created");
        let _scratch = Scratch(relay_root.clone());
        let (proxy_port, proxy) = start_http_proxy(ProxyOptions { credentials: Some((PROXY_USER, PROXY_PASS)), ..ProxyOptions::default() }).await;
        let handle = start_relay(&relay_root).await;
        let relay = handle.relay.clone();
        let _resolver = ResolverGuard::install();
        let spawned = Mutex::new(Vec::new());
        let origin = format!("https://127.0.0.2:{port}");

        let outcome: Result<anyhow::Result<()>, _> = tokio::time::timeout(SCENARIO_LIMIT, async {
            let spawned_value = call_json(
                &relay,
                "spawn_raptor",
                json!({
                    "url": format!("{origin}/cert-ok.html"),
                    "id": "r-tls-pin",
                    "allowedOrigins": [origin],
                    // `<-loopback>` subtracts Chrome's implicit loopback bypass so the CONNECT really
                    // reaches the authenticated proxy.
                    "flank": {
                        "proxy": format!("http://127.0.0.1:{proxy_port}"),
                        "proxyBypassList": "<-loopback>",
                        "proxyRef": "vault://test/proxy",
                    },
                }),
            )
            .await
            .context("spawn_raptor behind the authenticated CONNECT")?;
            record_spawn(&spawned, &spawned_value);
            let tab = spawned_value["tab"].as_i64().context("the pinned-cert spawn returns a tab")?;
            ensure!(!spawned_value.to_string().contains(PROXY_PASS), "the credential leaked into the output: {spawned_value}");
            let body = poll_body_contains(&relay, tab, "cert-ok", Duration::from_secs(30)).await?;
            ensure!(body.contains("cert-ok"), "the HTTPS page must load over the authenticated CONNECT: {body:?}");
            let entries = proxy.entries();
            let connects: Vec<&ProxyEntry> = entries.iter().filter(|entry| entry.method == "CONNECT" && entry.host == "127.0.0.2").collect();
            ensure!(!connects.is_empty(), "the HTTPS origin never reached the proxy as CONNECT: {entries:?}");
            ensure!(connects.iter().any(|entry| !entry.auth_ok), "CONNECT was never challenged with 407: {connects:?}");
            ensure!(connects.iter().any(|entry| entry.auth_ok), "CONNECT was never retried authenticated: {connects:?}");
            call_json(&relay, "destroy_raptor", json!({ "tab": tab })).await?;
            Ok(())
        })
        .await;

        let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        for tab in recorded {
            let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
        }
        handle.stop();
        handle.wait().await;
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(error)) => panic!("{error:#}"),
            Err(_) => panic!("the pinned-cert scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
        }
    }
}
