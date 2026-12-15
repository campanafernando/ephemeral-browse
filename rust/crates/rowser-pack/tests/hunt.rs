//! T1 `rowser-pack hunt`: deterministic fake executors (gates via
//! `watch`, barriers, counters — no fragile sleeps). Every await that
//! could hang is wrapped in a generous timeout so a deadlock fails
//! instead of hanging. No Chrome: scheduling overhead is measured with
//! fake tasks only.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rowser_pack::{
    EventKind, Hunt, HuntMode, HuntStatus, HuntTask, PackLimits, PackScheduler, RaptorFactory,
    RaptorSpec, SimpleRaptorFactory, TaskOutcome,
};
use rowser_raptor::{
    CancellationToken, RaptorConfig, RaptorHandle, Task, TaskError, TaskExecutor, TaskOutput,
};
use tokio::sync::Barrier as TokioBarrier;
use tokio::sync::watch;

const TIMEOUT: Duration = Duration::from_secs(15);
const CANARY: &str = "CANARY-SECRET-DO-NOT-LEAK-9f27";

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(TIMEOUT, future)
        .await
        .expect("timed out (deadlock?)")
}

async fn wait_until(mut cond: impl FnMut() -> bool) {
    within(async move {
        while !cond() {
            tokio::task::yield_now().await;
        }
    })
    .await;
}

