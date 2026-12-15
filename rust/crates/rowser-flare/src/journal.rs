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

/// One persisted pause. Metadata only: every field is an id, a label or a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalEntry {
    /// The lease/challenge this entry belongs to (also the map key).
    pub challenge_id: String,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    /// What kind of pause this was (`flare`, `take_over`, ...).
    pub kind: String,
    pub ttl_seconds: u64,
    /// Wall-clock deadline in unix seconds: survives a restart, unlike `Instant`.
    pub deadline_unix: u64,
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
        }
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
    let Ok(list) = serde_json::from_slice::<Vec<JournalEntry>>(&bytes) else { return BTreeMap::new() };
    list.into_iter().map(|entry| (entry.challenge_id.clone(), entry)).collect()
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
