//! The per-Raptor actor: one Tokio task owns all mutable state.
//!
//! No `Arc<Mutex<...>>` exists in this crate, let alone across an `.await`:
//! the state machine lives in the actor struct, owned by the actor task;
//! get cloned [`Snapshot`]s through a `watch` channel the actor publishes to.
//! Work runs one task at a time in a `JoinSet` the actor supervises, so the
//! control channel stays responsive (status/pause/resume/attach) while busy.
//!
//! Semantics:
//! - Submit channel is bounded and polled only while `Ready`: while busy the
//!   queue fills and [`RaptorError::QueueFull`] is returned immediately.
//! - `pause` while `Ready` pauses at once; while `Busy` it is flagged and
//!   takes effect when the running task ends (`Busy -> PausedForHuman`).
//!   Either way only this Raptor pauses.
//! - Cooperative cancel: the [`TaskHandle`] token, the raptor token, and any
//!   hunt ancestor token all cancel the running task (executor observes its
//!   token). Cancellation returns the Raptor to `Ready`, never `Failed`.
//! - Task failure / lost driver / executor panic -> `Failed` (typed kind in
//!   the snapshot). Recovery: `attach` a replacement driver (-> `Ready`),
//!   `reset` (-> `Ready` if a driver is attached), or `shutdown`.
//! - `shutdown` cancels the running task, drains queued submits with a typed
//!   `Closed` error, waits up to the grace timeout, then aborts what is left.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::cancel::CancellationToken;
use crate::command::{
    ControlCommand, SubmitCommand, Task, TaskError, TaskErrorKind, TaskExecutor, TaskOutput,
};
use crate::state::{FailureKind, RaptorState, Snapshot, can_transition};

/// Default per-channel capacity (submit and control).
pub const DEFAULT_QUEUE: usize = 8;
/// Default grace period for a running task during shutdown before abort.
pub const DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// Typed errors returned by handle commands and task results.
#[derive(Debug, thiserror::Error)]
pub enum RaptorError {
    /// Illegal state machine transition.
    #[error("invalid transition {from:?} -> {to:?}")]
    InvalidTransition {
        /// State the actor was in.
        from: RaptorState,
        /// State that was requested.
        to: RaptorState,
    },
    /// Operation not allowed in the current (non-terminal) state.
    #[error("cannot {operation} while {state:?}")]
    WrongState {
        /// State the actor was in.
        state: RaptorState,
        /// Operation that was attempted.
        operation: &'static str,
    },
    /// Bounded submit queue is full (backpressure, not a deadlock).
    #[error("command queue full")]
    QueueFull,
    /// Actor is closed (or shut down while the command was queued).
    #[error("raptor closed")]
    Closed,
    /// Actor is paused for a human; submit rejected instead of queued.
    #[error("raptor paused for human")]
    PausedForHuman,
    /// No executor/driver attached.
    #[error("no driver attached")]
    NoDriver,
    /// Empty driver id on attach.
    #[error("invalid driver id")]
    InvalidDriver,
    /// Empty tab id on attach.
    #[error("invalid tab id")]
    InvalidTab,
    /// Empty task id on submit.
    #[error("invalid task id")]
    InvalidTask,
    /// Actor is `Failed`; recovery is attach/reset/shutdown.
    #[error("raptor failed: {kind:?}")]
    Failed {
        /// Why it failed.
        kind: FailureKind,
    },
    /// The actor task is gone (oneshot dropped without an answer).
    #[error("actor gone")]
    ActorGone,
    /// The task itself failed or was cancelled.
    #[error(transparent)]
    Task(#[from] TaskError),
}

/// Actor configuration.
pub struct RaptorConfig {
    id: String,
    queue: usize,
    shutdown_timeout: Duration,
    executor: Option<Arc<dyn TaskExecutor>>,
    parent_token: Option<CancellationToken>,
}

impl RaptorConfig {
    /// Defaults: queue 8 per channel, 5s shutdown grace, no driver.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            queue: DEFAULT_QUEUE,
            shutdown_timeout: DEFAULT_SHUTDOWN_TIMEOUT,
            executor: None,
            parent_token: None,
        }
    }

    /// Bound both channels to at least 1.
    #[must_use]
    pub fn with_queue(mut self, queue: usize) -> Self {
        self.queue = queue.max(1);
        self
    }

    /// Grace period before a stubborn task is aborted on shutdown.
    #[must_use]
    pub fn with_shutdown_timeout(mut self, timeout: Duration) -> Self {
        self.shutdown_timeout = timeout.max(Duration::from_millis(1));
        self
    }

    /// Attach the initial executor.
    #[must_use]
    pub fn with_executor(mut self, executor: Arc<dyn TaskExecutor>) -> Self {
        self.executor = Some(executor);
        self
    }

    /// Make this Raptor's token a child of a hunt (or other parent) token:
    /// cancelling the parent cancels the raptor and its tasks.
    #[must_use]
    pub fn with_parent_token(mut self, parent: CancellationToken) -> Self {
        self.parent_token = Some(parent);
        self
    }

    /// The raptor id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// Handle to one submitted task: cancel it, then await its result.
