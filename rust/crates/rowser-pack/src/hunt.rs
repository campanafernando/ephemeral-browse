//! Hunt: a validated batch of tasks executed over fresh Raptors.
//!
//! A `Hunt` is pure data (plus an optional `Barrier`). It is validated
//! against the pack limits BEFORE anything is spawned — ids, duplicates,
//! concurrency and timeout — so an invalid hunt has zero side effects
//! (no factory call, no permit taken, no Raptor created). Execution lives
//! in `scheduler.rs`; this module owns the shapes and the report.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::Barrier;

use crate::limits::PackLimits;

/// How a Hunt reacts to a task failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HuntMode {
    /// Run every task; failures become per-task `ok: false` results and
    /// siblings keep going.
    #[default]
    CollectAll,
    /// First failure cancels the hunt token cooperatively: in-flight
    /// siblings are cancelled, nothing new spawns, and unrun tasks are
    /// reported as `not_run`.
    FailFast,
}

impl HuntMode {
    /// Stable snake_case label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CollectAll => "collect_all",
            Self::FailFast => "fail_fast",
        }
    }
}

/// One task in a Hunt. Each task runs on its own freshly created Raptor
/// (created by the scheduler's `RaptorFactory`), so `id` must be unique
/// within the hunt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HuntTask {
    /// Unique, non-empty task id.
    pub id: String,
    /// Short label for results (no secret/page content).
    pub label: String,
    /// Optional opaque navigation payload for tab executors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Explicit Raptor id; `None` derives `"<hunt-id>-<task-id>"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raptor_id: Option<String>,
    /// Browser context this task targets (telemetry/limits identity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_context_id: Option<String>,
    /// Tab/target this task targets (telemetry/limits identity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
}

impl HuntTask {
    /// A task without URL or ids.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: None,
            raptor_id: None,
            browser_context_id: None,
            target_id: None,
        }
    }

    /// Attach an opaque URL payload.
    #[must_use]
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Pin the Raptor id created for this task.
    #[must_use]
    pub fn with_raptor(mut self, raptor_id: impl Into<String>) -> Self {
        self.raptor_id = Some(raptor_id.into());
        self
    }

    /// Attach the browser context and target this task belongs to.
    #[must_use]
    pub fn with_context(
        mut self,
        browser_context_id: impl Into<String>,
        target_id: impl Into<String>,
    ) -> Self {
        self.browser_context_id = Some(browser_context_id.into());
        self.target_id = Some(target_id.into());
        self
    }

    /// The Raptor id for this task in `hunt_id` (explicit or derived).
    #[must_use]
    pub fn resolved_raptor_id(&self, hunt_id: &str) -> String {
        match &self.raptor_id {
            Some(id) => id.clone(),
            None => format!("{hunt_id}-{}", self.id),
        }
    }
}

/// Validation failures. Returned before any side effect: no factory
/// calls, no permits, no Raptors.
#[derive(Debug, thiserror::Error)]
pub enum HuntError {
    /// Hunt id is blank.
    #[error("hunt id must not be empty")]
    EmptyHuntId,
    /// Hunt carries no tasks.
    #[error("hunt must contain at least one task")]
    EmptyTasks,
    /// A task id is blank.
    #[error("task id at index {index} must not be empty")]
    EmptyTaskId {
        /// Index of the offending task.
        index: usize,
    },
    /// Two tasks share an id.
    #[error("duplicate task id {id:?}")]
    DuplicateTaskId {
        /// The duplicated id.
        id: String,
    },
    /// Concurrency is 0 or exceeds the pack's Raptor limit.
    #[error("invalid concurrency {concurrency} (max_raptors {max_raptors})")]
    InvalidConcurrency {
        /// Requested concurrency.
        concurrency: usize,
        /// Pack Raptor limit it was checked against.
        max_raptors: usize,
    },
    /// Global timeout is zero.
    #[error("hunt timeout must be positive")]
    InvalidTimeout,
}

/// A batch of tasks to run over fresh Raptors, with bounded concurrency.
pub struct Hunt {
    id: String,
    tasks: Vec<HuntTask>,
    concurrency: usize,
    mode: HuntMode,
    timeout: Option<Duration>,
    barrier: Option<Arc<Barrier>>,
}

impl Hunt {
    /// A hunt with defaults: concurrency = task count (at least 1,
    /// clamped at validation against the pack limits), `CollectAll`,
    /// no global timeout, no barrier.
    pub fn new(id: impl Into<String>, tasks: Vec<HuntTask>) -> Self {
        let concurrency = tasks.len().max(1);
        Self {
            id: id.into(),
            tasks,
            concurrency,
            mode: HuntMode::CollectAll,
            timeout: None,
            barrier: None,
        }
    }

