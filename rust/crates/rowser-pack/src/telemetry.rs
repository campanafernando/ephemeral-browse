//! P1-13: minimal structured telemetry for Hunts and Raptors.
//!
//! Events carry ONLY identifiers (`hunt_id`, `raptor_id`,
//! `browser_context_id`, `target_id`, `task_id`), an outcome label and a
//! duration. There is deliberately no field for page values, input text,
//! task output or error messages, so a secret handled by an executor can
//! never leak through this channel by construction (the submitter still
//! receives task results directly, as in `rowser-raptor`).
//!
//! `tracing` is not in the workspace lockfile, so spans/events are plain
//! structs behind a pluggable [`TelemetrySink`]: an in-memory collector
//! ships in this crate and production can forward to `tracing` at the
//! relay boundary without changing call sites. Recording is synchronous
//! and allocation-light; counters are atomics, never locked across an
//! `.await`.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Kind of a telemetry event. Paired start/finish kinds are emitted by
/// [`TelemetrySpan`]; raptor lifecycle events are recorded directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    HuntStarted,
    HuntFinished,
    RaptorCreated,
    RaptorShutdown,
    TaskStarted,
    TaskFinished,
}

impl EventKind {
    /// Stable snake_case label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HuntStarted => "hunt_started",
            Self::HuntFinished => "hunt_finished",
            Self::RaptorCreated => "raptor_created",
            Self::RaptorShutdown => "raptor_shutdown",
            Self::TaskStarted => "task_started",
            Self::TaskFinished => "task_finished",
        }
    }
}

/// Identifier bundle attached to every event. All fields are opaque,
/// caller-chosen ids (never page content or secrets).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanContext {
    /// Hunt this event belongs to.
    pub hunt_id: Option<String>,
    /// Raptor actor id, if the event is raptor/task scoped.
    pub raptor_id: Option<String>,
    /// Browser context id, when the task targets a specific context.
    pub browser_context_id: Option<String>,
    /// Tab/target id, when known.
    pub target_id: Option<String>,
    /// Task id, when task scoped.
    pub task_id: Option<String>,
}

impl SpanContext {
    /// Empty context (all ids absent).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Context scoped to one Hunt.
    #[must_use]
    pub fn hunt(hunt_id: impl Into<String>) -> Self {
        Self {
            hunt_id: Some(hunt_id.into()),
            ..Self::default()
        }
    }

    /// Attach a raptor id.
    #[must_use]
    pub fn with_raptor(mut self, raptor_id: impl Into<String>) -> Self {
        self.raptor_id = Some(raptor_id.into());
        self
    }

    /// Attach browser context and target ids.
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

    /// Attach a task id.
    #[must_use]
    pub fn with_task(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }
}

/// One recorded event. `seq` is a per-`Telemetry` monotonic counter.
/// No free-text fields exist here by design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryEvent {
    /// Monotonic sequence within one `Telemetry` instance.
    pub seq: u64,
    /// Event kind.
    pub kind: EventKind,
    /// Outcome label for finished events (`ok`, `failed`, `cancelled`,
    /// `timeout`, `not_run`, `dropped`, or a hunt status label).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// Wall duration for finished spans, in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Hunt id, if scoped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hunt_id: Option<String>,
    /// Raptor id, if scoped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raptor_id: Option<String>,
    /// Browser context id, if scoped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_context_id: Option<String>,
    /// Target/tab id, if scoped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    /// Task id, if scoped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

/// Pluggable event destination. Implementations must be cheap and
/// non-blocking: `record` is called from async task code.
pub trait TelemetrySink: Send + Sync + 'static {
    /// Consume one event.
    fn record(&self, event: &TelemetryEvent);
}

/// Sink that discards everything (default when telemetry is unwired).
pub struct NoopSink;

impl TelemetrySink for NoopSink {
    fn record(&self, _event: &TelemetryEvent) {}
}

/// In-memory collector for tests and local inspection. The internal lock
/// is held only for the push/clone, never across an `.await`.
#[derive(Default)]
pub struct InMemorySink {
    events: Mutex<Vec<TelemetryEvent>>,
}

impl InMemorySink {
    /// Empty collector.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot of all recorded events, in `seq` order of arrival.
    #[must_use]
    pub fn events(&self) -> Vec<TelemetryEvent> {
        self.events
            .lock()
            .expect("in-memory sink mutex poisoned")
            .clone()
    }

