//! Per-Raptor Flare pause.
//!
//! One Tokio actor owns each Raptor's state. Commands arrive on a bounded mpsc queue; a `request_flare` pauses
//! only that actor while it waits on a oneshot decision, a timeout, or shutdown. Siblings are separate actors and
//! keep running. The ephemeral tunnel is an RAII value: it is closed when the pause resolves, times out, the
//! resolver is dropped, the handle is dropped, or the actor shuts down.
//!
//! This module deliberately has no browser, network or OpenBao dependency. The stream/WebRTC transport is a later
//! phase; here the contract is the state machine, the outcome and the cleanup.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::token::{FlareBind, FlareError, FlareIssuer, IssuedFlare};

/// How long a Raptor waits for a human before the pause times out.
pub const DEFAULT_PAUSE_TIMEOUT: Duration = Duration::from_secs(600);

/// Bounded command queue per Raptor.
pub const DEFAULT_QUEUE: usize = 8;

/// Per-Raptor state. `Failed` means the actor panicked; `Closed` means it stopped normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RaptorState {
    Ready = 0,
    Busy = 1,
    PausedForHuman = 2,
    Failed = 3,
    Closed = 4,
}

impl RaptorState {
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Ready,
            1 => Self::Busy,
            2 => Self::PausedForHuman,
            3 => Self::Failed,
            _ => Self::Closed,
        }
    }
}

/// What happened to a Flare pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlareOutcome {
    Resumed,
    Timeout,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HumanDecision {
    Resume,
    Cancel,
}

/// RAII view of the ephemeral tunnel. `is_closed` turns true when the pause ends for any reason.
#[derive(Clone)]
pub struct TunnelHandle {
    closed: Arc<AtomicBool>,
    origin: Arc<str>,
}

impl TunnelHandle {
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }
}

impl fmt::Debug for TunnelHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TunnelHandle")
            .field("origin", &self.origin)
            .field("closed", &self.is_closed())
            .finish()
    }
}

struct Tunnel {
    closed: Arc<AtomicBool>,
    origin: Arc<str>,
}

impl Tunnel {
    fn new(origin: &str) -> Self {
        Self {
            closed: Arc::new(AtomicBool::new(false)),
            origin: Arc::from(origin),
        }
    }

    fn handle(&self) -> TunnelHandle {
        TunnelHandle {
            closed: Arc::clone(&self.closed),
            origin: Arc::clone(&self.origin),
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

/// Human side of a pause: `resume` or `cancel` exactly once. Dropping it without a decision cancels.
pub struct FlareResolver {
    tx: Option<oneshot::Sender<HumanDecision>>,
}

impl FlareResolver {
    pub fn resume(mut self) -> Result<(), FlareError> {
        self.decide(HumanDecision::Resume)
    }

    pub fn cancel(mut self) -> Result<(), FlareError> {
        self.decide(HumanDecision::Cancel)
    }

    fn decide(&mut self, decision: HumanDecision) -> Result<(), FlareError> {
        let tx = self.tx.take().ok_or(FlareError::SessionGone)?;
        tx.send(decision).map_err(|_| FlareError::SessionGone)
    }
}

impl fmt::Debug for FlareResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlareResolver")
            .field("pending", &self.tx.is_some())
            .finish()
    }
}

/// Agent side of a pause: resolves to exactly one [`FlareOutcome`]. If the actor dies first this is `Cancelled`.
pub struct FlareAwait {
    rx: oneshot::Receiver<FlareOutcome>,
}

impl FlareAwait {
    pub async fn outcome(self) -> FlareOutcome {
        self.rx.await.unwrap_or(FlareOutcome::Cancelled)
    }
}

/// What a supervisor hands to the human: the token, the tunnel handle and the resolver.
pub struct FlareRequest {
    pub token: IssuedFlare,
    pub tunnel: TunnelHandle,
    pub resolver: FlareResolver,
}

impl FlareRequest {
    pub fn token(&self) -> &str {
        self.token.token()
    }

    pub fn bind(&self) -> &FlareBind {
        self.token.bind()
    }
}

impl fmt::Debug for FlareRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlareRequest")
            .field("token", &"[redacted]")
            .field("bind", self.token.bind())
            .field("tunnel", &self.tunnel)
            .field("resolver", &self.resolver)
            .finish()
    }
}

/// Typed audit trail. Labels carry no token, code or secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlareEventKind {
    WorkStarted(String),
    WorkFinished(String),
    Paused,
    Resumed,
    TimedOut,
    Cancelled,
    Closed,
}

#[derive(Debug, Clone)]
pub struct FlareEvent {
    pub raptor_id: String,
    pub kind: FlareEventKind,
    pub at: Instant,
}

/// Shared event log for a Hunt/supervisor. Cloneable.
#[derive(Clone, Default)]
pub struct EventLog {
    events: Arc<Mutex<Vec<FlareEvent>>>,
}

