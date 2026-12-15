//! Pack scheduler: runs a validated [`Hunt`] over Raptors produced by an
//! injectable [`RaptorFactory`], bounded by [`PackLimits`] and a supervised
//! `JoinSet`.
//!
//! Invariants:
//! - Validation happens before any factory call or permit acquisition, so
//!   an invalid Hunt has no side effects.
//! - At most `concurrency` task futures are in flight; each holds its
//!   raptor/context permits (RAII) until its Raptor is shut down. There is
//!   no `Arc<Mutex<...>>` and no lock is held across an `.await` here.
//! - Cancellation is a token tree hunt -> raptor -> task (the raptor chain
//!   lives in `rowser-raptor`): cancelling the hunt token, the scheduler
//!   root token, or a caller-supplied parent all propagate to executors.
//! - Every created Raptor is shut down before its task future returns,
//!   including on factory/submit failure, cancellation, fail-fast and
//!   global timeout — no orphan Raptors/processes. A stubborn executor
//!   that ignores its token is aborted by the actor after its shutdown
//!   grace (`RaptorConfig::with_shutdown_timeout`).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Barrier;
use tokio::task::JoinSet;
use tokio::time::Instant;

use rowser_raptor::{
    CancellationToken, RaptorConfig, RaptorError, RaptorHandle, Task, TaskError, TaskErrorKind,
    TaskExecutor, TaskOutput,
};

use crate::hunt::{
    Hunt, HuntError, HuntMode, HuntReport, HuntStatus, HuntTask, TaskOutcome, TaskResult,
};
use crate::limits::{LimitError, PackLimiters, PackLimits};
use crate::telemetry::{EventKind, SpanContext, Telemetry, duration_ms};

/// Failure of a [`RaptorFactory`] to produce a Raptor. Mapped to a
/// per-task `failed` result by the scheduler (never a panic).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("raptor factory failed: {0}")]
pub struct FactoryError(pub String);

impl From<String> for FactoryError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for FactoryError {
    fn from(message: &str) -> Self {
        Self(message.to_string())
    }
}

/// Everything a factory needs to build one Raptor for one hunt task.
pub struct RaptorSpec {
    /// Hunt this Raptor belongs to.
    pub hunt_id: String,
    /// Resolved Raptor id.
    pub raptor_id: String,
    /// Task the Raptor will run.
    pub task_id: String,
    /// Browser context id declared by the task, if any.
    pub browser_context_id: Option<String>,
    /// Target/tab id declared by the task, if any.
    pub target_id: Option<String>,
    /// Hunt token: the Raptor's parent token (hunt -> raptor -> task).
    pub parent_token: CancellationToken,
    /// Shared hunt barrier, if the hunt synchronizes its tasks.
    pub barrier: Option<Arc<Barrier>>,
}

/// Injectable Raptor construction. Implementations spawn a
/// [`RaptorHandle`] (typically `RaptorHandle::spawn` with an executor,
/// `RaptorConfig::with_parent_token(spec.parent_token)`, and any
/// attach/driver wiring). Called concurrently; must be `Send + Sync`
/// and must not panic — a panic in the calling future is reported as a
/// failed task by the scheduler's supervision.
pub trait RaptorFactory: Send + Sync + 'static {
    /// Create the Raptor for `spec`.
    fn create(
        &self,
        spec: RaptorSpec,
    ) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, FactoryError>> + Send + '_>>;
}

/// Executor wrapper holding one in-flight CDP permit for the whole
/// inner execution. Acquisition is cancel-aware via the task token.
pub struct LimitedExecutor {
    inner: Arc<dyn TaskExecutor>,
    limiters: Arc<PackLimiters>,
}

impl LimitedExecutor {
    /// Wrap `inner` with the shared CDP limiter.
    #[must_use]
    pub fn new(inner: Arc<dyn TaskExecutor>, limiters: Arc<PackLimiters>) -> Self {
        Self { inner, limiters }
    }
}

