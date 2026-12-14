//! Per-Raptor pause contract: one actor pauses, siblings keep running, outcomes and cleanup.

use std::sync::Arc;
use std::time::Duration;

use rowser_flare::{
    EventLog, FlareError, FlareEventKind, FlareExpect, FlareIssuer, FlareKey, FlareOutcome,
    RaptorConfig, RaptorHandle, RaptorMonitor, RaptorState,
};
use tokio::sync::mpsc;

const ORIGIN: &str = "https://example.com";
const TOKEN_TTL: Duration = Duration::from_secs(300);
const PAUSE_TIMEOUT: Duration = Duration::from_secs(5);

fn issuer() -> Arc<FlareIssuer> {
    Arc::new(FlareIssuer::new(Arc::new(FlareKey::generate()), TOKEN_TTL).expect("valid ttl"))
}

fn config(id: &str, issuer: &Arc<FlareIssuer>, log: &EventLog) -> RaptorConfig {
    RaptorConfig::new(id, format!("tab-{id}"), Arc::clone(issuer))
        .with_pause_timeout(PAUSE_TIMEOUT)
        .with_log(log.clone())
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

async fn wait_exit(monitor: &RaptorMonitor) {
    for _ in 0..10_000 {
        if monitor.is_exited() {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("actor did not exit; state {:?}", monitor.state());
}

/// Evidence for phase 4: three Raptors in the same Hunt; A pauses for a human while B and C finish work.
#[tokio::test(start_paused = true)]
async fn siblings_keep_working_while_one_raptor_pauses() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    let b = RaptorHandle::spawn(config("b", &issuer, &log));
    let c = RaptorHandle::spawn(config("c", &issuer, &log));
    let a_monitor = a.monitor();
    let b_monitor = b.monitor();
    let c_monitor = c.monitor();

    let (prompt_tx, mut prompt_rx) = mpsc::channel(1);
    let (outcome_tx, mut outcome_rx) = mpsc::channel(1);
    let a_task = tokio::spawn(async move {
        let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
        prompt_tx
            .send(request)
            .await
            .expect("test receives the prompt");
        let outcome = wait.outcome().await;
        outcome_tx
            .send(outcome)
            .await
            .expect("test receives the outcome");
        a
    });

    let request = prompt_rx.recv().await.expect("prompt");
    assert_eq!(a_monitor.state(), RaptorState::PausedForHuman);
    assert!(!request.tunnel.is_closed());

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

    // A stays paused for the whole window; B and C need virtual time to finish their three units each.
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
    assert_eq!(
        a_monitor.state(),
        RaptorState::PausedForHuman,
        "siblings finishing must not resume A"
    );

    request.resolver.resume().expect("resume");
    assert_eq!(outcome_rx.recv().await, Some(FlareOutcome::Resumed));
    assert_eq!(a_monitor.state(), RaptorState::Ready);
    assert!(request.tunnel.is_closed());
    let a = a_task.await.expect("a joins");

    let events = log.snapshot();
    let paused = events
        .iter()
        .position(|event| event.raptor_id == "a" && event.kind == FlareEventKind::Paused)
        .expect("paused event");
    let resumed = events
        .iter()
        .position(|event| event.raptor_id == "a" && event.kind == FlareEventKind::Resumed)
        .expect("resumed event");
    assert!(paused < resumed);
    let finished: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            matches!(event.kind, FlareEventKind::WorkFinished(_))
                && (event.raptor_id == "b" || event.raptor_id == "c")
        })
        .map(|(index, _)| index)
        .collect();
    assert_eq!(finished.len(), 6, "B and C each finished three units");
    assert!(
        finished.iter().all(|index| *index < resumed),
        "all sibling work finished before A resumed"
    );
    assert!(
        events[resumed].at.duration_since(events[paused].at) >= Duration::from_millis(30),
        "A waited while B and C worked"
    );
    assert!(
        events
            .iter()
            .all(|event| !(event.kind == FlareEventKind::Paused && event.raptor_id != "a")),
        "only A paused"
    );

    // The token minted for A is bound to A and is spent on first verification.
    let bind = request.token.bind().clone();
    assert_eq!(bind.raptor_id, "a");
    assert_eq!(bind.tab_id, "tab-a");
    assert_eq!(bind.origin, ORIGIN);
    let verifier = issuer.verifier();
    let expected = FlareExpect::new("a", "tab-a", ORIGIN);
    let verified = verifier
        .verify(request.token.token(), &expected, bind.exp_unix - 1)
        .expect("token verifies");
    assert_eq!(verified, bind);
    assert_eq!(
        verifier.verify(request.token.token(), &expected, bind.exp_unix - 1),
        Err(FlareError::Replayed)
    );

    a.shutdown().await.expect("a shutdown");
    b.shutdown().await.expect("b shutdown");
    c.shutdown().await.expect("c shutdown");
}

