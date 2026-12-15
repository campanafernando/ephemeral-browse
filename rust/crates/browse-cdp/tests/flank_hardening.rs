//! Flank hardening: real-Chrome acceptance for per-`BrowserContext` proxies.
//!
//! Proves, against a throwaway headless Chrome:
//! 1. HTTP proxy + 407 `Proxy-Authorization` answered through `Fetch.handleAuthRequests`.
//! 2. HTTPS `CONNECT` + 407, then a bidirectional tunnel to a local TLS origin.
//! 3. SOCKS5 handshake/CONNECT/relay for a plain-HTTP origin.
//! 4. `proxyBypassList` keeps a host direct while other hosts still use the proxy.
//! 5. Two contexts with different proxies get distinct egress IPs and never share proxy auth.
//!
//! `browse-cdp` exposes only the per-tab `Cdp` trait, so this file carries the same minimal
//! browser-level CDP client as `browser_context.rs`. Skipped only when no Chrome is configured
//! (`BROWSE_TEST_CHROME` wins, else the default Chrome for Testing path); when
//! `BROWSE_TEST_CHROME` is set, a failed launch fails the test. Never touches the user's
//! browser, profile, or the live relay.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

const PROXY_A_USER: &str = "flank-user-a";
const PROXY_A_PASS: &str = "flank-pass-a";
const PROXY_B_USER: &str = "flank-user-b";
const PROXY_B_PASS: &str = "flank-pass-b";

fn find_chrome() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("BROWSE_TEST_CHROME")
        && !path.is_empty()
    {
        return Some(PathBuf::from(path));
    }
    let default = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    default.exists().then_some(default)
}

/// Scratch space under `/tmp/opencode` when it exists (the approved external tmp), else the
/// system temp dir.
fn scratch_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let base = if Path::new("/tmp/opencode").is_dir() {
        PathBuf::from("/tmp/opencode")
    } else {
        std::env::temp_dir()
    };
    let dir = base.join(format!("rowser-flank-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

struct Chrome {
    child: tokio::process::Child,
    profile: PathBuf,
}

impl Drop for Chrome {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

/// Minimal browser-level CDP client over one WebSocket: id-correlated calls + raw event broadcast.
struct Client {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
    next: AtomicU64,
    events: broadcast::Sender<Value>,
}

impl Client {
    async fn send(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        self.out.send(message.to_string()).map_err(|_| "websocket writer gone".to_string())?;
        match tokio::time::timeout(Duration::from_secs(30), rx).await {
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(error))) => Err(error),
            Ok(Err(_)) => Err("cdp response channel closed".into()),
            Err(_) => Err(format!("timed out waiting for {method}")),
        }
    }

    async fn send_ok(&self, method: &str, params: Value, session: Option<&str>) -> Value {
        self.send(method, params, session).await.unwrap_or_else(|e| panic!("{method} failed: {e}"))
    }

    fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }
}