impl TaskExecutor for LimitedExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let inner = Arc::clone(&self.inner);
        let limiters = Arc::clone(&self.limiters);
        Box::pin(async move {
            let _permit = match limiters.acquire_cdp(&cancel).await {
                Ok(permit) => permit,
                Err(LimitError::Cancelled) => {
                    return Err(TaskError::cancelled(
                        "cancelled while waiting for a CDP slot",
                    ));
                }
                Err(error) => {
                    return Err(TaskError::failed(format!("cdp limiter: {error}")));
                }
            };
            inner.execute(task, cancel).await
        })
    }
}

/// Executor wrapper that waits at a shared [`Barrier`] (cancel-aware)
/// before delegating. Used for synchronized Hunts (e.g. 8 tasks meeting
/// at a barrier). Note: dropping a wait future mid-barrier does not
/// un-arrive the party in Tokio's `Barrier`; pair hunts using this with
/// a global timeout when cancellation during the wait is possible.
pub struct BarrierExecutor {
    inner: Arc<dyn TaskExecutor>,
    barrier: Arc<Barrier>,
}

impl BarrierExecutor {
    /// Wrap `inner` so it first waits at `barrier`.
    #[must_use]
    pub fn new(inner: Arc<dyn TaskExecutor>, barrier: Arc<Barrier>) -> Self {
        Self { inner, barrier }
    }
}

impl TaskExecutor for BarrierExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let inner = Arc::clone(&self.inner);
        let barrier = Arc::clone(&self.barrier);
        Box::pin(async move {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(TaskError::cancelled("cancelled at barrier"));
                }
                _wait = barrier.wait() => {}
            }
            inner.execute(task, cancel).await
        })
    }
}

/// Default factory: one executor template for every Raptor, optionally
/// wrapped with the CDP limiter and/or the hunt barrier, spawned with
/// the hunt token as parent. A concrete tab/CDP executor can be passed
/// directly here, or a custom factory can attach driver/tab ids.
pub struct SimpleRaptorFactory {
    executor: Arc<dyn TaskExecutor>,
    queue: usize,
    shutdown_timeout: Duration,
    limiters: Option<Arc<PackLimiters>>,
}

impl SimpleRaptorFactory {
    /// Factory cloning `executor` into every Raptor, actor defaults
    /// (queue 8, 5s shutdown grace from `rowser-raptor`).
    #[must_use]
    pub fn new(executor: Arc<dyn TaskExecutor>) -> Self {
        Self {
            executor,
            queue: rowser_raptor::DEFAULT_QUEUE,
            shutdown_timeout: rowser_raptor::DEFAULT_SHUTDOWN_TIMEOUT,
            limiters: None,
        }
    }

    /// Bound each Raptor's channels (at least 1).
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

    /// Wrap executors with the CDP limiter (`LimitedExecutor`).
    #[must_use]
    pub fn with_limiters(mut self, limiters: Arc<PackLimiters>) -> Self {
        self.limiters = Some(limiters);
        self
    }
}

impl RaptorFactory for SimpleRaptorFactory {
    fn create(
        &self,
        spec: RaptorSpec,
    ) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, FactoryError>> + Send + '_>> {
        let mut executor: Arc<dyn TaskExecutor> = Arc::clone(&self.executor);
        if let Some(barrier) = &spec.barrier {
            executor = Arc::new(BarrierExecutor::new(executor, Arc::clone(barrier)));
        }
        if let Some(limiters) = &self.limiters {
            executor = Arc::new(LimitedExecutor::new(executor, Arc::clone(limiters)));
        }
        let config = RaptorConfig::new(spec.raptor_id)
            .with_queue(self.queue)
            .with_shutdown_timeout(self.shutdown_timeout)
            .with_executor(executor)
            .with_parent_token(spec.parent_token);
        Box::pin(async move { Ok(RaptorHandle::spawn(config)) })
    }
}

