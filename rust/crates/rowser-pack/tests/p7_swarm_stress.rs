//! Fase 7 (`p7-engine-stress`): stress/measurement over the Pack/Hunt scheduler on deterministic
//! fake executors (no Chrome, no network).
//!
//! Covers: 96-task throughput + 16-way barrier latency, CollectAll/FailFast/backpressure under
//! bounded concurrency, independent PackLimiters, metadata-only telemetry under load (canary never
//! reaches a span), zero orphan actors/permits, and (feature `fail`) a short soak + multi-victim
//! supervisor replacement wave.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rowser_pack::{
    EventKind, FactoryError, Hunt, HuntMode, HuntStatus, HuntTask, PackLimiters, PackLimits, PackScheduler, RaptorFactory, RaptorSpec, SimpleRaptorFactory,
    TaskOutcome, Telemetry,
};
use rowser_raptor::{CancellationToken, RaptorConfig, RaptorHandle, Task, TaskError, TaskExecutor, TaskOutput};
use tokio::sync::{Barrier, watch};

const TIMEOUT: Duration = Duration::from_secs(30);
const CANARY: &str = "CANARY-P7-PACK-SECRET-5c1f";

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

fn dyn_exec<E: TaskExecutor>(executor: E) -> Arc<dyn TaskExecutor> {
    Arc::new(executor)
}

struct EchoExecutor;

impl TaskExecutor for EchoExecutor {
    fn execute(&self, task: Task, _cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move { Ok(TaskOutput::new(task.id, "echo")) })
    }
}

/// Echoes the canary into submitter-facing output and errors; telemetry must never see it.
struct CanaryExecutor;

impl TaskExecutor for CanaryExecutor {
    fn execute(&self, task: Task, _cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move {
            if task.id.starts_with("bad") {
                Err(TaskError::failed(format!("failure mentioning {CANARY}")))
            } else {
                Ok(TaskOutput::new(task.id, format!("{CANARY} {}", task.label)))
            }
        })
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

struct ScriptedExecutor {
    gate: watch::Sender<bool>,
    started: Arc<AtomicUsize>,
}

impl ScriptedExecutor {
    fn new(gate_open: bool) -> Self {
        let (gate, _rx) = watch::channel(gate_open);
        Self { gate, started: Arc::new(AtomicUsize::new(0)) }
    }
    fn open(&self) {
        let _ = self.gate.send(true);
    }
}

impl TaskExecutor for ScriptedExecutor {
    fn execute(&self, task: Task, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut rx = self.gate.subscribe();
        let started = Arc::clone(&self.started);
        Box::pin(async move {
            started.fetch_add(1, Ordering::SeqCst);
            if task.id.starts_with("bad") {
                return Err(TaskError::failed("boom"));
            }
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                () = wait_gate(&mut rx) => Ok(TaskOutput::new(task.id, "gate-done")),
            }
        })
    }
}

struct CountingFactory {
    calls: Arc<AtomicUsize>,
    handles: Arc<Mutex<Vec<RaptorHandle>>>,
    executor: Arc<dyn TaskExecutor>,
}

