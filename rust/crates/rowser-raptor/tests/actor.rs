//! T1 `rowser-raptor actor`: deterministic fake executors (gates and
//! barriers via `watch`, no fragile sleeps). Every await that could hang is
//! wrapped in a generous 10s timeout so a deadlock fails instead of hanging.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rowser_raptor::{
    CancellationToken, FailureKind, RaptorConfig, RaptorError, RaptorHandle, RaptorState, Task,
    TaskError, TaskErrorKind, TaskExecutor, TaskOutput,
};
use tokio::sync::watch;

const TIMEOUT: Duration = Duration::from_secs(10);

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(TIMEOUT, future)
        .await
        .expect("timed out (deadlock?)")
}

async fn wait_state(handle: &RaptorHandle, want: RaptorState) -> rowser_raptor::Snapshot {
    let mut rx = handle.subscribe();
    within(async move {
        loop {
            let snapshot = rx.borrow_and_update().clone();
            if snapshot.state == want {
                return snapshot;
            }
            if rx.changed().await.is_err() {
                return rx.borrow().clone();
            }
        }
    })
    .await
}

fn dyn_exec<E: TaskExecutor>(executor: E) -> Arc<dyn TaskExecutor> {
    Arc::new(executor)
}

fn spawn_with(id: &str, executor: Arc<dyn TaskExecutor>) -> RaptorHandle {
    RaptorHandle::spawn(RaptorConfig::new(id).with_executor(executor))
}

// --- Fake executors -------------------------------------------------------

struct EchoExecutor;

impl TaskExecutor for EchoExecutor {
    fn execute(
        &self,
        task: Task,
        _cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move {
            Ok(TaskOutput::new(
                task.id.clone(),
                format!("echo:{}", task.label),
            ))
        })
    }
}

/// Blocks on a gate (`watch`, no sleep), honouring cancellation unless
/// `stubborn`, in which case it ignores the token (shutdown must abort it).
struct GateExecutor {
    gate: watch::Sender<bool>,
    stubborn: bool,
    started: Arc<AtomicUsize>,
}

impl GateExecutor {
    fn new(gate: watch::Sender<bool>, stubborn: bool) -> Self {
        Self {
            gate,
            stubborn,
            started: Arc::new(AtomicUsize::new(0)),
        }
    }
}

async fn wait_gate(rx: &mut watch::Receiver<bool>) {
    loop {
        if *rx.borrow() {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

impl TaskExecutor for GateExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let gate = self.gate.clone();
        let stubborn = self.stubborn;
        let started = Arc::clone(&self.started);
        Box::pin(async move {
            started.fetch_add(1, Ordering::SeqCst);
            let mut rx = gate.subscribe();
            if stubborn {
                wait_gate(&mut rx).await;
                return Ok(TaskOutput::new(task.id, "stubborn-done"));
            }
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                () = wait_gate(&mut rx) => Ok(TaskOutput::new(task.id, "gate-done")),
            }
        })
    }
}

struct FailExecutor {
    kind: TaskErrorKind,
    message: &'static str,
}

impl TaskExecutor for FailExecutor {
    fn execute(
        &self,
        _task: Task,
        _cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let (kind, message) = (self.kind, self.message);
        Box::pin(async move {
            Err(match kind {
                TaskErrorKind::DriverLost => TaskError::driver_lost(message),
                _ => TaskError::failed(message),
            })
        })
    }
}

struct PanicExecutor;

impl TaskExecutor for PanicExecutor {
    fn execute(
        &self,
        _task: Task,
        _cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move {
            panic!("fake executor panic");
        })
    }
}

fn gate() -> watch::Sender<bool> {
    watch::channel(false).0
}

// --- Tests ----------------------------------------------------------------

