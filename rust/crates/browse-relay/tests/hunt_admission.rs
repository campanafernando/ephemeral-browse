//! Hunt admission (`rowse::AdmissionController` wiring): fake, no-Chrome tests for the
//! relay-wide Raptor budget, the bounded wait queue, typed refusals and env limits.
//!
//! Every test builds its own [`AdmissionController`], so nothing here depends on the
//! process environment or on another test's in-flight hunts.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use browse_relay::rowse;
use rowser_pack::{AdmissionController, AdmissionError, AdmissionLimits, FactoryError, RaptorFactory, RaptorSpec};
use rowser_raptor::{CancellationToken, RaptorConfig, RaptorHandle, Task, TaskError, TaskExecutor, TaskOutput};
use serde_json::json;
use tokio::sync::watch;

const TIMEOUT: Duration = Duration::from_secs(20);

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(TIMEOUT, future).await.expect("timed out (deadlock?)")
}

async fn wait_until(mut cond: impl FnMut() -> bool) {
    within(async move {
        while !cond() {
            tokio::task::yield_now().await;
        }
    })
    .await;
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

/// Gated executor: every task waits for the shared gate (cancel-aware) and succeeds.
struct GatedExecutor {
    gate: watch::Sender<bool>,
    inside: Arc<AtomicUsize>,
}

impl TaskExecutor for GatedExecutor {
    fn execute(&self, task: Task, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut gate_rx = self.gate.subscribe();
        let inside = Arc::clone(&self.inside);
        Box::pin(async move {
            inside.fetch_add(1, Ordering::SeqCst);
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                () = wait_gate(&mut gate_rx) => Ok(TaskOutput::new(task.id, "gate-done")),
            };
            inside.fetch_sub(1, Ordering::SeqCst);
            result
        })
    }
}

/// Factory over the gated executor; counts Raptor creation (a refused hunt must not call it).
struct FakeFactory {
    gate: watch::Sender<bool>,
    calls: Arc<AtomicUsize>,
    handles: Arc<Mutex<Vec<RaptorHandle>>>,
    executor: Arc<dyn TaskExecutor>,
    inside: Arc<AtomicUsize>,
}

impl FakeFactory {
    /// A factory whose tasks stay gated until [`FakeFactory::open`].
    fn gated() -> Arc<Self> {
        let (gate, _rx) = watch::channel(false);
        let inside = Arc::new(AtomicUsize::new(0));
        let executor = Arc::new(GatedExecutor { gate: gate.clone(), inside: Arc::clone(&inside) });
        Arc::new(Self { gate, calls: Arc::new(AtomicUsize::new(0)), handles: Arc::new(Mutex::new(Vec::new())), executor, inside })
    }

    fn open(&self) {
        let _ = self.gate.send(true);
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    async fn assert_all_exited(&self) {
        let handles: Vec<RaptorHandle> = self.handles.lock().expect("handles mutex").clone();
        for handle in handles {
            within(handle.exited()).await;
        }
    }
}

impl RaptorFactory for FakeFactory {
    fn create(&self, spec: RaptorSpec) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, FactoryError>> + Send + '_>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let handle = RaptorHandle::spawn(
            RaptorConfig::new(spec.raptor_id)
                .with_executor(Arc::clone(&self.executor))
                .with_shutdown_timeout(Duration::from_millis(300))
                .with_parent_token(spec.parent_token),
        );
        self.handles.lock().expect("handles mutex").push(handle.clone());
        Box::pin(async move { Ok(handle) })
    }
}

fn gate(max_in_flight: usize, max_waiters: usize) -> AdmissionController {
    AdmissionController::new(AdmissionLimits { max_in_flight, max_waiters }).expect("valid admission limits")
}

fn request(tasks: &[&str], concurrency: usize) -> rowse::HuntRequest {
    let task_values: Vec<serde_json::Value> = tasks.iter().map(|id| json!({ "id": id })).collect();
    rowse::parse_hunt_args(&json!({ "tasks": task_values, "concurrency": concurrency, "timeoutSeconds": 30 })).expect("valid hunt")
}