pub struct TaskHandle {
    id: String,
    token: CancellationToken,
    result: oneshot::Receiver<Result<TaskOutput, RaptorError>>,
}

impl TaskHandle {
    /// Task id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// This task's cancellation token (child of the raptor token).
    #[must_use]
    pub fn token(&self) -> CancellationToken {
        self.token.clone()
    }

    /// True if this task has been cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Cooperatively cancel this task only (raptor and siblings unaffected).
    pub fn cancel(&self) {
        self.token.cancel();
    }

    /// Wait for the task result.
    pub async fn wait(self) -> Result<TaskOutput, RaptorError> {
        self.result.await.map_err(|_| RaptorError::ActorGone)?
    }
}

impl std::fmt::Debug for TaskHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TaskHandle")
            .field("id", &self.id)
            .field("cancelled", &self.token.is_cancelled())
            .finish()
    }
}

/// Cloneable handle to a Raptor actor. Dropping every clone closes the
/// actor's channels, which the actor treats as a shutdown.
#[derive(Clone)]
pub struct RaptorHandle {
    id: String,
    submit_tx: mpsc::Sender<SubmitCommand>,
    control_tx: mpsc::Sender<ControlCommand>,
    snapshots: watch::Receiver<Snapshot>,
    exited: watch::Receiver<bool>,
    token: CancellationToken,
}

impl RaptorHandle {
    /// Spawn the actor. Must be called inside a Tokio runtime.
    #[must_use = "dropping the handle immediately shuts the actor down"]
    pub fn spawn(config: RaptorConfig) -> Self {
        let (submit_tx, submit_rx) = mpsc::channel(config.queue);
        let (control_tx, control_rx) = mpsc::channel(config.queue);
        let has_driver = config.executor.is_some();
        let initial = Snapshot::new(config.id.clone(), has_driver);
        let (snapshot_tx, snapshot_rx) = watch::channel(initial.clone());
        let (exit_tx, exit_rx) = watch::channel(false);
        let token = match &config.parent_token {
            Some(parent) => parent.child_token(),
            None => CancellationToken::new(),
        };
        let id = config.id.clone();
        let guard = ExitGuard {
            snapshot_tx: snapshot_tx.clone(),
            snapshot_rx: snapshot_rx.clone(),
            exit_tx,
        };
        tokio::spawn(async move {
            let _guard = guard;
            let mut actor = Actor {
                core: Core { snapshot: initial },
                executor: config.executor,
                running: None,
                tasks: JoinSet::new(),
                shutdown_timeout: config.shutdown_timeout,
                submit_rx,
                submit_open: true,
                control_rx,
                snapshot_tx,
            };
            actor.run().await;
        });
        Self {
            id,
            submit_tx,
            control_tx,
            snapshots: snapshot_rx,
            exited: exit_rx,
            token,
        }
    }

    /// The raptor id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// This Raptor's token: child of the hunt token (if any) and parent of
    /// every task token. Cancelling it cancels current and future tasks.
    #[must_use]
    pub fn token(&self) -> CancellationToken {
        self.token.clone()
    }