impl CountingFactory {
    fn new(executor: Arc<dyn TaskExecutor>) -> Self {
        Self { calls: Arc::new(AtomicUsize::new(0)), handles: Arc::new(Mutex::new(Vec::new())), executor }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    async fn assert_all_exited(&self) {
        self.drain_exited().await;
    }

    /// Await exit of every recorded handle and forget them so the soak loop does not retain one
    /// handle per task (harness retention, not scheduler retention).
    async fn drain_exited(&self) {
        let handles = std::mem::take(&mut *self.handles.lock().expect("handles mutex"));
        for handle in handles {
            within(handle.exited()).await;
        }
    }
}

impl RaptorFactory for CountingFactory {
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

fn scheduler_with(factory: Arc<CountingFactory>, limits: PackLimits) -> PackScheduler {
    let dyn_factory: Arc<dyn RaptorFactory> = factory;
    PackScheduler::new(dyn_factory, limits).expect("scheduler builds")
}

fn assert_permits_drained(scheduler: &PackScheduler) {
    let snapshot = scheduler.limiters().snapshot();
    assert_eq!(snapshot.raptors.active, 0, "raptor permit leak");
    assert_eq!(snapshot.contexts.active, 0, "context permit leak");
    assert_eq!(snapshot.cdp_inflight.active, 0, "cdp permit leak");
}

/// 96 tasks over 12 concurrency: throughput print, status report, all permits drained, every
/// actor shut down. Then a 16-way barrier across 12 rounds measures synchronization overhead.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn p7_pack_swarm_throughput_and_barrier() {
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(12).with_max_contexts(12).with_max_cdp_inflight(64));
    let tasks: Vec<HuntTask> =
        (0..96).map(|index| HuntTask::new(format!("t{index}"), format!("task-{index}")).with_context("ctx", format!("target-{index}"))).collect();
    let hunt = Hunt::new("p7-throughput", tasks).with_concurrency(12);
    let started = Instant::now();
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    let elapsed = started.elapsed();
    assert_eq!(report.status, HuntStatus::Completed, "{report:?}");
    assert!(report.all_ok(), "{report:?}");
    assert_eq!(report.results.len(), 96);
    assert_eq!(factory.calls(), 96);
    let snapshot = scheduler.limiters().snapshot();
    assert!(snapshot.raptors.peak <= 12 && snapshot.raptors.peak >= 1, "{snapshot:?}");
    assert_eq!(snapshot.cdp_inflight.peak, 0, "no CDP limiter wired in this factory");
    assert_permits_drained(&scheduler);
    factory.assert_all_exited().await;
    let throughput = 96.0 / elapsed.as_secs_f64().max(f64::EPSILON);
    eprintln!("P7_PACK_THROUGHPUT tasks=96 concurrency=12 elapsed={elapsed:?} throughput={throughput:.0} tasks/s report_ms={}", report.duration_ms);
    assert!(throughput > 50.0, "pack throughput {throughput:.0} tasks/s is implausibly low");

    // Barrier: SimpleRaptorFactory wraps spec.barrier into BarrierExecutor automatically.
    let barrier_factory: Arc<dyn RaptorFactory> = Arc::new(SimpleRaptorFactory::new(dyn_exec(EchoExecutor)).with_shutdown_timeout(Duration::from_millis(300)));
    let barrier_scheduler = PackScheduler::new(barrier_factory, PackLimits::new().with_max_raptors(16).with_max_contexts(16)).expect("barrier scheduler");
    const ROUNDS: usize = 12;
    let mut durations = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let tasks: Vec<HuntTask> = (0..16).map(|index| HuntTask::new(format!("b{index}"), format!("task-{index}"))).collect();
        let hunt = Hunt::new(format!("p7-barrier-{round}"), tasks).with_concurrency(16).with_barrier(Arc::new(Barrier::new(16)));
        let started = Instant::now();
        let report = within(barrier_scheduler.run_hunt(hunt)).await.expect("barrier hunt runs");
        durations.push(started.elapsed());
        assert!(report.all_ok(), "{report:?}");
    }
    durations.sort();
    let p95 = durations[(ROUNDS as f64 * 0.95).ceil() as usize - 1];
    let median = durations[ROUNDS / 2];
    eprintln!("P7_PACK_BARRIER rounds={ROUNDS} tasks=16 median={median:?} p95={p95:?} max={:?}", durations[ROUNDS - 1]);
    assert!(p95 < Duration::from_millis(250), "barrier p95 {p95:?} exceeded 250ms");
    assert_permits_drained(&barrier_scheduler);
}