fn dyn_exec<E: TaskExecutor>(executor: E) -> Arc<dyn TaskExecutor> {
    Arc::new(executor)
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

/// Tasks named like `bad` fail immediately; everything else waits for a
/// `watch` gate (honouring cancellation) unless the gate starts open.
struct ScriptedExecutor {
    gate: watch::Sender<bool>,
    started: Arc<AtomicUsize>,
}

impl ScriptedExecutor {
    fn new(gate_open: bool) -> Self {
        let (gate, _rx) = watch::channel(gate_open);
        Self {
            gate,
            started: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn open_gate(&self) {
        let _ = self.gate.send(true);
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

impl TaskExecutor for ScriptedExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut gate_rx = self.gate.subscribe();
        let started = Arc::clone(&self.started);
        Box::pin(async move {
            started.fetch_add(1, Ordering::SeqCst);
            if task.id == "bad" {
                return Err(TaskError::failed("boom"));
            }
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                () = wait_gate(&mut gate_rx) => Ok(TaskOutput::new(task.id, "gate-done")),
            }
        })
    }
}

/// Echoes the global CANARY into success detail and failure messages:
/// submitter-facing results may carry it, telemetry must never.
struct CanaryExecutor;

impl TaskExecutor for CanaryExecutor {
    fn execute(
        &self,
        task: Task,
        _cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move {
            if task.id == "bad" {
                Err(TaskError::failed(format!("failure mentioning {CANARY}")))
            } else {
                Ok(TaskOutput::new(
                    task.id.clone(),
                    format!("{} {CANARY}", task.label),
                ))
            }
        })
    }
}

/// Gate executor that also tracks how many executions are inside at once.
struct TrackingGateExecutor {
    gate: watch::Sender<bool>,
    inside: Arc<AtomicUsize>,
    peak_inside: Arc<AtomicUsize>,
}

impl TaskExecutor for TrackingGateExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut gate_rx = self.gate.subscribe();
        let inside = Arc::clone(&self.inside);
        let peak = Arc::clone(&self.peak_inside);
        Box::pin(async move {
            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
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

// --- Counting factory -----------------------------------------------------

struct CountingFactory {
    calls: Arc<AtomicUsize>,
    handles: Arc<Mutex<Vec<RaptorHandle>>>,
    executor: Arc<dyn TaskExecutor>,
}

impl CountingFactory {
    fn new(executor: Arc<dyn TaskExecutor>) -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            handles: Arc::new(Mutex::new(Vec::new())),
            executor,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn handles(&self) -> Vec<RaptorHandle> {
        self.handles.lock().expect("handles mutex").clone()
    }

    async fn assert_all_exited(&self) {
        for handle in self.handles() {
            within(handle.exited()).await;
        }
    }
}

impl RaptorFactory for CountingFactory {
    fn create(
        &self,
        spec: RaptorSpec,
    ) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, rowser_pack::FactoryError>> + Send + '_>>
    {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let handle = RaptorHandle::spawn(
            RaptorConfig::new(spec.raptor_id)
                .with_executor(Arc::clone(&self.executor))
                .with_shutdown_timeout(Duration::from_millis(300))
                .with_parent_token(spec.parent_token),
        );
        self.handles
            .lock()
            .expect("handles mutex")
            .push(handle.clone());
        Box::pin(async move { Ok(handle) })
    }
}

fn scheduler_with(factory: Arc<CountingFactory>, limits: PackLimits) -> PackScheduler {
    let dyn_factory: Arc<dyn RaptorFactory> = factory;
    PackScheduler::new(dyn_factory, limits).expect("scheduler builds")
}

// --- Tests ----------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_barrier_8_synchronizes_and_p95_under_50ms() {
    let limits = PackLimits::new().with_max_raptors(8).with_max_contexts(8);
    let factory: Arc<dyn RaptorFactory> = Arc::new(
        SimpleRaptorFactory::new(dyn_exec(EchoExecutor))
            .with_shutdown_timeout(Duration::from_secs(1)),
    );
    let scheduler = PackScheduler::new(factory, limits).expect("scheduler builds");

    const ROUNDS: usize = 25;
    let mut durations = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let tasks: Vec<HuntTask> = (0..8)
            .map(|index| HuntTask::new(format!("t{index}"), format!("task-{index}")))
            .collect();
        let hunt = Hunt::new(format!("barrier-{round}"), tasks)
            .with_concurrency(8)
            .with_barrier(Arc::new(TokioBarrier::new(8)));
        let started = Instant::now();
        let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
        durations.push(started.elapsed());
        assert_eq!(report.status, HuntStatus::Completed, "{report:?}");
        assert!(report.all_ok(), "{report:?}");
        assert_eq!(report.results.len(), 8);
    }
    durations.sort();
    let p95 = durations[(ROUNDS as f64 * 0.95).ceil() as usize - 1];
    let median = durations[ROUNDS / 2];
    let max = *durations.last().expect("rounds recorded");
    eprintln!(
        "hunt barrier scheduling ({ROUNDS} rounds, 8 fake tasks, no Chrome): \
         median={median:?} p95={p95:?} max={max:?}"
    );
    assert!(
        p95 < Duration::from_millis(50),
        "barrier/scheduling p95 {p95:?} must stay under 50ms"
    );
}

#[tokio::test]
async fn hunt_validation_never_calls_factory() {
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let limits = PackLimits::new().with_max_raptors(2);
    let scheduler = scheduler_with(Arc::clone(&factory), limits);
    let cases: Vec<Hunt> = vec![
        Hunt::new(" ", vec![HuntTask::new("a", "A")]),
        Hunt::new("h", vec![]),
        Hunt::new("h", vec![HuntTask::new(" ", "A")]),
        Hunt::new(
            "h",
            vec![HuntTask::new("a", "A"), HuntTask::new("a", "again")],
        ),
        Hunt::new("h", vec![HuntTask::new("a", "A")]).with_concurrency(0),
        Hunt::new("h", vec![HuntTask::new("a", "A")]).with_concurrency(3),
        Hunt::new("h", vec![HuntTask::new("a", "A")]).with_timeout(Duration::ZERO),
    ];
    for hunt in cases {
        assert!(
            scheduler.run_hunt(hunt).await.is_err(),
            "invalid hunt must be rejected"
        );
    }
    assert_eq!(factory.calls(), 0, "factory untouched on validation error");
}

#[tokio::test]
async fn hunt_collect_all_reports_partial_failures() {
    let executor = Arc::new(ScriptedExecutor::new(true));
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(3));
    let hunt = Hunt::new(
        "collect",
        vec![
            HuntTask::new("ok1", "fine"),
            HuntTask::new("bad", "broken"),
            HuntTask::new("ok2", "fine too"),
        ],
    )
    .with_concurrency(3)
    .with_mode(HuntMode::CollectAll);
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    assert_eq!(report.status, HuntStatus::PartialFailure);
    let oks: Vec<bool> = report.results.iter().map(|r| r.ok).collect();
    assert_eq!(oks, [true, false, true]);
    assert_eq!(report.results[1].outcome, TaskOutcome::Failed);
    assert!(
        report.results[1]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("boom")),
        "{:?}",
        report.results[1]
    );
    assert_eq!(report.ok_count(), 2);
    assert_eq!(factory.calls(), 3);
    factory.assert_all_exited().await;
}

