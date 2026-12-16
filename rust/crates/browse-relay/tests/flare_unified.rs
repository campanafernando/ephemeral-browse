//! Unified HITL: one `FlareActor` owns the lease (`HumanControl`), the Flare audit `EventLog`
//! and the durable journal. Virtual clock only: no Chrome, no relay, no network.
//!
//! Proves: three Raptors are independent (A paused, B/C keep working), resume returns
//! `resumed`, the deadline returns `timeout`, cancel returns `cancelled`, the audit carries ids
//! and ttl (never a token), and a second pause on the same session is refused (no double HITL).

use std::sync::Arc;
use std::time::Duration;

use browse_relay::human_control::FlareActor;
use rowser_flare::{EventLog, FlareOutcome, PauseJournal};
use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState};
use rowser_stream::token::{StreamKey, TokenService};

const PAUSE: Duration = Duration::from_secs(600);

fn control() -> Arc<HumanControl> {
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::generate())));
    Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout: PAUSE, resume_ttl: Duration::from_secs(120) }))
}

fn scratch(name: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("flare-unified-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the scratch directory");
    dir
}

#[test]
fn flare_unified_lease_pauses_one_raptor_and_audits_without_token() {
    let dir = scratch("main");
    let control = control();
    let log = EventLog::new();
    let actor = FlareActor::new(control.clone(), log.clone(), Arc::new(PauseJournal::open(dir.join("journal.json"))));

    // A pauses: the agent is refused on A's lease while the human holds it.
    let mut a = actor.begin_at("r-a", "10", "https://a.example", "flare", Duration::from_secs(60), 1_000).expect("A starts");
    assert_eq!(a.lease.state, LeaseState::Paused);
    assert!(control.ensure_agent_allowed(&a.challenge_id).is_err(), "A is paused for the human");
    let token_a = a.take_token().expect("A has one out-of-band capability").token().to_string();
    assert!(token_a.starts_with("rstr1."), "the capability is a stream token");

    // B and C are separate Raptors with their own sessions: they keep working (not paused)
    // while A waits, and complete independently.
    assert!(control.is_agent_paused("r-a", "10", "https://a.example"));
    let b = control.begin_challenge_at("r-b", "11", "https://b.example", "generic", 1_000).expect("B starts");
    let c = control.begin_challenge_at("r-c", "12", "https://c.example", "generic", 1_000).expect("C starts");
    for sibling in [&b, &c] {
        assert!(control.ensure_agent_allowed(&sibling.challenge_id).is_ok(), "a sibling Raptor keeps running");
        assert!(!control.is_agent_paused(&sibling.raptor_id, &sibling.tab_id, &sibling.origin));
    }
    control.release(&b.challenge_id).expect("B completes");
    control.release(&c.challenge_id).expect("C completes");

    // No double HITL: the same session cannot start a second pause.
    let duplicate = actor.begin_at("r-a", "10", "https://a.example", "flare", Duration::from_secs(60), 1_001);
    assert!(matches!(duplicate, Err(rowser_stream::StreamError::Busy)), "a second pause on the same session is refused");

    // Resume: the human hands A back.
    let resumed = actor.resume(&a.challenge_id).expect("A resumes");
    assert_eq!(resumed.state, LeaseState::Resumed);
    assert_eq!(resumed.outcome.as_deref(), Some("resumed"));
    assert!(control.ensure_agent_allowed(&a.challenge_id).is_ok(), "the agent can drive A again");

    // Timeout: the pause deadline passes (virtual time, no sleep).
    let d = actor.begin_at("r-d", "13", "https://d.example", "flare", Duration::from_secs(60), 2_000).expect("D starts");
    assert_eq!(control.expire_due_at(2_000 + PAUSE.as_secs()), 1, "D's deadline expires exactly once");
    actor.record_outcome(&d.challenge_id, FlareOutcome::Timeout);
    let expired = control.state(&d.challenge_id).expect("D is still known").state;
    assert_eq!(expired, LeaseState::Expired);

    // Timeout through the actor (the card path): terminal failed with outcome timed_out.
    let e = actor.begin_at("r-e", "14", "https://e.example", "flare", Duration::from_secs(60), 3_000).expect("E starts");
    let timed = actor.timeout(&e.challenge_id).expect("E times out");
    assert_eq!(timed.state, LeaseState::Failed);
    assert_eq!(timed.outcome.as_deref(), Some("timed_out"));

    // Cancel/release without an answer: terminal failed, outcome cancelled.
    let f = actor.begin_at("r-f", "15", "https://f.example", "flare", Duration::from_secs(60), 4_000).expect("F starts");
    let cancelled = actor.cancel(&f.challenge_id, "cancelled").expect("F cancels");
    assert_eq!(cancelled.state, LeaseState::Failed);
    assert_eq!(cancelled.outcome.as_deref(), Some("cancelled"));

    // The integrated audit: one line per lifecycle event, closed fields, ids + ttl, no token.
    let lines = log.lines();
    let joined = lines.join("\n");
    for needle in [
        "\"event\":\"opened\"",
        "\"event\":\"paused\"",
        "\"event\":\"resumed\"",
        "\"event\":\"timed_out\"",
        "\"event\":\"cancelled\"",
        "\"raptor_id\":\"r-a\"",
        "\"ttl_seconds\":",
    ] {
        assert!(joined.contains(needle), "audit is missing {needle}:\n{joined}");
    }
    assert!(joined.contains("\"outcome\":\"resumed\"") && joined.contains("\"outcome\":\"timeout\""), "outcomes are recorded:\n{joined}");
    assert!(!joined.contains(&token_a), "the capability never reaches the audit:\n{joined}");
    assert!(!joined.contains("rstr1."), "no token prefix in the audit:\n{joined}");
    // The journal only holds metadata too, and every finished pause removed its entry.
    assert!(actor.journal_entries().is_empty(), "finished pauses leave no journal entry: {:?}", actor.journal_entries());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pause resolved outside the actor (the stream's own `release` message, or a deadline seen by
/// a state read) is finished by `reconcile` with the lease's true outcome, once, so the two audit
/// trails agree and both stay metadata-only/closed.
#[test]
fn terminal_pause_reconciled_once_in_both_trails_with_closed_fields() {
    let dir = scratch("reconcile");
    let control = control();
    let log = EventLog::new();
    let actor = FlareActor::new(control.clone(), log.clone(), Arc::new(PauseJournal::open(dir.join("journal.json"))));

    // Resumed outside the actor: the journal entry must not survive to be reaped as a timeout.
    let mut a = actor.begin_at("r-a", "10", "https://a.example", "flare", Duration::from_secs(60), 1_000).expect("A starts");
    let token_a = a.take_token().expect("A's capability").token().to_string();
    let released = control.release_at(&a.challenge_id, 1_030).expect("A released out of band");
    assert_eq!(released.state, LeaseState::Resumed);
    assert!(actor.reconcile(&released), "the stale pause is finished with its true outcome");
    assert!(!actor.reconcile(&released), "reconcile is idempotent");
    let lines = log.lines().join("\n");
    assert!(lines.contains("\"event\":\"resumed\"") && !lines.contains("\"event\":\"timed_out\""), "a resumed pause is never audited as a timeout:\n{lines}");
    assert!(actor.journal_entries().is_empty(), "{:?}", actor.journal_entries());

    // Expired: reconciled as a timeout.
    let b = actor.begin_at("r-b", "11", "https://b.example", "flare", Duration::from_secs(60), 2_000).expect("B starts");
    assert_eq!(control.expire_due_at(2_000 + PAUSE.as_secs()), 1);
    let expired = control.state(&b.challenge_id).expect("B is still known");
    assert_eq!(expired.state, LeaseState::Expired);
    assert!(actor.reconcile(&expired));
    let lines = log.lines().join("\n");
    assert!(lines.contains("\"raptor_id\":\"r-b\"") && lines.contains("\"event\":\"timed_out\""), "{lines}");
    assert!(actor.journal_entries().is_empty(), "{:?}", actor.journal_entries());

    // Trail 1 (Flare EventLog): every line has exactly the closed seven-field set.
    let closed = ["at_unix_ms", "event", "hunt_id", "origin", "outcome", "raptor_id", "ttl_seconds"];
    for line in log.lines() {
        let value: serde_json::Value = serde_json::from_str(&line).expect("an audit line is JSON");
        let object = value.as_object().expect("an audit line is an object");
        assert_eq!(object.len(), closed.len(), "{line}");
        assert!(object.keys().all(|key| closed.contains(&key.as_str())), "unexpected field in {line}");
    }

    // Trail 2 (HumanControl AuditRecord): documented event/outcome vocabulary only, no capability.
    let audit = control.audit();
    let events = ["start", "take_over", "auth", "resume_auth", "auth_renewed", "release", "revoke", "expire", "disconnect", "auth_failed"];
    assert!(audit.iter().any(|record| record.event == "release" && record.outcome == "resumed"), "{audit:?}");
    assert!(audit.iter().any(|record| record.event == "expire" && record.outcome == "expired"), "{audit:?}");
    for record in &audit {
        assert!(events.contains(&record.event.as_str()), "undocumented audit event {:?}", record.event);
        let line = format!("{record:?}");
        assert!(!line.contains("rstr1.") && !line.contains(&token_a), "the capability never reaches the audit: {line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