    /// Max tasks in flight at once. Must be in `1..=limits.max_raptors`.
    #[must_use]
    pub fn with_concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = concurrency;
        self
    }

    /// Failure mode (`CollectAll` default, or `FailFast`).
    #[must_use]
    pub fn with_mode(mut self, mode: HuntMode) -> Self {
        self.mode = mode;
        self
    }

    /// Global deadline: when it fires, the hunt token is cancelled and
    /// in-flight tasks are drained (Raptors shut down, never orphaned).
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Synchronize tasks at a shared `Barrier` before their executors
    /// proceed (the barrier is handed to executors via the factory spec).
    /// The barrier's party count is the caller's choice; a mismatch can
    /// deadlock the wrapped executors, so pair it with a hunt timeout.
    #[must_use]
    pub fn with_barrier(mut self, barrier: Arc<Barrier>) -> Self {
        self.barrier = Some(barrier);
        self
    }

    /// Hunt id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Tasks, in submission order.
    #[must_use]
    pub fn tasks(&self) -> &[HuntTask] {
        &self.tasks
    }

    /// Requested concurrency.
    #[must_use]
    pub fn concurrency(&self) -> usize {
        self.concurrency
    }

    /// Failure mode.
    #[must_use]
    pub fn mode(&self) -> HuntMode {
        self.mode
    }

    /// Global timeout, if any.
    #[must_use]
    pub fn timeout(&self) -> Option<Duration> {
        self.timeout
    }

    /// Shared barrier, if any.
    #[must_use]
    pub fn barrier(&self) -> Option<Arc<Barrier>> {
        self.barrier.clone()
    }

    /// Validate against `limits` BEFORE anything spawns. Checks: hunt id
    /// non-blank, at least one task, task ids non-blank and unique,
    /// concurrency in `1..=max_raptors`, positive timeout when set.
    pub fn validate(&self, limits: &PackLimits) -> Result<(), HuntError> {
        if self.id.trim().is_empty() {
            return Err(HuntError::EmptyHuntId);
        }
        if self.tasks.is_empty() {
            return Err(HuntError::EmptyTasks);
        }
        let mut seen = std::collections::HashSet::with_capacity(self.tasks.len());
        for (index, task) in self.tasks.iter().enumerate() {
            if task.id.trim().is_empty() {
                return Err(HuntError::EmptyTaskId { index });
            }
            if !seen.insert(task.id.as_str()) {
                return Err(HuntError::DuplicateTaskId {
                    id: task.id.clone(),
                });
            }
        }
        if self.concurrency == 0 || self.concurrency > limits.max_raptors {
            return Err(HuntError::InvalidConcurrency {
                concurrency: self.concurrency,
                max_raptors: limits.max_raptors,
            });
        }
        if self.timeout == Some(Duration::ZERO) {
            return Err(HuntError::InvalidTimeout);
        }
        Ok(())
    }
}

impl std::fmt::Debug for Hunt {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Hunt")
            .field("id", &self.id)
            .field("tasks", &self.tasks.len())
            .field("concurrency", &self.concurrency)
            .field("mode", &self.mode)
            .field("timeout", &self.timeout)
            .field("barrier", &self.barrier.is_some())
            .finish()
    }
}

/// Final outcome of one task inside a Hunt report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskOutcome {
    /// Task completed successfully.
    Ok,
    /// Task (or its factory/submit) failed.
    Failed,
    /// Task was cooperatively cancelled (hunt cancelled / fail-fast).
    Cancelled,
    /// Task never started (fail-fast stopped spawning).
    NotRun,
    /// Task never started because the global timeout fired.
    Timeout,
}

impl TaskOutcome {
    /// Stable snake_case label (also the telemetry outcome label).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::NotRun => "not_run",
            Self::Timeout => "timeout",
        }
    }

    /// True for successful completion.
    #[must_use]
    pub fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }
}

/// Per-task result in a [`HuntReport`], addressing the caller (like the
/// raptor `oneshot` results). `detail`/`error` carry executor output for
/// the submitter only; telemetry never sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskResult {
    /// Task id (echoes [`HuntTask::id`]).
    pub task_id: String,
    /// Raptor id the task ran (or would have run) on.
    pub raptor_id: String,
    /// Browser context id, if the task declared one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_context_id: Option<String>,
    /// Target id, if the task declared one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    /// True iff the task completed successfully.
    pub ok: bool,
    /// Outcome category.
    pub outcome: TaskOutcome,
    /// Executor detail on success (submitter-facing only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Error description on failure/cancel (submitter-facing only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Wall duration of this task's execution slot, in milliseconds.
    pub duration_ms: u64,
}

