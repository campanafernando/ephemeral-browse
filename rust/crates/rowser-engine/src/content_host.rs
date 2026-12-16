//! The content-host seam: [`ContentEngine`](crate::ContentEngine)'s backend over a host process.
//!
//! Rowser's own content engine is a separate host program (a CEF/Chromium embedder in the long
//! run, the `cxx` scaffold in `engine/` today). This module is the Rust side of that boundary: it
//! spawns the host and speaks a closed, line-delimited JSON protocol with it over stdin/stdout
//! ([`HostRequest`]/[`HostFrame`]). No host type crosses: phases 1-5 keep seeing the typed
//! [`crate::engine`] boundary only, and this crate links no `cxx`.
//!
//! The host is a deployment artifact. When it is not configured ([`HostConfig`] absent), cannot
//! start, or answers something else than the protocol, the content engine fails closed with a
//! typed [`EngineError`]; it never falls back to the CDP engine and never pretends a Raptor
//! exists. Whether the host is a real browser is the host's own claim: this boundary only knows
//! the operations below, and today it does not carry capture/streaming (`TabSession::capture`
//! answers `None`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard as StdMutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::TabId;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use tokio::time::timeout;

use crate::ax::{AxOptions, AxSnapshot};
use crate::content::ContentBackend;
use crate::engine::{
    Action, ActionOutcome, EngineAvailability, EngineError, EngineKind, EngineResult, Navigation, ReadOutcome, ReadQuery, Tab, TabSession, TabSummary,
};

/// Version of the host protocol in this build. A host that answers another version is refused
/// during the handshake instead of being driven half-blind.
pub const HOST_PROTOCOL_VERSION: u32 = 1;

/// How long the handshake, shutdown and each request may take by default.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How long shutdown waits for a host to exit before killing it.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// The most bytes one answer line may carry.
///
/// An answer is one line of JSON; the largest legitimate one is an AX snapshot, which the
/// boundary already caps at [`crate::ax::MAX_AX_BYTES`] (2 MB) before serialization, so 8 MiB
/// leaves envelope headroom. The cap is what keeps a broken host from making this side buffer
/// an unbounded line: over it the read fails typed and the host is closed.
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

/// The static reason a content selection has no host to run.
pub const CONTENT_HOST_NOT_CONFIGURED: &str = "no content host is configured: set EngineConfig::content_host (or use ContentEngine::launch_with_host)";

/// One host program to spawn and the limits of talking to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// Executable of the host (the bridge/embedder; never a phase-1-5 crate).
    pub program: PathBuf,
    /// Arguments passed to it.
    pub args: Vec<String>,
    /// Per-request limit; a host that exceeds it is killed and the engine fails closed.
    pub request_timeout: Duration,
}

impl HostConfig {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self { program: program.into(), args: Vec::new(), request_timeout: DEFAULT_REQUEST_TIMEOUT }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = String>) -> Self {
        self.args = args.into_iter().collect();
        self
    }

    pub fn with_request_timeout(mut self, request_timeout: Duration) -> Self {
        self.request_timeout = request_timeout;
        self
    }
}

/// One request: a correlation id and the operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostRequest {
    pub id: u64,
    pub op: HostOp,
}

/// The closed set of operations the host must answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostOp {
    /// Handshake: the host answers its protocol version and a name.
    Hello {
        protocol: u32,
    },
    OpenTab {
        url: Option<String>,
    },
    AttachTab {
        tab: TabId,
    },
    Tabs,
    CloseTab {
        tab: TabId,
    },
    Navigate {
        tab: TabId,
        url: String,
    },
    Act {
        tab: TabId,
        action: Action,
    },
    Read {
        tab: TabId,
        query: ReadQuery,
    },
    AxSnapshot {
        tab: TabId,
        options: AxOptions,
    },
    /// The engine is going away: answer once and exit.
    Shutdown,
}

/// One answer, correlated to its request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostFrame {
    pub id: u64,
    pub result: HostResult,
}

/// The closed set of answers. A typed error carries no page string and no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum HostResult {
    Hello { protocol: u32, name: String },
    Opened { tab: TabSummary },
    Attached { tab: TabSummary },
    Tabs { tabs: Vec<TabSummary> },
    Closed,
    Navigated { navigation: Navigation },
    Acted { outcome: ActionOutcome },
    Read { outcome: ReadOutcome },
    Ax { snapshot: AxSnapshot },
    Shutdown,
    Error { error: HostError },
}

