//! Commands, tasks and the injectable executor trait.
//!
//! The actor owns two bounded channels: a submit channel polled only while
//! `Ready` (this is the backpressure point: a full queue is a typed
//! [`RaptorError::QueueFull`], never a deadlock) and a control channel always
//! polled (status/pause/resume/attach stay responsive while a task runs).
//! Every command answers through its own `oneshot`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::RaptorError;
use crate::cancel::CancellationToken;
use crate::state::{FailureKind, Snapshot};

/// One unit of work for a Raptor. `url` is an opaque payload for executors
/// that drive a real tab; label-only executors (tests) ignore it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// Caller-chosen, unique per submission; non-empty.
    pub id: String,
    /// Short label for logs/results (no secret/page content).
    pub label: String,
    /// Optional opaque navigation payload for tab executors.
    pub url: Option<String>,
}

impl Task {
    /// A task without a URL payload.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: None,
        }
    }

    /// Attach an opaque URL payload.
    #[must_use]
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
}

/// Successful task output. Goes only to the submitter (via its `oneshot`),
/// never into the published [`crate::Snapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskOutput {
    /// Echoes [`Task::id`].
    pub task_id: String,
    /// Executor-produced detail (must not contain secrets).
    pub detail: String,
}

impl TaskOutput {
    /// Build an output for `task_id`.
    pub fn new(task_id: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            detail: detail.into(),
        }
    }
}

/// Category of a task-level failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaskErrorKind {
    /// Cooperative cancellation (task token, raptor token or hunt ancestor).
    Cancelled,
    /// The work itself failed; the Raptor goes `Failed`.
    Failed,
    /// The driver/session is gone; the Raptor goes `Failed`, replaceable.
    DriverLost,
}

/// Task failure returned by an executor. The `message` reaches only the
/// submitter; the snapshot published to observers carries just the
/// [`FailureKind`]. Executors must still not put secrets in messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskError {
    /// Category.
    pub kind: TaskErrorKind,
    /// Human-readable detail (no secrets).
    pub message: String,
}

impl TaskError {
    /// A failed task.
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            kind: TaskErrorKind::Failed,
            message: message.into(),
        }
    }

    /// A cancelled task.
    pub fn cancelled(message: impl Into<String>) -> Self {
        Self {
            kind: TaskErrorKind::Cancelled,
            message: message.into(),
        }
    }

    /// A lost driver/session.
    pub fn driver_lost(message: impl Into<String>) -> Self {
        Self {
            kind: TaskErrorKind::DriverLost,
            message: message.into(),
        }
    }

    /// Map to the snapshot-visible failure kind (cancelled maps to none:
    /// cancellation is control flow, the Raptor returns to `Ready`).
    #[must_use]
    pub fn failure_kind(&self) -> Option<FailureKind> {
        match self.kind {
            TaskErrorKind::Cancelled => None,
            TaskErrorKind::Failed => Some(FailureKind::TaskFailed),
            TaskErrorKind::DriverLost => Some(FailureKind::DriverLost),
        }
    }
}

impl std::fmt::Display for TaskError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.kind_label(), self.message)
    }
}

impl TaskError {
    fn kind_label(&self) -> &'static str {
        match self.kind {
            TaskErrorKind::Cancelled => "cancelled",
            TaskErrorKind::Failed => "failed",
            TaskErrorKind::DriverLost => "driver_lost",
        }
    }
}

impl std::error::Error for TaskError {}

/// Injectable work executor: the integration point for a real driver/tab.
/// A tab-backed implementation (future P1-07/P1-08 wiring) validates its
/// driver/tab ids at `attach` time and reports a dead session as
/// [`TaskError::driver_lost`]; this crate deliberately does not duplicate
/// `rowse.rs`/`browse-cdp`. Implementations must observe `cancel` promptly
/// (select on [`CancellationToken::cancelled`]); a task that ignores it is
/// aborted only after the shutdown grace timeout.
pub trait TaskExecutor: Send + Sync + 'static {
    /// Run one task to completion, cancellation, or failure.
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>>;
}

/// Submit-channel message. The reply oneshot carries the task result.
pub(crate) struct SubmitCommand {
    pub(crate) task: Task,
    pub(crate) token: CancellationToken,
    pub(crate) reply: oneshot::Sender<Result<TaskOutput, RaptorError>>,
}

/// Control-channel message. Always polled, even while `Busy`.
pub(crate) enum ControlCommand {
    Status {
        reply: oneshot::Sender<Snapshot>,
    },
    Pause {
        reason: String,
        reply: oneshot::Sender<Result<Snapshot, RaptorError>>,
    },
    Resume {
        reply: oneshot::Sender<Result<Snapshot, RaptorError>>,
    },
    Attach {
        driver_id: String,
        tab_id: String,
        executor: Arc<dyn TaskExecutor>,
        reply: oneshot::Sender<Result<Snapshot, RaptorError>>,
    },
    Detach {
        reply: oneshot::Sender<Result<Snapshot, RaptorError>>,
    },
    Reset {
        reply: oneshot::Sender<Result<Snapshot, RaptorError>>,
    },
    Shutdown {
        reply: oneshot::Sender<Result<(), RaptorError>>,
    },
}