impl EventLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, raptor_id: &str, kind: FlareEventKind) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(FlareEvent {
                raptor_id: raptor_id.to_owned(),
                kind,
                at: Instant::now(),
            });
    }

    pub fn snapshot(&self) -> Vec<FlareEvent> {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn clear(&self) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

impl fmt::Debug for EventLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventLog")
            .field("events", &self.snapshot().len())
            .finish()
    }
}

/// Actor configuration. `raptor_id` and `tab_id` are bound into every token this Raptor asks for.
pub struct RaptorConfig {
    raptor_id: String,
    tab_id: String,
    pause_timeout: Duration,
    queue: usize,
    issuer: Arc<FlareIssuer>,
    log: EventLog,
}

impl RaptorConfig {
    pub fn new(
        raptor_id: impl Into<String>,
        tab_id: impl Into<String>,
        issuer: Arc<FlareIssuer>,
    ) -> Self {
        Self {
            raptor_id: raptor_id.into(),
            tab_id: tab_id.into(),
            pause_timeout: DEFAULT_PAUSE_TIMEOUT,
            queue: DEFAULT_QUEUE,
            issuer,
            log: EventLog::new(),
        }
    }

    pub fn with_pause_timeout(mut self, pause_timeout: Duration) -> Self {
        self.pause_timeout = pause_timeout.max(Duration::from_millis(1));
        self
    }

    pub fn with_queue(mut self, queue: usize) -> Self {
        self.queue = queue.max(1);
        self
    }

    pub fn with_log(mut self, log: EventLog) -> Self {
        self.log = log;
        self
    }
}

type FlareReply = oneshot::Sender<Result<(FlareRequest, FlareAwait), FlareError>>;

enum Command {
    Work {
        label: String,
        millis: u64,
        done: oneshot::Sender<()>,
    },
    RequestFlare {
        origin: String,
        reply: FlareReply,
    },
}

/// Observability handle: state and exit without owning the command channel.
#[derive(Clone)]
pub struct RaptorMonitor {
    id: String,
    state: Arc<AtomicU8>,
    exited: watch::Receiver<bool>,
}

impl RaptorMonitor {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn state(&self) -> RaptorState {
        RaptorState::from_u8(self.state.load(Ordering::SeqCst))
    }

    pub fn is_exited(&self) -> bool {
        *self.exited.borrow()
    }

    /// Wait until the actor task has fully stopped.
    pub async fn exited(&mut self) {
        if *self.exited.borrow() {
            return;
        }
        let _ = self.exited.changed().await;
    }
}

impl fmt::Debug for RaptorMonitor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RaptorMonitor")
            .field("id", &self.id)
            .field("state", &self.state())
            .finish()
    }
}

/// One Raptor. Dropping the handle (or calling [`RaptorHandle::shutdown`]) closes the actor and any live tunnel.
pub struct RaptorHandle {
    id: String,
    tx: mpsc::Sender<Command>,
    state: Arc<AtomicU8>,
    shutdown: watch::Sender<bool>,
    exited: watch::Receiver<bool>,
}

impl RaptorHandle {
    /// Spawn the actor. Must be called inside a Tokio runtime.
    pub fn spawn(config: RaptorConfig) -> Self {
        let (tx, rx) = mpsc::channel(config.queue);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let (exit_tx, exit_rx) = watch::channel(false);
        let state = Arc::new(AtomicU8::new(RaptorState::Ready as u8));
        let id = config.raptor_id.clone();
        let actor_state = Arc::clone(&state);
        tokio::spawn(async move {
            run(config, rx, shutdown_rx, exit_tx, actor_state).await;
        });
        Self {
            id,
            tx,
            state,
            shutdown: shutdown_tx,
            exited: exit_rx,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn monitor(&self) -> RaptorMonitor {
        RaptorMonitor {
            id: self.id.clone(),
            state: Arc::clone(&self.state),
            exited: self.exited.clone(),
        }
    }

    /// Run one unit of work: `Busy` for `millis`, then `Ready`. The queue is per Raptor.
    pub async fn work(&self, label: impl Into<String>, millis: u64) -> Result<(), FlareError> {
        let (done, finished) = oneshot::channel();
        self.tx
            .send(Command::Work {
                label: label.into(),
                millis,
                done,
            })
            .await
            .map_err(|_| FlareError::Closed)?;
        finished.await.map_err(|_| FlareError::Closed)
    }

    /// Ask for a human. Returns as soon as the actor is paused; the caller then awaits [`FlareAwait::outcome`].
    pub async fn request_flare(
        &self,
        origin: impl Into<String>,
    ) -> Result<(FlareRequest, FlareAwait), FlareError> {
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(Command::RequestFlare {
                origin: origin.into(),
                reply,
            })
            .await
            .map_err(|_| FlareError::Closed)?;
        answer.await.map_err(|_| FlareError::Closed)?
    }

    /// Stop the actor and wait for it to exit. A live pause resolves as `Cancelled` and its tunnel closes.
    pub async fn shutdown(self) -> Result<(), FlareError> {
        let mut monitor = self.monitor();
        let _ = self.shutdown.send(true);
        monitor.exited().await;
        Ok(())
    }
}

impl Drop for RaptorHandle {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
    }
}

impl fmt::Debug for RaptorHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RaptorHandle")
            .field("id", &self.id)
            .field("state", &self.monitor().state())
            .finish()
    }
}