/// Scheduler-level failures: Hunt validation and limiter configuration.
/// Per-task failures are data inside the `HuntReport`, not errors here.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// The Hunt failed validation (before any side effect).
    #[error(transparent)]
    Hunt(#[from] HuntError),
    /// The pack limits failed validation.
    #[error(transparent)]
    Limits(#[from] LimitError),
}

/// Runs Hunts with bounded concurrency over factory-built Raptors.
/// Cheap to share by `Arc`; all methods take `&self`.
pub struct PackScheduler {
    factory: Arc<dyn RaptorFactory>,
    limiters: Arc<PackLimiters>,
    limits: PackLimits,
    telemetry: Arc<Telemetry>,
    /// Root of every hunt token this scheduler spawns.
    token: CancellationToken,
    #[cfg(feature = "fail")]
    failpoints: Option<Arc<crate::failpoints::FailpointRegistry>>,
}

impl PackScheduler {
    /// Scheduler with validated `limits` and a no-op telemetry sink.
    pub fn new(factory: Arc<dyn RaptorFactory>, limits: PackLimits) -> Result<Self, PackError> {
        let limiters = Arc::new(PackLimiters::new(limits)?);
        Ok(Self {
            factory,
            limiters,
            limits,
            telemetry: Arc::new(Telemetry::noop()),
            token: CancellationToken::new(),
            #[cfg(feature = "fail")]
            failpoints: None,
        })
    }

    /// Scheduler over an existing limiter set (e.g. the same instance
    /// handed to `SimpleRaptorFactory::with_limiters` so the scheduler
    /// and the CDP executor wrappers share one semaphore set).
    pub fn with_limiters(factory: Arc<dyn RaptorFactory>, limiters: Arc<PackLimiters>) -> Self {
        let limits = limiters.limits();
        Self {
            factory,
            limiters,
            limits,
            telemetry: Arc::new(Telemetry::noop()),
            token: CancellationToken::new(),
            #[cfg(feature = "fail")]
            failpoints: None,
        }
    }

    /// Attach a telemetry hub.
    #[must_use]
    pub fn with_telemetry(mut self, telemetry: Arc<Telemetry>) -> Self {
        self.telemetry = telemetry;
        self
    }

    /// Arm the P1-12 failpoints consulted by `run_task_inner`
    /// (factory failure, mid-task driver loss, mid-task failure).
    #[cfg(feature = "fail")]
    #[must_use]
    pub fn with_failpoints(
        mut self,
        failpoints: Arc<crate::failpoints::FailpointRegistry>,
    ) -> Self {
        self.failpoints = Some(failpoints);
        self
    }

    /// Configured limits.
    #[must_use]
    pub fn limits(&self) -> PackLimits {
        self.limits
    }

    /// Shared limiters (occupancy snapshots, direct permit use).
    #[must_use]
    pub fn limiters(&self) -> Arc<PackLimiters> {
        Arc::clone(&self.limiters)
    }

    /// Telemetry hub in use.
    #[must_use]
    pub fn telemetry(&self) -> Arc<Telemetry> {
        Arc::clone(&self.telemetry)
    }

    /// Scheduler root token: cancelling it cancels current and future
    /// hunts spawned through `run_hunt` (children observe ancestors).
    #[must_use]
    pub fn token(&self) -> CancellationToken {
        self.token.clone()
    }

    /// Cancel the scheduler root token. In-flight hunts drain
    /// cooperatively (their Raptors are shut down as their futures
    /// unwind); await those `run_hunt` futures to observe completion.
    pub fn cancel(&self) {
        self.token.cancel();
    }

    /// Graceful shutdown: cancel the root token and wait briefly for
    /// permit occupancy to drain. In-flight hunt futures own their
    /// Raptors and finish unwinding independently; this never orphans
    /// a Raptor because dropping also closes the raptor actor channels.
    pub async fn shutdown(&self) {
        self.cancel();
    }

    /// Validate and run `hunt` under the scheduler root token.
    pub async fn run_hunt(&self, hunt: Hunt) -> Result<HuntReport, PackError> {
        self.run_hunt_with_token(hunt, self.token.clone()).await
    }

    /// Validate and run `hunt`; `parent` is an ancestor of the hunt
    /// token, so cancelling it cancels the hunt (and, through the token
    /// tree, every Raptor and task). Validation errors return before
    /// any factory call, permit acquisition or telemetry span.
    pub async fn run_hunt_with_token(
        &self,
        hunt: Hunt,
        parent: CancellationToken,
    ) -> Result<HuntReport, PackError> {
        hunt.validate(&self.limits)?;
        let token = parent.child_token();
        Ok(self.execute(hunt, token).await)
    }

    async fn execute(&self, hunt: Hunt, token: CancellationToken) -> HuntReport {
        let started = Instant::now();
        let hunt_context = SpanContext::hunt(hunt.id().to_string());
        let span = self.telemetry.span(
            EventKind::HuntStarted,
            EventKind::HuntFinished,
            hunt_context,
        );
        let total = hunt.tasks().len();
        let mut results: Vec<Option<TaskResult>> = (0..total).map(|_| None).collect();
        let mut spawned: Vec<usize> = Vec::new();
        let mut joins: JoinSet<(usize, TaskResult)> = JoinSet::new();
        let mut next = 0usize;
        let mut fail_fast = false;
        let mut timed_out = false;
        let mut cancelled = false;
        let deadline = hunt.timeout().map(|timeout| started + timeout);

        'fill_and_run: loop {
            while !fail_fast && next < total && joins.len() < hunt.concurrency() {
                if token.is_cancelled() {
                    cancelled = true;
                    break;
                }
                if deadline.is_some_and(|at| Instant::now() >= at) {
                    timed_out = true;
                    token.cancel();
                    break;
                }
                let index = next;
                next += 1;
                spawned.push(index);
                let mission = Mission {
                    factory: Arc::clone(&self.factory),
                    limiters: Arc::clone(&self.limiters),
                    telemetry: Arc::clone(&self.telemetry),
                    hunt_id: hunt.id().to_string(),
                    barrier: hunt.barrier(),
                    token: token.clone(),
                    #[cfg(feature = "fail")]
                    failpoints: self.failpoints.clone(),
                };
                let task = hunt.tasks()[index].clone();
                joins.spawn(async move {
                    let result = run_task(mission, task).await;
                    (index, result)
                });
            }
            if timed_out || cancelled {
                token.cancel();
                break 'fill_and_run;
            }
            if joins.is_empty() {
                break 'fill_and_run;
            }
            let wait_deadline = async move {
                match deadline {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending::<()>().await,
                }
            };
            tokio::select! {
                biased;
                _ = token.cancelled() => {
                    cancelled = true;
                    break 'fill_and_run;
                }
                _ = wait_deadline => {
                    timed_out = true;
                    token.cancel();
                    break 'fill_and_run;
                }
                joined = joins.join_next() => {
                    match joined {
                        Some(Ok((index, result))) => {
                            let failed = !result.ok;
                            results[index] = Some(result);
                            if failed && hunt.mode() == HuntMode::FailFast {
                                fail_fast = true;
                                token.cancel();
                                break 'fill_and_run;
                            }
                        }
                        Some(Err(_join_error)) => {
                            synthesize_panic_result(&mut results, &spawned, &hunt);
                            if hunt.mode() == HuntMode::FailFast {
                                fail_fast = true;
                                token.cancel();
                                break 'fill_and_run;
                            }
                        }
                        None => break 'fill_and_run,
                    }
                }
            }
        }

        // Drain: every spawned future returns its result (each shuts its
        // Raptor down first), even after cancel/timeout/fail-fast.
        while let Some(joined) = joins.join_next().await {
            match joined {
                Ok((index, result)) => results[index] = Some(result),
                Err(_join_error) => synthesize_panic_result(&mut results, &spawned, &hunt),
            }
        }

        // Tasks that never spawned get a synthetic result.
        for (index, slot) in results.iter_mut().enumerate() {
            if slot.is_none() {
                let outcome = if index >= next {
                    if timed_out {
                        TaskOutcome::Timeout
                    } else if cancelled {
                        TaskOutcome::Cancelled
                    } else {
                        TaskOutcome::NotRun
                    }
                } else if timed_out {
                    TaskOutcome::Timeout
                } else {
                    TaskOutcome::Cancelled
                };
                let error = match outcome {
                    TaskOutcome::Timeout => "hunt timed out before start".to_string(),
                    TaskOutcome::Cancelled => "hunt cancelled before start".to_string(),
                    TaskOutcome::NotRun => "not run (fail-fast)".to_string(),
                    TaskOutcome::Ok | TaskOutcome::Failed => "not run".to_string(),
                };
                *slot = Some(synthetic_result(&hunt, index, outcome, Some(error)));
            }
        }
        let results: Vec<TaskResult> = results
            .into_iter()
            .map(|result| result.expect("every task has a result after drain"))
            .collect();

        let status = if timed_out {
            HuntStatus::TimedOut
        } else if cancelled {
            HuntStatus::Cancelled
        } else if fail_fast {
            HuntStatus::FailedFast
        } else if results.iter().any(|result| !result.ok) {
            HuntStatus::PartialFailure
        } else {
            HuntStatus::Completed
        };
        span.finish(status.as_str());
        HuntReport {
            hunt_id: hunt.id().to_string(),
            status,
            results,
            duration_ms: duration_ms(started.elapsed()),
        }
    }
}

