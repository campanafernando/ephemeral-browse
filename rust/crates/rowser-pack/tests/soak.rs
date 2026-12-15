//! P1-12: soak + failpoints (feature `fail` only).
//!
//! Soak duration is configurable: `SOAK_SECONDS` (default 3 s for CI);
//! `SOAK_FULL=1` runs the full 3600 s soak manually — that 1 h run is
//! **not** executed by CI and was not executed for this report unless
//! the log line at the end of the soak test says otherwise:
//!
//! ```sh
//! SOAK_FULL=1 cargo test -p rowser-pack --features fail --test soak \
//!   soak_short_run_resources_flat --locked -- --test-threads=1 --nocapture
//! ```
//!
//! (with `SOAK_SECONDS` taking precedence over `SOAK_FULL` when set).
//! The soak drives fake-executor hunts (no Chrome) and tracks RSS, fds,
//! threads and zombie children before/after; real-Chrome crash and
//! 100-target lifecycle behaviour live in `browse-cdp`'s
//! `tests/context_lifecycle.rs`.

#![cfg(feature = "fail")]

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rowser_pack::{
    FactoryError, FailpointRegistry, Hunt, HuntMode, HuntStatus, HuntTask, PackLimits,
    PackScheduler, RaptorFactory, RaptorSpec, ReplacementPolicy, TaskOutcome, run_supervised,
};
use rowser_raptor::{
    CancellationToken, FailureKind, RaptorConfig, RaptorError, RaptorHandle, RaptorState, Task,
    TaskError, TaskErrorKind, TaskExecutor, TaskOutput,
};
use tokio::sync::watch;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Allowed fd growth across the soak (runtime warmup is excluded by
/// sampling after a warmup hunt; small slack for driver bookkeeping).
const FD_TOLERANCE: usize = 4;
/// Allowed thread growth across the soak.
const THREAD_TOLERANCE: usize = 2;
/// Allowed RSS growth across the soak: `max(8 MiB, 10% of baseline)`.
const RSS_TOLERANCE_KB: u64 = 8 * 1024;

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(TIMEOUT, future)
        .await
        .expect("timed out (deadlock?)")
}

// --- executors -------------------------------------------------------------

struct EchoExecutor;

impl TaskExecutor for EchoExecutor {
    fn execute(
        &self,
        task: Task,
        _cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move { Ok(TaskOutput::new(task.id, "echo")) })
    }
}

/// Task `kill` loses its driver; everything else echoes. Used by the
/// actor-level `attach` replacement test.
struct DriverLostExecutor;

impl TaskExecutor for DriverLostExecutor {
    fn execute(
        &self,
        task: Task,
        _cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        Box::pin(async move {
            if task.id == "kill" {
                Err(TaskError::driver_lost("chrome process gone (failpoint)"))
            } else {
                Ok(TaskOutput::new(task.id, "echo"))
            }
        })
    }
}

/// Waits for a gate (honouring cancellation); used to prove FailFast
/// cancels a busy sibling while the failpoint victim fails at once.
struct GateExecutor {
    gate: watch::Sender<bool>,
}

impl TaskExecutor for GateExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut gate_rx = self.gate.subscribe();
        Box::pin(async move {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                () = async {
                    loop {
                        if *gate_rx.borrow() { break; }
                        if gate_rx.changed().await.is_err() { break; }
                    }
                } => Ok(TaskOutput::new(task.id, "gate-done")),
            }
        })
    }
}

fn dyn_exec<E: TaskExecutor>(executor: E) -> Arc<dyn TaskExecutor> {
    Arc::new(executor)
}

// --- counting factory --------------------------------------------------------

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

    async fn assert_all_exited(&self) {
        let handles = self.handles.lock().expect("handles mutex").clone();
        for handle in handles {
            within(handle.exited()).await;
        }
    }

    /// Await exit of every recorded handle, then forget them (the soak
    /// loop would otherwise retain one handle per task forever, which
    /// is test-harness retention, not scheduler retention).
    async fn drain_exited(&self) {
        let handles = std::mem::take(&mut *self.handles.lock().expect("handles mutex"));
        for handle in handles {
            within(handle.exited()).await;
        }
    }
}

