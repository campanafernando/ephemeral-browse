//! Optional durable single-use replay store shared by the TOTP and OTP caches.
//!
//! The store keeps **metadata only**: a fixed-width truncated SHA-256 digest of the cache's scope
//! (the TOTP secret for [`crate::ReplayCache`], the code digest for [`crate::OtpUseCache`]) plus
//! the TOTP step (`0` for OTP codes). It never holds a seed, a code, a credential or a resolved
//! value, and no `Debug`/error string prints an entry.
//!
//! Persistence is opt-in and per cache: with no path configured the caches stay exactly as they
//! were (memory only, lost on restart). A path comes from the caller (the relay's environment):
//! [`TOTP_REPLAY_ENV`] for the TOTP cache and [`OTP_REPLAY_ENV`] for the OTP cache. The file is
//! written atomically (temporary file in the same directory, `fsync`, rename, directory `fsync`)
//! with owner-only `0600` permissions, and a file that is a symlink, not a regular file, readable
//! by anyone else, larger than [`MAX_STORE_BYTES`] or not in the exact versioned format is
//! **refused** instead of being trusted.
//!
//! # What durability means
//!
//! The store is a best-effort guard against *accidental* replay across a process restart: an
//! attacker who can write the file can also delete it, so it is not an authentication mechanism.
//! It is owned by one process at a time (the relay is a singleton): concurrent readers in the same
//! process are serialized by a mutex, but two processes writing the same path would be a
//! read-modify-write race and are not supported.

use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use thiserror::Error;

/// Environment variable naming the durable TOTP replay file (opt-in; unset = memory only).
pub const TOTP_REPLAY_ENV: &str = "OPENCODE_BROWSER_TOTP_REPLAY_PATH";
/// Environment variable naming the durable OTP/recovery-code replay file (opt-in; unset = memory only).
pub const OTP_REPLAY_ENV: &str = "OPENCODE_BROWSER_OTP_REPLAY_PATH";
/// Default number of entries kept by a durable TOTP store.
pub const DEFAULT_TOTP_REPLAY_ENTRIES: usize = 4_096;
/// Largest number of entries a durable store accepts.
pub const MAX_STORE_ENTRIES: usize = 16_384;
/// Largest store file read back (an entry line is under 64 bytes, so this holds every entry).
pub const MAX_STORE_BYTES: u64 = 1 << 20;

const HEADER: &str = "rowser-replay-v1";
const SCOPE_BYTES: usize = 16;
const SCOPE_HEX: usize = SCOPE_BYTES * 2;
const FILE_MODE: u32 = 0o600;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Why the durable store refused to load or persist.
///
/// Every variant is a static label: no path, entry, digest, code or secret reaches `Display` or
/// `Debug`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReplayStoreError {
    /// The file could not be created, read, written, synced or renamed.
    #[error("the replay store could not be read or written")]
    Io,
    /// The content is not the exact versioned format (tampered, truncated or foreign file).
    #[error("the replay store content is corrupt or was tampered with")]
    Corrupt,
    /// The path is a symlink or not a regular file, or its permissions are wider than `0600`.
    #[error("the replay store must be a regular file with owner-only (0600) permissions")]
    Permissions,
    /// The file is larger than [`MAX_STORE_BYTES`].
    #[error("the replay store file is too large")]
    TooLarge,
    /// The path is empty or the entry cap is outside `1..=`[`MAX_STORE_ENTRIES`].
    #[error("the replay store configuration is invalid")]
    InvalidConfig,
}

/// One burned entry: a truncated scope digest plus a step counter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct ReplayEntry {
    scope: [u8; SCOPE_BYTES],
    step: u64,
}

impl ReplayEntry {
    fn render(&self) -> String {
        let mut digest = String::with_capacity(SCOPE_HEX);
        for byte in self.scope {
            digest.push_str(&format!("{byte:02x}"));
        }
        format!("{digest} {}", self.step)
    }
}

#[derive(Default)]
struct StoreState {
    entries: VecDeque<ReplayEntry>,
    index: HashSet<ReplayEntry>,
}

/// Durable, metadata-only single-use record backed by one owner-only file.
pub struct ReplayStore {
    path: PathBuf,
    max_entries: usize,
    state: Mutex<StoreState>,
}