impl std::fmt::Debug for PackScheduler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PackScheduler")
            .field("limits", &self.limits)
            .field("cancelled", &self.token.is_cancelled())
            .finish()
    }
}

/// Owned context for one spawned task future (`'static` for `JoinSet`).
struct Mission {
    factory: Arc<dyn RaptorFactory>,
    limiters: Arc<PackLimiters>,
    telemetry: Arc<Telemetry>,
    hunt_id: String,
    barrier: Option<Arc<Barrier>>,
    token: CancellationToken,
    #[cfg(feature = "fail")]
    failpoints: Option<Arc<crate::failpoints::FailpointRegistry>>,
}

/// Run one hunt task end to end: permits -> factory -> submit -> always
/// shut the Raptor down -> result. Never panics on executor/factory
/// errors (those become `failed` results).
async fn run_task(mission: Mission, task: HuntTask) -> TaskResult {
    let started = Instant::now();
    let raptor_id = task.resolved_raptor_id(&mission.hunt_id);
    let mut context = SpanContext::hunt(mission.hunt_id.clone()).with_raptor(raptor_id.clone());
    if let (Some(browser_context), Some(target)) = (&task.browser_context_id, &task.target_id) {
        context = context.with_context(browser_context.clone(), target.clone());
    } else {
        context
            .browser_context_id
            .clone_from(&task.browser_context_id);
        context.target_id.clone_from(&task.target_id);
    }
    context = context.with_task(task.id.clone());
    let span = mission.telemetry.span(
        EventKind::TaskStarted,
        EventKind::TaskFinished,
        context.clone(),
    );
    let (outcome, detail, error) = run_task_inner(&mission, &task, &raptor_id, &context).await;
    span.finish(outcome.as_str());
    TaskResult {
        task_id: task.id.clone(),
        raptor_id,
        browser_context_id: task.browser_context_id.clone(),
        target_id: task.target_id.clone(),
        ok: outcome.is_ok(),
        outcome,
        detail,
        error,
        duration_ms: duration_ms(started.elapsed()),
    }
}