/// Launches a throwaway headless Chrome. `--ignore-certificate-errors` is test-only here: the
/// HTTPS origin fixture uses a runtime self-signed certificate.
async fn launch() -> Option<(Chrome, Arc<Client>)> {
    let binary = find_chrome()?;
    let env_set = std::env::var_os("BROWSE_TEST_CHROME").is_some();
    let profile = scratch_dir("profile");
    let mut command = tokio::process::Command::new(&binary);
    command
        .args([
            "--headless=new",
            "--no-sandbox",
            "--remote-debugging-port=0",
            "--disable-gpu",
            "--disable-dev-shm-usage",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--ignore-certificate-errors",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            assert!(!env_set, "BROWSE_TEST_CHROME is set but Chrome did not launch: {error}");
            return None;
        }
    };
    let stderr = child.stderr.take()?;
    let mut lines = tokio::io::BufReader::new(stderr).lines();
    let url = tokio::time::timeout(Duration::from_secs(20), async {
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(url) = line.strip_prefix("DevTools listening on ") {
                return Some(url.trim().to_string());
            }
        }
        None
    })
    .await;
    let url = match url {
        Ok(Some(url)) => url,
        _ => {
            assert!(!env_set, "BROWSE_TEST_CHROME is set but Chrome printed no DevTools line within 20 s");
            return None;
        }
    };
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
    let chrome = Chrome { child, profile };
    let (socket, _) = match tokio_tungstenite::connect_async(url).await {
        Ok(pair) => pair,
        Err(error) => {
            assert!(!env_set, "BROWSE_TEST_CHROME is set but the DevTools websocket failed: {error}");
            return None;
        }
    };
    let (mut sink, mut stream) = socket.split();
    let (out, mut outgoing) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(text) = outgoing.recv().await {
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });
    let client = Arc::new(Client {
        out,
        pending: Arc::default(),
        next: AtomicU64::new(1),
        events: broadcast::channel(4096).0,
    });
    let reader = client.clone();
    tokio::spawn(async move {
        while let Some(Ok(message)) = stream.next().await {
            let Message::Text(text) = message else { continue };
            let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
            if let Some(id) = value.get("id").and_then(Value::as_u64) {
                if let Some(tx) = reader.pending.lock().unwrap().remove(&id) {
                    let result = match value.get("error") {
                        Some(error) => Err(error.get("message").and_then(Value::as_str).unwrap_or("error").to_string()),
                        None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    let _ = tx.send(result);
                }
                continue;
            }
            if value.get("method").is_some() {
                let _ = reader.events.send(value);
            }
        }
    });
    Some((chrome, client))
}

async fn create_context(client: &Client, params: Value) -> String {
    let created = client.send_ok("Target.createBrowserContext", params, None).await;
    let id = created
        .get("browserContextId")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("createBrowserContext returned no id: {created}"))
        .to_string();
    assert!(!id.is_empty());
    id
}

async fn attach(client: &Client, target_id: &str) -> String {
    let attached = client
        .send_ok("Target.attachToTarget", json!({ "targetId": target_id, "flatten": true }), None)
        .await;
    attached["sessionId"].as_str().unwrap_or_else(|| panic!("attachToTarget returned no sessionId: {attached}")).to_string()
}

async fn eval_value(client: &Client, session: &str, expression: &str) -> Result<Value, String> {
    let result = client
        .send(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
            Some(session),
        )
        .await?;
    if let Some(details) = result.get("exceptionDetails") {
        let text = details
            .pointer("/exception/description")
            .and_then(Value::as_str)
            .or_else(|| details.get("text").and_then(Value::as_str))
            .unwrap_or("Runtime.evaluate exception");
        return Err(text.to_string());
    }
    Ok(result.pointer("/result/value").cloned().unwrap_or(Value::Null))
}

async fn eval_string(client: &Client, session: &str, expression: &str) -> Result<String, String> {
    match eval_value(client, session, expression).await? {
        Value::String(text) => Ok(text),
        other => Err(format!("non-string result: {other}")),
    }
}

async fn poll_body_contains(client: &Client, session: &str, needle: &str, timeout: Duration) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match eval_string(client, session, "document.body ? document.body.innerText : ''").await {
            Ok(text) if text.contains(needle) => return Ok(text),
            Ok(text) => {
                if Instant::now() >= deadline {
                    return Err(format!("body so far: {text:?}"));
                }
            }
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(error);
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

/// Opens a page target inside `context`, attaches, and enables Page/Runtime.
async fn open_page(client: &Client, context: &str, url: &str) -> (String, String) {
    let created = client
        .send_ok("Target.createTarget", json!({ "url": url, "browserContextId": context }), None)
        .await;
    let target = created["targetId"].as_str().unwrap_or_else(|| panic!("createTarget returned no id: {created}")).to_string();
    let session = attach(client, &target).await;
    client.send_ok("Page.enable", json!({}), Some(&session)).await;
    client.send_ok("Runtime.enable", json!({}), Some(&session)).await;
    (target, session)
}

async fn close_page(client: &Client, target: &str, context: &str) {
    let _ = client.send("Target.closeTarget", json!({ "targetId": target }), None).await;
    let _ = client.send("Target.disposeBrowserContext", json!({ "browserContextId": context }), None).await;
}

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
        if let Some(index) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let end = index + 4;
            let head = String::from_utf8_lossy(&buffer[..end]).to_string();
            return Some((head, buffer[end..].to_vec()));
        }
        if buffer.len() > 64 * 1024 {
            return None;
        }
    }
}