#[tokio::test]
async fn actor_submit_busy_ready_oneshot_and_status_while_busy() {
    let (gate_tx, _) = watch::channel(false);
    let handle = spawn_with(
        "r-busy",
        dyn_exec(GateExecutor::new(gate_tx.clone(), false)),
    );

    let task = within(handle.submit(Task::new("t1", "slow")))
        .await
        .expect("submit");
    let busy = wait_state(&handle, RaptorState::Busy).await;
    assert_eq!(busy.current_task.as_deref(), Some("t1"));
    assert!(busy.seq >= 1);

    // Control channel stays responsive while busy.
    let status = within(handle.status()).await.expect("status");
    assert_eq!(status.state, RaptorState::Busy);
    assert_eq!(status.current_task.as_deref(), Some("t1"));

    gate_tx.send_replace(true);
    let output = within(task.wait()).await.expect("task ok");
    assert_eq!(output.task_id, "t1");
    assert_eq!(output.detail, "gate-done");

    let ready = wait_state(&handle, RaptorState::Ready).await;
    assert!(ready.seq > busy.seq);
    assert_eq!(ready.current_task, None);
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_backpressure_queue_full_is_typed_error() {
    let gate_tx = gate();
    let handle = RaptorHandle::spawn(
        RaptorConfig::new("r-full")
            .with_queue(1)
            .with_executor(dyn_exec(GateExecutor::new(gate_tx.clone(), false))),
    );
    let first = within(handle.submit(Task::new("t1", "one")))
        .await
        .expect("t1");
    wait_state(&handle, RaptorState::Busy).await;
    let second = within(handle.submit(Task::new("t2", "two")))
        .await
        .expect("t2 queued");

    let third = within(handle.submit(Task::new("t3", "three"))).await;
    assert!(
        matches!(third, Err(RaptorError::QueueFull)),
        "expected QueueFull, got {third:?}"
    );

    gate_tx.send_replace(true);
    within(first.wait()).await.expect("t1 ok");
    within(second.wait()).await.expect("t2 ok");
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_cooperative_cancel_running_task_child_only() {
    let gate_tx = gate();
    let handle = spawn_with(
        "r-cancel",
        dyn_exec(GateExecutor::new(gate_tx.clone(), false)),
    );
    let task = within(handle.submit(Task::new("t1", "slow")))
        .await
        .expect("submit");
    wait_state(&handle, RaptorState::Busy).await;

    task.cancel();
    let result = within(task.wait()).await;
    assert!(
        matches!(
            result,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::Cancelled,
                ..
            }))
        ),
        "expected task cancelled, got {result:?}"
    );
    wait_state(&handle, RaptorState::Ready).await;
    // Child cancel leaves the raptor token usable.
    assert!(!handle.token().is_cancelled());
    assert!(!handle.snapshot().state.is_terminal());

    gate_tx.send_replace(true);
    let output = within(handle.run(Task::new("t2", "again")))
        .await
        .expect("reuse");
    assert_eq!(output.detail, "gate-done");
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_parent_token_cancels_child_task() {
    let gate_tx = gate();
    let hunt = CancellationToken::new();
    let handle = RaptorHandle::spawn(
        RaptorConfig::new("r-child")
            .with_parent_token(hunt.clone())
            .with_executor(dyn_exec(GateExecutor::new(gate_tx.clone(), false))),
    );
    let task = within(handle.submit(Task::new("t1", "slow")))
        .await
        .expect("submit");
    wait_state(&handle, RaptorState::Busy).await;

    hunt.cancel();
    let result = within(task.wait()).await;
    assert!(
        matches!(
            result,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::Cancelled,
                ..
            }))
        ),
        "expected cancelled via hunt, got {result:?}"
    );
    wait_state(&handle, RaptorState::Ready).await;
    assert!(handle.token().is_cancelled(), "raptor token is hunt child");

    let again = within(handle.submit(Task::new("t2", "late"))).await;
    assert!(
        matches!(
            again,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::Cancelled,
                ..
            }))
        ),
        "new submit on cancelled chain, got {again:?}"
    );
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_pause_resume_only_that_raptor_sibling_continues() {
    let paused = spawn_with("r-paused", dyn_exec(EchoExecutor));
    let sibling = spawn_with("r-sibling", dyn_exec(EchoExecutor));

    let snap = within(paused.pause("captcha")).await.expect("pause");
    assert_eq!(snap.state, RaptorState::PausedForHuman);
    assert_eq!(snap.pause_reason.as_deref(), Some("captcha"));

    // Sibling keeps running while the first raptor is paused.
    let out = within(sibling.run(Task::new("s1", "work")))
        .await
        .expect("sibling runs");
    assert_eq!(out.detail, "echo:work");
    assert_eq!(paused.snapshot().state, RaptorState::PausedForHuman);

    let rejected = within(paused.submit(Task::new("t1", "late"))).await;
    assert!(
        matches!(rejected, Err(RaptorError::PausedForHuman)),
        "submit while paused, got {rejected:?}"
    );

    let resumed = within(paused.resume()).await.expect("resume");
    assert_eq!(resumed.state, RaptorState::Ready);
    assert_eq!(resumed.pause_reason, None);
    let out = within(paused.run(Task::new("t2", "after")))
        .await
        .expect("after resume");
    assert_eq!(out.detail, "echo:after");

    within(paused.shutdown()).await.expect("shutdown a");
    within(sibling.shutdown()).await.expect("shutdown b");
}

