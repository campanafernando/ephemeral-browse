//! P1-07 + P1-13: Pack scheduler over `rowser-raptor` actors, with
//! separate resource limiters and minimal structured telemetry.
//!
//! A [`Hunt`] is a validated batch of tasks. [`PackScheduler`] runs it
//! over fresh Raptors built by an injectable [`RaptorFactory`]:
//! bounded concurrency via a supervised `JoinSet`, separate semaphores
//! for Raptor processes / browser contexts / in-flight CDP commands
//! ([`PackLimiters`], RAII permits), bounded admission with a typed
//! refusal ([`AdmissionController`]), `CollectAll` or `FailFast` modes, a
//! global timeout that cancels without orphaning Raptors, and a token
//! tree hunt -> raptor -> task (`rowser_raptor::CancellationToken`).
//!
//! Telemetry ([`Telemetry`]) records spans/events carrying only ids,
//! outcome labels and durations — never page values, input text or
//! secrets. `tracing` is not in the workspace lockfile, so the sink is a
//! pluggable trait with an in-memory collector in this crate.

#![deny(unsafe_code)]

pub mod admission;
#[cfg(feature = "fail")]
pub mod failpoints;
pub mod hunt;
pub mod limits;
pub mod scheduler;
pub mod telemetry;

pub use admission::{AdmissionController, AdmissionError, AdmissionLimits, AdmissionPermit, AdmissionSnapshot};
#[cfg(feature = "fail")]
pub use failpoints::{FailpointRegistry, ReplacementPolicy, SupervisedReport, run_supervised};

pub use hunt::{Hunt, HuntError, HuntMode, HuntReport, HuntStatus, HuntTask, TaskOutcome, TaskResult};
pub use limits::{CdpPermit, ContextPermit, LimitError, LimitResource, LimitSnapshot, PackLimiters, PackLimits, RaptorPermit, ResourceSnapshot};
pub use scheduler::{BarrierExecutor, FactoryError, LimitedExecutor, PackError, PackScheduler, RaptorFactory, RaptorSpec, SimpleRaptorFactory};
pub use telemetry::{EventKind, InMemorySink, NoopSink, SpanContext, Telemetry, TelemetryEvent, TelemetrySink, TelemetrySnapshot, TelemetrySpan};