/// Loopback HTTP origin serving a fixed body; records nothing.
async fn serve_origin(body: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = read_head(&mut socket).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    port
}

/// Loopback HTTP origin that reports the peer IP it sees, to measure proxy egress.
async fn serve_peer_echo() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, peer)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = read_head(&mut socket).await;
                let body = format!("<!doctype html><html><body>peer={}</body></html>", peer.ip());
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    port
}

#[derive(Clone, Debug)]
struct ProxyEntry {
    method: String,
    host: String,
    auth: Option<String>,
    auth_ok: bool,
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
        Self { credentials: None, backend: None, egress: None, page_body: "<!doctype html><html><body>proxy-ok</body></html>" }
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

/// Loopback HTTP proxy fixture: optional Basic proxy auth (407 until it arrives), optional
/// upstream relay/tunnel, optional egress bind. Records every request line + its auth verdict.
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
    log.entries.lock().unwrap().push(ProxyEntry {
        method: method.clone(),
        host: target_host(&target),
        auth: auth.clone(),
        auth_ok,
    });
    if !auth_ok {
        let challenge = "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"flank\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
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
        let _ = tokio::io::copy_bidirectional(&mut socket, &mut upstream).await;
    } else if let Some(backend) = options.backend {
        let Some(mut upstream) = connect_upstream(backend, options.egress).await else {
            let _ = socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
            return;
        };
        let forwarded = format!(
            "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            target_host(&target)
        );
        let _ = upstream.write_all(forwarded.as_bytes()).await;
        let _ = upstream.write_all(&rest).await;
        let _ = tokio::io::copy(&mut upstream, &mut socket).await;
    } else {
        let body = options.page_body;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = socket.write_all(response.as_bytes()).await;
    }
}

#[derive(Clone, Default)]
struct Socks5Log {
    targets: Arc<Mutex<Vec<String>>>,
}

impl Socks5Log {
    fn targets(&self) -> Vec<String> {
        self.targets.lock().unwrap().clone()
    }
}

/// Loopback SOCKS5 fixture (version 5, no-auth, CONNECT only) relaying to `backend`.
async fn start_socks5_proxy(backend: SocketAddr) -> (u16, Socks5Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Socks5Log::default();
    let seen = log.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move { handle_socks5(socket, backend, seen).await });
        }
    });
    (port, log)
}

async fn handle_socks5(mut socket: TcpStream, backend: SocketAddr, log: Socks5Log) {
    let mut header = [0u8; 2];
    if socket.read_exact(&mut header).await.is_err() || header[0] != 0x05 {
        return;
    }
    let mut methods = vec![0u8; header[1] as usize];
    if socket.read_exact(&mut methods).await.is_err() {
        return;
    }
    // No-auth only.
    if socket.write_all(&[0x05, 0x00]).await.is_err() {
        return;
    }
    let mut request = [0u8; 4];
    if socket.read_exact(&mut request).await.is_err() || request[0] != 0x05 || request[1] != 0x01 {
        return;
    }
    let target = match request[3] {
        0x01 => {
            let mut addr = [0u8; 4];
            let mut port = [0u8; 2];
            if socket.read_exact(&mut addr).await.is_err() || socket.read_exact(&mut port).await.is_err() {
                return;
            }
            format!("{}.{}.{}.{}:{}", addr[0], addr[1], addr[2], addr[3], u16::from_be_bytes(port))
        }
        0x03 => {
            let mut len = [0u8; 1];
            let mut port = [0u8; 2];
            if socket.read_exact(&mut len).await.is_err() {
                return;
            }
            let mut name = vec![0u8; len[0] as usize];
            if socket.read_exact(&mut name).await.is_err() || socket.read_exact(&mut port).await.is_err() {
                return;
            }
            format!("{}:{}", String::from_utf8_lossy(&name), u16::from_be_bytes(port))
        }
        0x04 => {
            let mut addr = [0u8; 16];
            let mut port = [0u8; 2];
            if socket.read_exact(&mut addr).await.is_err() || socket.read_exact(&mut port).await.is_err() {
                return;
            }
            format!("[{}]:{}", std::net::Ipv6Addr::from(addr), u16::from_be_bytes(port))
        }
        _ => return,
    };
    log.targets.lock().unwrap().push(target);
    let Some(mut upstream) = connect_upstream(backend, None).await else {
        let _ = socket.write_all(&[0x05, 0x01, 0x00, 0x01, 0, 0, 0, 0, 0, 0]).await;
        return;
    };
    // Success; BND.ADDR is unspecified here (Chrome accepts it).
    if socket.write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0]).await.is_err() {
        return;
    }
    let _ = tokio::io::copy_bidirectional(&mut socket, &mut upstream).await;
}