impl RaptorFactory for CountingFactory {
    fn create(
        &self,
        spec: RaptorSpec,
    ) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, FactoryError>> + Send + '_>> {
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

fn scheduler_with(
    factory: Arc<CountingFactory>,
    limits: PackLimits,
    failpoints: Option<Arc<FailpointRegistry>>,
) -> PackScheduler {
    let dyn_factory: Arc<dyn RaptorFactory> = factory;
    let scheduler = PackScheduler::new(dyn_factory, limits).expect("scheduler builds");
    match failpoints {
        Some(failpoints) => scheduler.with_failpoints(failpoints),
        None => scheduler,
    }
}

fn assert_permits_drained(scheduler: &PackScheduler) {
    let snapshot = scheduler.limiters().snapshot();
    assert_eq!(snapshot.raptors.active, 0, "raptor permit leak");
    assert_eq!(snapshot.contexts.active, 0, "context permit leak");
    assert_eq!(snapshot.cdp_inflight.active, 0, "cdp permit leak");
}

// --- failpoint tests ---------------------------------------------------------

#[tokio::test]
async fn failpoint_factory_failure_fails_one_task_siblings_continue() {
    let failpoints = Arc::new(FailpointRegistry::new());
    failpoints.fail_factory_on_call(2);
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(3),
        Some(Arc::clone(&failpoints)),
    );
    // Concurrency 1 makes factory call order deterministic: a=1, b=2, c=3.
    let hunt = Hunt::new(
        "factory-fail",
        vec![
            HuntTask::new("a", "A"),
            HuntTask::new("b", "B"),
            HuntTask::new("c", "C"),
        ],
    )
    .with_concurrency(1)
    .with_mode(HuntMode::CollectAll);
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    assert_eq!(report.status, HuntStatus::PartialFailure, "{report:?}");
    assert!(report.results[0].ok && report.results[2].ok, "{report:?}");
    assert_eq!(report.results[1].outcome, TaskOutcome::Failed);
    assert!(
        report.results[1]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("factory")),
        "{:?}",
        report.results[1]
    );
    assert_eq!(failpoints.factory_calls(), 3);
    // The failed creation never reached the real factory.
    assert_eq!(factory.calls(), 2);
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
}

#[tokio::test]
async fn failpoint_task_failure_reports_failed_siblings_ok() {
    let failpoints = Arc::new(FailpointRegistry::new());
    failpoints.fail_task("bad");
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(3),
        Some(Arc::clone(&failpoints)),
    );
    let hunt = Hunt::new(
        "task-fail",
        vec![
            HuntTask::new("ok1", "fine"),
            HuntTask::new("bad", "broken"),
            HuntTask::new("ok2", "fine too"),
        ],
    )
    .with_concurrency(3)
    .with_mode(HuntMode::CollectAll);
    let report = within(scheduler.run_hunt(hunt)).await.expect("hunt runs");
    assert_eq!(report.status, HuntStatus::PartialFailure, "{report:?}");
    assert!(report.results[0].ok && report.results[2].ok, "{report:?}");
    assert_eq!(report.results[1].outcome, TaskOutcome::Failed);
    assert!(
        report.results[1]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("task_failed")),
        "{:?}",
        report.results[1]
    );
    assert_eq!(failpoints.task_fails_fired(), 1);
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
}