/// What a host may refuse with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostError {
    /// The host cannot do work now (not configured, gone, out of resources).
    Unavailable {
        reason: String,
    },
    UnknownTab {
        tab: TabId,
    },
    /// The request did not parse or was out of order.
    Malformed {
        reason: String,
    },
    /// This host does not implement that operation.
    Unsupported {
        what: String,
    },
}

fn host_error(error: HostError) -> EngineError {
    match error {
        HostError::Unavailable { reason } => EngineError::Unavailable { kind: EngineKind::Content, reason },
        HostError::UnknownTab { tab } => EngineError::UnknownTab(tab),
        HostError::Malformed { .. } => EngineError::Malformed,
        HostError::Unsupported { what } => EngineError::Degraded { kind: EngineKind::Content, reason: format!("the content host does not support {what}") },
    }
}

fn lock<T>(mutex: &StdMutex<T>) -> StdMutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The live pipe to one host process. Held under one async lock, so requests are serialized.
struct HostChannel {
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    child: Child,
    next_id: u64,
    request_timeout: Duration,
}

/// Why one answer line could not be read.
enum FrameLineError {
    /// The pipe itself failed.
    Io(std::io::Error),
    /// The host wrote more than [`MAX_FRAME_BYTES`] before ending the line.
    TooLong,
}

/// Reads one line of at most `max` bytes.
///
/// Unlike [`AsyncBufReadExt::read_line`] the buffer never grows past `max`: the cap is checked
/// against the buffered chunk before it is appended, so a host streaming a huge line costs one
/// [`BufReader`] buffer, never the line itself. Over the cap the read stops at once (the rest of
/// the line stays unread; the caller closes the pipe). EOF returns `None`; a trailing partial
/// line is returned as-is so the caller parses and refuses it as malformed.
async fn read_frame_line(reader: &mut BufReader<ChildStdout>, max: usize) -> Result<Option<Vec<u8>>, FrameLineError> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await.map_err(FrameLineError::Io)?;
        if available.is_empty() {
            return Ok(if line.is_empty() { None } else { Some(line) });
        }
        let ended = available.iter().position(|&byte| byte == b'\n');
        let take = ended.map_or(available.len(), |index| index + 1);
        if line.len() + take > max {
            return Err(FrameLineError::TooLong);
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if ended.is_some() {
            return Ok(Some(line));
        }
    }
}

/// State shared by the backend and every tab handle it hands out.
struct HostInner {
    name: String,
    channel: Mutex<HostChannel>,
    closed: AtomicBool,
    reason: StdMutex<String>,
    tab_flags: StdMutex<BTreeMap<TabId, Arc<AtomicBool>>>,
}

impl HostInner {
    fn close_with(&self, reason: String) {
        *lock(&self.reason) = reason;
        self.closed.store(true, Ordering::SeqCst);
    }