/// Decodes one PEM block into DER bytes.
fn pem_der(pem: &str, label: &str) -> Vec<u8> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let body = pem.split_once(&begin).unwrap_or_else(|| panic!("missing {begin}")).1;
    let body = body.split_once(&end).unwrap_or_else(|| panic!("missing {end}")).0;
    let encoded: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(encoded).expect("pem base64")
}

/// Generates a self-signed certificate + PKCS#8 key with the `openssl` CLI (present on this
/// host) and returns them as DER.
fn generate_tls_material(dir: &Path) -> (Vec<u8>, Vec<u8>) {
    let cert_path = dir.join("cert.pem");
    let key_path = dir.join("key.pem");
    let output = std::process::Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=127.0.0.1",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
        ])
        .arg("-keyout")
        .arg(&key_path)
        .arg("-out")
        .arg(&cert_path)
        .output()
        .expect("openssl CLI is required for the TLS origin fixture");
    assert!(output.status.success(), "openssl req failed: {}", String::from_utf8_lossy(&output.stderr));
    let cert_pem = std::fs::read_to_string(&cert_path).unwrap();
    let key_pem = std::fs::read_to_string(&key_path).unwrap();
    (pem_der(&cert_pem, "CERTIFICATE"), pem_der(&key_pem, "PRIVATE KEY"))
}

/// Blocking TLS origin on a std thread: rustls `StreamOwned` over a std socket serves one fixed
/// HTML page per connection. Returns its port.
fn start_tls_origin(cert_der: Vec<u8>, key_der: Vec<u8>, body: &'static str) -> u16 {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certs = vec![CertificateDer::from(cert_der)];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));
    let config = Arc::new(
        rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .expect("tls server config"),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let config = config.clone();
            std::thread::spawn(move || {
                let Ok(conn) = rustls::ServerConnection::new(config) else { return };
                let mut tls = rustls::StreamOwned::new(conn, stream);
                let mut head = Vec::new();
                let mut chunk = [0u8; 4096];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match tls.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(read) => head.extend_from_slice(&chunk[..read]),
                    }
                }
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(response.as_bytes());
                let _ = tls.flush();
            });
        }
    });
    port
}

#[derive(Default)]
struct AuthLog {
    entries: Mutex<Vec<String>>,
}

impl AuthLog {
    fn push(&self, line: String) {
        self.entries.lock().unwrap().push(line);
    }

    fn entries(&self) -> Vec<String> {
        self.entries.lock().unwrap().clone()
    }
}

/// Answers `Fetch.authRequired` with the given credentials and forwards paused requests.
fn spawn_fetch_auth(
    client: Arc<Client>,
    session: String,
    credentials: (&'static str, &'static str),
    log: Arc<AuthLog>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let (user, pass) = credentials;
        let mut events = client.subscribe();
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            };
            if event.get("sessionId").and_then(Value::as_str) != Some(session.as_str()) {
                continue;
            }
            let method = event.get("method").and_then(Value::as_str).unwrap_or("");
            let request_id = event.pointer("/params/requestId").and_then(Value::as_str).map(str::to_string);
            match method {
                "Fetch.authRequired" => {
                    let challenge = &event["params"]["authChallenge"];
                    log.push(format!(
                        "authRequired source={} scheme={} realm={} origin={}",
                        challenge["source"].as_str().unwrap_or(""),
                        challenge["scheme"].as_str().unwrap_or(""),
                        challenge["realm"].as_str().unwrap_or(""),
                        challenge["origin"].as_str().unwrap_or(""),
                    ));
                    if let Some(request_id) = request_id {
                        let outcome = client
                            .send(
                                "Fetch.continueWithAuth",
                                json!({
                                    "requestId": request_id,
                                    "authChallengeResponse": { "response": "ProvideCredentials", "username": user, "password": pass },
                                }),
                                Some(&session),
                            )
                            .await;
                        log.push(format!("continueWithAuth -> {}", outcome.map(|_| "ok".to_string()).unwrap_or_else(|e| e)));
                    }
                }
                "Fetch.requestPaused" => {
                    if let Some(request_id) = request_id {
                        let _ = client.send("Fetch.continueRequest", json!({ "requestId": request_id }), Some(&session)).await;
                    }
                }
                _ => {}
            }
        }
    })
}