    /// Latest published snapshot (synchronous, no command round-trip).
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        self.snapshots.borrow().clone()
    }

    /// Subscribe to future snapshots (`watch`); includes the current value.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.snapshots.clone()
    }

    /// Resolve once the actor task has fully exited.
    pub async fn exited(&self) {
        let mut rx = self.exited.clone();
        if *rx.borrow() {
            return;
        }
        let _ = rx.changed().await;
    }

    /// Authoritative status via the control channel (works while busy).
    pub async fn status(&self) -> Result<Snapshot, RaptorError> {
        self.call(|reply| ControlCommand::Status { reply }).await
    }

    /// Submit a task without waiting for its result. Fails fast with a typed
    /// error on a full queue, paused/failed/closed actor, missing driver,
    /// or an already-cancelled token chain.
    pub async fn submit(&self, task: Task) -> Result<TaskHandle, RaptorError> {
        if task.id.trim().is_empty() {
            return Err(RaptorError::InvalidTask);
        }
        let snapshot = self.snapshot();
        match snapshot.state {
            RaptorState::Ready => {}
            RaptorState::PausedForHuman => return Err(RaptorError::PausedForHuman),
            RaptorState::Failed => {
                return Err(RaptorError::Failed {
                    kind: snapshot.failure.unwrap_or(FailureKind::TaskFailed),
                });
            }
            RaptorState::Closed => return Err(RaptorError::Closed),
            RaptorState::Busy => {}
        }
        if !snapshot.has_driver {
            return Err(RaptorError::NoDriver);
        }
        let token = self.token.child_token();
        if token.is_cancelled() {
            return Err(RaptorError::Task(TaskError::cancelled(
                "task token cancelled before submit",
            )));
        }
        let (reply, result) = oneshot::channel();
        let id = task.id.clone();
        self.submit_tx
            .try_send(SubmitCommand {
                task,
                token: token.clone(),
                reply,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => RaptorError::QueueFull,
                mpsc::error::TrySendError::Closed(_) => RaptorError::Closed,
            })?;
        Ok(TaskHandle { id, token, result })
    }

    /// Submit and wait for the result in one call.
    pub async fn run(&self, task: Task) -> Result<TaskOutput, RaptorError> {
        self.submit(task).await?.wait().await
    }

    /// Pause this Raptor for a human. From `Ready` it pauses now; from
    /// `Busy` the pause takes effect when the running task ends. Siblings
    /// are unaffected.
    pub async fn pause(&self, reason: impl Into<String>) -> Result<Snapshot, RaptorError> {
        let reason = reason.into();
        self.call(|reply| ControlCommand::Pause { reason, reply })
            .await?
    }

    /// Resume from `PausedForHuman`, or cancel a pause pending on a busy
    /// task. Anything else is an invalid transition.
    pub async fn resume(&self) -> Result<Snapshot, RaptorError> {
        self.call(|reply| ControlCommand::Resume { reply }).await?
    }

    /// Attach (or replace) the executor. Validates ids; from `Failed` this
    /// is the replacement path back to `Ready`.
    pub async fn attach(
        &self,
        driver_id: impl Into<String>,
        tab_id: impl Into<String>,
        executor: Arc<dyn TaskExecutor>,
    ) -> Result<Snapshot, RaptorError> {
        let driver_id = driver_id.into();
        let tab_id = tab_id.into();
        self.call(|reply| ControlCommand::Attach {
            driver_id,
            tab_id,
            executor,
            reply,
        })
        .await?
    }

    /// Detach the executor (idle or failed only).
    pub async fn detach(&self) -> Result<Snapshot, RaptorError> {
        self.call(|reply| ControlCommand::Detach { reply }).await?
    }

    /// Recover `Failed -> Ready` when a driver is still attached.
    pub async fn reset(&self) -> Result<Snapshot, RaptorError> {
        self.call(|reply| ControlCommand::Reset { reply }).await?
    }

    /// Cancel this Raptor's token: running and future tasks are cancelled.
    /// The actor itself stays alive until `shutdown`.
    pub fn request_cancel(&self) {
        self.token.cancel();
    }

    /// Cancel the running task, drain queued submits (typed `Closed`
    /// errors), wait the grace timeout, abort leftovers, and exit. Safe to
    /// call more than once (later calls succeed once exited).
    pub async fn shutdown(&self) -> Result<(), RaptorError> {
        match self.call(|reply| ControlCommand::Shutdown { reply }).await {
            Ok(inner) => inner,
            Err(RaptorError::Closed | RaptorError::ActorGone) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn call<T>(
        &self,
        make: impl FnOnce(oneshot::Sender<T>) -> ControlCommand,
    ) -> Result<T, RaptorError> {
        let (reply, answer) = oneshot::channel();
        self.control_tx
            .send(make(reply))
            .await
            .map_err(|_| RaptorError::Closed)?;
        answer.await.map_err(|_| RaptorError::ActorGone)
    }
}

impl std::fmt::Debug for RaptorHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RaptorHandle")
            .field("id", &self.id)
            .field("state", &self.snapshot().state)
            .finish()
    }
}