impl ReplayStore {
    /// Opens (or creates) the store at `path`, keeping at most `max_entries` entries.
    ///
    /// An existing file is validated strictly before it is trusted; a missing file is created
    /// with the versioned header.
    pub fn open(path: impl Into<PathBuf>, max_entries: usize) -> Result<Self, ReplayStoreError> {
        if max_entries == 0 || max_entries > MAX_STORE_ENTRIES {
            return Err(ReplayStoreError::InvalidConfig);
        }
        let path = path.into();
        if path.as_os_str().is_empty() {
            return Err(ReplayStoreError::InvalidConfig);
        }
        let state = match std::fs::symlink_metadata(&path) {
            Ok(metadata) => StoreState::load(&path, &metadata, max_entries)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let empty = StoreState::default();
                persist(&path, &empty)?;
                empty
            }
            Err(_) => return Err(ReplayStoreError::Io),
        };
        Ok(Self { path, max_entries, state: Mutex::new(state) })
    }

    /// Opens the store named by `variable` when it is set in the environment; `None` keeps the
    /// caller memory-only. An empty or whitespace value is a configuration error, never a
    /// silent fallback.
    pub fn from_env(variable: &str, max_entries: usize) -> Result<Option<Self>, ReplayStoreError> {
        let value = std::env::var(variable).ok();
        Self::from_value(value.as_deref(), max_entries)
    }

    /// [`Self::from_env`] over an explicit value (tests never mutate the process environment).
    pub fn from_value(value: Option<&str>, max_entries: usize) -> Result<Option<Self>, ReplayStoreError> {
        match value {
            None => Ok(None),
            Some(raw) if raw.trim().is_empty() => Err(ReplayStoreError::InvalidConfig),
            Some(raw) => Self::open(raw.trim(), max_entries).map(Some),
        }
    }

    /// The file this store owns.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Entries currently held.
    pub fn len(&self) -> usize {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).entries.len()
    }

    /// Whether nothing was burned yet.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether `scope`/`step` was already burned (read-only; no persistence).
    pub fn contains(&self, scope: [u8; SCOPE_BYTES], step: u64) -> bool {
        let entry = ReplayEntry { scope, step };
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).index.contains(&entry)
    }

    /// Burns `scope`/`step`: `Ok(true)` when it was fresh, `Ok(false)` when it was already burned.
    ///
    /// `prune_below` drops every entry whose step is below it first (the TOTP window: a step
    /// outside every accepted window can never be presented again). A persistence failure is
    /// returned as an error and the entry stays burned in memory: the caller must fail closed
    /// (never treat the code as accepted).
    pub fn check_and_burn(&self, scope: [u8; SCOPE_BYTES], step: u64, prune_below: Option<u64>) -> Result<bool, ReplayStoreError> {
        let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cutoff) = prune_below {
            state.retain_from(cutoff);
        }
        let entry = ReplayEntry { scope, step };
        if state.index.contains(&entry) {
            return Ok(false);
        }
        state.entries.push_back(entry);
        state.index.insert(entry);
        while state.entries.len() > self.max_entries {
            if let Some(oldest) = state.entries.pop_front() {
                state.index.remove(&oldest);
            }
        }
        persist(&self.path, &state)?;
        Ok(true)
    }
}

impl fmt::Debug for ReplayStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplayStore").field("entries", &self.len()).field("max_entries", &self.max_entries).finish()
    }
}

impl StoreState {
    fn load(path: &Path, metadata: &std::fs::Metadata, max_entries: usize) -> Result<Self, ReplayStoreError> {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(ReplayStoreError::Permissions);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o777 != FILE_MODE {
                return Err(ReplayStoreError::Permissions);
            }
        }
        if metadata.len() > MAX_STORE_BYTES {
            return Err(ReplayStoreError::TooLarge);
        }
        let contents = std::fs::read(path).map_err(|_| ReplayStoreError::Io)?;
        if contents.len() as u64 > MAX_STORE_BYTES {
            return Err(ReplayStoreError::TooLarge);
        }
        let text = std::str::from_utf8(&contents).map_err(|_| ReplayStoreError::Corrupt)?;
        let mut state = Self::default();
        for entry in parse(text)? {
            if state.index.insert(entry) {
                state.entries.push_back(entry);
            }
        }
        while state.entries.len() > max_entries {
            if let Some(oldest) = state.entries.pop_front() {
                state.index.remove(&oldest);
            }
        }
        Ok(state)
    }

    fn retain_from(&mut self, cutoff: u64) {
        self.entries.retain(|entry| entry.step >= cutoff);
        self.index = self.entries.iter().copied().collect();
    }
}