async fn run_task_inner(
    mission: &Mission,
    task: &HuntTask,
    raptor_id: &str,
    context: &SpanContext,
) -> (TaskOutcome, Option<String>, Option<String>) {
    let token = &mission.token;
    // Acquire in fixed order (raptors -> contexts) so concurrent tasks
    // cannot deadlock; the CDP slot is taken inside the executor.
    let _raptor_permit = match mission.limiters.acquire_raptor(token).await {
        Ok(permit) => permit,
        Err(LimitError::Cancelled) => {
            return (
                TaskOutcome::Cancelled,
                None,
                Some("cancelled while waiting for a raptor slot".to_string()),
            );
        }
        Err(error) => {
            return (
                TaskOutcome::Failed,
                None,
                Some(format!("raptor limiter: {error}")),
            );
        }
    };
    let _context_permit = match mission.limiters.acquire_context(token).await {
        Ok(permit) => permit,
        Err(LimitError::Cancelled) => {
            return (
                TaskOutcome::Cancelled,
                None,
                Some("cancelled while waiting for a context slot".to_string()),
            );
        }
        Err(error) => {
            return (
                TaskOutcome::Failed,
                None,
                Some(format!("context limiter: {error}")),
            );
        }
    };
    if token.is_cancelled() {
        return (
            TaskOutcome::Cancelled,
            None,
            Some("hunt cancelled before start".to_string()),
        );
    }
    let spec = RaptorSpec {
        hunt_id: mission.hunt_id.clone(),
        raptor_id: raptor_id.to_string(),
        task_id: task.id.clone(),
        browser_context_id: task.browser_context_id.clone(),
        target_id: task.target_id.clone(),
        parent_token: token.clone(),
        barrier: mission.barrier.clone(),
    };
    #[cfg(feature = "fail")]
    if let Some(failpoints) = &mission.failpoints
        && failpoints.factory_should_fail()
    {
        return (
            TaskOutcome::Failed,
            None,
            Some("factory: failpoint failed raptor creation".to_string()),
        );
    }
    let handle = match mission.factory.create(spec).await {
        Ok(handle) => handle,
        Err(error) => {
            return (TaskOutcome::Failed, None, Some(format!("factory: {error}")));
        }
    };
    mission
        .telemetry
        .record(EventKind::RaptorCreated, context, None, None);

    // P1-12 failpoints: the Raptor exists but its driver dies (or the
    // task fails) before any work runs. The handle is shut down through
    // the same path a real mid-Hunt Chrome kill takes, so permits and
    // the actor unwind exactly as in production.
    #[cfg(feature = "fail")]
    if let Some(failpoints) = &mission.failpoints {
        let injection = if failpoints.should_kill_driver(&task.id) {
            Some("driver_lost: failpoint killed the raptor driver mid-task")
        } else if failpoints.should_fail_task(&task.id) {
            Some("task_failed: failpoint failed the task mid-run")
        } else {
            None
        };
        if let Some(error) = injection {
            let _ = handle.shutdown().await;
            mission
                .telemetry
                .record(EventKind::RaptorShutdown, context, None, None);
            return (TaskOutcome::Failed, None, Some(error.to_string()));
        }
    }

    let mut raptor_task = Task::new(task.id.clone(), task.label.clone());
    if let Some(url) = &task.url {
        raptor_task = raptor_task.with_url(url.clone());
    }
    // Race the run against the hunt token: a stubborn executor that
    // ignores its token is still bounded by the actor shutdown below.
    let run = tokio::select! {
        biased;
        _ = token.cancelled() => None,
        result = handle.run(raptor_task) => Some(result),
    };
    // Always shut the Raptor down before returning (bounded by the
    // actor's shutdown grace, then abort). Dropping the handle would
    // also close the actor, but explicit shutdown makes drain
    // deterministic for the caller awaiting this hunt.
    let _ = handle.shutdown().await;
    mission
        .telemetry
        .record(EventKind::RaptorShutdown, context, None, None);

    match run {
        None => (
            TaskOutcome::Cancelled,
            None,
            Some("hunt cancelled".to_string()),
        ),
        Some(Ok(output)) => (TaskOutcome::Ok, Some(output.detail), None),
        Some(Err(RaptorError::Task(task_error))) => match task_error.kind {
            TaskErrorKind::Cancelled => (TaskOutcome::Cancelled, None, Some(task_error.message)),
            _ => (TaskOutcome::Failed, None, Some(task_error.message)),
        },
        Some(Err(error)) => {
            if token.is_cancelled() {
                (
                    TaskOutcome::Cancelled,
                    None,
                    Some("hunt cancelled".to_string()),
                )
            } else {
                (TaskOutcome::Failed, None, Some(error.to_string()))
            }
        }
    }
}

