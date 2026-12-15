//! Observable Raptor state machine.
//!
//! [`RaptorState`] is the public, serializable state. [`Snapshot`] is what every
//! transition publishes on the actor's watch channel and what `status` answers:
//! ids and kinds only, never a secret, a page value or an executor error message
//! (messages go only to the submitter of the task that produced them).

use serde::{Deserialize, Serialize};

/// Observable state of one Raptor actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RaptorState {
    /// Idle, accepting tasks.
    Ready,
    /// A task is executing.
    Busy,
    /// Paused for a human. Only this Raptor pauses; siblings keep running.
    PausedForHuman,
    /// The last task/driver failed, or the actor panicked. Sticky until the
    /// driver is replaced (`attach`) or the actor is `reset`/`shutdown`.
    Failed,
    /// Terminal. The actor has exited (or is exiting) and accepts nothing.
    Closed,
}

impl RaptorState {
    /// Stable lowercase label for logs and serialization consumers.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Busy => "busy",
            Self::PausedForHuman => "paused_for_human",
            Self::Failed => "failed",
            Self::Closed => "closed",
        }
    }

    /// `Closed` accepts no further transition; `Failed` only recovers to
    /// `Ready` (replace/reset) or ends in `Closed`.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Closed)
    }
}

/// Whether `from -> to` is a legal transition. Self-transitions are illegal:
/// the actor publishes a new snapshot only on a real change.
#[must_use]
pub fn can_transition(from: RaptorState, to: RaptorState) -> bool {
    use RaptorState::{Busy, Closed, Failed, PausedForHuman, Ready};
    matches!(
        (from, to),
        (Ready, Busy)
            | (Ready, PausedForHuman)
            | (Ready, Failed)
            | (Ready, Closed)
            | (Busy, Ready)
            | (Busy, PausedForHuman)
            | (Busy, Failed)
            | (Busy, Closed)
            | (PausedForHuman, Ready)
            | (PausedForHuman, Failed)
            | (PausedForHuman, Closed)
            | (Failed, Ready)
            | (Failed, Closed)
    )
}

/// Typed reason a Raptor entered [`RaptorState::Failed`]. Kinds only: no free
/// text, so a snapshot can be logged/serialized without leaking task output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FailureKind {
    /// The executor returned a task failure.
    TaskFailed,
    /// The executor reported the driver/session gone.
    DriverLost,
    /// The executor task (or the actor) panicked.
    Panicked,
}

impl FailureKind {
    /// Stable lowercase label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TaskFailed => "task_failed",
            Self::DriverLost => "driver_lost",
            Self::Panicked => "panicked",
        }
    }
}

/// Immutable point-in-time view of a Raptor, published on every transition.
/// `seq` increments once per transition so observers can skip stale copies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Actor-local Raptor id (opaque, caller-chosen; never a secret).
    pub raptor_id: String,
    /// Current state.
    pub state: RaptorState,
    /// Monotonic transition counter (0 at spawn).
    pub seq: u64,
    /// Id of the task currently executing, if any.
    pub current_task: Option<String>,
    /// Why the Raptor is `Failed`, if it is.
    pub failure: Option<FailureKind>,
    /// A pause was requested while `Busy` and takes effect when the task ends.
    pub pause_requested: bool,
    /// Human-pause reason (a label such as `captcha`; no page content).
    pub pause_reason: Option<String>,
    /// Whether an executor/driver is attached.
    pub has_driver: bool,
    /// Attached driver id (opaque), if any.
    pub driver_id: Option<String>,
    /// Attached tab id (opaque), if any.
    pub tab_id: Option<String>,
}

impl Snapshot {
    /// Initial snapshot for a freshly spawned actor.
    #[must_use]
    pub fn new(raptor_id: impl Into<String>, has_driver: bool) -> Self {
        Self {
            raptor_id: raptor_id.into(),
            state: RaptorState::Ready,
            seq: 0,
            current_task: None,
            failure: None,
            pause_requested: false,
            pause_reason: None,
            has_driver,
            driver_id: None,
            tab_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FailureKind, RaptorState, Snapshot, can_transition};

    #[test]
    fn transition_table() {
        use RaptorState::{Busy, Closed, Failed, PausedForHuman, Ready};
        for (from, to) in [
            (Ready, Busy),
            (Ready, PausedForHuman),
            (Ready, Failed),
            (Ready, Closed),
            (Busy, Ready),
            (Busy, PausedForHuman),
            (Busy, Failed),
            (Busy, Closed),
            (PausedForHuman, Ready),
            (PausedForHuman, Failed),
            (PausedForHuman, Closed),
            (Failed, Ready),
            (Failed, Closed),
        ] {
            assert!(can_transition(from, to), "{from:?} -> {to:?}");
        }
        for (from, to) in [
            (Ready, Ready),
            (Busy, Busy),
            (PausedForHuman, PausedForHuman),
            (PausedForHuman, Busy),
            (Failed, Busy),
            (Failed, PausedForHuman),
            (Failed, Failed),
            (Closed, Ready),
            (Closed, Busy),
            (Closed, PausedForHuman),
            (Closed, Failed),
            (Closed, Closed),
        ] {
            assert!(!can_transition(from, to), "{from:?} -> {to:?}");
        }
        assert!(Closed.is_terminal());
        assert!(!Failed.is_terminal());
        assert_eq!(FailureKind::TaskFailed.as_str(), "task_failed");
    }

    #[test]
    fn snapshot_serializes_without_extra_fields() {
        let snapshot = Snapshot::new("r1", true);
        let json = serde_json::to_string(&snapshot).expect("snapshot serializes");
        assert!(json.contains("\"raptor_id\":\"r1\""), "{json}");
        assert!(json.contains("\"state\":\"Ready\""), "{json}");
        assert_eq!(snapshot.state.as_str(), "ready");
    }
}