/// CollectAll partial failures, FailFast cancellation, backpressure bound (20 gated tasks,
/// concurrency 5), independent limiters, and a metadata-only telemetry storm with a canary.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn p7_pack_swarm_failfast_backpressure_limits_and_telemetry_canary() {
    // CollectAll: 3 failures among 12, siblings keep going, order preserved.
    let collect_exec = Arc::new(ScriptedExecutor::new(true));
    let collect_factory = Arc::new(CountingFactory::new(Arc::clone(&collect_exec) as _));
    let collect_scheduler = scheduler_with(Arc::clone(&collect_factory), PackLimits::new().with_max_raptors(6).with_max_contexts(6));
    let tasks: Vec<HuntTask> = (0..12)
        .map(|index| if index % 4 == 1 { HuntTask::new(format!("bad{index}"), "broken") } else { HuntTask::new(format!("ok{index}"), "fine") })
        .collect();
    let report =
        within(collect_scheduler.run_hunt(Hunt::new("p7-collect", tasks).with_concurrency(6).with_mode(HuntMode::CollectAll))).await.expect("collect all");
    assert_eq!(report.status, HuntStatus::PartialFailure, "{report:?}");
    assert_eq!(report.ok_count(), 9);
    assert_eq!(report.failed_count(), 3);
    for result in &report.results {
        let expected_ok = !result.task_id.starts_with("bad");
        assert_eq!(result.ok, expected_ok, "{result:?}");
        assert_eq!(result.outcome, if expected_ok { TaskOutcome::Ok } else { TaskOutcome::Failed });
    }
    assert_permits_drained(&collect_scheduler);
    collect_factory.assert_all_exited().await;

    // FailFast: bad fails immediately, 3 started siblings cancel, remaining 8 never spawn.
    let fail_exec = Arc::new(ScriptedExecutor::new(false));
    let started = Arc::clone(&fail_exec.started);
    let fail_factory = Arc::new(CountingFactory::new(Arc::clone(&fail_exec) as _));
    let fail_scheduler = scheduler_with(Arc::clone(&fail_factory), PackLimits::new().with_max_raptors(4).with_max_contexts(4));
    let mut tasks = vec![HuntTask::new("bad", "broken")];
    for index in 1..12 {
        tasks.push(HuntTask::new(format!("slow{index}"), "waits"));
    }
    let report = within(fail_scheduler.run_hunt(Hunt::new("p7-failfast", tasks).with_concurrency(4).with_mode(HuntMode::FailFast))).await.expect("fail fast");
    assert_eq!(report.status, HuntStatus::FailedFast, "{report:?}");
    assert_eq!(report.results[0].outcome, TaskOutcome::Failed);
    assert!(report.results[1..4].iter().all(|result| result.outcome == TaskOutcome::Cancelled), "{report:?}");
    assert!(report.results[4..].iter().all(|result| result.outcome == TaskOutcome::NotRun), "{report:?}");
    assert_eq!(fail_factory.calls(), 4, "exactly concurrency-many tasks spawned before fail-fast");
    assert!(started.load(Ordering::SeqCst) <= 4);
    assert_permits_drained(&fail_scheduler);
    fail_factory.assert_all_exited().await;

    // Backpressure: 20 gated tasks with concurrency 5 never spawn more than 5 live Raptors.
    let bp_exec = Arc::new(ScriptedExecutor::new(false));
    let bp_started = Arc::clone(&bp_exec.started);
    let bp_factory = Arc::new(CountingFactory::new(Arc::clone(&bp_exec) as _));
    let bp_scheduler = Arc::new(scheduler_with(Arc::clone(&bp_factory), PackLimits::new().with_max_raptors(5).with_max_contexts(5)));
    let tasks: Vec<HuntTask> = (0..20).map(|index| HuntTask::new(format!("slow{index}"), "waits")).collect();
    let runner = Arc::clone(&bp_scheduler);
    let hunt_task = tokio::spawn(async move { runner.run_hunt(Hunt::new("p7-bp", tasks).with_concurrency(5)).await });
    wait_until(|| bp_started.load(Ordering::SeqCst) >= 5).await;
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
    assert_eq!(bp_factory.calls(), 5, "only concurrency-many Raptors spawn while gated");
    assert!(bp_scheduler.limiters().snapshot().raptors.peak <= 5);
    bp_exec.open();
    let report = within(hunt_task).await.expect("bp task joins").expect("bp hunt runs");
    assert!(report.all_ok(), "{report:?}");
    assert_eq!(bp_factory.calls(), 20);
    assert_permits_drained(&bp_scheduler);
    bp_factory.assert_all_exited().await;

    // Independent semaphores: exhausting raptors leaves contexts/cdp free; cancellation releases.
    let limiters = PackLimiters::new(PackLimits::new().with_max_raptors(1).with_max_contexts(1).with_max_cdp_inflight(1)).expect("limiters");
    let _raptor = limiters.try_acquire_raptor().expect("raptor slot");
    assert!(matches!(limiters.try_acquire_raptor(), Err(rowser_pack::LimitError::Full { .. })));
    let context = limiters.try_acquire_context().expect("context independent");
    let cdp = limiters.try_acquire_cdp().expect("cdp independent");
    drop(context);
    drop(cdp);
    let cancel = CancellationToken::new();
    let waiter_cancel = cancel.clone();
    let waiting_limiters = limiters.clone();
    let waiter = tokio::spawn(async move {
        let result = waiting_limiters.acquire_raptor(&waiter_cancel).await;
        assert!(matches!(result, Err(rowser_pack::LimitError::Cancelled)));
    });
    wait_until(|| limiters.snapshot().raptors.waiting > 0).await;
    cancel.cancel();
    within(waiter).await.expect("waiter joins");
    assert_eq!(limiters.snapshot().raptors.active, 1);
    assert_eq!(limiters.snapshot().raptors.waiting, 0);
    drop(_raptor);
    assert_eq!(limiters.snapshot().raptors.active, 0);

    // Telemetry storm: 60 tasks with canary output/errors; zero canary or free-text in spans.
    let (telemetry, sink) = Telemetry::in_memory();
    let tel_factory = Arc::new(CountingFactory::new(dyn_exec(CanaryExecutor)));
    let tel_scheduler =
        scheduler_with(Arc::clone(&tel_factory), PackLimits::new().with_max_raptors(6).with_max_contexts(6)).with_telemetry(Arc::clone(&telemetry));
    let tasks: Vec<HuntTask> = (0..60)
        .map(|index| HuntTask::new(format!("{}t{index}", if index % 10 == 0 { "bad" } else { "" }), CANARY).with_context("ctx", format!("target-{index}")))
        .collect();
    let report = within(tel_scheduler.run_hunt(Hunt::new("p7-telemetry-storm", tasks).with_concurrency(6))).await.expect("telemetry storm");
    assert!(report.results.iter().any(|result| result.ok));
    assert!(report.results.iter().any(|result| !result.ok));
    let events = sink.events();
    assert!(events.len() >= 60 * 3, "expected lifecycle spans, got {} events", events.len());
    let json = serde_json::to_string(&events).expect("events serialize");
    assert!(!json.contains(CANARY), "canary leaked into telemetry: {json}");
    assert!(!json.contains("echo") && !json.contains("failure mentioning"), "free-text leaked into telemetry: {json}");
    assert!(events.iter().any(|event| event.kind == EventKind::HuntStarted));
    assert!(events.iter().any(|event| event.kind == EventKind::TaskFinished));
    assert!(events.iter().any(|event| event.kind == EventKind::RaptorShutdown));
    let snapshot = telemetry.snapshot();
    assert_eq!(snapshot.hunts_started, 1);
    assert_eq!(snapshot.hunts_finished, 1);
    assert_eq!(snapshot.tasks_started, 60);
    assert_eq!(snapshot.raptors_created, 60);
    assert_eq!(snapshot.raptors_shutdown, 60);
    assert_permits_drained(&tel_scheduler);
    tel_factory.assert_all_exited().await;
}

