//! Audit contract: metadata-only events with a closed field set, one outcome per pause, and no
//! token/code canary in the debug or serialized forms.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use rowser_flare::{EventContext, EventLog, FlareEvent, FlareEventKind, FlareIssuer, FlareKey, FlareOutcome, RaptorConfig, RaptorHandle};
use serde_json::Value;

const ORIGIN: &str = "https://example.com";
const TOKEN_TTL: Duration = Duration::from_secs(300);
const HUNT: &str = "hunt-1";

fn issuer() -> Arc<FlareIssuer> {
    Arc::new(FlareIssuer::new(Arc::new(FlareKey::generate()), TOKEN_TTL).expect("valid ttl"))
}

fn config(id: &str, issuer: &Arc<FlareIssuer>, log: &EventLog) -> RaptorConfig {
    RaptorConfig::new(id, format!("tab-{id}"), Arc::clone(issuer)).with_pause_timeout(Duration::from_secs(5)).with_log(log.clone()).with_hunt_id(HUNT)
}

fn find<'a>(events: &'a [FlareEvent], raptor_id: &str, label: &str) -> Option<&'a FlareEvent> {
    events.iter().find(|event| event.raptor_id == raptor_id && event.kind.label() == label)
}

fn closed_keys() -> BTreeSet<String> {
    ["at_unix_ms", "event", "hunt_id", "origin", "outcome", "raptor_id", "ttl_seconds"].iter().map(|key| (*key).to_owned()).collect()
}

#[tokio::test(start_paused = true)]
async fn pause_and_resume_record_the_closed_field_set() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    a.shutdown().await.expect("shutdown");

    let events = log.snapshot();
    let opened = find(&events, "a", "opened").expect("opened event");
    let paused = find(&events, "a", "paused").expect("paused event");
    let resumed = find(&events, "a", "resumed").expect("resumed event");
    assert!(events.iter().position(|event| event.kind.label() == "opened") < events.iter().position(|event| event.kind.label() == "paused"));
    assert!(events.iter().position(|event| event.kind.label() == "paused") < events.iter().position(|event| event.kind.label() == "resumed"));

    for event in [opened, paused, resumed] {
        assert_eq!(event.hunt_id.as_deref(), Some(HUNT));
        assert_eq!(event.origin.as_deref(), Some(ORIGIN));
        assert_eq!(event.ttl_seconds, Some(TOKEN_TTL.as_secs()));
        assert!(event.at_unix_ms > 0);
    }
    assert_eq!(resumed.kind.outcome(), Some("resumed"));
    assert_eq!(paused.kind.outcome(), None);

    for line in log.lines() {
        let value: Value = serde_json::from_str(&line).expect("audit line is JSON");
        let keys: BTreeSet<String> = value.as_object().expect("object").keys().cloned().collect();
        assert_eq!(keys, closed_keys(), "no field outside the closed set: {line}");
    }
}

#[tokio::test(start_paused = true)]
async fn cancel_timeout_and_shutdown_have_one_outcome_each() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    let b = RaptorHandle::spawn(config("b", &issuer, &log).with_pause_timeout(Duration::from_millis(50)));
    let c = RaptorHandle::spawn(config("c", &issuer, &log));

    let (request_a, wait_a) = a.request_flare(ORIGIN).await.expect("a flare");
    request_a.resolver.cancel().expect("cancel a");
    assert_eq!(wait_a.outcome().await, FlareOutcome::Cancelled);

    let (_request_b, wait_b) = b.request_flare(ORIGIN).await.expect("b flare");
    tokio::time::advance(Duration::from_millis(51)).await;
    assert_eq!(wait_b.outcome().await, FlareOutcome::Timeout);

    let (request_c, wait_c) = c.request_flare(ORIGIN).await.expect("c flare");
    c.shutdown().await.expect("shutdown c");
    assert_eq!(wait_c.outcome().await, FlareOutcome::Cancelled);
    drop(request_c);

    a.shutdown().await.expect("shutdown a");
    b.shutdown().await.expect("shutdown b");

    let events = log.snapshot();
    let outcomes =
        |raptor: &str| -> Vec<&'static str> { events.iter().filter(|event| event.raptor_id == raptor).filter_map(|event| event.kind.outcome()).collect() };
    assert_eq!(outcomes("a"), vec!["cancelled"]);
    assert_eq!(outcomes("b"), vec!["timeout"]);
    assert_eq!(outcomes("c"), vec!["cancelled"]);

    // Each Raptor's last event is its actor Close.
    for raptor in ["a", "b", "c"] {
        let last = events.iter().rev().find(|event| event.raptor_id == raptor).expect("events per raptor");
        assert_eq!(last.kind, FlareEventKind::Closed, "{raptor} closes last");
    }
}

#[tokio::test(start_paused = true)]
async fn token_and_jti_never_reach_debug_or_the_audit_lines() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    let token = request.token().to_owned();
    let jti = request.bind().jti.clone();
    let debug_request = format!("{request:?}");
    let debug_resolver = format!("{:?}", request.resolver);
    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    a.shutdown().await.expect("shutdown");

    assert!(debug_request.contains("[redacted]"));
    assert!(!debug_request.contains(&token), "token leaked in {debug_request}");
    assert_eq!(debug_resolver, "FlareResolver { pending: true }");
    for line in log.lines() {
        assert!(!line.contains(&token), "token leaked in {line}");
        assert!(!line.contains(&jti), "jti leaked in {line}");
        assert!(!line.contains("flr1."), "token prefix leaked in {line}");
    }
}

#[tokio::test(start_paused = true)]
async fn work_labels_stay_out_of_the_audit_lines() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    a.work("unit-label-xyz", 0).await.expect("work");
    a.shutdown().await.expect("shutdown");

    let events = log.snapshot();
    let started = find(&events, "a", "work_started").expect("work started");
    assert_eq!(started.kind, FlareEventKind::WorkStarted("unit-label-xyz".into()));
    assert!(!format!("{started:?}").contains("unit-label-xyz"), "the label is not part of the audit debug");
    for line in log.lines() {
        assert!(!line.contains("unit-label-xyz"));
        assert!(!line.contains("label"));
    }
}

#[test]
fn push_keeps_the_legacy_context_empty() {
    let log = EventLog::new();
    log.push("r1", FlareEventKind::Paused);
    let events = log.snapshot();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].raptor_id, "r1");
    assert_eq!(events[0].hunt_id, None);
    assert_eq!(events[0].origin, None);
    assert_eq!(events[0].ttl_seconds, None);
    assert_eq!(events[0].kind.outcome(), None);
}

#[test]
fn event_context_builder_is_explicit() {
    let context = EventContext::new("r1").with_hunt_id("h").with_origin(ORIGIN).with_ttl_seconds(60);
    assert_eq!(context.raptor_id, "r1");
    assert_eq!(context.hunt_id.as_deref(), Some("h"));
    assert_eq!(context.origin.as_deref(), Some(ORIGIN));
    assert_eq!(context.ttl_seconds, Some(60));
}
