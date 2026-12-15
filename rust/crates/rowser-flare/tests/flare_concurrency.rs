//! P4-07: concurrency and TTL under virtual time (`tokio::time::pause`), no real sleep.
//!
//! Three Raptors share one Hunt: A pauses for a human while B and C finish their units. Decisions
//! (resume/cancel/timeout) are independent per Raptor, a dropped request never leaks a tunnel, and
//! the audit trail is consistent for every pause.

use std::sync::Arc;
use std::time::Duration;

use rowser_flare::{
    EventLog, FlareError, FlareExpect, FlareIssuer, FlareKey, FlareOutcome, RaptorConfig, RaptorHandle, RaptorMonitor, RaptorState, TunnelRegistry,
};

const ORIGIN: &str = "https://example.com";
const TOKEN_TTL: Duration = Duration::from_secs(300);
const HUNT: &str = "hunt-7";

fn issuer() -> Arc<FlareIssuer> {
    Arc::new(FlareIssuer::new(Arc::new(FlareKey::generate()), TOKEN_TTL).expect("valid ttl"))
}

fn config(id: &str, issuer: &Arc<FlareIssuer>, log: &EventLog) -> RaptorConfig {
    RaptorConfig::new(id, format!("tab-{id}"), Arc::clone(issuer)).with_pause_timeout(Duration::from_secs(5)).with_log(log.clone()).with_hunt_id(HUNT)
}

async fn wait_state(monitor: &RaptorMonitor, want: RaptorState) {
    for _ in 0..10_000 {
        if monitor.state() == want {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("state did not become {want:?}; got {:?}", monitor.state());
}

#[tokio::test(start_paused = true)]
async fn siblings_finish_while_a_waits_and_the_decision_is_virtual() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log).with_pause_timeout(Duration::from_millis(100)));
    let b = RaptorHandle::spawn(config("b", &issuer, &log));
    let c = RaptorHandle::spawn(config("c", &issuer, &log));
    let a_monitor = a.monitor();
    let b_monitor = b.monitor();
    let c_monitor = c.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("a flare");
    assert_eq!(a_monitor.state(), RaptorState::PausedForHuman);

    let b_task = tokio::spawn(async move {
        for index in 0..3 {
            b.work(format!("b{index}"), 10).await.expect("b work");
        }
        b
    });
    let c_task = tokio::spawn(async move {
        for index in 0..3 {
            c.work(format!("c{index}"), 10).await.expect("c work");
        }
        c
    });
    wait_state(&b_monitor, RaptorState::Busy).await;
    wait_state(&c_monitor, RaptorState::Busy).await;
    for _ in 0..100 {
        tokio::time::advance(Duration::from_millis(10)).await;
        tokio::task::yield_now().await;
        if b_task.is_finished() && c_task.is_finished() {
            break;
        }
    }
    let b = b_task.await.expect("b joins");
    let c = c_task.await.expect("c joins");
    assert_eq!(b_monitor.state(), RaptorState::Ready);
    assert_eq!(c_monitor.state(), RaptorState::Ready);
    assert_eq!(a_monitor.state(), RaptorState::PausedForHuman, "siblings finishing must not resume A");
    assert!(!request.tunnel.is_expired(), "30 ms of virtual time is below the 100 ms pause deadline");

    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    assert_eq!(a_monitor.state(), RaptorState::Ready);
    assert!(request.tunnel.is_closed());

    // The token minted for A is bound to A and is spent on first verification.
    let bind = request.token.bind().clone();
    let verifier = issuer.verifier();
    let expected = FlareExpect::new("a", "tab-a", ORIGIN);
    verifier.verify(request.token.token(), &expected, bind.exp_unix - 1).expect("token verifies");
    assert_eq!(verifier.verify(request.token.token(), &expected, bind.exp_unix - 1), Err(FlareError::Replayed));

    a.shutdown().await.expect("a shutdown");
    b.shutdown().await.expect("b shutdown");
    c.shutdown().await.expect("c shutdown");
}