#[tokio::test]
async fn driver_lost_mid_hunt_fails_task_then_supervisor_replaces_raptor() {
    let failpoints = Arc::new(FailpointRegistry::new());
    failpoints.kill_driver_for_task("victim");
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(3),
        Some(Arc::clone(&failpoints)),
    );

    // Without supervision the killed Raptor's task reports Failed with
    // a driver_lost error; siblings are unaffected (CollectAll).
    let hunt = Hunt::new(
        "crash",
        vec![
            HuntTask::new("ok1", "fine"),
            HuntTask::new("victim", "loses its driver"),
            HuntTask::new("ok2", "fine too"),
        ],
    )
    .with_concurrency(3)
    .with_mode(HuntMode::CollectAll);
    let unsupervised = within(run_supervised(
        &scheduler,
        hunt,
        ReplacementPolicy {
            max_replacements_per_task: 0,
        },
    ))
    .await
    .expect("supervised run returns");
    assert_eq!(unsupervised.replacements, 0);
    assert_eq!(unsupervised.report.status, HuntStatus::PartialFailure);
    assert!(unsupervised.report.results[0].ok && unsupervised.report.results[2].ok);
    assert_eq!(unsupervised.report.results[1].outcome, TaskOutcome::Failed);
    assert!(
        unsupervised.report.results[1]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("driver_lost")),
        "{:?}",
        unsupervised.report.results[1]
    );
    assert_eq!(failpoints.driver_kills_fired(), 1);
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);

    // Re-arm the same one-shot kill: the supervisor must replace the
    // Raptor (fresh factory call) and the retried task must succeed.
    failpoints.kill_driver_for_task("victim");
    let hunt = Hunt::new(
        "crash-fixed",
        vec![
            HuntTask::new("ok1", "fine"),
            HuntTask::new("victim", "loses its driver"),
            HuntTask::new("ok2", "fine too"),
        ],
    )
    .with_concurrency(3)
    .with_mode(HuntMode::CollectAll);
    let supervised = within(run_supervised(
        &scheduler,
        hunt,
        ReplacementPolicy::default(),
    ))
    .await
    .expect("supervised run returns");
    assert_eq!(supervised.replacements, 1);
    assert_eq!(supervised.replacement_attempts, 1);
    assert_eq!(
        supervised.report.status,
        HuntStatus::Completed,
        "{:?}",
        supervised.report
    );
    assert!(supervised.report.all_ok(), "{:?}", supervised.report);
    assert!(
        supervised.report.results[1]
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("replaced raptor")),
        "{:?}",
        supervised.report.results[1]
    );
    // 3 (first hunt) + 3 + 1 replacement factory-side creations.
    assert_eq!(factory.calls(), 7);
    assert_eq!(failpoints.driver_kills_fired(), 2);
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
}

#[tokio::test]
async fn failpoint_fail_fast_cancels_siblings_and_supervisor_never_replaces() {
    let (gate, _rx) = watch::channel(false);
    let failpoints = Arc::new(FailpointRegistry::new());
    failpoints.kill_driver_for_task("victim");
    let factory = Arc::new(CountingFactory::new(dyn_exec(GateExecutor { gate })));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(3),
        Some(Arc::clone(&failpoints)),
    );
    let hunt = Hunt::new(
        "failfast-crash",
        vec![
            HuntTask::new("victim", "loses its driver"),
            HuntTask::new("slow", "waits at the gate"),
            HuntTask::new("never", "never spawns"),
        ],
    )
    .with_concurrency(2)
    .with_mode(HuntMode::FailFast);
    let supervised = within(run_supervised(
        &scheduler,
        hunt,
        ReplacementPolicy::default(),
    ))
    .await
    .expect("supervised run returns");
    // FailFast contract: no replacement; the failure stands.
    assert_eq!(supervised.replacements, 0);
    assert_eq!(supervised.replacement_attempts, 0);
    assert_eq!(
        supervised.report.status,
        HuntStatus::FailedFast,
        "{:?}",
        supervised.report
    );
    assert_eq!(supervised.report.results[0].outcome, TaskOutcome::Failed);
    assert!(
        supervised.report.results[0]
            .error
            .as_deref()
            .is_some_and(|error| error.contains("driver_lost")),
        "{:?}",
        supervised.report.results[0]
    );
    assert_eq!(supervised.report.results[1].outcome, TaskOutcome::Cancelled);
    assert_eq!(supervised.report.results[2].outcome, TaskOutcome::NotRun);
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
}

#[tokio::test]
async fn supervisor_exhaustion_keeps_failed_and_releases_permits() {
    let failpoints = Arc::new(FailpointRegistry::new());
    // First hunt creation and the replacement attempt both fail.
    failpoints.fail_factory_on_call(1);
    failpoints.fail_factory_on_call(2);
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(1),
        Some(Arc::clone(&failpoints)),
    );
    let hunt = Hunt::new("hopeless", vec![HuntTask::new("only", "no luck")])
        .with_concurrency(1)
        .with_mode(HuntMode::CollectAll);
    let supervised = within(run_supervised(
        &scheduler,
        hunt,
        ReplacementPolicy::default(),
    ))
    .await
    .expect("supervised run returns");
    assert_eq!(supervised.replacements, 0);
    assert_eq!(supervised.replacement_attempts, 1);
    assert_eq!(supervised.report.status, HuntStatus::PartialFailure);
    assert_eq!(supervised.report.results[0].outcome, TaskOutcome::Failed);
    assert_eq!(factory.calls(), 0, "every creation was failpointed");
    assert_eq!(failpoints.factory_calls(), 2);
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
}