#[tokio::test]
async fn actor_pause_while_busy_applies_after_task() {
    let gate_tx = gate();
    let handle = spawn_with(
        "r-pause-busy",
        dyn_exec(GateExecutor::new(gate_tx.clone(), false)),
    );
    let task = within(handle.submit(Task::new("t1", "slow")))
        .await
        .expect("submit");
    wait_state(&handle, RaptorState::Busy).await;

    let snap = within(handle.pause("human"))
        .await
        .expect("pause while busy");
    assert_eq!(snap.state, RaptorState::Busy);
    assert!(snap.pause_requested);

    gate_tx.send_replace(true);
    within(task.wait()).await.expect("task finishes");
    wait_state(&handle, RaptorState::PausedForHuman).await;

    within(handle.resume()).await.expect("resume");
    wait_state(&handle, RaptorState::Ready).await;
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_invalid_transitions_via_commands() {
    let handle = spawn_with("r-invalid", dyn_exec(EchoExecutor));
    let resume = within(handle.resume()).await;
    assert!(
        matches!(
            resume,
            Err(RaptorError::InvalidTransition {
                from: RaptorState::Ready,
                to: RaptorState::Ready
            })
        ),
        "resume ready, got {resume:?}"
    );
    let reset = within(handle.reset()).await;
    assert!(
        matches!(
            reset,
            Err(RaptorError::InvalidTransition {
                from: RaptorState::Ready,
                to: RaptorState::Ready
            })
        ),
        "reset ready, got {reset:?}"
    );
    within(handle.pause("x")).await.expect("pause");
    let twice = within(handle.pause("y")).await;
    assert!(
        matches!(
            twice,
            Err(RaptorError::InvalidTransition {
                from: RaptorState::PausedForHuman,
                to: RaptorState::PausedForHuman
            })
        ),
        "pause twice, got {twice:?}"
    );
    within(handle.resume()).await.expect("resume");

    // Attach/resume are wrong while busy.
    let gate_tx = gate();
    let busy = spawn_with(
        "r-invalid-busy",
        dyn_exec(GateExecutor::new(gate_tx.clone(), false)),
    );
    let task = within(busy.submit(Task::new("t1", "slow")))
        .await
        .expect("submit");
    wait_state(&busy, RaptorState::Busy).await;
    let attach = within(busy.attach("d", "tab", dyn_exec(EchoExecutor))).await;
    assert!(
        matches!(
            attach,
            Err(RaptorError::WrongState {
                state: RaptorState::Busy,
                ..
            })
        ),
        "attach while busy, got {attach:?}"
    );
    let resume_busy = within(busy.resume()).await;
    assert!(
        matches!(
            resume_busy,
            Err(RaptorError::InvalidTransition {
                from: RaptorState::Busy,
                to: RaptorState::Ready
            })
        ),
        "resume busy, got {resume_busy:?}"
    );
    gate_tx.send_replace(true);
    within(task.wait()).await.expect("task ok");

    within(busy.shutdown()).await.expect("shutdown busy");
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_task_failure_failed_then_attach_replaces() {
    let handle = spawn_with(
        "r-fail",
        dyn_exec(FailExecutor {
            kind: TaskErrorKind::Failed,
            message: "boom",
        }),
    );
    // Invalid attach ids are typed and leave state untouched.
    let bad_driver = within(handle.attach("", "tab", dyn_exec(EchoExecutor))).await;
    assert!(
        matches!(bad_driver, Err(RaptorError::InvalidDriver)),
        "{bad_driver:?}"
    );
    let bad_tab = within(handle.attach("drv", "", dyn_exec(EchoExecutor))).await;
    assert!(
        matches!(bad_tab, Err(RaptorError::InvalidTab)),
        "{bad_tab:?}"
    );
    assert_eq!(handle.snapshot().state, RaptorState::Ready);

    let result = within(handle.run(Task::new("t1", "will-fail"))).await;
    assert!(
        matches!(
            result,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::Failed,
                ..
            }))
        ),
        "expected task failure, got {result:?}"
    );
    let failed = wait_state(&handle, RaptorState::Failed).await;
    assert_eq!(failed.failure, Some(FailureKind::TaskFailed));

    let rejected = within(handle.submit(Task::new("t2", "nope"))).await;
    assert!(
        matches!(
            rejected,
            Err(RaptorError::Failed {
                kind: FailureKind::TaskFailed
            })
        ),
        "submit while failed, got {rejected:?}"
    );

    let replaced = within(handle.attach("drv2", "tab2", dyn_exec(EchoExecutor)))
        .await
        .expect("attach replacement");
    assert_eq!(replaced.state, RaptorState::Ready);
    assert_eq!(replaced.driver_id.as_deref(), Some("drv2"));
    assert_eq!(replaced.tab_id.as_deref(), Some("tab2"));
    assert_eq!(replaced.failure, None);

    let out = within(handle.run(Task::new("t3", "works")))
        .await
        .expect("recovered");
    assert_eq!(out.detail, "echo:works");
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_driver_lost_failed_detach_and_reset_without_driver() {
    let handle = spawn_with(
        "r-lost",
        dyn_exec(FailExecutor {
            kind: TaskErrorKind::DriverLost,
            message: "session gone",
        }),
    );
    let result = within(handle.run(Task::new("t1", "x"))).await;
    assert!(
        matches!(
            result,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::DriverLost,
                ..
            }))
        ),
        "expected driver lost, got {result:?}"
    );
    let failed = wait_state(&handle, RaptorState::Failed).await;
    assert_eq!(failed.failure, Some(FailureKind::DriverLost));

    within(handle.detach()).await.expect("detach in failed");
    assert!(!handle.snapshot().has_driver);
    let reset = within(handle.reset()).await;
    assert!(
        matches!(reset, Err(RaptorError::NoDriver)),
        "reset no driver {reset:?}"
    );

    within(handle.attach("drv", "tab", dyn_exec(EchoExecutor)))
        .await
        .expect("attach");
    let out = within(handle.run(Task::new("t2", "ok")))
        .await
        .expect("recovered");
    assert_eq!(out.detail, "echo:ok");
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_panic_executor_failed_no_hang() {
    let handle = spawn_with("r-panic", dyn_exec(PanicExecutor));
    let result = within(handle.run(Task::new("t1", "boom"))).await;
    assert!(
        matches!(
            result,
            Err(RaptorError::Failed {
                kind: FailureKind::Panicked
            })
        ),
        "expected panicked failure, got {result:?}"
    );
    let failed = wait_state(&handle, RaptorState::Failed).await;
    assert_eq!(failed.failure, Some(FailureKind::Panicked));
    within(handle.shutdown()).await.expect("shutdown");
    within(handle.exited()).await;
}