// ---------------------------------------------------------------------------
// Fake scheduler through the real admitted runner (no Chrome, no relay)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admitted_hunts_are_bounded_and_overload_is_refused_typed() {
    let admission = gate(2, 0);
    let first_factory = FakeFactory::gated();
    let first_dyn: Arc<dyn RaptorFactory> = first_factory.clone();
    let runner_admission = admission.clone();
    let runner =
        tokio::spawn(async move { rowse::run_hunt_request_admitted(request(&["a", "b"], 2), first_dyn, &runner_admission, CancellationToken::new()).await });
    wait_until(|| first_factory.inside.load(Ordering::SeqCst) == 2).await;
    assert_eq!(admission.snapshot().in_flight, 2);

    // Second hunt while the budget is fully held and no queue is allowed: typed refusal
    // before any Raptor (factory) call.
    let second_factory = FakeFactory::gated();
    let second_dyn: Arc<dyn RaptorFactory> = second_factory.clone();
    let refused = rowse::run_hunt_request_admitted(request(&["c"], 1), second_dyn, &admission, CancellationToken::new()).await;
    let error = refused.expect_err("a saturated admission gate must refuse the hunt");
    assert!(error.to_string().contains("hunt refused: admission busy"), "{error}");
    assert_eq!(second_factory.calls(), 0, "a refused hunt never creates a Raptor");

    first_factory.open();
    let value = within(runner).await.expect("hunt joins").expect("first hunt runs");
    assert_eq!(value["status"], "completed", "{value}");
    first_factory.assert_all_exited().await;
    let snapshot = admission.snapshot();
    assert_eq!(snapshot.in_flight, 0);
    assert_eq!(snapshot.waiters, 0);
    assert_eq!(snapshot.peak, 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admitted_hunt_waits_within_the_bounded_queue_then_runs() {
    let admission = gate(1, 1);
    let first_factory = FakeFactory::gated();
    let first_dyn: Arc<dyn RaptorFactory> = first_factory.clone();
    let runner_admission = admission.clone();
    let runner =
        tokio::spawn(async move { rowse::run_hunt_request_admitted(request(&["a"], 1), first_dyn, &runner_admission, CancellationToken::new()).await });
    wait_until(|| first_factory.inside.load(Ordering::SeqCst) == 1).await;

    // One hunt may queue; it spawns nothing while waiting.
    let second_factory = FakeFactory::gated();
    let second_dyn: Arc<dyn RaptorFactory> = second_factory.clone();
    let queued_admission = admission.clone();
    let queued =
        tokio::spawn(async move { rowse::run_hunt_request_admitted(request(&["b"], 1), second_dyn, &queued_admission, CancellationToken::new()).await });
    wait_until(|| admission.snapshot().waiters == 1).await;
    assert_eq!(second_factory.calls(), 0, "a queued hunt has not spawned its Raptor yet");

    // The queue is now full: a third hunt is refused.
    let third_factory = FakeFactory::gated();
    let third_dyn: Arc<dyn RaptorFactory> = third_factory.clone();
    let error =
        rowse::run_hunt_request_admitted(request(&["c"], 1), third_dyn, &admission, CancellationToken::new()).await.expect_err("the bounded queue is full");
    assert!(error.to_string().contains("hunt refused: admission busy"), "{error}");

    first_factory.open();
    within(runner).await.expect("first joins").expect("first runs");
    // The queued hunt is admitted after the first releases its slot and holds the slot
    // until its own gate opens.
    wait_until(|| second_factory.inside.load(Ordering::SeqCst) == 1).await;
    assert_eq!(second_factory.calls(), 1);
    assert_eq!(third_factory.calls(), 0);
    assert_eq!(admission.snapshot().in_flight, 1);
    assert_eq!(admission.snapshot().waiters, 0);
    second_factory.open();
    within(queued).await.expect("queued joins").expect("queued runs");
    second_factory.assert_all_exited().await;
    assert_eq!(admission.snapshot().in_flight, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admitted_hunt_larger_than_capacity_is_refused_before_spawning() {
    let admission = gate(1, 1);
    let factory = FakeFactory::gated();
    let dyn_factory: Arc<dyn RaptorFactory> = factory.clone();
    let error = rowse::run_hunt_request_admitted(request(&["a", "b"], 2), dyn_factory, &admission, CancellationToken::new())
        .await
        .expect_err("2 slots can never fit a 1-slot gate");
    assert!(error.to_string().contains("hunt refused: admission request of 2 slots exceeds the capacity of 1"), "{error}");
    assert_eq!(factory.calls(), 0);
    assert_eq!(admission.snapshot().in_flight, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admitted_queue_wait_is_cancelled_by_the_parent_token() {
    let admission = gate(1, 1);
    let first_factory = FakeFactory::gated();
    let first_dyn: Arc<dyn RaptorFactory> = first_factory.clone();
    let runner_admission = admission.clone();
    let runner =
        tokio::spawn(async move { rowse::run_hunt_request_admitted(request(&["a"], 1), first_dyn, &runner_admission, CancellationToken::new()).await });
    wait_until(|| first_factory.inside.load(Ordering::SeqCst) == 1).await;

    let second_factory = FakeFactory::gated();
    let second_dyn: Arc<dyn RaptorFactory> = second_factory.clone();
    let parent = CancellationToken::new();
    let child_parent = parent.clone();
    let queued_admission = admission.clone();
    let queued = tokio::spawn(async move { rowse::run_hunt_request_admitted(request(&["b"], 1), second_dyn, &queued_admission, child_parent).await });
    wait_until(|| admission.snapshot().waiters == 1).await;
    parent.cancel();
    let error = within(queued).await.expect("queued joins").expect_err("a cancelled queue wait refuses the hunt");
    assert!(error.to_string().contains("hunt refused: admission wait cancelled"), "{error}");
    assert_eq!(second_factory.calls(), 0, "a hunt cancelled in the queue never spawns");
    assert_eq!(admission.snapshot().waiters, 0);

    first_factory.open();
    within(runner).await.expect("first joins").expect("first runs");
    first_factory.assert_all_exited().await;
}

#[test]
fn admission_error_limits_are_typed() {
    let admission = gate(2, 0);
    let _two = admission.try_admit(2).expect("two slots");
    match admission.try_admit(1) {
        Err(AdmissionError::Busy { max_in_flight: 2, max_waiters: 0 }) => {}
        other => panic!("expected typed Busy, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Env-configurable limits (child process: the environment is set by the parent)
// ---------------------------------------------------------------------------

const ENV_PROBE: &str = "BROWSE_HUNT_ENV_PROBE";

#[test]
fn hunt_env_limits_are_clamped_and_defaulted() {
    if std::env::var(ENV_PROBE).as_deref() == Ok("1") {
        // Parent set: MAX_RAPTORS=4, MAX_INFLIGHT=99 (clamped to 8), MAX_QUEUE=0.
        assert_eq!(rowse::hunt_max_raptors(), 4);
        let limits = rowse::hunt_limits();
        assert_eq!((limits.max_raptors, limits.max_contexts, limits.max_cdp_inflight), (4, 4, 4));
        let admission = rowse::hunt_admission_limits();
        assert_eq!((admission.max_in_flight, admission.max_waiters), (8, 0));
        return;
    }
    if std::env::var(ENV_PROBE).as_deref() == Ok("2") {
        // Parent set every override empty/unparsable: defaults, nothing panics.
        assert_eq!(rowse::hunt_max_raptors(), rowse::MAX_HUNT_TASKS);
        let limits = rowse::hunt_limits();
        assert_eq!(
            (limits.max_raptors, limits.max_contexts, limits.max_cdp_inflight),
            (rowse::MAX_HUNT_TASKS, rowse::MAX_HUNT_TASKS, rowse::MAX_HUNT_CONCURRENCY)
        );
        let admission = rowse::hunt_admission_limits();
        assert_eq!((admission.max_in_flight, admission.max_waiters), (rowse::DEFAULT_HUNT_MAX_RAPTORS, rowse::DEFAULT_HUNT_MAX_QUEUE));
        return;
    }
    run_self(
        "hunt_env_limits_are_clamped_and_defaulted",
        "1",
        &[("OPENCODE_BROWSER_HUNT_MAX_RAPTORS", "4"), ("OPENCODE_BROWSER_HUNT_MAX_INFLIGHT", "99"), ("OPENCODE_BROWSER_HUNT_MAX_QUEUE", "0")],
    );
    run_self(
        "hunt_env_limits_are_clamped_and_defaulted",
        "2",
        &[("OPENCODE_BROWSER_HUNT_MAX_RAPTORS", "not-a-number"), ("OPENCODE_BROWSER_HUNT_MAX_INFLIGHT", ""), ("OPENCODE_BROWSER_HUNT_MAX_QUEUE", "-1")],
    );
}

/// Re-runs this exact test in a child process with `probe` and `env` set (the environment
/// is process-global, so each configuration gets its own process).
fn run_self(test: &str, probe: &str, env: &[(&str, &str)]) {
    let exe = std::env::current_exe().expect("the test binary path");
    let mut command = std::process::Command::new(exe);
    command.arg("--exact").arg(test).arg("--nocapture").arg("--test-threads=1").env(ENV_PROBE, probe);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the {probe} probe failed:\n{combined}");
}