/// Authoritative actor state, owned by the actor task.
struct Core {
    snapshot: Snapshot,
}

impl Core {
    fn transition(
        &mut self,
        tx: &watch::Sender<Snapshot>,
        next: RaptorState,
    ) -> Result<(), RaptorError> {
        let from = self.snapshot.state;
        if !can_transition(from, next) {
            return Err(RaptorError::InvalidTransition { from, to: next });
        }
        self.snapshot.state = next;
        self.snapshot.seq += 1;
        if next != RaptorState::Failed {
            self.snapshot.failure = None;
        }
        tx.send_replace(self.snapshot.clone());
        Ok(())
    }

    fn publish(&self, tx: &watch::Sender<Snapshot>) {
        tx.send_replace(self.snapshot.clone());
    }
}

struct Running {
    token: CancellationToken,
    reply: oneshot::Sender<Result<TaskOutput, RaptorError>>,
}

type Joined = Option<Result<Result<TaskOutput, TaskError>, tokio::task::JoinError>>;

struct Actor {
    core: Core,
    executor: Option<Arc<dyn TaskExecutor>>,
    running: Option<Running>,
    tasks: JoinSet<Result<TaskOutput, TaskError>>,
    shutdown_timeout: Duration,
    submit_rx: mpsc::Receiver<SubmitCommand>,
    submit_open: bool,
    control_rx: mpsc::Receiver<ControlCommand>,
    snapshot_tx: watch::Sender<Snapshot>,
}

impl Actor {
    async fn run(&mut self) {
        loop {
            tokio::select! {
                biased;
                control = self.control_rx.recv() => {
                    match control {
                        None => {
                            self.close().await;
                            break;
                        }
                        Some(command) => {
                            if self.handle_control(command).await {
                                break;
                            }
                        }
                    }
                }
                joined = self.tasks.join_next(), if self.running.is_some() => {
                    self.finish(joined);
                }
                submit = self.submit_rx.recv(), if self.submit_open
                    && self.running.is_none()
                    && self.core.snapshot.state == RaptorState::Ready
                    && self.executor.is_some() => {
                    match submit {
                        Some(command) => self.start(command),
                        None => self.submit_open = false,
                    }
                }
            }
        }
    }

    fn start(&mut self, command: SubmitCommand) {
        let SubmitCommand { task, token, reply } = command;
        if token.is_cancelled() {
            let _ = reply.send(Err(RaptorError::Task(TaskError::cancelled(
                "task token cancelled before start",
            ))));
            return;
        }
        let Some(executor) = self.executor.clone() else {
            let _ = reply.send(Err(RaptorError::NoDriver));
            return;
        };
        self.core.snapshot.current_task = Some(task.id.clone());
        if self
            .core
            .transition(&self.snapshot_tx, RaptorState::Busy)
            .is_err()
        {
            self.core.snapshot.current_task = None;
            let _ = reply.send(Err(RaptorError::WrongState {
                state: self.core.snapshot.state,
                operation: "start task",
            }));
            return;
        }
        let exec_token = token.clone();
        self.tasks
            .spawn(async move { executor.execute(task, exec_token).await });
        self.running = Some(Running { token, reply });
    }

    /// Normal completion path (not shutting down).
    fn finish(&mut self, joined: Joined) {
        let Some(running) = self.running.take() else {
            return;
        };
        self.core.snapshot.current_task = None;
        match joined {
            Some(Ok(Ok(output))) => {
                let _ = running.reply.send(Ok(output));
                self.settle();
            }
            Some(Ok(Err(error))) => {
                let cancelled = error.kind == TaskErrorKind::Cancelled;
                let failure = error.failure_kind();
                let _ = running.reply.send(Err(RaptorError::Task(error)));
                if cancelled {
                    self.core.snapshot.failure = None;
                    self.settle();
                } else if let Some(kind) = failure {
                    self.enter_failed(kind);
                }
            }
            Some(Err(_)) | None => {
                let _ = running.reply.send(Err(RaptorError::Failed {
                    kind: FailureKind::Panicked,
                }));
                self.enter_failed(FailureKind::Panicked);
            }
        }
    }

