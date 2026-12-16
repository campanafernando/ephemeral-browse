//! Durable metadata journal for live Flare pauses.
//!
//! RAII closes a tunnel while the process lives; this journal is what a restarted supervisor can
//! still read afterwards. It persists the minimum needed to reap a pause: ids, origin, ttl and a
//! wall-clock deadline. There is deliberately no field for a token, a captcha/2FA code, typed text,
//! a cookie or page content, so none of those can reach the file through this API.
//!
//! One JSON file, rewritten atomically: a temp file in the same directory is written, synced and
//! renamed over the journal (mode 0600). A crash leaves either the old or the new file, never a
//! torn one; a leftover temp file is ignored. A damaged journal loads as empty instead of
//! failing the relay: the pause is already gone, and the next write replaces it.
//!
//! Limits (honest): a local filesystem on a single host, no distributed clock and no locking
//! across processes. Deadlines are unix seconds from the host clock; two supervisors sharing one
//! journal are out of scope.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// Journal schema written for plain single-step pauses (v1 compatible: new fields omitted).
pub const JOURNAL_SCHEMA_V1: u32 = 1;
/// Journal schema written when a flow/step is attached (v2: optional metadata fields only).
pub const JOURNAL_SCHEMA_V2: u32 = 2;

fn schema_v1() -> u32 {
    JOURNAL_SCHEMA_V1
}

fn is_schema_v1(schema: &u32) -> bool {
    *schema == JOURNAL_SCHEMA_V1
}

/// One persisted pause. Metadata only: every field is an id, a label or a number.
///
/// v2 adds optional flow/step metadata (`flow_id`, `step_index`, `step_kind`) with `serde(default)`;
/// a v1 entry still loads unchanged and a v2 entry keeps every v1 field. There is deliberately no
/// field for a token, code, seed, typed text, cookie or page content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalEntry {
    /// The lease/challenge this entry belongs to (also the map key).
    pub challenge_id: String,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    /// What kind of pause this was (`flare`, `take_over`, ...). Closed ChallengeKind label on v2 flows.
    pub kind: String,
    pub ttl_seconds: u64,
    /// Wall-clock deadline in unix seconds: survives a restart, unlike `Instant`.
    pub deadline_unix: u64,
    /// Journal schema version (absent in v1 files; defaults to 1).
    #[serde(default = "schema_v1", skip_serializing_if = "is_schema_v1")]
    pub schema: u32,
    /// Optional auth-flow id when the pause belongs to a multi-step flow (v2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_id: Option<String>,
    /// Optional active step index in the flow (v2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_index: Option<u32>,
    /// Optional active step kind label (closed ChallengeKind, v2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_kind: Option<String>,
}

impl JournalEntry {
    pub fn new(
        challenge_id: impl Into<String>,
        raptor_id: impl Into<String>,
        tab_id: impl Into<String>,
        origin: impl Into<String>,
        kind: impl Into<String>,
        ttl_seconds: u64,
        deadline_unix: u64,
    ) -> Self {
        Self {
            challenge_id: challenge_id.into(),
            raptor_id: raptor_id.into(),
            tab_id: tab_id.into(),
            origin: origin.into(),
            kind: kind.into(),
            ttl_seconds,
            deadline_unix,
            schema: JOURNAL_SCHEMA_V1,
            flow_id: None,
            step_index: None,
            step_kind: None,
        }
    }

    /// Attach multi-step flow metadata (writes schema v2). Metadata only: no secret/ref value.
    pub fn with_flow(mut self, flow_id: impl Into<String>, step_index: u32, step_kind: impl Into<String>) -> Self {
        self.schema = JOURNAL_SCHEMA_V2;
        self.flow_id = Some(flow_id.into());
        self.step_index = Some(step_index);
        self.step_kind = Some(step_kind.into());
        self
    }

    /// Update the active step of an existing v2 flow entry without touching ids/deadline.
    pub fn with_step(mut self, step_index: u32, step_kind: impl Into<String>) -> Self {
        self.schema = JOURNAL_SCHEMA_V2;
        self.step_index = Some(step_index);
        self.step_kind = Some(step_kind.into());
        self
    }

    pub fn is_expired(&self, now_unix: u64) -> bool {
        self.deadline_unix <= now_unix
    }
}

/// Durable set of live pauses, keyed by challenge id.
#[derive(Debug)]
pub struct PauseJournal {
    path: PathBuf,
    entries: Mutex<BTreeMap<String, JournalEntry>>,
}