#[tokio::test]
async fn actor_snapshot_never_carries_executor_message() {
    let handle = spawn_with(
        "r-secret",
        dyn_exec(FailExecutor {
            kind: TaskErrorKind::Failed,
            message: "canary-secret-value",
        }),
    );
    // The submitter does receive the executor message...
    let result = within(handle.run(Task::new("t1", "x"))).await;
    assert!(format!("{result:?}").contains("canary-secret-value"));
    // ...but the published snapshot (Debug + serde) must not.
    let snapshot = wait_state(&handle, RaptorState::Failed).await;
    let rendered = format!(
        "{snapshot:?} {}",
        serde_json::to_string(&snapshot).expect("serializes")
    );
    assert!(!rendered.contains("canary-secret-value"), "{rendered}");
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_no_driver_submit_attach_detach() {
    let handle = RaptorHandle::spawn(RaptorConfig::new("r-none"));
    let rejected = within(handle.submit(Task::new("t1", "x"))).await;
    assert!(
        matches!(rejected, Err(RaptorError::NoDriver)),
        "{rejected:?}"
    );
    assert!(!within(handle.status()).await.expect("status").has_driver);

    let bad = within(handle.attach("drv", " ", dyn_exec(EchoExecutor))).await;
    assert!(matches!(bad, Err(RaptorError::InvalidTab)), "{bad:?}");

    let attached = within(handle.attach("drv", "tab", dyn_exec(EchoExecutor)))
        .await
        .expect("attach");
    assert!(attached.has_driver);
    within(handle.run(Task::new("t2", "ok")))
        .await
        .expect("runs");

    // Poll-based wait so the detach command itself is exercised
    // deterministically (no sleep): detach answers only after applying.
    within(handle.detach()).await.expect("detach");
    assert!(!handle.snapshot().has_driver);
    let rejected = within(handle.submit(Task::new("t3", "x"))).await;
    assert!(
        matches!(rejected, Err(RaptorError::NoDriver)),
        "{rejected:?}"
    );
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_shutdown_drains_queue_and_exits() {
    let gate_tx = gate();
    let handle = spawn_with("r-drain", dyn_exec(GateExecutor::new(gate_tx, false)));
    let running = within(handle.submit(Task::new("t1", "slow")))
        .await
        .expect("t1");
    wait_state(&handle, RaptorState::Busy).await;
    let queued = within(handle.submit(Task::new("t2", "queued")))
        .await
        .expect("t2");

    within(handle.shutdown()).await.expect("shutdown drains");
    within(handle.exited()).await;
    assert_eq!(handle.snapshot().state, RaptorState::Closed);

    let first = within(running.wait()).await;
    assert!(
        matches!(
            first,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::Cancelled,
                ..
            }))
        ),
        "running cancelled by shutdown, got {first:?}"
    );
    let second = within(queued.wait()).await;
    assert!(
        matches!(second, Err(RaptorError::Closed)),
        "queued closed, got {second:?}"
    );

    let late = within(handle.submit(Task::new("t3", "late"))).await;
    assert!(
        matches!(late, Err(RaptorError::Closed)),
        "late submit {late:?}"
    );
}