    /// Completion while closing: deliver the result, never reopen.
    fn finish_closed(&mut self, joined: Joined) {
        let Some(running) = self.running.take() else {
            return;
        };
        self.core.snapshot.current_task = None;
        let result = match joined {
            Some(Ok(Ok(output))) => Ok(output),
            Some(Ok(Err(error))) => Err(RaptorError::Task(error)),
            Some(Err(_)) | None => Err(RaptorError::Failed {
                kind: FailureKind::Panicked,
            }),
        };
        let _ = running.reply.send(result);
        self.core.publish(&self.snapshot_tx);
    }

    fn settle(&mut self) {
        self.core.snapshot.current_task = None;
        if self.core.snapshot.pause_requested {
            self.core.snapshot.pause_requested = false;
            let _ = self
                .core
                .transition(&self.snapshot_tx, RaptorState::PausedForHuman);
        } else {
            let _ = self.core.transition(&self.snapshot_tx, RaptorState::Ready);
        }
    }

    fn enter_failed(&mut self, kind: FailureKind) {
        self.core.snapshot.current_task = None;
        self.core.snapshot.pause_requested = false;
        self.core.snapshot.pause_reason = None;
        self.core.snapshot.failure = Some(kind);
        let _ = self.core.transition(&self.snapshot_tx, RaptorState::Failed);
    }

    /// Returns true when the actor must exit (shutdown completed).
    async fn handle_control(&mut self, command: ControlCommand) -> bool {
        match command {
            ControlCommand::Status { reply } => {
                let _ = reply.send(self.core.snapshot.clone());
                false
            }
            ControlCommand::Pause { reason, reply } => {
                let result = self.pause(reason);
                let _ = reply.send(result);
                false
            }
            ControlCommand::Resume { reply } => {
                let result = self.resume();
                let _ = reply.send(result);
                false
            }
            ControlCommand::Attach {
                driver_id,
                tab_id,
                executor,
                reply,
            } => {
                let result = self.attach(driver_id, tab_id, executor);
                let _ = reply.send(result);
                false
            }
            ControlCommand::Detach { reply } => {
                let result = self.detach();
                let _ = reply.send(result);
                false
            }
            ControlCommand::Reset { reply } => {
                let result = self.reset();
                let _ = reply.send(result);
                false
            }
            ControlCommand::Shutdown { reply } => {
                self.close().await;
                let _ = reply.send(Ok(()));
                true
            }
        }
    }