/// Strict, versioned parse: the exact header, then one canonical `hex step` line per entry. Any
/// deviation (blank line, uppercase hex, wrong width, non-canonical number) refuses the whole file.
fn parse(text: &str) -> Result<Vec<ReplayEntry>, ReplayStoreError> {
    let mut lines = text.split('\n');
    if lines.next() != Some(HEADER) {
        return Err(ReplayStoreError::Corrupt);
    }
    let mut entries = Vec::new();
    let mut rest = lines.peekable();
    while let Some(line) = rest.next() {
        if line.is_empty() {
            // Only one trailing newline at the very end is allowed.
            if rest.peek().is_some() {
                return Err(ReplayStoreError::Corrupt);
            }
            break;
        }
        entries.push(parse_entry(line)?);
    }
    Ok(entries)
}

fn parse_entry(line: &str) -> Result<ReplayEntry, ReplayStoreError> {
    let (digest, step) = line.split_once(' ').ok_or(ReplayStoreError::Corrupt)?;
    if digest.len() != SCOPE_HEX || step.is_empty() {
        return Err(ReplayStoreError::Corrupt);
    }
    let bytes = digest.as_bytes();
    let mut scope = [0u8; SCOPE_BYTES];
    for (index, slot) in scope.iter_mut().enumerate() {
        let high = hex_nibble(bytes[index * 2]).ok_or(ReplayStoreError::Corrupt)?;
        let low = hex_nibble(bytes[index * 2 + 1]).ok_or(ReplayStoreError::Corrupt)?;
        *slot = (high << 4) | low;
    }
    let parsed: u64 = step.parse().map_err(|_| ReplayStoreError::Corrupt)?;
    if parsed.to_string() != step {
        return Err(ReplayStoreError::Corrupt);
    }
    Ok(ReplayEntry { scope, step: parsed })
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// Writes the whole state atomically: temporary file in the same directory (`create_new`, never
/// following a leftover symlink), full write, `fsync`, rename over the target, directory `fsync`.
fn persist(path: &Path, state: &StoreState) -> Result<(), ReplayStoreError> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    std::fs::create_dir_all(&parent).map_err(|_| ReplayStoreError::Io)?;
    let name = path.file_name().ok_or(ReplayStoreError::InvalidConfig)?.to_string_lossy().into_owned();
    let tmp = parent.join(format!(".{name}.tmp-{}-{}", std::process::id(), TMP_COUNTER.fetch_add(1, Ordering::Relaxed)));

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(FILE_MODE);
    }
    let mut file = options.open(&tmp).map_err(|_| ReplayStoreError::Io)?;
    let cleanup = TmpCleanup(Some(tmp.clone()));
    let mut body = String::with_capacity(HEADER.len() + 1 + state.entries.len() * 54);
    body.push_str(HEADER);
    body.push('\n');
    for entry in &state.entries {
        body.push_str(&entry.render());
        body.push('\n');
    }
    let written = file.write_all(body.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    written.map_err(|_| ReplayStoreError::Io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(FILE_MODE)).map_err(|_| ReplayStoreError::Io)?;
    }
    std::fs::rename(&tmp, path).map_err(|_| ReplayStoreError::Io)?;
    cleanup.defuse();
    File::open(&parent).and_then(|directory| directory.sync_all()).map_err(|_| ReplayStoreError::Io)?;
    Ok(())
}

/// Removes the temporary file when an error unwinds before the rename.
struct TmpCleanup(Option<PathBuf>);

impl TmpCleanup {
    fn defuse(mut self) {
        self.0 = None;
    }
}