    fn availability(&self) -> EngineAvailability {
        if self.closed.load(Ordering::SeqCst) {
            let reason = lock(&self.reason).clone();
            EngineAvailability::Unavailable { reason: if reason.is_empty() { "the content host is not running".to_string() } else { reason } }
        } else {
            EngineAvailability::Ready
        }
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Marks the host closed after a protocol breach, kills it and returns the typed error.
    ///
    /// The caller holds the channel lock, so the child is reachable without re-locking.
    fn breach_locked(&self, channel: &mut HostChannel, reason: String) -> EngineError {
        self.close_with(reason);
        let _ = channel.child.start_kill();
        EngineError::Malformed
    }

    /// [`HostInner::breach_locked`] for callers that see a wrong answer shape after the request
    /// lock was released: no responder is left waiting because every later request sees the
    /// closed state first.
    async fn breach(&self, reason: String) -> EngineError {
        let mut channel = self.channel.lock().await;
        self.breach_locked(&mut channel, reason)
    }

    async fn request(&self, op: HostOp) -> EngineResult<HostResult> {
        if self.closed() {
            return Err(EngineError::Closed);
        }
        let mut channel = self.channel.lock().await;
        let id = channel.next_id;
        channel.next_id += 1;
        let line = serde_json::to_string(&HostRequest { id, op }).map_err(|_| EngineError::InvalidInput)?;
        let sent = async {
            channel.stdin.write_all(line.as_bytes()).await?;
            channel.stdin.write_all(b"\n").await?;
            channel.stdin.flush().await
        }
        .await;
        if let Err(error) = sent {
            self.close_with(format!("the content host pipe failed: {error}"));
            let _ = channel.child.start_kill();
            return Err(EngineError::Closed);
        }
        let line = match timeout(channel.request_timeout, read_frame_line(&mut channel.stdout, MAX_FRAME_BYTES)).await {
            Err(_) => {
                let reason = format!("the content host did not answer within {:?}", channel.request_timeout);
                self.close_with(reason.clone());
                let _ = channel.child.start_kill();
                return Err(EngineError::Unavailable { kind: EngineKind::Content, reason });
            }
            Ok(Err(FrameLineError::TooLong)) => {
                return Err(self.breach_locked(&mut channel, format!("the content host wrote an answer line over {MAX_FRAME_BYTES} bytes")));
            }
            Ok(Err(FrameLineError::Io(error))) => {
                self.close_with(format!("the content host pipe failed: {error}"));
                let _ = channel.child.start_kill();
                return Err(EngineError::Closed);
            }
            Ok(Ok(None)) => {
                self.close_with("the content host exited".to_string());
                return Err(EngineError::Closed);
            }
            Ok(Ok(Some(line))) => line,
        };
        let frame: HostFrame = match serde_json::from_slice(&line) {
            Ok(frame) => frame,
            Err(_) => return Err(self.breach_locked(&mut channel, "the content host wrote an unparseable frame".to_string())),
        };
        if frame.id != id {
            return Err(self.breach_locked(&mut channel, format!("the content host answered request {id} with frame id {}", frame.id)));
        }
        match frame.result {
            HostResult::Error { error } => Err(host_error(error)),
            result => Ok(result),
        }
    }

    async fn shutdown(&self) -> EngineResult<()> {
        let mut channel = self.channel.lock().await;
        if !self.closed.swap(true, Ordering::SeqCst) {
            *lock(&self.reason) = "the content host was shut down".to_string();
            let id = channel.next_id;
            channel.next_id += 1;
            if let Ok(line) = serde_json::to_string(&HostRequest { id, op: HostOp::Shutdown }) {
                let _ = channel.stdin.write_all(line.as_bytes()).await;
                let _ = channel.stdin.write_all(b"\n").await;
                let _ = channel.stdin.flush().await;
            }
        }
        if channel.child.try_wait().ok().flatten().is_none() {
            match timeout(SHUTDOWN_GRACE, channel.child.wait()).await {
                Ok(Ok(_)) => {}
                _ => {
                    let _ = channel.child.start_kill();
                    let _ = channel.child.wait().await;
                }
            }
        }
        Ok(())
    }
}

/// A [`ContentBackend`] over one host process.
///
/// Tabs are handles into the host: every operation is one request over the pipe, and the host's
/// own context is the Raptor boundary. Two backends are two processes and share nothing.
pub struct HostBackend {
    inner: Arc<HostInner>,
}

impl HostBackend {
    /// Spawns the host and performs the protocol handshake.
    ///
    /// Fails closed: a program that does not start, a host without pipes, a wrong protocol
    /// version or a malformed handshake answer all come back as a typed error and the child is
    /// killed, never left running.
    pub async fn spawn(config: &HostConfig) -> EngineResult<Self> {
        let mut command = Command::new(&config.program);
        command.args(&config.args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).kill_on_drop(true);
        let mut child = command
            .spawn()
            .map_err(|error| EngineError::Unavailable { kind: EngineKind::Content, reason: format!("could not start the content host: {error}") })?;
        let stdin =
            child.stdin.take().ok_or_else(|| EngineError::Unavailable { kind: EngineKind::Content, reason: "the content host has no stdin".to_string() })?;
        let stdout =
            child.stdout.take().ok_or_else(|| EngineError::Unavailable { kind: EngineKind::Content, reason: "the content host has no stdout".to_string() })?;
        let mut inner = HostInner {
            name: String::new(),
            channel: Mutex::new(HostChannel { stdin, stdout: BufReader::new(stdout), child, next_id: 1, request_timeout: config.request_timeout }),
            closed: AtomicBool::new(false),
            reason: StdMutex::new(String::new()),
            tab_flags: StdMutex::new(BTreeMap::new()),
        };
        match inner.request(HostOp::Hello { protocol: HOST_PROTOCOL_VERSION }).await? {
            HostResult::Hello { protocol, name } if protocol == HOST_PROTOCOL_VERSION => {
                inner.name = name;
                Ok(Self { inner: Arc::new(inner) })
            }
            HostResult::Hello { protocol, .. } => {
                let reason = format!("the content host speaks protocol {protocol}, this build needs {HOST_PROTOCOL_VERSION}");
                inner.close_with(reason.clone());
                let _ = inner.shutdown().await;
                Err(EngineError::Unavailable { kind: EngineKind::Content, reason })
            }
            _ => {
                inner.close_with("the content host did not answer the handshake".to_string());
                let _ = inner.shutdown().await;
                Err(EngineError::Malformed)
            }
        }
    }

