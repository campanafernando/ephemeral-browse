//! P1-12 failpoints + replacement supervisor. Behind the `fail`
//! feature only: default builds carry none of this code.
//!
//! Failpoints are deterministic, one-shot injections consulted by the
//! scheduler at three points (all in `scheduler.rs`):
//! - factory creation: `fail_factory_on_call(n)` makes the n-th
//!   (1-based) `RaptorFactory::create` fail;
//! - mid-task driver loss: `kill_driver_for_task(id)` shuts the freshly
//!   created Raptor down instead of running its task — the observable
//!   result is a `Failed` task whose error says `driver_lost`, exactly
//!   what a Chrome process killed mid-Hunt produces upstream;
//! - mid-task failure: `fail_task(id)` skips the run and fails the task.
//!
//! Each injection disarms after firing once, so a supervisor
//! replacement run for the same task proceeds normally unless the
//! caller arms the failure again (or uses several factory call numbers).
//!
//! Supervisor semantics (`run_supervised`): after a `CollectAll` hunt,
//! every `Failed` task is retried on a **fresh** Raptor — a brand-new
//! hunt containing just that task, so the factory builds a new actor
//! (and, with a real Chrome factory, a new browser process). The dead
//! actor is never resurrected: its permits were released by the first
//! run and the replacement takes its own. `FailFast`, cancelled and
//! timed-out hunts are never replaced (their `Failed` results stand);
//! a replacement that also fails keeps the original failure report.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::hunt::{Hunt, HuntMode, HuntReport, TaskOutcome};
use crate::scheduler::{PackError, PackScheduler};

/// Deterministic one-shot failure injections for soak/failpoint tests.
#[derive(Debug, Default)]
pub struct FailpointRegistry {
    factory_fail_calls: Mutex<HashSet<usize>>,
    factory_calls: AtomicUsize,
    kill_driver_tasks: Mutex<HashSet<String>>,
    fail_tasks: Mutex<HashSet<String>>,
    driver_kills_fired: AtomicUsize,
    task_fails_fired: AtomicUsize,
}

impl FailpointRegistry {
    /// Empty registry; arm it with the `fail_*` / `kill_*` methods.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The `call`-th factory creation (1-based) fails once.
    pub fn fail_factory_on_call(&self, call: usize) {
        self.factory_fail_calls
            .lock()
            .expect("failpoint mutex")
            .insert(call);
    }

    /// The Raptor running `task_id` loses its driver mid-task, once.
    pub fn kill_driver_for_task(&self, task_id: impl Into<String>) {
        self.kill_driver_tasks
            .lock()
            .expect("failpoint mutex")
            .insert(task_id.into());
    }

    /// The task `task_id` fails mid-run, once.
    pub fn fail_task(&self, task_id: impl Into<String>) {
        self.fail_tasks
            .lock()
            .expect("failpoint mutex")
            .insert(task_id.into());
    }

    /// Factory creations seen so far (including failed ones).
    #[must_use]
    pub fn factory_calls(&self) -> usize {
        self.factory_calls.load(Ordering::SeqCst)
    }

    /// Driver-loss injections fired so far.
    #[must_use]
    pub fn driver_kills_fired(&self) -> usize {
        self.driver_kills_fired.load(Ordering::SeqCst)
    }

    /// Task-failure injections fired so far.
    #[must_use]
    pub fn task_fails_fired(&self) -> usize {
        self.task_fails_fired.load(Ordering::SeqCst)
    }

    pub(crate) fn factory_should_fail(&self) -> bool {
        let call = self.factory_calls.fetch_add(1, Ordering::SeqCst) + 1;
        self.factory_fail_calls
            .lock()
            .expect("failpoint mutex")
            .remove(&call)
    }

    pub(crate) fn should_kill_driver(&self, task_id: &str) -> bool {
        let fired = self
            .kill_driver_tasks
            .lock()
            .expect("failpoint mutex")
            .remove(task_id);
        if fired {
            self.driver_kills_fired.fetch_add(1, Ordering::SeqCst);
        }
        fired
    }

