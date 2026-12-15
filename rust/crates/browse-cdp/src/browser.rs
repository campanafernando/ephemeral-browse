//! Browser-level headless Chromium driver for Rowser Raptors (phase 1 integration).
//!
//! A Raptor is one isolated headless Chromium process driven over the browser-level DevTools WebSocket; its
//! targets are attached as flat CDP sessions and wrapped in `CdpTabDriver`, so every existing tab tool works
//! on a Raptor tab.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{
    BrowserDriver, BrowserEvent, CloseReason, DriverError, DriverInfo, DriverResult, TabDriver, TabOptions, TargetId,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::{Cdp, CdpError, CdpEvent, CdpTabDriver};

/// How long Chromium has to print its DevTools URL.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the browser-level WebSocket handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one CDP command may wait for its answer.
const SEND_TIMEOUT: Duration = Duration::from_secs(30);
/// The viewport a Raptor starts with when the Flank names none.
const DEFAULT_VIEWPORT: (u32, u32) = (1280, 720);
/// The test/container Chromium, checked before the common install locations.
const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
/// Executable names searched on `PATH`, in order.
const COMMON_CHROME: [&str; 4] = ["google-chrome", "chromium", "chromium-browser", "chrome"];
/// Where Chromium leaves its DevTools endpoint on stderr.
const DEVTOOLS_PREFIX: &str = "DevTools listening on ";

/// Per-Raptor network/identity isolation (Flank). All fields are optional; defaults are the host profile.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlankConfig {
    /// `http://host:port`, `https://host:port` or `socks5://host:port` for the browser's `--proxy-server`.
    pub proxy: Option<String>,
    /// Chrome `--proxy-bypass-list` (semicolon separated).
    pub proxy_bypass: Option<String>,
    /// IANA timezone id (`America/Sao_Paulo`) applied with `Emulation.setTimezoneOverride`.
    pub timezone: Option<String>,
    /// Locale (`pt-BR`) applied with `Emulation.setLocaleOverride` and `--lang`.
    pub locale: Option<String>,
    /// Viewport `(width, height)` applied with `Emulation.setDeviceMetricsOverride`.
    pub viewport: Option<(u32, u32)>,
    /// User-Agent applied with `Emulation.setUserAgentOverride`.
    pub user_agent: Option<String>,
    /// Geolocation this Raptor reports; granted inside the Raptor's own process, never the user's browser.
    pub geolocation: Option<FlankGeolocation>,
    /// Optional explicit Chromium/Chrome executable; otherwise `OPENCODE_BROWSER_CHROME`, then common paths.
    pub executable: Option<PathBuf>,
}

/// The coordinates one Raptor reports through `navigator.geolocation` (Flank).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlankGeolocation {
    /// Latitude in degrees, `-90..=90`.
    pub latitude: f64,
    /// Longitude in degrees, `-180..=180`.
    pub longitude: f64,
    /// Accuracy in meters, `>= 0`.
    pub accuracy: f64,
}

/// The stable code every Raptor launch failure carries: no real isolated browser (its own headless process and
/// profile) could be created. The Raptor tools never fall back to the user's profile or extension.
pub const ISOLATED_CONTEXT_NOT_AVAILABLE: &str = "isolated_context_not_available";

/// A Raptor launch failed before it could produce an isolated browser. Display always starts with
/// [`ISOLATED_CONTEXT_NOT_AVAILABLE`]; proxy values and URL userinfo are redacted from the detail.
#[derive(Debug)]
pub struct IsolatedContextUnavailable {
    detail: String,
}

impl IsolatedContextUnavailable {
    /// A typed launch failure with a human-readable, already redacted detail.
    pub fn new(detail: impl Into<String>) -> Self {
        Self { detail: detail.into() }
    }

    /// The stable machine-readable code (`isolated_context_not_available`).
    pub fn code(&self) -> &'static str {
        ISOLATED_CONTEXT_NOT_AVAILABLE
    }

    /// What failed, with proxy credentials redacted.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for IsolatedContextUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ISOLATED_CONTEXT_NOT_AVAILABLE}: {}", self.detail)
    }
}

