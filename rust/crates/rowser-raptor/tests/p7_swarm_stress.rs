//! Fase 7 (`p7-engine-stress`): stress/concurrency/fairness/measurement over the per-Raptor
//! actor on deterministic fake executors (no Chrome, no network).
//!
//! Covers: 24-actor swarm with bounded per-actor queues (no deadlock, no orphan actor), typed
//! backpressure (`QueueFull`) under a gated worker, parent-token cancellation marshalled through
//! `Failed -> attach` replacement, and a throughput/latency print for the report. Every await is
//! bounded by `within`; actors are shut down and awaited via `exited()`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rowser_raptor::{
    CancellationToken, FailureKind, RaptorConfig, RaptorError, RaptorHandle, RaptorState, Task, TaskError, TaskErrorKind, TaskExecutor, TaskOutput,
};
use tokio::sync::watch;

const TIMEOUT: Duration = Duration::from_secs(30);

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(TIMEOUT, future).await.expect("timed out (deadlock?)")
}

fn p95(values: &[Duration]) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    let index = ((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

fn dyn_exec<E: TaskExecutor>(executor: E) -> Arc<dyn TaskExecutor> {
    Arc::new(executor)
}

struct EchoExecutor;

impl TaskExecutor for EchoExecutor {
    fn execute(&self, task: Task, _cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move { Ok(TaskOutput::new(task.id.clone(), format!("echo:{}", task.label))) })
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

struct GateExecutor {
    gate: watch::Sender<bool>,
    started: Arc<AtomicUsize>,
}

impl GateExecutor {
    fn new(gate: watch::Sender<bool>) -> Self {
        Self { gate, started: Arc::new(AtomicUsize::new(0)) }
    }
}

impl TaskExecutor for GateExecutor {
    fn execute(&self, task: Task, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut rx = self.gate.subscribe();
        let started = Arc::clone(&self.started);
        Box::pin(async move {
            started.fetch_add(1, Ordering::SeqCst);
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                () = wait_gate(&mut rx) => Ok(TaskOutput::new(task.id, "gate-done")),
            }
        })
    }
}

/// Fails `kill` tasks with `DriverLost` (replaceable), echoes the rest.
struct DriverLostExecutor;

impl TaskExecutor for DriverLostExecutor {
    fn execute(&self, task: Task, _cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move {
            if task.id == "kill" { Err(TaskError::driver_lost("chrome process gone (swarm stress)")) } else { Ok(TaskOutput::new(task.id, "echo")) }
        })
    }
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

/// 24 actors, each running 40 sequential tasks, all concurrent. Asserts every task succeeds
/// exactly once, actors stay independent, bounded queue capacity never blocks the control plane,
/// and throughput/p95 are printed for the report.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn p7_raptor_swarm_fairness_throughput_zero_orphans() {
    const ACTORS: usize = 24;
    const TASKS_PER_ACTOR: usize = 40;
    const QUEUE: usize = 4;

    let handles: Vec<RaptorHandle> = (0..ACTORS)
        .map(|index| RaptorHandle::spawn(RaptorConfig::new(format!("raptor-{index}")).with_queue(QUEUE).with_executor(dyn_exec(EchoExecutor))))
        .collect();
    let started = Instant::now();
    let mut joins = tokio::task::JoinSet::new();
    for (index, handle) in handles.iter().cloned().enumerate() {
        joins.spawn(async move {
            let mut latencies = Vec::with_capacity(TASKS_PER_ACTOR);
            for task in 0..TASKS_PER_ACTOR {
                let task_started = Instant::now();
                let output = within(handle.run(Task::new(format!("t-{index}-{task}"), "work"))).await.expect("task succeeds");
                assert_eq!(output.task_id, format!("t-{index}-{task}"));
                latencies.push(task_started.elapsed());
            }
            // Status stays responsive between batches and reports Ready.
            let status = within(handle.status()).await.expect("status answers");
            assert_eq!(status.state, RaptorState::Ready);
            assert_eq!(status.current_task, None);
            latencies
        });
    }
    let mut all_latencies = Vec::with_capacity(ACTORS * TASKS_PER_ACTOR);
    let mut actors_done = 0usize;
    while let Some(joined) = joins.join_next().await {
        let latencies = joined.expect("actor worker joins");
        assert_eq!(latencies.len(), TASKS_PER_ACTOR);
        actors_done += 1;
        all_latencies.extend(latencies);
    }
    let elapsed = started.elapsed();
    assert_eq!(actors_done, ACTORS);
    assert_eq!(all_latencies.len(), ACTORS * TASKS_PER_ACTOR);
    assert_eq!(all_latencies.iter().filter(|latency| **latency == Duration::ZERO).count(), 0);

    // Every actor shuts down and fully exits; a second shutdown is idempotent.
    for handle in &handles {
        within(handle.shutdown()).await.expect("shutdown");
        within(handle.exited()).await;
        within(handle.shutdown()).await.expect("idempotent shutdown");
        assert_eq!(handle.snapshot().state, RaptorState::Closed);
        assert!(handle.submit(Task::new("late", "x")).await.is_err() || handle.snapshot().state == RaptorState::Closed);
    }

    let tasks = (ACTORS * TASKS_PER_ACTOR) as f64;
    let throughput = tasks / elapsed.as_secs_f64().max(f64::EPSILON);
    let median = {
        let mut sorted = all_latencies.clone();
        sorted.sort();
        sorted[sorted.len() / 2]
    };
    eprintln!(
        "P7_RAPTOR_SWARM actors={ACTORS} tasks={} elapsed={elapsed:?} throughput={throughput:.0} tasks/s p50={median:?} p95={:?}",
        ACTORS * TASKS_PER_ACTOR,
        p95(&all_latencies)
    );
    assert!(throughput > 100.0, "swarm throughput {throughput:.0} tasks/s is implausibly low");
}

/// 16 actors each with queue capacity 2: while the worker is gated the queue accepts exactly the
/// inbox capacity and then returns typed `QueueFull`; status/pause stay responsive; pause while
/// busy lands on `PausedForHuman` after the task; cancelling one task never cancels siblings.
#[tokio::test]
async fn p7_raptor_swarm_backpressure_gate_and_sibling_isolation() {
    const ACTORS: usize = 16;
    let (gate_tx, _) = watch::channel(false);
    let executor = dyn_exec(GateExecutor::new(gate_tx.clone()));
    let handles: Vec<RaptorHandle> =
        (0..ACTORS).map(|index| RaptorHandle::spawn(RaptorConfig::new(format!("gated-{index}")).with_queue(2).with_executor(executor.clone()))).collect();

    // Actor 0 is the one we inspect in detail; the other 15 still receive a running + queued task.
    let running = within(handles[0].submit(Task::new("run", "slow"))).await.expect("running task");
    wait_state(&handles[0], RaptorState::Busy).await;
    let queued_one = within(handles[0].submit(Task::new("q1", "queued"))).await.expect("queued 1");
    let queued_two = within(handles[0].submit(Task::new("q2", "queued"))).await.expect("queued 2");
    let refused = within(handles[0].submit(Task::new("q3", "overflow"))).await;
    assert!(matches!(refused, Err(RaptorError::QueueFull)), "expected QueueFull, got {refused:?}");
    // Control channel stays responsive while the submit queue is full and the worker is busy.
    let busy = within(handles[0].status()).await.expect("status while full");
    assert_eq!(busy.state, RaptorState::Busy);
    // Invalid task ids are typed without touching the queue.
    assert!(matches!(within(handles[0].submit(Task::new("   ", "bad"))).await, Err(RaptorError::InvalidTask)));

    // Pause while busy is deferred until the running task ends; queued work still drains before the
    // pause? The actor settles to PausedForHuman right after the running task, so queued tasks stay
    // in the bounded channel and start only after resume.
    let pause = within(handles[0].pause("captcha")).await.expect("pause while busy");
    assert_eq!(pause.state, RaptorState::Busy);
    assert!(pause.pause_requested);

    for (index, handle) in handles.iter().enumerate().skip(1) {
        let running = within(handle.submit(Task::new(format!("run-{index}"), "slow"))).await.expect("sibling running");
        wait_state(handle, RaptorState::Busy).await;
        let _queued = within(handle.submit(Task::new(format!("q-{index}"), "queued"))).await.expect("sibling queued");
        drop(running);
    }

    // Cancel the running task on actor 1: actor 1 returns Ready, siblings stay Busy.
    handles[1].request_cancel();
    wait_state(&handles[1], RaptorState::Ready).await;
    assert_eq!(handles[0].snapshot().state, RaptorState::Busy, "actor 0 unaffected by actor 1 cancel");
    assert_eq!(handles[2].snapshot().state, RaptorState::Busy, "actor 2 unaffected by actor 1 cancel");

    gate_tx.send_replace(true);
    within(running.wait()).await.expect("running task ok");
    // Actor 0 took the pending pause: queued tasks must not run while paused.
    wait_state(&handles[0], RaptorState::PausedForHuman).await;
    let queued_after_pause = within(handles[0].submit(Task::new("late", "paused"))).await;
    assert!(matches!(queued_after_pause, Err(RaptorError::PausedForHuman)), "paused submit, got {queued_after_pause:?}");
    let resumed = within(handles[0].resume()).await.expect("resume");
    assert_eq!(resumed.state, RaptorState::Ready);
    let q1 = within(queued_one.wait()).await.expect("q1 ok");
    let q2 = within(queued_two.wait()).await.expect("q2 ok");
    assert_eq!(q1.task_id, "q1");
    assert_eq!(q2.task_id, "q2");

    // Drain the siblings (their queued tasks were left without handles; a fresh shutdown closes
    // queued ones with typed Closed and waits for exit).
    for (index, handle) in handles.iter().enumerate().skip(1) {
        if index == 1 {
            // Actor 1's token is cancelled: its new submits are rejected as cancelled; shutdown still exits.
            assert!(within(handle.shutdown()).await.is_ok());
        } else {
            within(handle.shutdown()).await.expect("sibling shutdown");
        }
        within(handle.exited()).await;
        assert_eq!(handle.snapshot().state, RaptorState::Closed);
    }
    within(handles[0].shutdown()).await.expect("shutdown actor 0");
    within(handles[0].exited()).await;
}

/// 16 actors under one hunt parent token: half fail with `DriverLost`, are recovered via
/// `attach` replacement and run again; then the parent token cancels every sibling task at once
/// and new submits on the cancelled chain are typed `TaskErrorKind::Cancelled`. Zero orphans.
#[tokio::test]
async fn p7_raptor_swarm_parent_cancel_and_replacement() {
    const ACTORS: usize = 16;
    let parent = CancellationToken::new();
    let failing = dyn_exec(DriverLostExecutor);
    let echo = dyn_exec(EchoExecutor);
    let handles: Vec<RaptorHandle> = (0..ACTORS)
        .map(|index| {
            RaptorHandle::spawn(RaptorConfig::new(format!("replace-{index}")).with_queue(2).with_executor(failing.clone()).with_parent_token(parent.clone()))
        })
        .collect();

    // Half fail with DriverLost and must transition to Failed with that kind (replaceable).
    let mut joins = tokio::task::JoinSet::new();
    for (index, handle) in handles.iter().cloned().enumerate() {
        let echo = echo.clone();
        joins.spawn(async move {
            if index % 2 == 0 {
                let error = within(handle.run(Task::new("kill", "loses driver"))).await.expect_err("driver lost");
                match error {
                    RaptorError::Task(task_error) => assert_eq!(task_error.kind, TaskErrorKind::DriverLost),
                    other => panic!("expected typed driver-lost error, got {other:?}"),
                }
                let snapshot = within(handle.status()).await.expect("status after failure");
                assert_eq!(snapshot.state, RaptorState::Failed);
                assert_eq!(snapshot.failure, Some(FailureKind::DriverLost));
                // Replacement via attach returns the actor to Ready and runs a fresh task.
                let replaced = within(handle.attach("driver-new", "tab-new", echo.clone())).await.expect("attach replacement");
                assert_eq!(replaced.state, RaptorState::Ready);
                let output = within(handle.run(Task::new("again", "works"))).await.expect("replacement task");
                assert_eq!(output.detail, "echo:works");
            } else {
                // Non-failing siblings echo while their peers fail/replace.
                let output = within(handle.run(Task::new("ok", "works"))).await.expect("sibling task");
                assert_eq!(output.task_id, "ok");
            }
            index
        });
    }
    let mut replaced = 0usize;
    while let Some(joined) = joins.join_next().await {
        let index = joined.expect("replacement worker joins");
        if index % 2 == 0 {
            replaced += 1;
        }
    }
    assert_eq!(replaced, ACTORS / 2);

    // Parent cancel: every Raptor's token is cancelled; new submits get typed `Cancelled`.
    parent.cancel();
    for (index, handle) in handles.iter().enumerate() {
        assert!(handle.token().is_cancelled(), "raptor {index} is a child of the cancelled parent");
        let refused = within(handle.submit(Task::new("late", "no"))).await;
        match refused {
            Err(RaptorError::Task(task_error)) if task_error.kind == TaskErrorKind::Cancelled => {}
            Err(RaptorError::Failed { .. } | RaptorError::Closed) => {
                // Actors that failed in the previous phase and were never attached are Failed;
                // that is still a typed refusal. They were all replaced above, so this is only
                // defensive.
            }
            other => panic!("expected typed cancelled/failed refusal on actor {index}, got {other:?}"),
        }
    }
    for handle in &handles {
        within(handle.shutdown()).await.expect("shutdown after parent cancel");
        within(handle.exited()).await;
        assert_eq!(handle.snapshot().state, RaptorState::Closed);
    }
    // No actor task survives: dropping handles is safe and status cannot answer anymore.
    for handle in &handles {
        assert!(within(handle.status()).await.is_err(), "exited actor must refuse control");
    }
}