#[tokio::test]
async fn hunt_fail_fast_cancels_siblings_and_spawns_nothing_more() {
    let executor = Arc::new(ScriptedExecutor::new(false));
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(4));
    let hunt = Hunt::new(
        "failfast",
        vec![
            HuntTask::new("bad", "broken"),
            HuntTask::new("slow1", "waits"),
            HuntTask::new("slow2", "never spawns"),
            HuntTask::new("slow3", "never spawns either"),
        ],
    )
    .with_concurrency(2)
    .with_mode(HuntMode::FailFast);
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    assert_eq!(report.status, HuntStatus::FailedFast, "{report:?}");
    assert_eq!(report.results[0].outcome, TaskOutcome::Failed);
    assert_eq!(report.results[1].outcome, TaskOutcome::Cancelled);
    assert_eq!(report.results[2].outcome, TaskOutcome::NotRun);
    assert_eq!(report.results[3].outcome, TaskOutcome::NotRun);
    assert_eq!(factory.calls(), 2, "nothing spawns after fail-fast");
    factory.assert_all_exited().await;
}

#[tokio::test]
async fn hunt_timeout_cancels_and_drains_without_zombies() {
    let executor = Arc::new(ScriptedExecutor::new(false));
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(3));
    let hunt = Hunt::new(
        "timeout",
        vec![
            HuntTask::new("slow1", "waits"),
            HuntTask::new("slow2", "waits"),
            HuntTask::new("slow3", "waits"),
        ],
    )
    .with_concurrency(3)
    .with_timeout(Duration::from_millis(250));
    let report = within(scheduler.run_hunt(hunt))
        .await
        .expect("hunt returns after timeout");
    assert_eq!(report.status, HuntStatus::TimedOut, "{report:?}");
    assert!(
        report
            .results
            .iter()
            .all(|r| r.outcome == TaskOutcome::Cancelled && !r.ok),
        "{report:?}"
    );
    factory.assert_all_exited().await;
    let snapshot = scheduler.limiters().snapshot();
    assert_eq!(snapshot.raptors.active, 0);
    assert_eq!(snapshot.contexts.active, 0);
    assert_eq!(snapshot.cdp_inflight.active, 0);
}

#[tokio::test]
async fn hunt_parent_cancel_drains_children() {
    let executor = Arc::new(ScriptedExecutor::new(false));
    let started = Arc::clone(&executor.started);
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = Arc::new(scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(3),
    ));
    let parent = CancellationToken::new();
    let hunt = Hunt::new(
        "parent-cancel",
        vec![
            HuntTask::new("slow1", "waits"),
            HuntTask::new("slow2", "waits"),
            HuntTask::new("slow3", "waits"),
        ],
    )
    .with_concurrency(3);
    let spawned_scheduler = Arc::clone(&scheduler);
    let spawned_parent = parent.clone();
    let hunt_task = tokio::spawn(async move {
        spawned_scheduler
            .run_hunt_with_token(hunt, spawned_parent)
            .await
    });
    wait_until(|| started.load(Ordering::SeqCst) >= 3).await;
    parent.cancel();
    let report = within(hunt_task)
        .await
        .expect("hunt task joins")
        .expect("hunt runs");
    assert_eq!(report.status, HuntStatus::Cancelled, "{report:?}");
    assert!(
        report
            .results
            .iter()
            .all(|r| r.outcome == TaskOutcome::Cancelled),
        "{report:?}"
    );
    factory.assert_all_exited().await;
    assert_eq!(scheduler.limiters().snapshot().raptors.active, 0);
}

#[tokio::test]
async fn hunt_scheduler_shutdown_cancels_root_and_children() {
    let executor = Arc::new(ScriptedExecutor::new(false));
    let started = Arc::clone(&executor.started);
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = Arc::new(scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(2),
    ));
    let hunt = Hunt::new(
        "root-cancel",
        vec![
            HuntTask::new("slow1", "waits"),
            HuntTask::new("slow2", "waits"),
        ],
    )
    .with_concurrency(2);
    let spawned_scheduler = Arc::clone(&scheduler);
    let hunt_task = tokio::spawn(async move { spawned_scheduler.run_hunt(hunt).await });
    wait_until(|| started.load(Ordering::SeqCst) >= 2).await;
    scheduler.shutdown().await;
    let report = within(hunt_task)
        .await
        .expect("hunt task joins")
        .expect("hunt runs");
    assert_eq!(report.status, HuntStatus::Cancelled, "{report:?}");
    factory.assert_all_exited().await;

    // Future hunts under a cancelled root return cancelled reports
    // without touching the factory.
    let calls_before = factory.calls();
    let late = Hunt::new("late", vec![HuntTask::new("x", "never")]);
    let late_report = within(scheduler.run_hunt(late))
        .await
        .expect("late hunt returns a report");
    assert_eq!(late_report.status, HuntStatus::Cancelled);
    assert_eq!(late_report.results[0].outcome, TaskOutcome::Cancelled);
    assert_eq!(factory.calls(), calls_before);
}