impl std::error::Error for IsolatedContextUnavailable {}

/// Launch a fresh isolated headless Chromium process for one Raptor and return its browser driver.
///
/// Isolation is mandatory: every Raptor gets its own `--headless=new` process with a unique temporary
/// `--user-data-dir` (0700) on a loopback-only DevTools socket. There is deliberately no path that opens a tab in
/// the user's browser/profile or loads its extension; when any step fails the process/profile are torn down and
/// the error is a typed [`IsolatedContextUnavailable`].
pub async fn launch_raptor(flank: FlankConfig) -> Result<Arc<dyn BrowserDriver>, IsolatedContextUnavailable> {
    let driver: Arc<dyn BrowserDriver> = launch_raptor_typed(flank).await?;
    Ok(driver)
}

/// Like [`launch_raptor`], but returns the concrete driver so callers
/// (tests, supervisors) can inspect the child process, its profile
/// directory, and the browser-level target list. Additive: existing
/// `launch_raptor` callers are unaffected.
pub async fn launch_raptor_typed(flank: FlankConfig) -> Result<Arc<RaptorDriver>, IsolatedContextUnavailable> {
    let executable = resolve_executable(&flank).map_err(|error| unavailable(&flank, error))?;
    let profile = unique_profile_dir().map_err(|error| unavailable(&flank, format!("creating the Raptor profile: {error}")))?;
    let (width, height) = flank.viewport.unwrap_or(DEFAULT_VIEWPORT);
    let mut command = Command::new(&executable);
    command
        .arg("--headless=new")
        .arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-gpu")
        .arg("--disable-dev-shm-usage")
        .arg(format!("--window-size={width},{height}"));
    if let Some(locale) = &flank.locale {
        command.arg(format!("--lang={locale}"));
    }
    if let Some(proxy) = &flank.proxy {
        command.arg(format!("--proxy-server={proxy}"));
    }
    if let Some(bypass) = &flank.proxy_bypass {
        command.arg(format!("--proxy-bypass-list={bypass}"));
    }
    if no_sandbox() {
        command.arg("--no-sandbox");
    }
    command
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            remove_profile_blocking(&profile);
            return Err(unavailable(&flank, format!("spawning {}: {error}", executable.display())));
        }
    };
    let mut guard = RaptorGuard { child: Some(child), profile: Some(profile) };
    let stderr = guard
        .child
        .as_mut()
        .and_then(|child| child.stderr.take())
        .ok_or_else(|| unavailable(&flank, "Chromium stderr was not piped"))?;
    let endpoint = read_devtools_url(stderr).await.map_err(|error| unavailable(&flank, error))?;
    if !is_loopback_devtools(&endpoint) {
        return Err(unavailable(
            &flank,
            format!("the DevTools endpoint {endpoint} is not loopback; refusing an unauthenticated remote socket"),
        ));
    }
    let ws = WsConnection::connect(&endpoint).await.map_err(|error| unavailable(&flank, error))?;
    let (child, profile) = guard.take();
    RaptorDriver::start(ws, child, profile, flank.clone()).await.map_err(|error| unavailable(&flank, error))
}

/// Builds the typed launch failure, redacting the configured proxy and any URL userinfo from `detail`.
fn unavailable(flank: &FlankConfig, detail: impl fmt::Display) -> IsolatedContextUnavailable {
    IsolatedContextUnavailable::new(redact(&detail.to_string(), flank.proxy.as_deref()))
}