async fn arm_fetch_auth(client: &Client, session: &str) {
    client
        .send_ok(
            "Fetch.enable",
            json!({ "handleAuthRequests": true, "patterns": [{ "urlPattern": "*", "requestStage": "Request" }] }),
            Some(session),
        )
        .await;
}

// 1) HTTP proxy + 407 auth, end to end: the page body comes from the proxy and the proxy saw the
// authenticated retry.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_proxy_auth_407_end_to_end() {
    let Some((_chrome, client)) = launch().await else {
        eprintln!("skipping: no Chrome found (set BROWSE_TEST_CHROME)");
        return;
    };
    let (proxy_port, proxy) = start_http_proxy(ProxyOptions {
        credentials: Some((PROXY_A_USER, PROXY_A_PASS)),
        page_body: "<!doctype html><html><head><title>http-proxy-ok</title></head><body>proxied-ok</body></html>",
        ..ProxyOptions::default()
    })
    .await;
    let context = create_context(&client, json!({ "proxyServer": format!("http://127.0.0.1:{proxy_port}") })).await;
    let (target, session) = open_page(&client, &context, "about:blank").await;
    arm_fetch_auth(&client, &session).await;
    let auth_log = Arc::new(AuthLog::default());
    let handler = spawn_fetch_auth(client.clone(), session.clone(), (PROXY_A_USER, PROXY_A_PASS), auth_log.clone());

    let navigation = client.send("Page.navigate", json!({ "url": "http://origin.test/" }), Some(&session)).await;
    eprintln!("Page.navigate(http://origin.test/) -> {navigation:?}");
    let body = poll_body_contains(&client, &session, "proxied-ok", Duration::from_secs(20)).await;
    let title = eval_string(&client, &session, "document.title").await;
    handler.abort();
    close_page(&client, &target, &context).await;

    let entries = proxy.entries();
    let auth_attempts = auth_log.entries();
    eprintln!("proxy entries={entries:?}");
    eprintln!("fetch auth log={auth_attempts:?}");
    body.unwrap_or_else(|e| panic!("HTTP proxied page never loaded: {e}"));
    assert_eq!(title.as_deref(), Ok("http-proxy-ok"));
    assert!(entries.iter().any(|entry| !entry.auth_ok), "proxy never issued the 407 challenge: {entries:?}");
    assert!(
        entries.iter().any(|entry| entry.auth_ok && entry.auth.as_deref() == Some(basic_auth(PROXY_A_USER, PROXY_A_PASS).as_str())),
        "proxy never saw a request with the expected Proxy-Authorization: {entries:?}"
    );
    assert!(
        auth_attempts.iter().any(|line| line.contains("source=Proxy")),
        "no Fetch.authRequired with source=Proxy: {auth_attempts:?}"
    );
    assert!(auth_attempts.iter().any(|line| line.contains("continueWithAuth -> ok")), "continueWithAuth never succeeded: {auth_attempts:?}");
}

