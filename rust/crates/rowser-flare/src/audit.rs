//! Metadata-only audit trail for Flare pauses.
//!
//! Every record has a closed set of fields: [`FlareEvent`] carries `raptor_id`, an optional
//! `hunt_id`, an optional `origin`, an optional token `ttl_seconds`, the event kind (with its
//! `outcome` when it resolves a pause), and a timestamp. There is deliberately no field for a
//! token, a captcha/2FA code, typed text, a cookie or any page content, so those values cannot
//! reach the log through this API. `Debug` and the JSON line ([`EventLog::lines`]) print only
//! that closed set.
//!
//! `WorkStarted`/`WorkFinished` keep the caller's work label for compatibility; labels are
//! caller-supplied metadata and must stay non-sensitive. The label is not part of the audit line.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::ser::SerializeStruct;
use tokio::time::Instant;

/// Typed audit trail. Labels carry no token, code or secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlareEventKind {
    WorkStarted(String),
    WorkFinished(String),
    /// The ephemeral tunnel for a pause was created.
    Opened,
    /// The Raptor is paused waiting for a human decision.
    Paused,
    Resumed,
    TimedOut,
    Cancelled,
    Closed,
}

impl FlareEventKind {
    /// Stable audit label (never the work label itself).
    pub fn label(&self) -> &'static str {
        match self {
            Self::WorkStarted(_) => "work_started",
            Self::WorkFinished(_) => "work_finished",
            Self::Opened => "opened",
            Self::Paused => "paused",
            Self::Resumed => "resumed",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
            Self::Closed => "closed",
        }
    }

    /// The decision this event records, when it resolves a pause.
    pub fn outcome(&self) -> Option<&'static str> {
        match self {
            Self::Resumed => Some("resumed"),
            Self::TimedOut => Some("timeout"),
            Self::Cancelled => Some("cancelled"),
            _ => None,
        }
    }
}

/// Closed field set attached to a pause event. Everything is optional metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventContext {
    pub raptor_id: String,
    pub hunt_id: Option<String>,
    pub origin: Option<String>,
    pub ttl_seconds: Option<u64>,
}

impl EventContext {
    pub fn new(raptor_id: impl Into<String>) -> Self {
        Self { raptor_id: raptor_id.into(), ..Self::default() }
    }

    pub fn with_hunt_id(mut self, hunt_id: impl Into<String>) -> Self {
        self.hunt_id = Some(hunt_id.into());
        self
    }

    pub fn with_origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = Some(origin.into());
        self
    }

    pub fn with_ttl_seconds(mut self, ttl_seconds: u64) -> Self {
        self.ttl_seconds = Some(ttl_seconds);
        self
    }
}

/// One audit record. All fields are metadata; the JSON form is [`EventLog::lines`].
#[derive(Clone)]
pub struct FlareEvent {
    pub raptor_id: String,
    pub hunt_id: Option<String>,
    pub origin: Option<String>,
    pub ttl_seconds: Option<u64>,
    pub kind: FlareEventKind,
    /// Monotonic stamp: ordering, and virtual time in tests.
    pub at: Instant,
    /// Wall-clock stamp for the serialized audit line.
    pub at_unix_ms: u64,
}

impl fmt::Debug for FlareEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlareEvent")
            .field("raptor_id", &self.raptor_id)
            .field("hunt_id", &self.hunt_id)
            .field("origin", &self.origin)
            .field("ttl_seconds", &self.ttl_seconds)
            .field("event", &self.kind.label())
            .field("outcome", &self.kind.outcome())
            .field("at_unix_ms", &self.at_unix_ms)
            .finish()
    }
}

impl Serialize for FlareEvent {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut record = serializer.serialize_struct("FlareEvent", 7)?;
        record.serialize_field("raptor_id", &self.raptor_id)?;
        record.serialize_field("hunt_id", &self.hunt_id)?;
        record.serialize_field("origin", &self.origin)?;
        record.serialize_field("ttl_seconds", &self.ttl_seconds)?;
        record.serialize_field("event", self.kind.label())?;
        record.serialize_field("outcome", &self.kind.outcome())?;
        record.serialize_field("at_unix_ms", &self.at_unix_ms)?;
        record.end()
    }
}

/// Shared event log for a Hunt/supervisor. Cloneable.
#[derive(Clone, Default)]
pub struct EventLog {
    events: Arc<Mutex<Vec<FlareEvent>>>,
}

impl EventLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an event without context (kept for the original API).
    pub fn push(&self, raptor_id: &str, kind: FlareEventKind) {
        self.record(&EventContext::new(raptor_id), kind);
    }

    /// Record an event with the closed metadata set.
    pub fn record(&self, context: &EventContext, kind: FlareEventKind) {
        let event = FlareEvent {
            raptor_id: context.raptor_id.clone(),
            hunt_id: context.hunt_id.clone(),
            origin: context.origin.clone(),
            ttl_seconds: context.ttl_seconds,
            kind,
            at: Instant::now(),
            at_unix_ms: unix_now_ms(),
        };
        self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(event);
    }

    pub fn snapshot(&self) -> Vec<FlareEvent> {
        self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn clear(&self) {
        self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
    }

    /// The audit trail as JSON lines: metadata-only, closed fields.
    ///
    /// The closed field set always serializes; a line that somehow cannot be serialized is
    /// skipped instead of panicking the audit path (no production `expect`).
    pub fn lines(&self) -> Vec<String> {
        self.snapshot().iter().filter_map(|event| serde_json::to_string(event).ok()).collect()
    }
}

impl fmt::Debug for EventLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventLog").field("events", &self.snapshot().len()).finish()
    }
}

fn unix_now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)).unwrap_or(0)
}