#[tokio::test]
async fn actor_driver_lost_goes_failed_then_attach_replacement_recovers() {
    let handle = RaptorHandle::spawn(
        RaptorConfig::new("actor-crash")
            .with_executor(dyn_exec(DriverLostExecutor))
            .with_shutdown_timeout(Duration::from_millis(300)),
    );
    let error = within(handle.run(Task::new("kill", "dies")))
        .await
        .expect_err("driver-lost task must fail");
    match &error {
        RaptorError::Task(task_error) => {
            assert_eq!(task_error.kind, TaskErrorKind::DriverLost);
        }
        other => panic!("expected task driver-lost error, got {other:?}"),
    }
    let snapshot = within(handle.status()).await.expect("status answers");
    assert_eq!(snapshot.state, RaptorState::Failed);
    assert_eq!(snapshot.failure, Some(FailureKind::DriverLost));

    // Replacement path: attach a fresh executor -> Ready -> task runs.
    let snapshot = within(handle.attach("driver-2", "tab-2", dyn_exec(EchoExecutor)))
        .await
        .expect("attach replaces the dead driver");
    assert_eq!(snapshot.state, RaptorState::Ready);
    let output = within(handle.run(Task::new("again", "works")))
        .await
        .expect("replacement raptor runs");
    assert_eq!(output.detail, "echo");
    within(handle.shutdown()).await.expect("shutdown");
    within(handle.exited()).await;
}

// --- soak --------------------------------------------------------------------

fn soak_seconds() -> u64 {
    if let Ok(value) = std::env::var("SOAK_SECONDS")
        && let Ok(seconds) = value.trim().parse::<u64>()
        && seconds > 0
    {
        return seconds;
    }
    if std::env::var("SOAK_FULL").is_ok_and(|value| value == "1") {
        3600
    } else {
        3
    }
}

#[derive(Debug, Clone, Copy)]
struct ResourceSample {
    rss_kb: u64,
    fds: usize,
    threads: usize,
    zombie_children: usize,
}

fn status_value(status: &str, key: &str) -> Option<u64> {
    status.lines().find_map(|line| {
        line.strip_prefix(key)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|number| number.parse().ok())
    })
}

fn linux_status() -> Option<String> {
    std::fs::read_to_string("/proc/self/status").ok()
}

fn rss_kb() -> u64 {
    linux_status()
        .as_deref()
        .and_then(|status| status_value(status, "VmRSS:"))
        .unwrap_or(0)
}

fn thread_count() -> usize {
    linux_status()
        .as_deref()
        .and_then(|status| status_value(status, "Threads:"))
        .unwrap_or(0) as usize
}

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .map(|entries| entries.count())
        .unwrap_or(0)
}

fn zombie_children() -> usize {
    let me = std::process::id().to_string();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return 0;
    };
    let mut zombies = 0;
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_none_or(|name| name.parse::<u32>().is_err())
        {
            continue;
        }
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let state_zombie = status
            .lines()
            .find(|line| line.starts_with("State:"))
            .is_some_and(|line| line.split_whitespace().nth(1) == Some("Z"));
        let mine = status
            .lines()
            .find(|line| line.starts_with("PPid:"))
            .is_some_and(|line| line.split_whitespace().nth(1) == Some(me.as_str()));
        if state_zombie && mine {
            zombies += 1;
        }
    }
    zombies
}

fn sample() -> ResourceSample {
    ResourceSample {
        rss_kb: rss_kb(),
        fds: fd_count(),
        threads: thread_count(),
        zombie_children: zombie_children(),
    }
}