/// Aggregated Hunt status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HuntStatus {
    /// Every task succeeded.
    Completed,
    /// `CollectAll` finished with at least one failure.
    PartialFailure,
    /// `FailFast` stopped the hunt at the first failure.
    FailedFast,
    /// The hunt (or its parent) token was cancelled.
    Cancelled,
    /// The global timeout fired; in-flight work was drained.
    TimedOut,
}

impl HuntStatus {
    /// Stable snake_case label (also the telemetry outcome label).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::PartialFailure => "partial_failure",
            Self::FailedFast => "failed_fast",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed_out",
        }
    }
}

/// Final Hunt report: one result per task, in submission order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HuntReport {
    /// Hunt id.
    pub hunt_id: String,
    /// Aggregated status.
    pub status: HuntStatus,
    /// Per-task results, in submission order.
    pub results: Vec<TaskResult>,
    /// Total wall duration of the hunt execution, in milliseconds.
    pub duration_ms: u64,
}

impl HuntReport {
    /// Number of successful tasks.
    #[must_use]
    pub fn ok_count(&self) -> usize {
        self.results.iter().filter(|result| result.ok).count()
    }

    /// Number of non-successful tasks.
    #[must_use]
    pub fn failed_count(&self) -> usize {
        self.results.len() - self.ok_count()
    }

    /// True when every task succeeded.
    #[must_use]
    pub fn all_ok(&self) -> bool {
        self.results.iter().all(|result| result.ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hunt::HuntMode;

    fn limits() -> PackLimits {
        PackLimits::new().with_max_raptors(4)
    }

    #[test]
    fn validate_accepts_well_formed_hunt() {
        let hunt = Hunt::new("h1", vec![HuntTask::new("a", "A"), HuntTask::new("b", "B")])
            .with_concurrency(2)
            .with_timeout(Duration::from_secs(1));
        assert!(hunt.validate(&limits()).is_ok());
        assert_eq!(hunt.tasks()[0].resolved_raptor_id("h1"), "h1-a");
        assert_eq!(
            HuntTask::new("a", "A")
                .with_raptor("pinned")
                .resolved_raptor_id("h1"),
            "pinned"
        );
    }

    #[test]
    fn validate_rejects_bad_shapes() {
        let cases: Vec<Hunt> = vec![
            Hunt::new("  ", vec![HuntTask::new("a", "A")]),
            Hunt::new("h", vec![]),
            Hunt::new("h", vec![HuntTask::new("", "A")]),
            Hunt::new(
                "h",
                vec![HuntTask::new("a", "A"), HuntTask::new("a", "again")],
            ),
            Hunt::new("h", vec![HuntTask::new("a", "A")]).with_concurrency(0),
            Hunt::new("h", vec![HuntTask::new("a", "A")]).with_concurrency(5),
            Hunt::new("h", vec![HuntTask::new("a", "A")]).with_timeout(Duration::ZERO),
        ];
        for hunt in cases {
            assert!(hunt.validate(&limits()).is_err(), "{hunt:?}");
        }
    }

    #[test]
    fn modes_and_outcomes_have_stable_labels() {
        assert_eq!(HuntMode::CollectAll.as_str(), "collect_all");
        assert_eq!(HuntMode::FailFast.as_str(), "fail_fast");
        assert_eq!(TaskOutcome::NotRun.as_str(), "not_run");
        assert_eq!(HuntStatus::TimedOut.as_str(), "timed_out");
        let report = HuntReport {
            hunt_id: "h".to_string(),
            status: HuntStatus::Completed,
            results: vec![TaskResult {
                task_id: "a".to_string(),
                raptor_id: "r".to_string(),
                browser_context_id: None,
                target_id: None,
                ok: true,
                outcome: TaskOutcome::Ok,
                detail: Some("done".to_string()),
                error: None,
                duration_ms: 1,
            }],
            duration_ms: 2,
        };
        assert!(report.all_ok());
        assert_eq!(report.ok_count(), 1);
        assert_eq!(report.failed_count(), 0);
        let json = serde_json::to_string(&report).expect("report serializes");
        assert!(json.contains("\"hunt_id\":\"h\""), "{json}");
    }
}