#[tokio::test]
async fn hunt_limits_respected_while_gated() {
    let executor = Arc::new(ScriptedExecutor::new(false));
    let started = Arc::clone(&executor.started);
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(2).with_max_contexts(2),
    );
    let limiters = scheduler.limiters();
    let hunt = Hunt::new(
        "limits",
        vec![
            HuntTask::new("slow1", "waits"),
            HuntTask::new("slow2", "waits"),
            HuntTask::new("slow3", "waits"),
            HuntTask::new("slow4", "waits"),
        ],
    )
    .with_concurrency(2);
    let spawned = Arc::new(scheduler);
    let runner = Arc::clone(&spawned);
    let hunt_task = tokio::spawn(async move { runner.run_hunt(hunt).await });
    wait_until(|| started.load(Ordering::SeqCst) >= 2 && limiters.snapshot().contexts.active == 2)
        .await;
    let mid = limiters.snapshot();
    assert_eq!(mid.raptors.active, 2);
    assert_eq!(mid.raptors.peak, 2);
    assert_eq!(mid.contexts.active, 2);
    assert_eq!(mid.contexts.peak, 2);
    assert_eq!(factory.calls(), 2);
    executor.open_gate();
    let report = within(hunt_task)
        .await
        .expect("hunt task joins")
        .expect("hunt runs");
    assert!(report.all_ok(), "{report:?}");
    assert_eq!(factory.calls(), 4);
    let after = limiters.snapshot();
    assert_eq!(after.raptors.active, 0);
    assert_eq!(after.contexts.active, 0);
    assert!(after.raptors.peak <= 2 && after.contexts.peak <= 2);
    factory.assert_all_exited().await;
}

#[tokio::test]
async fn hunt_cdp_limit_serializes_execution() {
    let (gate, _rx) = watch::channel(false);
    let inside = Arc::new(AtomicUsize::new(0));
    let peak_inside = Arc::new(AtomicUsize::new(0));
    let executor = dyn_exec(TrackingGateExecutor {
        gate: gate.clone(),
        inside: Arc::clone(&inside),
        peak_inside: Arc::clone(&peak_inside),
    });
    let limiters = Arc::new(
        rowser_pack::PackLimiters::new(
            PackLimits::new()
                .with_max_raptors(4)
                .with_max_contexts(4)
                .with_max_cdp_inflight(1),
        )
        .expect("limiters build"),
    );
    let factory: Arc<dyn RaptorFactory> = Arc::new(
        SimpleRaptorFactory::new(executor)
            .with_limiters(Arc::clone(&limiters))
            .with_shutdown_timeout(Duration::from_millis(300)),
    );
    let scheduler = PackScheduler::with_limiters(factory, Arc::clone(&limiters));
    let hunt = Hunt::new(
        "cdp-limit",
        vec![
            HuntTask::new("slow1", "waits"),
            HuntTask::new("slow2", "waits"),
            HuntTask::new("slow3", "waits"),
        ],
    )
    .with_concurrency(3);
    let runner = Arc::new(scheduler);
    let task_runner = Arc::clone(&runner);
    let hunt_task = tokio::spawn(async move { task_runner.run_hunt(hunt).await });
    wait_until(|| inside.load(Ordering::SeqCst) >= 1).await;
    // Give the other two every chance to sneak in: they must queue on
    // the CDP semaphore instead.
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
    assert_eq!(peak_inside.load(Ordering::SeqCst), 1, "cdp limit holds");
    assert_eq!(limiters.snapshot().cdp_inflight.peak, 1);
    assert!(limiters.snapshot().cdp_inflight.waiting >= 1);
    let _ = gate.send(true);
    let report = within(hunt_task)
        .await
        .expect("hunt task joins")
        .expect("hunt runs");
    assert!(report.all_ok(), "{report:?}");
    assert_eq!(limiters.snapshot().cdp_inflight.active, 0);
    assert_eq!(peak_inside.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn hunt_backpressure_bounds_inflight_and_factory_calls() {
    let executor = Arc::new(ScriptedExecutor::new(false));
    let factory = Arc::new(CountingFactory::new(Arc::clone(&executor) as _));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(5));
    let tasks: Vec<HuntTask> = (0..5)
        .map(|index| HuntTask::new(format!("slow{index}"), "waits"))
        .collect();
    let hunt = Hunt::new("backpressure", tasks).with_concurrency(2);
    let runner = Arc::new(scheduler);
    let hunt_runner = Arc::clone(&runner);
    let hunt_task = tokio::spawn(async move { hunt_runner.run_hunt(hunt).await });
    wait_until(|| factory.calls() >= 2).await;
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
    assert_eq!(factory.calls(), 2, "only concurrency-many tasks spawn");
    executor.open_gate();
    let report = within(hunt_task)
        .await
        .expect("hunt task joins")
        .expect("hunt runs");
    assert!(report.all_ok(), "{report:?}");
    assert_eq!(factory.calls(), 5);
}

#[tokio::test]
async fn hunt_stress_32_without_deadlock() {
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(8).with_max_contexts(8),
    );
    let tasks: Vec<HuntTask> = (0..32)
        .map(|index| HuntTask::new(format!("t{index}"), format!("task-{index}")))
        .collect();
    let hunt = Hunt::new("stress", tasks).with_concurrency(8);
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    assert_eq!(report.status, HuntStatus::Completed, "{report:?}");
    assert!(report.all_ok());
    assert_eq!(report.results.len(), 32);
    assert_eq!(factory.calls(), 32);
    let snapshot = scheduler.limiters().snapshot();
    assert_eq!(snapshot.raptors.active, 0);
    assert_eq!(snapshot.contexts.active, 0);
    assert!(snapshot.raptors.peak <= 8);
}