#[tokio::test]
async fn actor_shutdown_aborts_stubborn_task() {
    let gate_tx = gate();
    let handle = RaptorHandle::spawn(
        RaptorConfig::new("r-stubborn")
            .with_shutdown_timeout(Duration::from_millis(200))
            .with_executor(dyn_exec(GateExecutor::new(gate_tx, true))),
    );
    let task = within(handle.submit(Task::new("t1", "never")))
        .await
        .expect("submit");
    wait_state(&handle, RaptorState::Busy).await;

    within(handle.shutdown()).await.expect("shutdown aborts");
    within(handle.exited()).await;
    assert_eq!(handle.snapshot().state, RaptorState::Closed);
    let result = within(task.wait()).await;
    assert!(
        matches!(
            result,
            Err(RaptorError::Task(TaskError {
                kind: TaskErrorKind::Cancelled,
                ..
            }))
        ),
        "stubborn aborted as cancelled, got {result:?}"
    );
}

#[tokio::test]
async fn actor_concurrent_stress_no_deadlock() {
    let handle = spawn_with("r-stress", dyn_exec(EchoExecutor));
    let mut set = tokio::task::JoinSet::new();
    for index in 0..32 {
        let handle = handle.clone();
        set.spawn(async move {
            // Retry only on typed backpressure; anything else is a failure.
            loop {
                match handle.run(Task::new(format!("t{index}"), "stress")).await {
                    Ok(output) => return output,
                    Err(RaptorError::QueueFull) => {
                        tokio::task::yield_now().await;
                    }
                    Err(error) => panic!("unexpected {error:?}"),
                }
            }
        });
    }
    // Concurrent observers while the stress runs.
    for _ in 0..4 {
        let handle = handle.clone();
        set.spawn(async move {
            let snapshot = handle.status().await.expect("status during stress");
            assert!(!snapshot.raptor_id.is_empty());
            TaskOutput::new("status", "ok")
        });
    }
    let mut done = 0;
    within(async {
        while let Some(joined) = set.join_next().await {
            let output = joined.expect("worker ok");
            assert!(!output.task_id.is_empty());
            done += 1;
        }
    })
    .await;
    assert_eq!(done, 36);
    wait_state(&handle, RaptorState::Ready).await;
    within(handle.shutdown()).await.expect("shutdown");
}

#[tokio::test]
async fn actor_token_hierarchy_without_actor() {
    // Pure token contract (also covered in unit tests): hunt -> raptor ->
    // task, child cancel never propagates upward.
    let hunt = CancellationToken::new();
    let raptor = hunt.child_token();
    let task = raptor.child_token();
    task.cancel();
    assert!(task.is_cancelled());
    assert!(!raptor.is_cancelled());
    assert!(!hunt.is_cancelled());

    let hunt2 = CancellationToken::new();
    let task2 = hunt2.child_token().child_token();
    hunt2.cancel();
    within(task2.cancelled()).await;
}