#[cfg(feature = "fail")]
fn soak_seconds() -> u64 {
    std::env::var("P7_SOAK_SECONDS").ok().and_then(|value| value.trim().parse::<u64>().ok()).filter(|seconds| *seconds > 0).unwrap_or(1)
}

#[cfg(feature = "fail")]
fn status_value(status: &str, key: &str) -> Option<u64> {
    status.lines().find_map(|line| line.strip_prefix(key).and_then(|rest| rest.split_whitespace().next()).and_then(|number| number.parse().ok()))
}

#[cfg(feature = "fail")]
fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().as_deref().and_then(|status| status_value(status, "VmRSS:")).unwrap_or(0)
}

#[cfg(feature = "fail")]
fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd").map(|entries| entries.count()).unwrap_or(0)
}

#[cfg(feature = "fail")]
fn thread_count() -> usize {
    std::fs::read_to_string("/proc/self/status").ok().as_deref().and_then(|status| status_value(status, "Threads:")).unwrap_or(0) as usize
}

/// Feature `fail`: short soak (default 1 s, `P7_SOAK_SECONDS`) with resource flatness checks, then
/// a 32-task supervisor wave where four victims lose their driver and are each replaced once.
#[cfg(feature = "fail")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn p7_pack_soak_and_supervisor_replacement_wave() {
    use rowser_pack::{FailpointRegistry, ReplacementPolicy, run_supervised};

    // Warmup (~1.5 s of hunts, matching tests/soak.rs): runtime pools and allocator arenas reach
    // their plateau before the baseline sample, otherwise the measurement mostly records arena growth.
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(Arc::clone(&factory), PackLimits::new().with_max_raptors(8).with_max_contexts(8));
    let warmup_deadline = Instant::now() + Duration::from_millis(1500);
    let mut warmup = 0usize;
    while Instant::now() < warmup_deadline {
        let tasks: Vec<HuntTask> = (0..8).map(|index| HuntTask::new(format!("w{index}"), "warmup")).collect();
        let report = within(scheduler.run_hunt(Hunt::new(format!("p7-soak-w-{warmup}"), tasks).with_concurrency(4))).await.expect("warmup hunt");
        assert!(report.all_ok());
        warmup += 1;
        factory.drain_exited().await;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    factory.assert_all_exited().await;
    let before = (rss_kb(), fd_count(), thread_count());
    let seconds = soak_seconds();
    let started = Instant::now();
    let mut hunts = 0usize;
    let mut tasks_done = 0usize;
    while started.elapsed() < Duration::from_secs(seconds) {
        let tasks: Vec<HuntTask> = (0..8).map(|index| HuntTask::new(format!("s{index}"), "soak")).collect();
        let report = within(scheduler.run_hunt(Hunt::new(format!("p7-soak-{hunts}"), tasks).with_concurrency(4))).await.expect("soak hunt");
        assert!(report.all_ok(), "soak hunt must stay green: {report:?}");
        tasks_done += report.results.len();
        hunts += 1;
        factory.drain_exited().await;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let elapsed = started.elapsed();
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
    let after = (rss_kb(), fd_count(), thread_count());
    let rss_delta = after.0 as i64 - before.0 as i64;
    let rss_allowed = (8 * 1024).max(before.0 / 10) as i64;
    eprintln!(
        "P7_PACK_SOAK seconds={seconds} elapsed={elapsed:?} hunts={hunts} tasks={tasks_done} rss_kb={}->{} delta={rss_delta} fds={}->{} threads={}->{}",
        before.0, after.0, before.1, after.1, before.2, after.2
    );
    assert!(hunts >= 1);
    assert!(after.1 <= before.1 + 4, "fd growth {} -> {}", before.1, after.1);
    assert!(after.2 <= before.2 + 2, "thread growth {} -> {}", before.2, after.2);
    assert!(rss_delta <= rss_allowed, "rss grew {rss_delta} kB (allowed +{rss_allowed})");

    // Supervisor wave: 32 tasks, 4 victims named victim-i lose their driver once; each must be
    // replaced on a fresh Raptor and finish Ok; siblings unaffected; zero orphan actors/permits.
    let failpoints = Arc::new(FailpointRegistry::new());
    for victim in 0..4 {
        failpoints.kill_driver_for_task(format!("victim-{victim}"));
    }
    let wave_factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let dyn_factory: Arc<dyn RaptorFactory> = wave_factory.clone();
    let wave_scheduler = PackScheduler::new(dyn_factory, PackLimits::new().with_max_raptors(8).with_max_contexts(8))
        .expect("wave scheduler")
        .with_failpoints(Arc::clone(&failpoints));
    let tasks: Vec<HuntTask> = (0..32)
        .map(|index| {
            let id = if index % 8 == 3 { format!("victim-{}", index / 8) } else { format!("ok-{index}") };
            HuntTask::new(id, "wave")
        })
        .collect();
    let hunt = Hunt::new("p7-supervisor-wave", tasks).with_concurrency(8).with_mode(HuntMode::CollectAll);
    let supervised = within(run_supervised(&wave_scheduler, hunt, ReplacementPolicy::default())).await.expect("supervised hunt returns");
    assert_eq!(failpoints.driver_kills_fired(), 4, "four armed victims fired");
    assert_eq!(supervised.replacements, 4, "each victim recovered on a fresh Raptor");
    assert_eq!(supervised.replacement_attempts, 4);
    assert_eq!(supervised.report.status, HuntStatus::Completed, "{:?}", supervised.report);
    assert!(supervised.report.all_ok(), "{:?}", supervised.report);
    assert_eq!(supervised.report.results.len(), 32);
    assert_eq!(wave_factory.calls(), 32 + 4, "one fresh factory call per victim replacement");
    for result in &supervised.report.results {
        if result.task_id.starts_with("victim-") {
            assert!(result.detail.as_deref().is_some_and(|detail| detail.contains("replaced raptor")), "{result:?}");
        }
    }
    wave_factory.assert_all_exited().await;
    assert_permits_drained(&wave_scheduler);
    let snapshot = wave_scheduler.limiters().snapshot();
    assert!(snapshot.raptors.peak <= 8, "{snapshot:?}");
    eprintln!(
        "P7_PACK_SUPERVISOR tasks=32 victims=4 replacements={} factory_calls={} permits_active={}",
        supervised.replacements,
        wave_factory.calls(),
        snapshot.raptors.active
    );
}