impl PauseJournal {
    /// Open (or create on first write) the journal at `path`, loading the entries already there.
    ///
    /// A missing, unreadable or corrupt file loads as empty: the in-memory state is the source of
    /// truth for the running process, the journal only makes expiry survive it.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let entries = load(&path);
        Self { path, entries: Mutex::new(entries) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Entries currently persisted, in challenge-id order.
    pub fn entries(&self) -> Vec<JournalEntry> {
        self.lock().values().cloned().collect()
    }

    /// Insert or replace one entry and rewrite the file.
    pub fn put(&self, entry: JournalEntry) -> std::io::Result<()> {
        let mut entries = self.lock();
        entries.insert(entry.challenge_id.clone(), entry);
        persist(&self.path, &entries)
    }

    /// Forget one entry (release, cancel, expiry) and rewrite the file.
    pub fn remove(&self, challenge_id: &str) -> std::io::Result<()> {
        let mut entries = self.lock();
        if entries.remove(challenge_id).is_none() {
            return Ok(());
        }
        persist(&self.path, &entries)
    }

    /// Drop every entry whose deadline passed at `now_unix`; returns what was reaped so the
    /// caller can audit it. One rewrite for the whole batch.
    pub fn reap(&self, now_unix: u64) -> std::io::Result<Vec<JournalEntry>> {
        let mut entries = self.lock();
        let expired: Vec<String> = entries.values().filter(|entry| entry.is_expired(now_unix)).map(|entry| entry.challenge_id.clone()).collect();
        if expired.is_empty() {
            return Ok(Vec::new());
        }
        let reaped: Vec<JournalEntry> = expired.iter().filter_map(|id| entries.remove(id)).collect();
        persist(&self.path, &entries)?;
        Ok(reaped)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, JournalEntry>> {
        self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn load(path: &Path) -> BTreeMap<String, JournalEntry> {
    let Ok(bytes) = fs::read(path) else { return BTreeMap::new() };
    // Tolerant per-entry load: v1 files (no schema/flow fields) parse through serde(default); a
    // single damaged/newer entry is skipped instead of discarding every live pause, and a v2
    // file keeps its flow metadata. Only metadata fields exist on JournalEntry (no secret field).
    let Ok(values) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) else { return BTreeMap::new() };
    values.into_iter().filter_map(|value| serde_json::from_value::<JournalEntry>(value).ok()).map(|entry| (entry.challenge_id.clone(), entry)).collect()
}

/// Atomically replace the journal: temp file in the same directory, 0600, fsync, rename, fsync dir.
fn persist(path: &Path, entries: &BTreeMap<String, JournalEntry>) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let list: Vec<&JournalEntry> = entries.values().collect();
    let bytes = serde_json::to_vec(&list).map_err(std::io::Error::other)?;
    let temp = parent.join(format!(".{}.tmp-{}", file_name(path), std::process::id()));
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temp, path)?;
    // The rename itself must be durable too, or a crash can lose the new name.
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "journal".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("rowser-flare-journal-{}-{name}.json", std::process::id()))
    }

    #[test]
    fn v2_flow_fields_roundtrip_and_v1_file_still_loads() {
        let path = temp_path("roundtrip");
        let _ = fs::remove_file(&path);
        let journal = PauseJournal::open(&path);
        let v1 = JournalEntry::new("c-old", "r1", "7", "https://old.example", "captcha", 600, 1_700);
        journal.put(v1.clone()).expect("v1 entry persists");
        let v2 = JournalEntry::new("c-flow", "r1", "8", "https://flow.example", "password", 600, 1_800).with_flow("flow-1", 1, "totp");
        journal.put(v2.clone()).expect("v2 entry persists");

        let raw = fs::read(&path).expect("journal bytes");
        let values: Vec<serde_json::Value> = serde_json::from_slice(&raw).expect("json array");
        let old = values.iter().find(|value| value["challenge_id"] == "c-old").expect("v1 present");
        assert!(old.get("schema").is_none(), "v1 entries stay v1-shaped for rollback");
        assert!(old.get("flow_id").is_none());
        let flow = values.iter().find(|value| value["challenge_id"] == "c-flow").expect("v2 present");
        assert_eq!(flow["schema"], 2);
        assert_eq!(flow["flow_id"], "flow-1");
        assert_eq!(flow["step_index"], 1);
        assert_eq!(flow["step_kind"], "totp");

        // Reopening parses both v1 and v2 entries without losing metadata.
        let reopened = PauseJournal::open(&path);
        let entries = reopened.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries.iter().find(|entry| entry.challenge_id == "c-old"), Some(&v1));
        assert_eq!(entries.iter().find(|entry| entry.challenge_id == "c-flow"), Some(&v2));

        // A hand-written v1-only file (exact old field set, deny-unknown-compatible) loads.
        let legacy_path = temp_path("legacy");
        let legacy = r#"[{"challenge_id":"c-legacy","raptor_id":"r2","tab_id":"9","origin":"https://legacy.example","kind":"take_over","ttl_seconds":60,"deadline_unix":1900}]"#;
        fs::write(&legacy_path, legacy).expect("legacy journal written");
        let legacy_journal = PauseJournal::open(&legacy_path);
        let loaded = legacy_journal.entries();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].schema, JOURNAL_SCHEMA_V1);
        assert_eq!(loaded[0].flow_id, None);
        assert_eq!(loaded[0].step_kind, None);

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&legacy_path);
    }

    #[test]
    fn a_damaged_entry_is_skipped_without_dropping_live_entries() {
        let path = temp_path("damaged");
        let raw = r#"[
          {"challenge_id":"c-good","raptor_id":"r1","tab_id":"1","origin":"https://a.example","kind":"captcha","ttl_seconds":10,"deadline_unix":100},
          {"challenge_id":"c-bad","raptor_id":"r1","tab_id":"1","origin":"https://a.example","kind":"captcha","ttl_seconds":10,"deadline_unix":100,"secret":"CANARY-NOT-A-FIELD"},
          42
        ]"#;
        fs::write(&path, raw).expect("damaged journal written");
        let journal = PauseJournal::open(&path);
        let entries = journal.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].challenge_id, "c-good");
        assert!(!format!("{entries:?}").contains("CANARY"));
        let _ = fs::remove_file(&path);
    }
}