    pub(crate) fn should_fail_task(&self, task_id: &str) -> bool {
        let fired = self
            .fail_tasks
            .lock()
            .expect("failpoint mutex")
            .remove(task_id);
        if fired {
            self.task_fails_fired.fetch_add(1, Ordering::SeqCst);
        }
        fired
    }
}

/// How many fresh-Raptor replacements the supervisor may attempt per
/// failed task. `0` disables replacement (report passes through).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplacementPolicy {
    /// Replacement attempts allowed for each failed task.
    pub max_replacements_per_task: usize,
}

impl Default for ReplacementPolicy {
    fn default() -> Self {
        Self {
            max_replacements_per_task: 1,
        }
    }
}

/// Outcome of a supervised hunt: the (possibly patched) report plus the
/// replacement bookkeeping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisedReport {
    /// Final hunt report; successfully replaced tasks read `Ok`.
    pub report: HuntReport,
    /// Tasks recovered by a replacement Raptor.
    pub replacements: usize,
    /// Replacement attempts made (successful or not).
    pub replacement_attempts: usize,
}

/// Run `hunt` on `scheduler`; on `CollectAll`, retry each `Failed` task
/// on a fresh Raptor (new factory call) up to
/// `policy.max_replacements_per_task` times. See the module docs for
/// the exact semantics (FailFast/cancelled/timed-out never replaced).
pub async fn run_supervised(
    scheduler: &PackScheduler,
    hunt: Hunt,
    policy: ReplacementPolicy,
) -> Result<SupervisedReport, PackError> {
    let hunt_id = hunt.id().to_string();
    let mode = hunt.mode();
    let timeout = hunt.timeout();
    let tasks = hunt.tasks().to_vec();
    let mut report = scheduler.run_hunt(hunt).await?;
    let mut replacements = 0usize;
    let mut replacement_attempts = 0usize;

    if mode == HuntMode::CollectAll && policy.max_replacements_per_task > 0 {
        let failed: Vec<usize> = report
            .results
            .iter()
            .enumerate()
            .filter(|(_, result)| result.outcome == TaskOutcome::Failed)
            .map(|(index, _)| index)
            .collect();
        for index in failed {
            let (task_id, browser_context_id, target_id, duration_ms) = {
                let result = &report.results[index];
                (
                    result.task_id.clone(),
                    result.browser_context_id.clone(),
                    result.target_id.clone(),
                    result.duration_ms,
                )
            };
            for attempt in 1..=policy.max_replacements_per_task {
                replacement_attempts += 1;
                let mut single = Hunt::new(
                    format!("{hunt_id}-replace-{attempt}"),
                    vec![tasks[index].clone()],
                )
                .with_concurrency(1)
                .with_mode(HuntMode::CollectAll);
                if let Some(timeout) = timeout {
                    single = single.with_timeout(timeout);
                }
                let outcome = scheduler.run_hunt(single).await?;
                let replacement = &outcome.results[0];
                if replacement.ok {
                    let detail = replacement
                        .detail
                        .clone()
                        .map(|detail| format!("replaced raptor after failure: {detail}"))
                        .or_else(|| Some("replaced raptor after failure".to_string()));
                    report.results[index] = crate::hunt::TaskResult {
                        task_id: task_id.clone(),
                        raptor_id: replacement.raptor_id.clone(),
                        browser_context_id: browser_context_id.clone(),
                        target_id: target_id.clone(),
                        ok: true,
                        outcome: TaskOutcome::Ok,
                        detail,
                        error: None,
                        duration_ms: duration_ms + replacement.duration_ms,
                    };
                    replacements += 1;
                    break;
                }
            }
        }
        if report.all_ok() {
            report.status = crate::hunt::HuntStatus::Completed;
        }
    }
    Ok(SupervisedReport {
        report,
        replacements,
        replacement_attempts,
    })
}