// 2) HTTPS CONNECT + 407 auth, then a real TLS tunnel: Chrome reaches the TLS origin only
// through the authenticated CONNECT.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn https_connect_proxy_auth_407_tls_tunnel() {
    let Some((_chrome, client)) = launch().await else {
        eprintln!("skipping: no Chrome found (set BROWSE_TEST_CHROME)");
        return;
    };
    let dir = scratch_dir("tls");
    let (cert, key) = generate_tls_material(&dir);
    let tls_port = start_tls_origin(
        cert,
        key,
        "<!doctype html><html><head><title>tls-tunnel-ok</title></head><body>tls-origin-ok</body></html>",
    );
    let (proxy_port, proxy) = start_http_proxy(ProxyOptions { credentials: Some((PROXY_A_USER, PROXY_A_PASS)), ..ProxyOptions::default() }).await;
    // `<-loopback>` subtracts Chrome's implicit localhost bypass so 127.0.0.1 really goes
    // through the proxy.
    let context = create_context(
        &client,
        json!({
            "proxyServer": format!("http://127.0.0.1:{proxy_port}"),
            "proxyBypassList": "<-loopback>",
        }),
    )
    .await;
    let (target, session) = open_page(&client, &context, "about:blank").await;
    arm_fetch_auth(&client, &session).await;
    let auth_log = Arc::new(AuthLog::default());
    let handler = spawn_fetch_auth(client.clone(), session.clone(), (PROXY_A_USER, PROXY_A_PASS), auth_log.clone());

    let url = format!("https://127.0.0.1:{tls_port}/");
    let navigation = client.send("Page.navigate", json!({ "url": url }), Some(&session)).await;
    eprintln!("Page.navigate({url}) -> {navigation:?}");
    let body = poll_body_contains(&client, &session, "tls-origin-ok", Duration::from_secs(20)).await;
    let title = eval_string(&client, &session, "document.title").await;
    handler.abort();
    close_page(&client, &target, &context).await;

    let entries = proxy.entries();
    // Chrome may also CONNECT elsewhere in the background; only the TLS origin's host counts.
    let connects: Vec<&ProxyEntry> =
        entries.iter().filter(|entry| entry.method == "CONNECT" && entry.host == "127.0.0.1").collect();
    let auth_attempts = auth_log.entries();
    eprintln!("proxy entries={entries:?}");
    eprintln!("fetch auth log={auth_attempts:?}");
    let _ = std::fs::remove_dir_all(&dir);
    body.unwrap_or_else(|e| panic!("HTTPS page never loaded through the CONNECT tunnel: {e}"));
    assert_eq!(title.as_deref(), Ok("tls-tunnel-ok"));
    assert!(!connects.is_empty(), "proxy never saw a CONNECT: {entries:?}");
    assert!(connects.iter().any(|entry| !entry.auth_ok), "CONNECT was never challenged with 407: {connects:?}");
    assert!(
        connects.iter().any(|entry| entry.auth_ok),
        "CONNECT was never retried with valid Proxy-Authorization: {connects:?}"
    );
    assert!(
        auth_attempts.iter().any(|line| line.contains("source=Proxy")),
        "no Fetch.authRequired with source=Proxy for CONNECT: {auth_attempts:?}"
    );
}

// 3) SOCKS5: Chrome completes the handshake, the fixture records the CONNECT target and relays
// to a local HTTP origin.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn socks5_proxy_relays_http_origin() {
    let Some((_chrome, client)) = launch().await else {
        eprintln!("skipping: no Chrome found (set BROWSE_TEST_CHROME)");
        return;
    };
    let origin_port = serve_origin("<!doctype html><html><head><title>socks-ok</title></head><body>socks-origin-ok</body></html>").await;
    let backend = SocketAddr::from((Ipv4Addr::LOCALHOST, origin_port));
    let (socks_port, socks) = start_socks5_proxy(backend).await;
    let context = create_context(&client, json!({ "proxyServer": format!("socks5://127.0.0.1:{socks_port}") })).await;
    let (target, session) = open_page(&client, &context, "about:blank").await;

    let navigation = client.send("Page.navigate", json!({ "url": "http://origin.test/" }), Some(&session)).await;
    eprintln!("Page.navigate(http://origin.test/) via socks5 -> {navigation:?}");
    let body = poll_body_contains(&client, &session, "socks-origin-ok", Duration::from_secs(20)).await;
    let title = eval_string(&client, &session, "document.title").await;
    close_page(&client, &target, &context).await;

    let targets = socks.targets();
    eprintln!("socks5 CONNECT targets={targets:?}");
    body.unwrap_or_else(|e| panic!("SOCKS5 page never loaded: {e}"));
    assert_eq!(title.as_deref(), Ok("socks-ok"));
    assert!(!targets.is_empty(), "SOCKS5 proxy saw no CONNECT");
    assert!(
        targets.iter().any(|target| target.starts_with("origin.test:") || target.starts_with("127.0.0.1:")),
        "SOCKS5 CONNECT target unexpected: {targets:?}"
    );
}