    /// Number of recorded events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events
            .lock()
            .expect("in-memory sink mutex poisoned")
            .len()
    }

    /// True when nothing was recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drop all recorded events (counters in `Telemetry` are unaffected).
    pub fn clear(&self) {
        self.events
            .lock()
            .expect("in-memory sink mutex poisoned")
            .clear();
    }
}

impl TelemetrySink for InMemorySink {
    fn record(&self, event: &TelemetryEvent) {
        self.events
            .lock()
            .expect("in-memory sink mutex poisoned")
            .push(event.clone());
    }
}

/// Atomic counters derived from recorded events.
#[derive(Debug, Default)]
struct Counters {
    hunts_started: AtomicU64,
    hunts_finished: AtomicU64,
    hunts_cancelled: AtomicU64,
    hunts_timed_out: AtomicU64,
    hunts_failed_fast: AtomicU64,
    tasks_started: AtomicU64,
    tasks_completed: AtomicU64,
    tasks_failed: AtomicU64,
    tasks_cancelled: AtomicU64,
    raptors_created: AtomicU64,
    raptors_shutdown: AtomicU64,
    spans_dropped: AtomicU64,
    events_total: AtomicU64,
}

/// Point-in-time counter snapshot (queue/limiter occupancy is reported
/// separately via `PackLimiters::snapshot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    /// Hunts that emitted `hunt_started`.
    pub hunts_started: u64,
    /// Hunts that emitted `hunt_finished` (any outcome).
    pub hunts_finished: u64,
    /// Finished hunts whose outcome was `cancelled`.
    pub hunts_cancelled: u64,
    /// Finished hunts whose outcome was `timed_out`.
    pub hunts_timed_out: u64,
    /// Finished hunts whose outcome was `failed_fast`.
    pub hunts_failed_fast: u64,
    /// Tasks that emitted `task_started`.
    pub tasks_started: u64,
    /// Tasks finished with outcome `ok`.
    pub tasks_completed: u64,
    /// Tasks finished with outcome `failed`.
    pub tasks_failed: u64,
    /// Tasks finished with outcome `cancelled`/`timeout`.
    pub tasks_cancelled: u64,
    /// Raptors created.
    pub raptors_created: u64,
    /// Raptors shut down.
    pub raptors_shutdown: u64,
    /// Spans dropped without `finish` (counted as `dropped` finishes).
    pub spans_dropped: u64,
    /// All events recorded.
    pub events_total: u64,
}

/// Telemetry hub: owns the sink, the sequence counter and the atomic
/// counters. Clone the `Arc<Telemetry>` into schedulers/executors.
pub struct Telemetry {
    sink: Arc<dyn TelemetrySink>,
    seq: AtomicU64,
    counters: Counters,
}

impl Telemetry {
    /// Hub writing to `sink`.
    #[must_use]
    pub fn new(sink: Arc<dyn TelemetrySink>) -> Self {
        Self {
            sink,
            seq: AtomicU64::new(0),
            counters: Counters::default(),
        }
    }

    /// Hub that discards events but still keeps counters.
    #[must_use]
    pub fn noop() -> Self {
        Self::new(Arc::new(NoopSink))
    }

    /// Hub with an in-memory collector; returns the collector handle too.
    #[must_use]
    pub fn in_memory() -> (Arc<Self>, Arc<InMemorySink>) {
        let sink = Arc::new(InMemorySink::new());
        let telemetry = Arc::new(Self::new(Arc::clone(&sink) as Arc<dyn TelemetrySink>));
        (telemetry, sink)
    }

    /// The underlying sink.
    #[must_use]
    pub fn sink(&self) -> Arc<dyn TelemetrySink> {
        Arc::clone(&self.sink)
    }