/// Removes the configured proxy value and any `scheme://user:password@host` userinfo from an error detail.
fn redact(detail: &str, proxy: Option<&str>) -> String {
    let exact = match proxy.filter(|proxy| !proxy.is_empty()) {
        Some(proxy) => detail.replace(proxy, "<proxy>"),
        None => detail.to_string(),
    };
    exact
        .split_whitespace()
        .map(|token| match token.find("://") {
            Some(scheme) => {
                let start = scheme + 3;
                let authority_end = token[start..].find('/').map(|offset| start + offset).unwrap_or(token.len());
                match token[start..authority_end].rfind('@') {
                    Some(at) if at > 0 => {
                        let cut = start + at;
                        format!("{}<redacted>@{}", &token[..start], &token[cut + 1..])
                    }
                    _ => token.to_string(),
                }
            }
            None => token.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Chromium's DevTools socket has no authentication, so the driver only accepts a loopback endpoint.
fn is_loopback_devtools(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("ws://") else { return false };
    let authority = rest.split('/').next().unwrap_or_default();
    let host = match authority.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some((host, _)) => host,
        None => authority.split(':').next().unwrap_or_default(),
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// Kills the process and removes its profile unless the launch handed both to the driver.
struct RaptorGuard {
    child: Option<Child>,
    profile: Option<PathBuf>,
}

impl RaptorGuard {
    fn take(&mut self) -> (Child, PathBuf) {
        (self.child.take().expect("child is still guarded"), self.profile.take().expect("profile is still guarded"))
    }
}

impl Drop for RaptorGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
        if let Some(profile) = self.profile.take() {
            remove_profile_blocking(&profile);
        }
    }
}

/// `flank.executable`, then `OPENCODE_BROWSER_CHROME`, then the container Chromium, then `PATH`.
fn resolve_executable(flank: &FlankConfig) -> anyhow::Result<PathBuf> {
    if let Some(path) = &flank.executable {
        return require_file(path, "FlankConfig::executable");
    }
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
        return require_file(Path::new(&path), "OPENCODE_BROWSER_CHROME");
    }
    let container = Path::new(CONTAINER_CHROME);
    if container.is_file() {
        return Ok(container.to_path_buf());
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        for name in COMMON_CHROME {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    anyhow::bail!(
        "no Chromium/Chrome executable found: set FlankConfig::executable or OPENCODE_BROWSER_CHROME, or install google-chrome/chromium"
    )
}

fn require_file(path: &Path, source: &str) -> anyhow::Result<PathBuf> {
    if path.is_file() {
        Ok(path.to_path_buf())
    } else {
        anyhow::bail!("{source} points at {}, which is not a file", path.display())
    }
}

/// Chromium refuses to run as root with its sandbox; containers ask for that explicitly too.
fn no_sandbox() -> bool {
    if std::env::var("OPENCODE_BROWSER_CHROME_NO_SANDBOX").is_ok_and(|value| !value.is_empty() && value != "0") {
        return true;
    }
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

fn unique_profile_dir() -> std::io::Result<PathBuf> {
    static NEXT: AtomicI64 = AtomicI64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    for _ in 0..8 {
        let dir = std::env::temp_dir().join(format!(
            "rowse-raptor-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                restrict_profile(&dir)?;
                return Ok(dir);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no unique Raptor profile directory could be created"))
}

/// A Raptor profile holds cookies and storage: keep it private to this process.
#[cfg(unix)]
fn restrict_profile(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restrict_profile(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Reads Chromium's stderr until it prints the DevTools endpoint, then keeps draining it so the pipe never fills.
async fn read_devtools_url(stderr: ChildStderr) -> anyhow::Result<String> {
    let mut lines = BufReader::new(stderr).lines();
    let mut tail: Vec<String> = Vec::new();
    let found = tokio::time::timeout(LAUNCH_TIMEOUT, async {
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(url) = line.strip_prefix(DEVTOOLS_PREFIX) {
                return Some(url.trim().to_string());
            }
            if tail.len() == 20 {
                tail.remove(0);
            }
            tail.push(line);
        }
        None
    })
    .await;
    match found {
        Ok(Some(url)) => {
            tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
            Ok(url)
        }
        Ok(None) => Err(anyhow::anyhow!("Chromium exited before printing its DevTools URL{}", stderr_tail(&tail))),
        Err(_) => Err(anyhow::anyhow!(
            "Chromium printed no DevTools URL within {} s{}",
            LAUNCH_TIMEOUT.as_secs(),
            stderr_tail(&tail)
        )),
    }
}

fn stderr_tail(tail: &[String]) -> String {
    if tail.is_empty() {
        String::new()
    } else {
        format!("; stderr: {}", tail.join(" | "))
    }
}

type Pending = std::collections::HashMap<i64, oneshot::Sender<Result<Value, CdpError>>>;

/// One DevTools WebSocket: requests matched to answers by id, everything else broadcast as events.
struct WsConnection {
    out: mpsc::UnboundedSender<Message>,
    pending: Mutex<Pending>,
    next: AtomicI64,
    events: Mutex<Option<broadcast::Sender<CdpEvent>>>,
    closed: AtomicBool,
    reader: Mutex<Option<tokio::task::AbortHandle>>,
}

impl WsConnection {
    async fn connect(url: &str) -> anyhow::Result<Arc<WsConnection>> {
        let config = WebSocketConfig::default().max_message_size(Some(512 << 20)).max_frame_size(Some(512 << 20));
        let (socket, _) = tokio::time::timeout(
            CONNECT_TIMEOUT,
            tokio_tungstenite::connect_async_with_config(url, Some(config), true),
        )
        .await
        .map_err(|_| anyhow::anyhow!("connecting to {url} timed out"))?
        .map_err(|error| anyhow::anyhow!("connecting to {url}: {error}"))?;
        let (mut write, mut read) = socket.split();
        let (out, mut rx) = mpsc::unbounded_channel::<Message>();
        let (events, _) = broadcast::channel(8192);
        let connection = Arc::new(WsConnection {
            out,
            pending: Mutex::new(Pending::new()),
            next: AtomicI64::new(1),
            events: Mutex::new(Some(events)),
            closed: AtomicBool::new(false),
            reader: Mutex::new(None),
        });
        tokio::spawn(async move {
            while let Some(message) = rx.recv().await {
                let close = matches!(message, Message::Close(_));
                if write.send(message).await.is_err() || close {
                    break;
                }
            }
            let _ = write.close().await;
        });
        let reader = connection.clone();
        let task = tokio::spawn(async move {
            while let Some(Ok(message)) = read.next().await {
                let text = match message {
                    Message::Text(text) => text.to_string(),
                    Message::Binary(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                    Message::Close(_) => break,
                    _ => continue,
                };
                let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
                reader.dispatch(value);
            }
            reader.finish();
        });
        *connection.reader.lock().unwrap() = Some(task.abort_handle());
        Ok(connection)
    }

    fn dispatch(&self, value: Value) {
        if let Some(id) = value.get("id").and_then(Value::as_i64) {
            let Some(tx) = self.pending.lock().unwrap().remove(&id) else { return };
            let result = match value.get("error") {
                Some(error) => Err(CdpError::Protocol(
                    error.get("message").and_then(Value::as_str).unwrap_or("protocol error").to_string(),
                )),
                None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = tx.send(result);
        } else if let Some(method) = value.get("method").and_then(Value::as_str) {
            let event = CdpEvent {
                method: method.to_string(),
                params: value.get("params").cloned().unwrap_or(Value::Null),
                session_id: value.get("sessionId").and_then(Value::as_str).map(str::to_string),
            };
            if let Some(sender) = self.events.lock().unwrap().as_ref() {
                let _ = sender.send(event);
            }
        }
    }

    /// The socket closed: every request in flight fails, and event subscribers see the stream end.
    fn finish(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let pending: Vec<_> = self.pending.lock().unwrap().drain().collect();
        for (_, tx) in pending {
            let _ = tx.send(Err(CdpError::Disconnected));
        }
        self.events.lock().unwrap().take();
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn subscribe(&self) -> broadcast::Receiver<CdpEvent> {
        match self.events.lock().unwrap().as_ref() {
            Some(sender) => sender.subscribe(),
            None => broadcast::channel(1).1,
        }
    }

    async fn send(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, CdpError> {
        if self.is_closed() {
            return Err(CdpError::Disconnected);
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        if self.out.send(Message::Text(message.to_string().into())).is_err() {
            self.pending.lock().unwrap().remove(&id);
            return Err(CdpError::Disconnected);
        }
        // A request racing the socket's close may have missed the drain.
        if self.is_closed()
            && let Some(tx) = self.pending.lock().unwrap().remove(&id)
        {
            let _ = tx.send(Err(CdpError::Disconnected));
        }
        match tokio::time::timeout(SEND_TIMEOUT, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(CdpError::Disconnected),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(CdpError::Timeout(SEND_TIMEOUT.as_millis() as u64))
            }
        }
    }

    fn close(&self) {
        let _ = self.out.send(Message::Close(None));
        if let Some(reader) = self.reader.lock().unwrap().take() {
            reader.abort();
        }
        self.finish();
    }
}

/// A launched Raptor: the browser-level connection plus the Chromium process behind it.
pub struct RaptorDriver {
    info: DriverInfo,
    ws: Arc<WsConnection>,
    events: broadcast::Sender<BrowserEvent>,
    flank: FlankConfig,
    default_user_agent: String,
    process: Mutex<Option<Child>>,
    profile: Mutex<Option<PathBuf>>,
    pump: tokio::task::AbortHandle,
}

impl RaptorDriver {
    async fn start(ws: Arc<WsConnection>, child: Child, profile: PathBuf, flank: FlankConfig) -> anyhow::Result<Arc<RaptorDriver>> {
        let mut guard = RaptorGuard { child: Some(child), profile: Some(profile) };
        let version = ws.send("Browser.getVersion", json!({}), None).await?;
        let product = version.get("product").and_then(Value::as_str).unwrap_or_default();
        let default_user_agent = version.get("userAgent").and_then(Value::as_str).unwrap_or_default().to_string();
        let browser = match product.split_once('/') {
            Some((_, version)) if !version.is_empty() => format!("Chromium {version}"),
            _ => "Chromium".to_string(),
        };
        ws.send("Target.setDiscoverTargets", json!({ "discover": true }), None).await?;
        let (events, _) = broadcast::channel(256);
        let sender = events.clone();
        let mut raw = ws.subscribe();
        let pump = tokio::spawn(async move {
            loop {
                match raw.recv().await {
                    Ok(event) => {
                        if let Some(mapped) = browser_event(&event) {
                            let _ = sender.send(mapped);
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            let _ = sender.send(BrowserEvent::Disconnected);
        });
        let (child, profile) = guard.take();
        let info = DriverInfo {
            id: "rowser-raptor".into(),
            name: "Rowser Raptor".into(),
            protocol: "cdp".into(),
            transport: "ws".into(),
            browser,
        };
        Ok(Arc::new(Self {
            info,
            ws,
            events,
            flank,
            default_user_agent,
            process: Mutex::new(Some(child)),
            profile: Mutex::new(Some(profile)),
            pump: pump.abort_handle(),
        }))
    }

    /// PID of the Chromium browser process, while it is still owned
    /// (supervisors/tests use it to watch for crashes and zombies).
    #[must_use]
    pub fn process_id(&self) -> Option<u32> {
        self.process.lock().unwrap().as_ref().and_then(Child::id)
    }

    /// The still-owned `--user-data-dir` profile path, if tmp cleanup
    /// has not taken it yet.
    #[must_use]
    pub fn profile_dir(&self) -> Option<PathBuf> {
        self.profile.lock().unwrap().clone()
    }

    /// Browser-level `Target.getTargets`: every live target id the
    /// browser knows (pages, background pages, service workers…).
    pub async fn get_targets(&self) -> Result<Vec<String>, CdpError> {
        let result = self.ws.send("Target.getTargets", json!({}), None).await?;
        let targets = result
            .get("targetInfos")
            .and_then(Value::as_array)
            .map(|infos| {
                infos
                    .iter()
                    .filter_map(|info| info.get("targetId").and_then(Value::as_str).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        Ok(targets)
    }

    /// Ends the session and the browser: idempotent, and safe to call after the process already went away.
    async fn stop(&self) {
        self.ws.close();
        let child = self.process.lock().unwrap().take();
        if let Some(mut child) = child {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
        }
        let profile = self.profile.lock().unwrap().take();
        if let Some(profile) = profile {
            remove_profile(&profile).await;
        }
    }
}

/// Removes a Raptor profile, retrying while Chromium's helpers finish flushing into it.
async fn remove_profile(profile: &Path) {
    for attempt in 0..40 {
        match std::fs::remove_dir_all(profile) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) if attempt < 39 => tokio::time::sleep(Duration::from_millis(50)).await,
            Err(_) => return,
        }
    }
}

fn remove_profile_blocking(profile: &Path) {
    for attempt in 0..20 {
        match std::fs::remove_dir_all(profile) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) if attempt < 19 => std::thread::sleep(Duration::from_millis(25)),
            Err(_) => return,
        }
    }
}

impl Drop for RaptorDriver {
    fn drop(&mut self) {
        self.pump.abort();
        self.ws.close();
        if let Ok(mut process) = self.process.lock()
            && let Some(mut child) = process.take()
        {
            let _ = child.start_kill();
        }
        if let Ok(mut profile) = self.profile.lock()
            && let Some(profile) = profile.take()
        {
            remove_profile_blocking(&profile);
        }
    }
}

fn browser_event(event: &CdpEvent) -> Option<BrowserEvent> {
    if event.session_id.is_some() {
        return None;
    }
    let params = &event.params;
    match event.method.as_str() {
        "Target.targetCreated" if params["targetInfo"]["type"] == "page" => Some(BrowserEvent::TabOpened {
            target: TargetId::from(params["targetInfo"]["targetId"].as_str()?),
            opener: params["targetInfo"].get("openerId").and_then(Value::as_str).map(TargetId::from),
            url: params["targetInfo"].get("url").and_then(Value::as_str).unwrap_or_default().to_string(),
        }),
        "Target.targetDestroyed" => Some(BrowserEvent::TabClosed { target: TargetId::from(params["targetId"].as_str()?) }),
        _ => None,
    }
}

/// Applies the Flank to one attached tab session, before any tool touches it.
async fn apply_flank(ws: &WsConnection, session: &str, flank: &FlankConfig, default_user_agent: &str) -> Result<(), CdpError> {
    if let Some(timezone) = &flank.timezone {
        ws.send("Emulation.setTimezoneOverride", json!({ "timezoneId": timezone }), Some(session)).await?;
    }
    if let Some(locale) = &flank.locale {
        ws.send("Emulation.setLocaleOverride", json!({ "locale": locale }), Some(session)).await?;
    }
    // `navigator.language` follows the overridden Accept-Language, not `Emulation.setLocaleOverride` alone.
    if flank.locale.is_some() || flank.user_agent.is_some() {
        let mut params = json!({ "userAgent": flank.user_agent.as_deref().unwrap_or(default_user_agent) });
        if let Some(locale) = &flank.locale {
            params["acceptLanguage"] = json!(locale);
        }
        ws.send("Emulation.setUserAgentOverride", params, Some(session)).await?;
    }
    if let Some((width, height)) = flank.viewport {
        ws.send(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false }),
            Some(session),
        )
        .await?;
    }
    if let Some(geolocation) = &flank.geolocation {
        // `setGeolocationOverride` only supplies coordinates; the site still needs the permission, and a Raptor
        // process is dedicated to one identity, so the grant is scoped to that whole process (never the user's
        // browser or another Raptor's process). Headless Chrome would otherwise deny the prompt.
        ws.send("Browser.grantPermissions", json!({ "permissions": ["geolocation"] }), None).await?;
        ws.send(
            "Emulation.setGeolocationOverride",
            json!({
                "latitude": geolocation.latitude,
                "longitude": geolocation.longitude,
                "accuracy": geolocation.accuracy,
            }),
            Some(session),
        )
        .await?;
    }
    Ok(())
}

fn map_cdp(error: CdpError) -> DriverError {
    match error {
        CdpError::TargetClosed => DriverError::Closed(CloseReason::Closed),
        CdpError::Disconnected => DriverError::Closed(CloseReason::BrowserDisconnected),
        CdpError::Timeout(ms) => DriverError::Timeout(Duration::from_millis(ms)),
        CdpError::Protocol(message) => DriverError::Protocol(message),
    }
}

#[async_trait]
impl BrowserDriver for RaptorDriver {
    fn info(&self) -> &DriverInfo {
        &self.info
    }

    fn events(&self) -> broadcast::Receiver<BrowserEvent> {
        self.events.subscribe()
    }

    async fn open(&self, url: Option<&str>, _opts: &TabOptions) -> DriverResult<TargetId> {
        let created = self
            .ws
            .send("Target.createTarget", json!({ "url": url.unwrap_or("about:blank") }), None)
            .await
            .map_err(map_cdp)?;
        created
            .get("targetId")
            .and_then(Value::as_str)
            .map(TargetId::from)
            .ok_or_else(|| DriverError::Protocol("Target.createTarget returned no targetId".into()))
    }

    async fn close(&self, target: &TargetId) -> DriverResult<()> {
        let closed = self.ws.send("Target.closeTarget", json!({ "targetId": target.as_str() }), None).await;
        match closed {
            Ok(_) => Ok(()),
            Err(CdpError::Protocol(message)) if message.contains("No target with given id") => Ok(()),
            Err(error) => Err(map_cdp(error)),
        }
    }

    async fn attach(&self, target: &TargetId) -> DriverResult<Arc<dyn TabDriver>> {
        let attached = self
            .ws
            .send("Target.attachToTarget", json!({ "targetId": target.as_str(), "flatten": true }), None)
            .await
            .map_err(map_cdp)?;
        let session = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| DriverError::Protocol("Target.attachToTarget returned no sessionId".into()))?;
        if let Err(error) = apply_flank(&self.ws, &session, &self.flank, &self.default_user_agent).await {
            let _ = self.ws.send("Target.detachFromTarget", json!({ "sessionId": session }), None).await;
            return Err(map_cdp(error));
        }
        Ok(CdpTabDriver::new(Arc::new(TargetCdp::new(self.ws.clone(), target.clone(), session))))
    }

    async fn shutdown(&self) {
        self.stop().await;
    }

    async fn quit(&self) -> DriverResult<()> {
        let closed = tokio::time::timeout(Duration::from_secs(3), self.ws.send("Browser.close", json!({}), None)).await;
        self.stop().await;
        match closed {
            Ok(Ok(_)) | Ok(Err(CdpError::Disconnected)) | Err(_) => Ok(()),
            Ok(Err(error)) => Err(map_cdp(error)),
        }
    }
}

/// One Raptor tab's CDP pipe: a flat target session on the browser-level socket.
struct TargetCdp {
    ws: Arc<WsConnection>,
    base: String,
    detached: Arc<AtomicBool>,
    events: Arc<Mutex<Option<broadcast::Sender<CdpEvent>>>>,
    pump: tokio::task::AbortHandle,
}

impl TargetCdp {
    fn new(ws: Arc<WsConnection>, target: TargetId, base: String) -> Self {
        let children = Arc::new(Mutex::new(HashSet::new()));
        let detached = Arc::new(AtomicBool::new(false));
        let (events, _) = broadcast::channel(4096);
        let hub = Arc::new(Mutex::new(Some(events)));
        let mut raw = ws.subscribe();
        let pump_children = children.clone();
        let pump_detached = detached.clone();
        let pump_hub = hub.clone();
        let pump_base = base.clone();
        let pump_target = target.clone();
        let pump = tokio::spawn(async move {
            loop {
                match raw.recv().await {
                    Ok(event) => forward_event(&pump_hub, &pump_children, &pump_detached, &pump_base, &pump_target, event),
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            pump_hub.lock().unwrap().take();
        });
        Self { ws, base, detached, events: hub, pump: pump.abort_handle() }
    }

    fn subscribe(&self) -> broadcast::Receiver<CdpEvent> {
        match self.events.lock().unwrap().as_ref() {
            Some(sender) => sender.subscribe(),
            None => broadcast::channel(1).1,
        }
    }
}

impl Drop for TargetCdp {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

/// Maps browser-level session ids onto the tab's view: the base session is the tab, its children are OOPIFs and
/// workers, and everything else on the shared socket belongs to another Raptor tab.
fn forward_event(
    hub: &Mutex<Option<broadcast::Sender<CdpEvent>>>,
    children: &Mutex<HashSet<String>>,
    detached: &AtomicBool,
    base: &str,
    target: &TargetId,
    event: CdpEvent,
) {
    let session = event.session_id.clone();
    let mapped = match session.as_deref() {
        Some(session) if session == base => {
            match event.method.as_str() {
                "Target.attachedToTarget" => {
                    if let Some(child) = event.params.get("sessionId").and_then(Value::as_str) {
                        children.lock().unwrap().insert(child.to_string());
                    }
                }
                "Target.detachedFromTarget" => {
                    if let Some(child) = event.params.get("sessionId").and_then(Value::as_str) {
                        children.lock().unwrap().remove(child);
                    }
                }
                _ => {}
            }
            Some(CdpEvent { method: event.method, params: event.params, session_id: None })
        }
        Some(session) if children.lock().unwrap().contains(session) => Some(event),
        Some(_) => None,
        None => {
            // Browser-level: only this tab's own detachment matters here.
            let gone = (event.method == "Target.detachedFromTarget"
                && event.params.get("sessionId").and_then(Value::as_str) == Some(base))
                || (event.method == "Target.targetDestroyed"
                    && event.params.get("targetId").and_then(Value::as_str) == Some(target.as_str()));
            if gone {
                detached.store(true, Ordering::SeqCst);
                Some(CdpEvent { method: "Inspector.detached".into(), params: json!({ "reason": "target closed" }), session_id: None })
            } else {
                None
            }
        }
    };
    if let Some(mapped) = mapped
        && let Some(sender) = hub.lock().unwrap().as_ref()
    {
        let _ = sender.send(mapped);
    }
}

#[async_trait]
impl Cdp for TargetCdp {
    async fn send(&self, method: &str, params: Value, session_id: Option<&str>) -> Result<Value, CdpError> {
        if self.detached.load(Ordering::SeqCst) {
            return Err(CdpError::TargetClosed);
        }
        let session = session_id.unwrap_or(&self.base);
        self.ws.send(method, params, Some(session)).await
    }

    fn events(&self) -> broadcast::Receiver<CdpEvent> {
        self.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_context_error_is_typed_and_hides_proxy_credentials() {
        let error = IsolatedContextUnavailable::new("spawning /usr/bin/chrome: No such file or directory");
        assert_eq!(error.code(), "isolated_context_not_available");
        assert!(error.to_string().starts_with("isolated_context_not_available: "), "{error}");

        let flank = FlankConfig { proxy: Some("http://user:sup3rsecret@proxy.example:8080".into()), ..Default::default() };
        let detail = redact("Chromium refused http://user:sup3rsecret@proxy.example:8080 for this Raptor", flank.proxy.as_deref());
        assert!(!detail.contains("sup3rsecret") && !detail.contains("user:"), "proxy credentials leaked: {detail}");
        assert!(detail.contains("<proxy>"), "{detail}");

        let scrubbed = redact("connecting to ws://operator:hunter2@example.test:9 failed", None);
        assert!(!scrubbed.contains("hunter2") && scrubbed.contains("<redacted>@"), "{scrubbed}");
        assert_eq!(redact("plain detail", None), "plain detail");
        assert_eq!(redact("opened https://example.test/u@x", None), "opened https://example.test/u@x");
    }

    #[test]
    fn devtools_endpoint_must_stay_on_loopback() {
        assert!(is_loopback_devtools("ws://127.0.0.1:9222/devtools/browser/abc"));
        assert!(is_loopback_devtools("ws://localhost:9222/devtools/browser/abc"));
        assert!(is_loopback_devtools("ws://[::1]:9222/devtools/browser/abc"));
        assert!(!is_loopback_devtools("ws://192.0.2.1:9222/devtools/browser/abc"));
        assert!(!is_loopback_devtools("ws://0.0.0.0:9222/devtools/browser/abc"));
        assert!(!is_loopback_devtools("wss://127.0.0.1:9222/devtools/browser/abc"));
        assert!(!is_loopback_devtools("http://127.0.0.1:9222/devtools/browser/abc"));
        assert!(!is_loopback_devtools(""));
    }
}