#[tokio::test(start_paused = true)]
async fn resume_cancel_timeout_decisions_are_independent() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    let b = RaptorHandle::spawn(config("b", &issuer, &log));
    let c = RaptorHandle::spawn(config("c", &issuer, &log).with_pause_timeout(Duration::from_millis(50)));

    let (request_a, wait_a) = a.request_flare(ORIGIN).await.expect("a flare");
    let (request_b, wait_b) = b.request_flare(ORIGIN).await.expect("b flare");
    let (request_c, wait_c) = c.request_flare(ORIGIN).await.expect("c flare");
    request_a.resolver.resume().expect("resume a");
    request_b.resolver.cancel().expect("cancel b");
    tokio::time::advance(Duration::from_millis(51)).await;

    assert_eq!(wait_a.outcome().await, FlareOutcome::Resumed);
    assert_eq!(wait_b.outcome().await, FlareOutcome::Cancelled);
    assert_eq!(wait_c.outcome().await, FlareOutcome::Timeout);
    assert!(request_a.tunnel.is_closed());
    assert!(request_b.tunnel.is_closed());
    assert!(request_c.tunnel.is_closed());

    a.shutdown().await.expect("a shutdown");
    b.shutdown().await.expect("b shutdown");
    c.shutdown().await.expect("c shutdown");
}

#[tokio::test(start_paused = true)]
async fn dropping_the_request_cancels_without_leaking_a_tunnel() {
    let issuer = issuer();
    let registry = Arc::new(TunnelRegistry::new());
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()).with_tunnel_registry(Arc::clone(&registry)));
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    let view = request.tunnel.clone();
    assert_eq!(registry.live(), 1);
    drop(request); // resolver + tunnel handle gone: the actor must cancel and close the tunnel
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(view.is_closed());
    assert_eq!(registry.live(), 0);
    wait_state(&monitor, RaptorState::Ready).await;
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn audit_is_consistent_for_every_pause() {
    for round in 0..3 {
        let issuer = issuer();
        let log = EventLog::new();
        let a = RaptorHandle::spawn(config("a", &issuer, &log));
        let b = RaptorHandle::spawn(config("b", &issuer, &log));
        let c = RaptorHandle::spawn(config("c", &issuer, &log).with_pause_timeout(Duration::from_millis(20)));

        let (request_a, wait_a) = a.request_flare(ORIGIN).await.expect("a flare");
        let (request_b, wait_b) = b.request_flare(ORIGIN).await.expect("b flare");
        let (_request_c, wait_c) = c.request_flare(ORIGIN).await.expect("c flare");
        request_a.resolver.resume().expect("resume a");
        request_b.resolver.cancel().expect("cancel b");
        tokio::time::advance(Duration::from_millis(21)).await;
        assert_eq!(wait_a.outcome().await, FlareOutcome::Resumed);
        assert_eq!(wait_b.outcome().await, FlareOutcome::Cancelled);
        assert_eq!(wait_c.outcome().await, FlareOutcome::Timeout);
        a.shutdown().await.expect("a shutdown");
        b.shutdown().await.expect("b shutdown");
        c.shutdown().await.expect("c shutdown");

        let events = log.snapshot();
        for raptor in ["a", "b", "c"] {
            let labels: Vec<&str> = events.iter().filter(|event| event.raptor_id == raptor).map(|event| event.kind.label()).collect();
            let opened = labels.iter().position(|label| *label == "opened").expect("opened");
            let paused = labels.iter().position(|label| *label == "paused").expect("paused");
            let resolutions: Vec<usize> = (0..labels.len()).filter(|index| matches!(labels[*index], "resumed" | "timed_out" | "cancelled")).collect();
            assert_eq!(resolutions.len(), 1, "round {round} {raptor}: exactly one resolution, got {labels:?}");
            assert!(opened < paused && paused < resolutions[0], "round {round} {raptor}: {labels:?}");
            assert_eq!(labels.last(), Some(&"closed"), "round {round} {raptor}: closed last, got {labels:?}");
        }
        let expected = [("a", "resumed"), ("b", "cancelled"), ("c", "timeout")];
        for (raptor, outcome) in expected {
            let event = events.iter().find(|event| event.raptor_id == raptor && event.kind.outcome().is_some()).expect("resolution");
            assert_eq!(event.kind.outcome(), Some(outcome), "round {round} {raptor}");
            assert_eq!(event.hunt_id.as_deref(), Some(HUNT));
            assert_eq!(event.origin.as_deref(), Some(ORIGIN));
            assert_eq!(event.ttl_seconds, Some(TOKEN_TTL.as_secs()));
        }
    }
}