    /// Record one event, updating counters from kind/outcome. Synchronous.
    pub fn record(
        &self,
        kind: EventKind,
        context: &SpanContext,
        outcome: Option<&str>,
        duration: Option<Duration>,
    ) {
        let event = TelemetryEvent {
            seq: self.seq.fetch_add(1, Ordering::SeqCst),
            kind,
            outcome: outcome.map(str::to_string),
            duration_ms: duration.map(duration_ms),
            hunt_id: context.hunt_id.clone(),
            raptor_id: context.raptor_id.clone(),
            browser_context_id: context.browser_context_id.clone(),
            target_id: context.target_id.clone(),
            task_id: context.task_id.clone(),
        };
        self.counters.events_total.fetch_add(1, Ordering::SeqCst);
        match kind {
            EventKind::HuntStarted => {
                self.counters.hunts_started.fetch_add(1, Ordering::SeqCst);
            }
            EventKind::HuntFinished => {
                self.counters.hunts_finished.fetch_add(1, Ordering::SeqCst);
                match outcome {
                    Some("cancelled") => {
                        self.counters.hunts_cancelled.fetch_add(1, Ordering::SeqCst);
                    }
                    Some("timed_out") => {
                        self.counters.hunts_timed_out.fetch_add(1, Ordering::SeqCst);
                    }
                    Some("failed_fast") => {
                        self.counters
                            .hunts_failed_fast
                            .fetch_add(1, Ordering::SeqCst);
                    }
                    _ => {}
                }
            }
            EventKind::RaptorCreated => {
                self.counters.raptors_created.fetch_add(1, Ordering::SeqCst);
            }
            EventKind::RaptorShutdown => {
                self.counters
                    .raptors_shutdown
                    .fetch_add(1, Ordering::SeqCst);
            }
            EventKind::TaskStarted => {
                self.counters.tasks_started.fetch_add(1, Ordering::SeqCst);
            }
            EventKind::TaskFinished => match outcome {
                Some("ok") => {
                    self.counters.tasks_completed.fetch_add(1, Ordering::SeqCst);
                }
                Some("failed") => {
                    self.counters.tasks_failed.fetch_add(1, Ordering::SeqCst);
                }
                Some("cancelled" | "timeout") => {
                    self.counters.tasks_cancelled.fetch_add(1, Ordering::SeqCst);
                }
                _ => {}
            },
        }
        self.sink.record(&event);
    }

    /// Note a span that was dropped without `finish`.
    fn note_span_dropped(&self) {
        self.counters.spans_dropped.fetch_add(1, Ordering::SeqCst);
    }

    /// Start a paired span: emits the `start` kind now; call
    /// [`TelemetrySpan::finish`] to emit `finish` with the duration.
    /// Called on `Arc<Telemetry>` so the span keeps the hub alive.
    #[must_use]
    pub fn span(
        self: &Arc<Self>,
        start: EventKind,
        finish: EventKind,
        context: SpanContext,
    ) -> TelemetrySpan {
        self.record(start, &context, None, None);
        TelemetrySpan {
            telemetry: Arc::clone(self),
            finish_kind: finish,
            context,
            started: Instant::now(),
            done: false,
        }
    }

    /// Counter snapshot.
    #[must_use]
    pub fn snapshot(&self) -> TelemetrySnapshot {
        let load = |counter: &AtomicU64| counter.load(Ordering::SeqCst);
        TelemetrySnapshot {
            hunts_started: load(&self.counters.hunts_started),
            hunts_finished: load(&self.counters.hunts_finished),
            hunts_cancelled: load(&self.counters.hunts_cancelled),
            hunts_timed_out: load(&self.counters.hunts_timed_out),
            hunts_failed_fast: load(&self.counters.hunts_failed_fast),
            tasks_started: load(&self.counters.tasks_started),
            tasks_completed: load(&self.counters.tasks_completed),
            tasks_failed: load(&self.counters.tasks_failed),
            tasks_cancelled: load(&self.counters.tasks_cancelled),
            raptors_created: load(&self.counters.raptors_created),
            raptors_shutdown: load(&self.counters.raptors_shutdown),
            spans_dropped: load(&self.counters.spans_dropped),
            events_total: load(&self.counters.events_total),
        }
    }
}

impl std::fmt::Debug for Telemetry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Telemetry")
            .field("snapshot", &self.snapshot())
            .finish()
    }
}

/// Milliseconds of a duration, saturating at `u64::MAX`.
#[must_use]
pub fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// RAII paired span. `finish` emits the finish kind with the elapsed
/// duration and outcome label; dropping without `finish` emits it with
/// outcome `dropped` and bumps the dropped-spans counter.
pub struct TelemetrySpan {
    telemetry: Arc<Telemetry>,
    finish_kind: EventKind,
    context: SpanContext,
    started: Instant,
    done: bool,
}