impl Drop for TmpCleanup {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Truncated SHA-256 (`16` bytes) of `domain` + `material`: the only shape a store entry can hold.
pub(crate) fn hash16(domain: &[u8], material: &[u8]) -> [u8; SCOPE_BYTES] {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(material);
    let digest = hasher.finalize();
    let mut truncated = [0u8; SCOPE_BYTES];
    truncated.copy_from_slice(&digest[..SCOPE_BYTES]);
    truncated
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{DEFAULT_TOTP_REPLAY_ENTRIES, MAX_STORE_BYTES, MAX_STORE_ENTRIES, ReplayStore, ReplayStoreError, hash16, parse};

    static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> (Scratch, PathBuf) {
        let dir = std::env::temp_dir().join(format!("rowser-vault-replay-{}-{}", std::process::id(), DIR_COUNTER.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory is created");
        let path = dir.join("replay.store");
        (Scratch(dir), path)
    }

    const SCOPE: [u8; 16] = [7u8; 16];
    const OTHER: [u8; 16] = [9u8; 16];

    #[test]
    fn store_persists_metadata_only_and_reloads() {
        let (_scratch, path) = scratch();
        {
            let store = ReplayStore::open(&path, 8).expect("the store opens");
            assert!(store.is_empty());
            assert!(store.check_and_burn(SCOPE, 42, None).expect("fresh"));
            assert!(!store.check_and_burn(SCOPE, 42, None).expect("replay"));
            assert!(store.check_and_burn(OTHER, 42, None).expect("other scope"));
            assert_eq!(store.len(), 2);
        }
        // "Restart": a new store over the same file sees both burned entries.
        let reopened = ReplayStore::open(&path, 8).expect("the store reloads");
        assert_eq!(reopened.len(), 2);
        assert!(reopened.contains(SCOPE, 42));
        assert!(reopened.contains(OTHER, 42));
        assert!(!reopened.contains(SCOPE, 43));
        assert!(!reopened.check_and_burn(SCOPE, 42, None).expect("replay after restart"));

        let text = std::fs::read_to_string(&path).expect("the file is readable");
        assert!(text.starts_with("rowser-replay-v1\n"), "{text}");
        // Metadata only: the scope digest in hex and the step, nothing else.
        assert!(text.contains("07070707070707070707070707070707 42"), "{text}");
        assert_eq!(text.lines().count(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn store_file_is_owner_only_and_wider_permissions_are_refused() {
        use std::os::unix::fs::PermissionsExt;

        let (_scratch, path) = scratch();
        let store = ReplayStore::open(&path, 8).expect("the store opens");
        store.check_and_burn(SCOPE, 1, None).expect("fresh");
        let mode = std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the replay file is owner-only");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        assert_eq!(ReplayStore::open(&path, 8).unwrap_err(), ReplayStoreError::Permissions);
    }

    #[cfg(unix)]
    #[test]
    fn store_refuses_a_symlink_and_a_directory() {
        let (scratch, path) = scratch();
        let real = scratch.0.join("real.store");
        std::fs::write(&real, "rowser-replay-v1\n").expect("write");
        let link = scratch.0.join("link.store");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        assert_eq!(ReplayStore::open(&link, 8).unwrap_err(), ReplayStoreError::Permissions);
        assert_eq!(ReplayStore::open(path.parent().expect("parent"), 8).unwrap_err(), ReplayStoreError::Permissions);
    }

    #[test]
    fn store_refuses_corrupt_truncated_and_foreign_content() {
        let (_scratch, path) = scratch();
        for contents in [
            "",
            "rowser-replay-v1 \n",
            "other-header\n",
            "rowser-replay-v1\nzz\n",
            "rowser-replay-v1\n0707 1\n",
            "rowser-replay-v1\n\n07070707070707070707070707070707 1\n",
        ] {
            std::fs::write(&path, contents).expect("write");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
            }
            assert_eq!(ReplayStore::open(&path, 8).unwrap_err(), ReplayStoreError::Corrupt, "{contents:?}");
        }
        // Non-canonical step spelling and uppercase hex are refused too.
        for line in ["07070707070707070707070707070707 +1", "07070707070707070707070707070707 01", "0707070707070707070707070707070A 1"] {
            let text = format!("rowser-replay-v1\n{line}\n");
            assert_eq!(parse(&text).unwrap_err(), ReplayStoreError::Corrupt, "{line}");
        }
        // The exact format parses.
        let ok = format!("rowser-replay-v1\n{} 9\n", "ab".repeat(16));
        assert_eq!(parse(&ok).expect("valid").len(), 1);
    }

    #[test]
    fn store_refuses_an_oversized_file() {
        let (_scratch, path) = scratch();
        let mut text = String::from("rowser-replay-v1\n");
        while text.len() as u64 <= MAX_STORE_BYTES {
            text.push_str("00000000000000000000000000000000 0\n");
        }
        std::fs::write(&path, text).expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        }
        assert_eq!(ReplayStore::open(&path, 8).unwrap_err(), ReplayStoreError::TooLarge);
    }

    #[test]
    fn store_evicts_oldest_at_the_cap_and_prunes_below_the_window() {
        let (_scratch, path) = scratch();
        let store = ReplayStore::open(&path, 2).expect("the store opens");
        assert!(store.check_and_burn(SCOPE, 10, None).expect("fresh"));
        assert!(store.check_and_burn(SCOPE, 11, None).expect("fresh"));
        assert!(store.check_and_burn(SCOPE, 12, None).expect("fresh"));
        assert_eq!(store.len(), 2);
        // The oldest entry was evicted: the documented bounded-FIFO residual.
        assert!(!store.contains(SCOPE, 10));
        assert!(store.contains(SCOPE, 12));
        // A window cutoff drops everything older than it.
        assert!(store.check_and_burn(OTHER, 99, Some(99)).expect("fresh"));
        assert_eq!(store.len(), 1);
        assert!(store.contains(OTHER, 99));
    }

    #[test]
    fn store_config_is_validated_and_env_values_are_strict() {
        let (_scratch, path) = scratch();
        assert_eq!(ReplayStore::open(&path, 0).unwrap_err(), ReplayStoreError::InvalidConfig);
        assert_eq!(ReplayStore::open(&path, MAX_STORE_ENTRIES + 1).unwrap_err(), ReplayStoreError::InvalidConfig);
        assert_eq!(ReplayStore::open("", 8).unwrap_err(), ReplayStoreError::InvalidConfig);
        let _ = std::fs::remove_file(&path);
        assert!(ReplayStore::from_value(None, 8).expect("unset is fine").is_none());
        assert_eq!(ReplayStore::from_value(Some("  "), 8).unwrap_err(), ReplayStoreError::InvalidConfig);
        let store = ReplayStore::from_value(Some(path.to_str().expect("utf-8 path")), 8).expect("configured").expect("some store");
        assert_eq!(store.path(), path);
        assert_eq!(DEFAULT_TOTP_REPLAY_ENTRIES, 4_096);
    }

    #[test]
    fn store_debug_never_prints_entries_and_concurrent_burns_are_serialized() {
        let (_scratch, path) = scratch();
        let store = Arc::new(ReplayStore::open(&path, 64).expect("the store opens"));
        let canary = hash16(b"canary-domain|", b"CANARY-seed-value");
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let store = Arc::clone(&store);
                std::thread::spawn(move || store.check_and_burn(canary, 5, None).expect("the store is alive"))
            })
            .collect();
        let accepted = threads.into_iter().map(|handle| handle.join().expect("thread joins")).filter(|ok| *ok).count();
        assert_eq!(accepted, 1, "exactly one burn wins the race");
        let debug = format!("{store:?}");
        assert!(!debug.contains("0707") && !debug.contains("canary") && !debug.contains("CANARY"), "{debug}");
        let file = std::fs::read_to_string(&path).expect("read");
        assert!(!file.contains("CANARY") && !file.contains("canary-seed"), "{file}");
    }

    #[test]
    fn hash16_is_domain_separated_and_truncated() {
        let a = hash16(b"domain-a|", b"material");
        let b = hash16(b"domain-b|", b"material");
        let c = hash16(b"domain-a|", b"material");
        assert_eq!(a, c);
        assert_ne!(a, b);
        assert_ne!(a, [0u8; 16]);
    }
}