#[tokio::test]
async fn hunt_telemetry_ids_present_and_secret_absent() {
    let (telemetry, sink) = rowser_pack::Telemetry::in_memory();
    let factory = Arc::new(CountingFactory::new(dyn_exec(CanaryExecutor)));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(3))
        .with_telemetry(Arc::clone(&telemetry));
    let hunt = Hunt::new(
        "hunt-tel",
        vec![
            HuntTask::new("t-ok", "canary-label").with_context("ctx-1", "target-1"),
            HuntTask::new("bad", "canary-label").with_context("ctx-1", "target-2"),
            HuntTask::new("t-ok2", "plain"),
        ],
    )
    .with_concurrency(3);
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    // Submitter-facing results DO carry executor detail/errors...
    assert!(
        report.results[0]
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains(CANARY))
    );
    assert!(
        report.results[1]
            .error
            .as_deref()
            .is_some_and(|error| error.contains(CANARY))
    );
    // ...telemetry must never.
    let events = sink.events();
    let json = serde_json::to_string(&events).expect("events serialize");
    assert!(
        !json.contains(CANARY),
        "secret leaked into telemetry: {json}"
    );
    assert!(json.contains("\"hunt_id\":\"hunt-tel\""), "{json}");
    assert!(json.contains("\"raptor_id\":\"hunt-tel-t-ok\""), "{json}");
    assert!(json.contains("\"task_id\":\"t-ok\""), "{json}");
    assert!(json.contains("\"browser_context_id\":\"ctx-1\""), "{json}");
    assert!(json.contains("\"target_id\":\"target-1\""), "{json}");
    assert!(events.iter().any(|e| e.kind == EventKind::HuntStarted));
    assert!(events.iter().any(|e| e.kind == EventKind::RaptorCreated));
    assert!(
        events
            .iter()
            .any(|e| e.kind == EventKind::TaskFinished && e.outcome.as_deref() == Some("failed"))
    );
    let counters = telemetry.snapshot();
    assert_eq!(counters.hunts_started, 1);
    assert_eq!(counters.hunts_finished, 1);
    assert_eq!(counters.tasks_started, 3);
    assert_eq!(counters.tasks_completed, 2);
    assert_eq!(counters.tasks_failed, 1);
    assert_eq!(counters.raptors_created, 3);
    assert_eq!(counters.raptors_shutdown, 3);
}