impl TelemetrySpan {
    /// Elapsed wall time since the span started.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// The span context (ids).
    #[must_use]
    pub fn context(&self) -> &SpanContext {
        &self.context
    }

    /// Emit the finish event with an outcome label and consume the span.
    pub fn finish(mut self, outcome: &str) {
        self.done = true;
        self.telemetry.record(
            self.finish_kind,
            &self.context,
            Some(outcome),
            Some(self.started.elapsed()),
        );
    }
}

impl Drop for TelemetrySpan {
    fn drop(&mut self) {
        if !self.done {
            self.telemetry.note_span_dropped();
            self.telemetry.record(
                self.finish_kind,
                &self.context,
                Some("dropped"),
                Some(self.started.elapsed()),
            );
        }
    }
}

impl std::fmt::Debug for TelemetrySpan {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TelemetrySpan")
            .field("kind", &self.finish_kind)
            .field("done", &self.done)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_and_sink_track_events() {
        let (telemetry, sink) = Telemetry::in_memory();
        let ctx = SpanContext::hunt("h1")
            .with_raptor("h1-t1")
            .with_context("ctx-1", "target-1")
            .with_task("t1");
        telemetry.record(EventKind::HuntStarted, &ctx, None, None);
        telemetry.record(EventKind::RaptorCreated, &ctx, None, None);
        telemetry.record(EventKind::TaskStarted, &ctx, None, None);
        telemetry.record(
            EventKind::TaskFinished,
            &ctx,
            Some("ok"),
            Some(Duration::from_millis(3)),
        );
        telemetry.record(
            EventKind::TaskFinished,
            &ctx,
            Some("failed"),
            Some(Duration::from_millis(1)),
        );
        let snapshot = telemetry.snapshot();
        assert_eq!(snapshot.hunts_started, 1);
        assert_eq!(snapshot.tasks_completed, 1);
        assert_eq!(snapshot.tasks_failed, 1);
        assert_eq!(snapshot.raptors_created, 1);
        assert_eq!(snapshot.events_total, 5);
        let events = sink.events();
        assert_eq!(events.len(), 5);
        assert_eq!(events[0].seq, 0);
        assert_eq!(events[4].seq, 4);
        assert_eq!(events[0].hunt_id.as_deref(), Some("h1"));
        assert_eq!(events[0].raptor_id.as_deref(), Some("h1-t1"));
        assert_eq!(events[0].browser_context_id.as_deref(), Some("ctx-1"));
        assert_eq!(events[0].target_id.as_deref(), Some("target-1"));
        assert_eq!(events[0].task_id.as_deref(), Some("t1"));
        assert_eq!(events[3].duration_ms, Some(3));
    }

    #[test]
    fn span_finish_and_drop_paths() {
        let (telemetry, sink) = Telemetry::in_memory();
        let ctx = SpanContext::hunt("h2").with_task("t9");
        let span = telemetry.span(EventKind::TaskStarted, EventKind::TaskFinished, ctx.clone());
        span.finish("ok");
        let dropped = telemetry.span(EventKind::TaskStarted, EventKind::TaskFinished, ctx);
        drop(dropped);
        let snapshot = telemetry.snapshot();
        assert_eq!(snapshot.tasks_started, 2);
        assert_eq!(snapshot.tasks_completed, 1);
        assert_eq!(snapshot.spans_dropped, 1);
        let outcomes: Vec<_> = sink
            .events()
            .into_iter()
            .filter(|event| event.kind == EventKind::TaskFinished)
            .map(|event| event.outcome)
            .collect();
        assert_eq!(
            outcomes,
            [Some("ok".to_string()), Some("dropped".to_string())]
        );
    }

    #[test]
    fn event_serializes_ids_without_extra_text_fields() {
        let (telemetry, sink) = Telemetry::in_memory();
        let ctx = SpanContext::hunt("h3").with_raptor("r3").with_task("t3");
        telemetry.record(EventKind::TaskFinished, &ctx, Some("failed"), None);
        let json = serde_json::to_string(&sink.events()).expect("events serialize");
        assert!(json.contains("\"kind\":\"task_finished\""), "{json}");
        assert!(json.contains("\"hunt_id\":\"h3\""), "{json}");
        assert!(json.contains("\"raptor_id\":\"r3\""), "{json}");
        assert!(json.contains("\"outcome\":\"failed\""), "{json}");
    }
}