/// Marks the actor `Failed`/`Closed` and notifies monitors on every exit path, including panic unwinding.
struct ActorGuard {
    state: Arc<AtomicU8>,
    log: EventLog,
    id: String,
    exit: watch::Sender<bool>,
}

impl Drop for ActorGuard {
    fn drop(&mut self) {
        // A panicking actor is `Failed`; a normal exit is `Closed`.
        let final_state = if std::thread::panicking() {
            RaptorState::Failed
        } else {
            RaptorState::Closed
        };
        self.state.store(final_state as u8, Ordering::SeqCst);
        self.log.push(&self.id, FlareEventKind::Closed);
        let _ = self.exit.send(true);
    }
}

async fn run(
    config: RaptorConfig,
    mut rx: mpsc::Receiver<Command>,
    mut shutdown: watch::Receiver<bool>,
    exit: watch::Sender<bool>,
    state: Arc<AtomicU8>,
) {
    let _guard = ActorGuard {
        state: Arc::clone(&state),
        log: config.log.clone(),
        id: config.raptor_id.clone(),
        exit,
    };

    loop {
        tokio::select! {
            biased;
            _ = shutdown.changed() => break,
            command = rx.recv() => match command {
                None => break,
                Some(Command::Work { label, millis, done }) => {
                    set_state(&state, RaptorState::Busy);
                    config.log.push(&config.raptor_id, FlareEventKind::WorkStarted(label.clone()));
                    tokio::time::sleep(Duration::from_millis(millis)).await;
                    config.log.push(&config.raptor_id, FlareEventKind::WorkFinished(label));
                    set_state(&state, RaptorState::Ready);
                    let _ = done.send(());
                }
                Some(Command::RequestFlare { origin, reply }) => {
                    if !pause_for_human(&config, &state, &mut shutdown, origin, reply).await {
                        break;
                    }
                }
            },
        }
    }
}

/// Returns false when the actor must close (shutdown during the pause).
async fn pause_for_human(
    config: &RaptorConfig,
    state: &AtomicU8,
    shutdown: &mut watch::Receiver<bool>,
    origin: String,
    reply: FlareReply,
) -> bool {
    let issued = match config
        .issuer
        .issue_now(&config.raptor_id, &config.tab_id, &origin)
    {
        Ok(issued) => issued,
        Err(error) => {
            let _ = reply.send(Err(error));
            return true;
        }
    };
    let tunnel = Tunnel::new(&origin);
    let (decision_tx, decision_rx) = oneshot::channel();
    let (outcome_tx, outcome_rx) = oneshot::channel();
    let request = FlareRequest {
        token: issued,
        tunnel: tunnel.handle(),
        resolver: FlareResolver {
            tx: Some(decision_tx),
        },
    };
    set_state(state, RaptorState::PausedForHuman);
    config.log.push(&config.raptor_id, FlareEventKind::Paused);
    if reply
        .send(Ok((request, FlareAwait { rx: outcome_rx })))
        .is_err()
    {
        // The caller vanished before it could hold the resolver: no human will ever answer.
        config
            .log
            .push(&config.raptor_id, FlareEventKind::Cancelled);
        set_state(state, RaptorState::Ready);
        return true;
    }

    let (outcome, closing) = tokio::select! {
        biased;
        _ = shutdown.changed() => (FlareOutcome::Cancelled, true),
        decision = decision_rx => (
            match decision {
                Ok(HumanDecision::Resume) => FlareOutcome::Resumed,
                Ok(HumanDecision::Cancel) | Err(_) => FlareOutcome::Cancelled,
            },
            false,
        ),
        _ = tokio::time::sleep(config.pause_timeout) => (FlareOutcome::Timeout, false),
    };
    drop(tunnel);

    if closing {
        set_state(state, RaptorState::Closed);
        config
            .log
            .push(&config.raptor_id, FlareEventKind::Cancelled);
        let _ = outcome_tx.send(FlareOutcome::Cancelled);
        return false;
    }

    set_state(state, RaptorState::Ready);
    let kind = match outcome {
        FlareOutcome::Resumed => FlareEventKind::Resumed,
        FlareOutcome::Timeout => FlareEventKind::TimedOut,
        FlareOutcome::Cancelled => FlareEventKind::Cancelled,
    };
    config.log.push(&config.raptor_id, kind);
    let _ = outcome_tx.send(outcome);
    true
}

fn set_state(state: &AtomicU8, next: RaptorState) {
    state.store(next as u8, Ordering::SeqCst);
}