// 4) proxyBypassList: the bypassed host stays direct, others still use the proxy, and
// `<-loopback>` flips loopback back onto the proxy.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proxy_bypass_list_keeps_host_direct() {
    let Some((_chrome, client)) = launch().await else {
        eprintln!("skipping: no Chrome found (set BROWSE_TEST_CHROME)");
        return;
    };
    let origin_port = serve_origin("<!doctype html><html><head><title>direct-ok</title></head><body>direct-origin-ok</body></html>").await;
    let (bypass_proxy_port, bypass_proxy) = start_http_proxy(ProxyOptions {
        page_body: "<!doctype html><html><head><title>bypass-proxied-ok</title></head><body>bypass-proxied</body></html>",
        ..ProxyOptions::default()
    })
    .await;
    let (loopback_proxy_port, loopback_proxy) = start_http_proxy(ProxyOptions {
        page_body: "<!doctype html><html><head><title>loopback-proxied-ok</title></head><body>loopback-proxied</body></html>",
        ..ProxyOptions::default()
    })
    .await;

    let bypass_context = create_context(
        &client,
        json!({
            "proxyServer": format!("http://127.0.0.1:{bypass_proxy_port}"),
            "proxyBypassList": "127.0.0.1",
        }),
    )
    .await;
    let (bypass_target, bypass_session) = open_page(&client, &bypass_context, "about:blank").await;

    // Bypassed host: served directly by the origin, proxy sees nothing for it.
    let local_url = format!("http://127.0.0.1:{origin_port}/");
    client.send_ok("Page.navigate", json!({ "url": local_url }), Some(&bypass_session)).await;
    poll_body_contains(&client, &bypass_session, "direct-origin-ok", Duration::from_secs(20))
        .await
        .unwrap_or_else(|e| panic!("bypassed host did not load directly: {e}"));
    assert_eq!(bypass_proxy.count_host("127.0.0.1"), 0, "bypassed host reached the proxy: {:?}", bypass_proxy.entries());

    // Non-bypassed host: still proxied.
    client.send_ok("Page.navigate", json!({ "url": "http://origin.test/" }), Some(&bypass_session)).await;
    poll_body_contains(&client, &bypass_session, "bypass-proxied", Duration::from_secs(20))
        .await
        .unwrap_or_else(|e| panic!("non-bypassed host did not load through the proxy: {e}"));
    assert!(bypass_proxy.count_host("origin.test") >= 1, "non-bypassed host never reached the proxy: {:?}", bypass_proxy.entries());
    close_page(&client, &bypass_target, &bypass_context).await;

    // Contrast: `<-loopback>` removes the implicit bypass, so loopback goes through the proxy.
    let loopback_context = create_context(
        &client,
        json!({
            "proxyServer": format!("http://127.0.0.1:{loopback_proxy_port}"),
            "proxyBypassList": "<-loopback>",
        }),
    )
    .await;
    let (loopback_target, loopback_session) = open_page(&client, &loopback_context, "about:blank").await;
    client.send_ok("Page.navigate", json!({ "url": local_url }), Some(&loopback_session)).await;
    poll_body_contains(&client, &loopback_session, "loopback-proxied", Duration::from_secs(20))
        .await
        .unwrap_or_else(|e| panic!("<-loopback> host did not load through the proxy: {e}"));
    assert!(loopback_proxy.count_host("127.0.0.1") >= 1, "<-loopback> did not proxy loopback: {:?}", loopback_proxy.entries());
    close_page(&client, &loopback_target, &loopback_context).await;
}