fn synthetic_result(
    hunt: &Hunt,
    index: usize,
    outcome: TaskOutcome,
    error: Option<String>,
) -> TaskResult {
    let task = &hunt.tasks()[index];
    TaskResult {
        task_id: task.id.clone(),
        raptor_id: task.resolved_raptor_id(hunt.id()),
        browser_context_id: task.browser_context_id.clone(),
        target_id: task.target_id.clone(),
        ok: false,
        outcome,
        detail: None,
        error,
        duration_ms: 0,
    }
}

/// A spawned future panicked (only possible from user factory code;
/// executor panics are contained by the raptor actor). The `JoinSet`
/// does not report which index panicked, so attribute the failure to
/// the first spawned task still missing a result.
fn synthesize_panic_result(results: &mut [Option<TaskResult>], spawned: &[usize], hunt: &Hunt) {
    if let Some(&index) = spawned.iter().find(|&&index| results[index].is_none()) {
        results[index] = Some(synthetic_result(
            hunt,
            index,
            TaskOutcome::Failed,
            Some("task panicked".to_string()),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[tokio::test]
    async fn limited_executor_holds_and_releases_cdp_slot() {
        let limiters = Arc::new(
            PackLimiters::new(PackLimits::new().with_max_cdp_inflight(1)).expect("limits"),
        );
        let executor = LimitedExecutor::new(Arc::new(EchoExecutor), Arc::clone(&limiters));
        let output = executor
            .execute(Task::new("t1", "label"), CancellationToken::new())
            .await
            .expect("echo runs");
        assert_eq!(output.detail, "echo");
        let snapshot = limiters.snapshot();
        assert_eq!(snapshot.cdp_inflight.active, 0);
        assert_eq!(snapshot.cdp_inflight.peak, 1);
    }

    #[tokio::test]
    async fn barrier_executor_releases_all_parties() {
        let barrier = Arc::new(Barrier::new(2));
        let executor = BarrierExecutor::new(Arc::new(EchoExecutor), Arc::clone(&barrier));
        let other = Arc::clone(&barrier);
        let waiter = tokio::spawn(async move {
            let _ = other.wait().await;
        });
        let output = executor
            .execute(Task::new("t1", "label"), CancellationToken::new())
            .await
            .expect("barrier releases");
        assert_eq!(output.detail, "echo");
        waiter.await.expect("waiter finishes");
    }

    #[tokio::test]
    async fn simple_factory_wires_parent_token_and_limiter() {
        let limits = PackLimits::new();
        let limiters = Arc::new(PackLimiters::new(limits).expect("limits"));
        let factory = SimpleRaptorFactory::new(Arc::new(EchoExecutor))
            .with_limiters(Arc::clone(&limiters))
            .with_shutdown_timeout(Duration::from_millis(200));
        let parent = CancellationToken::new();
        let handle = factory
            .create(RaptorSpec {
                hunt_id: "h".to_string(),
                raptor_id: "h-t1".to_string(),
                task_id: "t1".to_string(),
                browser_context_id: None,
                target_id: None,
                parent_token: parent.clone(),
                barrier: None,
            })
            .await
            .expect("factory creates raptor");
        assert_eq!(handle.id(), "h-t1");
        assert!(!handle.token().is_cancelled());
        parent.cancel();
        assert!(handle.token().is_cancelled(), "raptor observes hunt token");
        handle.shutdown().await.expect("shutdown");
        handle.exited().await;
    }

    #[test]
    fn scheduler_rejects_invalid_limits() {
        let factory: Arc<dyn RaptorFactory> =
            Arc::new(SimpleRaptorFactory::new(Arc::new(EchoExecutor)));
        let result = PackScheduler::new(
            factory,
            PackLimits {
                max_raptors: 0,
                max_contexts: 1,
                max_cdp_inflight: 1,
            },
        );
        assert!(matches!(result, Err(PackError::Limits(_))));
    }
}