    fn pause(&mut self, reason: String) -> Result<Snapshot, RaptorError> {
        let state = self.core.snapshot.state;
        let reason = (!reason.trim().is_empty()).then_some(reason);
        match state {
            RaptorState::Ready => {
                self.core.snapshot.pause_reason = reason;
                self.core
                    .transition(&self.snapshot_tx, RaptorState::PausedForHuman)?;
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Busy => {
                self.core.snapshot.pause_requested = true;
                self.core.snapshot.pause_reason = reason;
                self.core.publish(&self.snapshot_tx);
                Ok(self.core.snapshot.clone())
            }
            RaptorState::PausedForHuman => Err(RaptorError::InvalidTransition {
                from: state,
                to: RaptorState::PausedForHuman,
            }),
            RaptorState::Failed => Err(RaptorError::Failed {
                kind: self
                    .core
                    .snapshot
                    .failure
                    .unwrap_or(FailureKind::TaskFailed),
            }),
            RaptorState::Closed => Err(RaptorError::Closed),
        }
    }

    fn resume(&mut self) -> Result<Snapshot, RaptorError> {
        let state = self.core.snapshot.state;
        match state {
            RaptorState::PausedForHuman => {
                self.core.snapshot.pause_reason = None;
                self.core.snapshot.pause_requested = false;
                self.core
                    .transition(&self.snapshot_tx, RaptorState::Ready)?;
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Busy if self.core.snapshot.pause_requested => {
                self.core.snapshot.pause_requested = false;
                self.core.snapshot.pause_reason = None;
                self.core.publish(&self.snapshot_tx);
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Closed => Err(RaptorError::Closed),
            _ => Err(RaptorError::InvalidTransition {
                from: state,
                to: RaptorState::Ready,
            }),
        }
    }

    fn attach(
        &mut self,
        driver_id: String,
        tab_id: String,
        executor: Arc<dyn TaskExecutor>,
    ) -> Result<Snapshot, RaptorError> {
        if driver_id.trim().is_empty() {
            return Err(RaptorError::InvalidDriver);
        }
        if tab_id.trim().is_empty() {
            return Err(RaptorError::InvalidTab);
        }
        let state = self.core.snapshot.state;
        match state {
            RaptorState::Ready => {
                self.executor = Some(executor);
                self.core.snapshot.driver_id = Some(driver_id);
                self.core.snapshot.tab_id = Some(tab_id);
                self.core.snapshot.has_driver = true;
                self.core.publish(&self.snapshot_tx);
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Failed => {
                self.executor = Some(executor);
                self.core.snapshot.driver_id = Some(driver_id);
                self.core.snapshot.tab_id = Some(tab_id);
                self.core.snapshot.has_driver = true;
                self.core.snapshot.failure = None;
                self.core
                    .transition(&self.snapshot_tx, RaptorState::Ready)?;
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Closed => Err(RaptorError::Closed),
            _ => Err(RaptorError::WrongState {
                state,
                operation: "attach driver",
            }),
        }
    }

    fn detach(&mut self) -> Result<Snapshot, RaptorError> {
        let state = self.core.snapshot.state;
        match state {
            RaptorState::Ready | RaptorState::Failed => {
                self.executor = None;
                self.core.snapshot.driver_id = None;
                self.core.snapshot.tab_id = None;
                self.core.snapshot.has_driver = false;
                self.core.publish(&self.snapshot_tx);
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Closed => Err(RaptorError::Closed),
            _ => Err(RaptorError::WrongState {
                state,
                operation: "detach driver",
            }),
        }
    }

    fn reset(&mut self) -> Result<Snapshot, RaptorError> {
        let state = self.core.snapshot.state;
        match state {
            RaptorState::Failed => {
                if self.executor.is_none() {
                    return Err(RaptorError::NoDriver);
                }
                self.core.snapshot.failure = None;
                self.core
                    .transition(&self.snapshot_tx, RaptorState::Ready)?;
                Ok(self.core.snapshot.clone())
            }
            RaptorState::Closed => Err(RaptorError::Closed),
            _ => Err(RaptorError::InvalidTransition {
                from: state,
                to: RaptorState::Ready,
            }),
        }
    }

    /// Drain-and-close used by shutdown and by all-handles-dropped.
    async fn close(&mut self) {
        if self.core.snapshot.state != RaptorState::Closed {
            let _ = self.core.transition(&self.snapshot_tx, RaptorState::Closed);
        }
        if let Some(running) = &self.running {
            running.token.cancel();
        }
        let deadline = Instant::now() + self.shutdown_timeout;
        while self.running.is_some() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.abort_running().await;
                break;
            }
            match tokio::time::timeout(remaining, self.tasks.join_next()).await {
                Ok(joined) => self.finish_closed(joined),
                Err(_) => {
                    self.abort_running().await;
                    break;
                }
            }
        }
        while let Ok(command) = self.submit_rx.try_recv() {
            let _ = command.reply.send(Err(RaptorError::Closed));
        }
        self.core.snapshot.current_task = None;
        self.core.snapshot.pause_requested = false;
        self.core.snapshot.has_driver = false;
        self.core.snapshot.driver_id = None;
        self.core.snapshot.tab_id = None;
        self.executor = None;
        self.core.publish(&self.snapshot_tx);
    }

    async fn abort_running(&mut self) {
        self.tasks.abort_all();
        while self.tasks.join_next().await.is_some() {}
        if let Some(running) = self.running.take() {
            self.core.snapshot.current_task = None;
            let _ = running
                .reply
                .send(Err(RaptorError::Task(TaskError::cancelled(
                    "shutdown timed out; task aborted",
                ))));
        }
    }
}

/// Marks the actor `Failed` on panic and notifies monitors on every exit.
struct ExitGuard {
    snapshot_tx: watch::Sender<Snapshot>,
    snapshot_rx: watch::Receiver<Snapshot>,
    exit_tx: watch::Sender<bool>,
}

impl Drop for ExitGuard {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut snapshot = self.snapshot_rx.borrow().clone();
            snapshot.state = RaptorState::Failed;
            snapshot.failure = Some(FailureKind::Panicked);
            snapshot.current_task = None;
            snapshot.seq += 1;
            let _ = self.snapshot_tx.send_replace(snapshot);
        }
        let _ = self.exit_tx.send_replace(true);
    }
}
