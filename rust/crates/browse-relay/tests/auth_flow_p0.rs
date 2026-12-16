//! P0 auth engine wiring through the unified `FlareActor`: one lease per flow, journal v2
//! metadata (flow_id/step_index/step_kind) with tolerant rollback, step advance updates and
//! terminal cleanup; canary secret/token never reaches journal/audit.

use std::sync::Arc;
use std::time::Duration;

use browse_relay::human_control::FlareActor;
use rowser_flare::{EventLog, PauseJournal};
use rowser_stream::auth::{ChallengeKind, FlowState};
use rowser_stream::state::{AuthFlowStart, HumanControl, HumanControlConfig, LeaseState};
use rowser_stream::token::{StreamKey, TokenService};

#[test]
fn flow_actor_journals_v2_steps_advances_and_cleans_up_terminal() {
    let path = std::env::temp_dir().join(format!("browse-relay-flow-journal-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let control = Arc::new(HumanControl::with_config(
        Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([91u8; 32])))),
        HumanControlConfig { pause_timeout: Duration::from_secs(600), resume_ttl: Duration::from_secs(120) },
    ));
    let actor = FlareActor::new(control.clone(), EventLog::new(), Arc::new(PauseJournal::open(&path)));
    let steps = [ChallengeKind::Password, ChallengeKind::Totp];
    let mut begun = actor
        .begin_flow_at(
            "raptor-1",
            "7",
            "https://github.com",
            AuthFlowStart { flow_id: Some("flow-login"), steps: &steps, step_timeout: Duration::from_secs(30), now: 1_000 },
            Duration::from_secs(60),
        )
        .expect("flow begins");
    let token = begun.take_token().expect("capability token is returned once out-of-band");
    let challenge_id = begun.challenge_id.clone();
    assert_eq!(begun.lease.state, LeaseState::Paused);
    assert_eq!(begun.lease.flow_state, Some(FlowState::AwaitingFactor));
    assert_eq!(begun.lease.flow_id.as_deref(), Some("flow-login"));
    assert_eq!(begun.lease.step_index, Some(0));
    assert_eq!(begun.lease.step_kind, Some(ChallengeKind::Password));

    // Journal v2: closed flow metadata only; the capability is never persisted.
    let entries = actor.journal_entries();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry.schema, rowser_flare::journal::JOURNAL_SCHEMA_V2);
    assert_eq!(entry.flow_id.as_deref(), Some("flow-login"));
    assert_eq!(entry.step_index, Some(0));
    assert_eq!(entry.step_kind.as_deref(), Some("password"));
    let file = std::fs::read_to_string(&path).expect("journal exists");
    assert!(file.contains("\"schema\":2"));
    assert!(file.contains("\"flow_id\":\"flow-login\""));
    assert!(!file.contains(token.token()), "capability token never reaches the journal");
    assert!(!file.contains("rstr1."));

    // Advance step 0 -> 1 on the same lease; journal v2 updates step metadata.
    let advanced = actor.advance_step_at(&challenge_id, 1_010).expect("step advances");
    assert_eq!(advanced.challenge_id, challenge_id, "one lease for the whole flow");
    assert_eq!(advanced.step_index, Some(1));
    assert_eq!(advanced.step_kind, Some(ChallengeKind::Totp));
    assert_eq!(advanced.flow_state, Some(FlowState::AwaitingFactor));
    let entries = actor.journal_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].flow_id.as_deref(), Some("flow-login"));
    assert_eq!(entries[0].step_index, Some(1));
    assert_eq!(entries[0].step_kind.as_deref(), Some("totp"));
    assert_eq!(entries[0].deadline_unix, 1_040);

    // Terminal release closes the flow and removes the journal entry; audit lines stay closed.
    let resumed = actor.resume(&challenge_id).expect("release resumes");
    assert_eq!(resumed.state, LeaseState::Resumed);
    assert_eq!(resumed.flow_state, Some(FlowState::Succeeded));
    assert!(actor.journal_entries().is_empty(), "terminal cleanup removed the journal entry");
    let audit = actor.audit_lines().join("\n");
    assert!(!audit.contains("rstr1."), "{audit}");
    assert!(!audit.contains(token.token()), "{audit}");
    drop(token);
    let _ = std::fs::remove_file(&path);
}