    /// The name the host gave during the handshake.
    pub fn name(&self) -> &str {
        &self.inner.name
    }

    /// Whether this backend can still do work (false after shutdown or a failed request).
    pub fn is_running(&self) -> bool {
        !self.inner.closed()
    }

    fn tab(&self, tab: TabId) -> Tab {
        let flag = {
            let mut flags = lock(&self.inner.tab_flags);
            flags.entry(tab).or_insert_with(|| Arc::new(AtomicBool::new(false))).clone()
        };
        Tab::new(Arc::new(HostTab { tab, inner: self.inner.clone(), closed: flag }))
    }
}

#[async_trait]
impl ContentBackend for HostBackend {
    fn availability(&self) -> EngineAvailability {
        self.inner.availability()
    }

    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab> {
        match self.inner.request(HostOp::OpenTab { url: url.map(str::to_string) }).await? {
            HostResult::Opened { tab } => Ok(self.tab(tab.tab)),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn attach_tab(&self, tab: TabId) -> EngineResult<Tab> {
        match self.inner.request(HostOp::AttachTab { tab }).await? {
            HostResult::Attached { tab } => Ok(self.tab(tab.tab)),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>> {
        match self.inner.request(HostOp::Tabs).await? {
            HostResult::Tabs { tabs } => Ok(tabs),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn close_tab(&self, tab: TabId) -> EngineResult<()> {
        match self.inner.request(HostOp::CloseTab { tab }).await? {
            HostResult::Closed => {
                if let Some(flag) = lock(&self.inner.tab_flags).remove(&tab) {
                    flag.store(true, Ordering::SeqCst);
                }
                Ok(())
            }
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn shutdown(&self) -> EngineResult<()> {
        self.inner.shutdown().await
    }
}

/// One tab in a [`HostBackend`], answering [`TabSession`] over the host pipe.
struct HostTab {
    tab: TabId,
    inner: Arc<HostInner>,
    closed: Arc<AtomicBool>,
}

impl HostTab {
    fn check_open(&self) -> EngineResult<()> {
        if self.inner.closed() || self.closed.load(Ordering::SeqCst) { Err(EngineError::Closed) } else { Ok(()) }
    }
}

#[async_trait]
impl TabSession for HostTab {
    fn id(&self) -> TabId {
        self.tab
    }

    async fn navigate(&self, url: &str) -> EngineResult<Navigation> {
        self.check_open()?;
        match self.inner.request(HostOp::Navigate { tab: self.tab, url: url.to_string() }).await? {
            HostResult::Navigated { navigation } => Ok(navigation),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn act(&self, action: Action) -> EngineResult<ActionOutcome> {
        self.check_open()?;
        match self.inner.request(HostOp::Act { tab: self.tab, action }).await? {
            HostResult::Acted { outcome } => Ok(outcome),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn read(&self, query: ReadQuery) -> EngineResult<ReadOutcome> {
        self.check_open()?;
        match self.inner.request(HostOp::Read { tab: self.tab, query }).await? {
            HostResult::Read { outcome } => Ok(outcome),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    async fn ax_snapshot(&self, options: &AxOptions) -> EngineResult<AxSnapshot> {
        self.check_open()?;
        match self.inner.request(HostOp::AxSnapshot { tab: self.tab, options: options.clone() }).await? {
            HostResult::Ax { snapshot } => Ok(snapshot),
            _ => Err(self.inner.breach("the content host answered with the wrong frame".to_string()).await),
        }
    }

    fn capture(&self) -> Option<Arc<dyn crate::engine::CaptureSeam>> {
        None
    }
}