#[tokio::test(start_paused = true)]
async fn resume_returns_resumed_and_closes_the_tunnel() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()));
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    assert_eq!(monitor.state(), RaptorState::PausedForHuman);
    assert!(!request.tunnel.is_closed());
    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    assert_eq!(monitor.state(), RaptorState::Ready);
    assert!(request.tunnel.is_closed());

    a.work("after-resume", 0).await.expect("work after resume");
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn cancel_returns_cancelled_and_closes_the_tunnel() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()));
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    request.resolver.cancel().expect("cancel");
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert_eq!(monitor.state(), RaptorState::Ready);
    assert!(request.tunnel.is_closed());

    a.work("after-cancel", 0).await.expect("work after cancel");
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn timeout_returns_timeout_and_cleans_up() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(
        config("a", &issuer, &EventLog::new()).with_pause_timeout(Duration::from_millis(50)),
    );
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    assert_eq!(monitor.state(), RaptorState::PausedForHuman);
    tokio::time::advance(Duration::from_millis(51)).await;
    assert_eq!(wait.outcome().await, FlareOutcome::Timeout);
    assert_eq!(monitor.state(), RaptorState::Ready);
    assert!(request.tunnel.is_closed());
    assert!(request.bind().exp_unix > 0);

    a.work("after-timeout", 0)
        .await
        .expect("work after timeout");
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn dropping_the_resolver_cancels_and_closes_the_tunnel() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()));
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    drop(request.resolver);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert_eq!(monitor.state(), RaptorState::Ready);
    assert!(request.tunnel.is_closed());

    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn shutdown_while_paused_cancels_closes_and_exits() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()));
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    a.shutdown().await.expect("shutdown");
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(request.tunnel.is_closed());
    assert_eq!(monitor.state(), RaptorState::Closed);
    assert!(monitor.is_exited());
}

#[tokio::test(start_paused = true)]
async fn dropping_the_handle_while_paused_cancels_closes_and_exits() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()));
    let monitor = a.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    drop(a);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    wait_exit(&monitor).await;
    assert_eq!(monitor.state(), RaptorState::Closed);
    assert!(request.tunnel.is_closed());
}

#[tokio::test(start_paused = true)]
async fn cancelling_one_raptor_leaves_the_sibling_running() {
    let issuer = issuer();
    let log = EventLog::new();
    let a = RaptorHandle::spawn(config("a", &issuer, &log));
    let b = RaptorHandle::spawn(config("b", &issuer, &log));
    let b_monitor = b.monitor();

    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    assert_eq!(b_monitor.state(), RaptorState::Ready);

    let b_task = tokio::spawn(async move {
        b.work("during-a", 10)
            .await
            .expect("b works while a is paused");
        b
    });
    wait_state(&b_monitor, RaptorState::Busy).await;
    tokio::time::advance(Duration::from_millis(11)).await;
    let b = b_task.await.expect("b joins");
    assert_eq!(b_monitor.state(), RaptorState::Ready);

    request.resolver.cancel().expect("cancel a");
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert_eq!(
        b_monitor.state(),
        RaptorState::Ready,
        "A's cancel must not cancel B"
    );

    b.work("after-a-cancelled", 0).await.expect("b still works");
    a.shutdown().await.expect("a shutdown");
    b.shutdown().await.expect("b shutdown");
}

#[tokio::test(start_paused = true)]
async fn work_moves_ready_busy_ready() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer, &EventLog::new()));
    let monitor = a.monitor();

    let task = tokio::spawn(async move {
        a.work("unit", 10).await.expect("work");
        a
    });
    wait_state(&monitor, RaptorState::Busy).await;
    tokio::time::advance(Duration::from_millis(11)).await;
    let a = task.await.expect("task joins");
    assert_eq!(monitor.state(), RaptorState::Ready);
    a.shutdown().await.expect("shutdown");
}