// 5) Egress + auth isolation: two contexts, two proxies with different source IPs and
// credentials; the echo origin sees distinct peer IPs and each proxy only its own auth.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn distinct_egress_ips_and_no_auth_mixing_across_contexts() {
    let Some((_chrome, client)) = launch().await else {
        eprintln!("skipping: no Chrome found (set BROWSE_TEST_CHROME)");
        return;
    };
    let echo_port = serve_peer_echo().await;
    let echo = SocketAddr::from((Ipv4Addr::LOCALHOST, echo_port));
    let (proxy_a_port, proxy_a) = start_http_proxy(ProxyOptions {
        credentials: Some((PROXY_A_USER, PROXY_A_PASS)),
        backend: Some(echo),
        egress: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        ..ProxyOptions::default()
    })
    .await;
    let (proxy_b_port, proxy_b) = start_http_proxy(ProxyOptions {
        credentials: Some((PROXY_B_USER, PROXY_B_PASS)),
        backend: Some(echo),
        egress: Some(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))),
        ..ProxyOptions::default()
    })
    .await;

    let context_a = create_context(&client, json!({ "proxyServer": format!("http://127.0.0.1:{proxy_a_port}") })).await;
    let context_b = create_context(&client, json!({ "proxyServer": format!("http://127.0.0.1:{proxy_b_port}") })).await;
    let (target_a, session_a) = open_page(&client, &context_a, "about:blank").await;
    let (target_b, session_b) = open_page(&client, &context_b, "about:blank").await;
    arm_fetch_auth(&client, &session_a).await;
    arm_fetch_auth(&client, &session_b).await;
    let auth_log_a = Arc::new(AuthLog::default());
    let auth_log_b = Arc::new(AuthLog::default());
    let handler_a = spawn_fetch_auth(client.clone(), session_a.clone(), (PROXY_A_USER, PROXY_A_PASS), auth_log_a.clone());
    let handler_b = spawn_fetch_auth(client.clone(), session_b.clone(), (PROXY_B_USER, PROXY_B_PASS), auth_log_b.clone());

    let (nav_a, nav_b) = tokio::join!(
        client.send("Page.navigate", json!({ "url": "http://origin.test/" }), Some(&session_a)),
        client.send("Page.navigate", json!({ "url": "http://origin.test/" }), Some(&session_b)),
    );
    eprintln!("Page.navigate ctx A -> {nav_a:?}; ctx B -> {nav_b:?}");
    let body_a = poll_body_contains(&client, &session_a, "peer=", Duration::from_secs(20)).await;
    let body_b = poll_body_contains(&client, &session_b, "peer=", Duration::from_secs(20)).await;
    handler_a.abort();
    handler_b.abort();
    close_page(&client, &target_a, &context_a).await;
    close_page(&client, &target_b, &context_b).await;

    let body_a = body_a.unwrap_or_else(|e| panic!("context A page never loaded: {e}"));
    let body_b = body_b.unwrap_or_else(|e| panic!("context B page never loaded: {e}"));
    let entries_a = proxy_a.entries();
    let entries_b = proxy_b.entries();
    eprintln!("ctx A body={body_a:?} proxyA={entries_a:?}");
    eprintln!("ctx B body={body_b:?} proxyB={entries_b:?}");

    // The echo origin sees the source IP each proxy bound for its upstream connection.
    assert!(body_a.contains("peer=127.0.0.1"), "context A egress was not 127.0.0.1: {body_a:?}");
    assert!(body_b.contains("peer=127.0.0.2"), "context B egress was not 127.0.0.2: {body_b:?}");

    // Auth never crosses contexts: each proxy only ever saw its own credentials.
    let auth_a = basic_auth(PROXY_A_USER, PROXY_A_PASS);
    let auth_b = basic_auth(PROXY_B_USER, PROXY_B_PASS);
    assert!(entries_a.iter().any(|entry| entry.auth.as_deref() == Some(auth_a.as_str())), "proxy A never saw its auth: {entries_a:?}");
    assert!(entries_b.iter().any(|entry| entry.auth.as_deref() == Some(auth_b.as_str())), "proxy B never saw its auth: {entries_b:?}");
    assert!(
        entries_a.iter().all(|entry| entry.auth.as_deref() != Some(auth_b.as_str())),
        "proxy A saw context B credentials: {entries_a:?}"
    );
    assert!(
        entries_b.iter().all(|entry| entry.auth.as_deref() != Some(auth_a.as_str())),
        "proxy B saw context A credentials: {entries_b:?}"
    );
}
