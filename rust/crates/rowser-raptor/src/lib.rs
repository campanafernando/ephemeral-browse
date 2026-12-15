//! P1-06: per-Raptor actor with bounded commands and cooperative cancellation.
//!
//! One Tokio actor task per Raptor owns its state machine
//! ([`RaptorState::Ready`]/`Busy`/`PausedForHuman`/`Failed`/`Closed`).
//! Callers drive it through a cloneable [`RaptorHandle`]: a bounded submit
//! channel (typed backpressure, polled only while ready), a bounded control
//! channel (status/pause/resume/attach/reset/shutdown, answered on its own
//! `oneshot` and responsive while busy), and a `watch` snapshot stream for
//! observers. There is no `Arc<Mutex<...>>` in this crate and nothing is
//! locked across an `.await` (`clippy::await_holding_lock` stays clean).
//!
//! Cancellation is a token chain hunt -> raptor -> task built on
//! `AtomicBool` + `Notify` ([`CancellationToken`]); `tokio-util` is not in
//! the workspace lockfile. Work itself is injected through [`TaskExecutor`],
//! so tests use deterministic fakes and a real driver/tab adapter can be
//! wired in P1-07 without duplicating `rowse.rs`/`browse-cdp` here.
//! Pausing affects only the Raptor that paused; siblings keep running.

#![deny(unsafe_code)]

pub mod actor;
pub mod cancel;
pub mod command;
pub mod state;

pub use actor::{
    DEFAULT_QUEUE, DEFAULT_SHUTDOWN_TIMEOUT, RaptorConfig, RaptorError, RaptorHandle, TaskHandle,
};
pub use cancel::CancellationToken;
pub use command::{Task, TaskError, TaskErrorKind, TaskExecutor, TaskOutput};
pub use state::{FailureKind, RaptorState, Snapshot, can_transition};