async fn run_echo_hunt(
    scheduler: &PackScheduler,
    factory: &CountingFactory,
    hunt_id: &str,
) -> usize {
    let tasks: Vec<HuntTask> = (0..8)
        .map(|index| HuntTask::new(format!("t{index}"), format!("soak-{index}")))
        .collect();
    let hunt = Hunt::new(hunt_id.to_string(), tasks).with_concurrency(4);
    let report = within(scheduler.run_hunt(hunt))
        .await
        .expect("soak hunt runs");
    assert!(report.all_ok(), "soak hunt must stay green: {report:?}");
    factory.drain_exited().await;
    report.results.len()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn soak_short_run_resources_flat() {
    let seconds = soak_seconds();
    let factory = Arc::new(CountingFactory::new(dyn_exec(EchoExecutor)));
    let scheduler = scheduler_with(
        Arc::clone(&factory),
        PackLimits::new().with_max_raptors(8).with_max_contexts(8),
        None,
    );

    // Warmup (~1.5 s of hunts): runtime pools and allocator arenas
    // must reach their plateau before the baseline sample, otherwise
    // the measurement mostly records glibc arena growth, not a leak.
    let warmup_deadline = Instant::now() + Duration::from_millis(1500);
    let mut warmup_hunts = 0usize;
    while Instant::now() < warmup_deadline {
        let _ = run_echo_hunt(&scheduler, &factory, &format!("soak-warmup-{warmup_hunts}")).await;
        warmup_hunts += 1;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let before = sample();
    let factory_calls_before = factory.calls();

    let started = Instant::now();
    let deadline = started + Duration::from_secs(seconds);
    let mut hunts = 0usize;
    let mut tasks_done = 0usize;
    let mut rss_series: Vec<(u64, u64)> = vec![(0, before.rss_kb)];
    let mut last_sample = Instant::now();
    while Instant::now() < deadline {
        tasks_done += run_echo_hunt(&scheduler, &factory, &format!("soak-{hunts}")).await;
        hunts += 1;
        if last_sample.elapsed() >= Duration::from_millis(250) {
            rss_series.push((started.elapsed().as_millis() as u64, rss_kb()));
            last_sample = Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    eprintln!("soak warmup_hunts={warmup_hunts} rss_series_ms_kb={rss_series:?}");
    let elapsed = started.elapsed();
    factory.assert_all_exited().await;
    assert_permits_drained(&scheduler);
    let after = sample();

    let rss_delta_kb = after.rss_kb as i64 - before.rss_kb as i64;
    let rss_slope_kb_per_sec = if elapsed.as_secs_f64() > 0.0 {
        rss_delta_kb as f64 / elapsed.as_secs_f64()
    } else {
        0.0
    };
    let rss_allowed_kb = RSS_TOLERANCE_KB.max(before.rss_kb / 10);
    eprintln!(
        "soak: requested={seconds}s elapsed={elapsed:?} hunts={hunts} tasks={tasks_done} \
         factory_calls_delta={} rss_kb {}->{} (delta {rss_delta_kb}, slope {rss_slope_kb_per_sec:.1} kB/s, \
         allowed +{rss_allowed_kb}) fds {}->{} threads {}->{} zombie_children {}->{}",
        factory.calls() - factory_calls_before,
        before.rss_kb,
        after.rss_kb,
        before.fds,
        after.fds,
        before.threads,
        after.threads,
        before.zombie_children,
        after.zombie_children,
    );

    assert!(hunts >= 1, "soak must run at least one hunt");
    assert_eq!(after.zombie_children, 0, "zombie child processes leaked");
    assert!(
        after.fds <= before.fds + FD_TOLERANCE,
        "fds grew {} -> {} (tolerance +{FD_TOLERANCE})",
        before.fds,
        after.fds
    );
    assert!(
        after.threads <= before.threads + THREAD_TOLERANCE,
        "threads grew {} -> {} (tolerance +{THREAD_TOLERANCE})",
        before.threads,
        after.threads
    );
    assert!(
        rss_delta_kb <= rss_allowed_kb as i64,
        "rss grew by {rss_delta_kb} kB (allowed +{rss_allowed_kb} kB; before={}, after={})",
        before.rss_kb,
        after.rss_kb
    );
}
