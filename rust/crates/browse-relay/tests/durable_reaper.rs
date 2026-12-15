//! Durable pause journal + reaper: lease metadata survives a restart, expired entries are reaped
//! (and audited), live ones are kept, the file is 0600 metadata-only, and a half-written file
//! never breaks the relay. Virtual clock; no Chrome.

use std::sync::Arc;
use std::time::Duration;

use browse_relay::human_control::FlareActor;
use rowser_flare::{EventLog, PauseJournal};
use rowser_stream::state::{HumanControl, HumanControlConfig};
use rowser_stream::token::{StreamKey, TokenService};

const CANARY: &str = "CANARY-journal-secret-never-on-disk";

fn control(pause: Duration) -> Arc<HumanControl> {
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::generate())));
    Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout: pause, resume_ttl: Duration::from_secs(120) }))
}

fn scratch(name: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("durable-reaper-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the scratch directory");
    dir
}

#[test]
fn durable_reaper_reaps_expired_keeps_live_and_survives_restart() {
    let dir = scratch("restart");
    let path = dir.join("human-control-journal.json");

    // First "process": two pauses with a 60s deadline, started 1000s apart.
    let (token_a, challenge_a) = {
        let first = FlareActor::new(control(Duration::from_secs(60)), EventLog::new(), Arc::new(PauseJournal::open(&path)));
        let mut a = first.begin_at("r-a", "10", "https://a.example", "flare", Duration::from_secs(60), 1_000).expect("A starts");
        let _b = first.begin_at("r-b", "11", "https://b.example", "flare", Duration::from_secs(60), 2_000).expect("B starts");
        let token = a.take_token().expect("A's capability").token().to_string();
        (token, a.challenge_id.clone())
    }; // dropped: no RAII cleanup of the journal, as after a crash

    // The file is metadata-only (0600, no token, no canary) and holds both pauses.
    let bytes = std::fs::read_to_string(&path).expect("the journal exists");
    assert!(!bytes.contains(&token_a), "the capability never reaches the journal: {bytes}");
    assert!(!bytes.contains(CANARY), "{bytes}");
    assert!(bytes.contains(&challenge_a) && bytes.contains("https://a.example") && bytes.contains("\"ttl_seconds\":60"), "{bytes}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).expect("journal metadata").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the journal is private (0600), got {mode:o}");
    }

    // Restart: a fresh actor reads the same file. B's deadline (2060) is in the future, A's (1060) is not.
    let log = EventLog::new();
    let restarted = FlareActor::new(control(Duration::from_secs(60)), log.clone(), Arc::new(PauseJournal::open(&path)));
    assert_eq!(restarted.journal_entries().len(), 2, "a restart reloads both entries");
    assert_eq!(restarted.reap_due(1_061), 1, "only the expired pause is reaped");
    let live = restarted.journal_entries();
    assert_eq!(live.len(), 1, "{live:?}");
    assert_eq!(live[0].raptor_id, "r-b", "the live pause is kept");
    let lines = log.lines().join("\n");
    assert!(lines.contains("\"event\":\"timed_out\"") && lines.contains("\"raptor_id\":\"r-a\""), "the reaped pause is audited: {lines}");
    assert!(!lines.contains(&token_a), "{lines}");

    // Reaping again is idempotent; once B's deadline passes it is reaped too and the file empties.
    assert_eq!(restarted.reap_due(1_061), 0);
    assert_eq!(restarted.reap_due(2_060), 1);
    assert!(restarted.journal_entries().is_empty());
    let bytes = std::fs::read_to_string(&path).expect("the journal file remains");
    assert_eq!(bytes, "[]", "the journal is emptied in place: {bytes}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn durable_reaper_tolerates_a_half_written_file() {
    let dir = scratch("corrupt");
    let path = dir.join("human-control-journal.json");
    // A crash mid-write cannot tear the real journal (write + fsync + rename), but external
    // damage must still never take the relay down: it loads as empty and the next put rewrites it.
    std::fs::write(&path, b"{\"challenge_id\":\"half").expect("the damaged file");
    let actor = FlareActor::new(control(Duration::from_secs(60)), EventLog::new(), Arc::new(PauseJournal::open(&path)));
    assert!(actor.journal_entries().is_empty(), "a corrupt journal loads as empty");
    assert_eq!(actor.reap_due(10_000), 0);
    actor.begin_at("r-a", "10", "https://a.example", "flare", Duration::from_secs(60), 1_000).expect("the actor still works");
    assert_eq!(actor.journal_entries().len(), 1);
    let bytes = std::fs::read_to_string(&path).expect("rewritten");
    assert!(bytes.starts_with('['), "the journal was rewritten whole: {bytes}");
    let _ = std::fs::remove_dir_all(&dir);
}
