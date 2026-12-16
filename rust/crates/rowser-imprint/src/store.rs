//! On-disk imprint store (P2-06) and the persistence decision.
//!
//! One `<imprint_id>.json` envelope per file, written atomically via
//! `browse_core::files::write_private` (0600 temp file, fsync, rename, parent fsync; directory
//! 0700) holding only ciphertext + sha256 + metadata. Plaintext and the key never touch disk.
//! Caps are enforced before writing or reading; corruption, an id/filename swap, or a wrong
//! size fails closed. This module deliberately does not use `browse-relay` paths: the default
//! directory mirrors `Paths::from_env`'s state root (see [`default_imprint_dir`]).

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail};

use crate::crypto::{ImprintKeySource, decode_b64_any, imprint_key_source};
use crate::envelope::{ImprintEnvelope, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, MAX_STORED_IMPRINTS};

/// Largest serialized envelope file accepted from disk: ciphertext cap + base64 expansion +
/// metadata slack.
pub fn max_imprint_file_bytes() -> usize {
    MAX_IMPRINT_BYTES + MAX_IMPRINT_BYTES / 3 + 256 * 1024
}

/// Whether disk persistence is enabled for a key source decision: only a stable env key enables
/// it. Without an env key imprints stay in process memory (`persisted: false`) — never
/// unreadable-on-disk.
pub fn imprint_persistence_enabled(has_env_key: bool) -> bool {
    has_env_key
}

/// A validated imprint id: 1..=64 chars, alphanumerics plus `-`/`_`, starting alphanumeric. The
/// whitelist has no path separators or dots, so an id can never escape the store directory
/// (`../`, `a/b`, `..` all fail).
pub fn validate_imprint_id(imprint_id: &str) -> anyhow::Result<String> {
    let valid = (1..=64).contains(&imprint_id.len())
        && imprint_id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && imprint_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        bail!("imprint_id is invalid: expected 1-64 chars of [A-Za-z0-9_-] starting with an alphanumeric");
    }
    Ok(imprint_id.to_string())
}

/// The default on-disk store directory, mirroring `browse-relay`'s `Paths::from_env` state root
/// without depending on it:
/// - `OPENCODE_BROWSER_HOME=<root>` (non-empty) → `<root>/imprints`
/// - else `$XDG_STATE_HOME/browse/imprints` (absolute XDG only), else
///   `$HOME/.local/state/browse/imprints` — never the repo, never a shared temp dir.
pub fn default_imprint_dir() -> PathBuf {
    if let Some(root) = std::env::var_os("OPENCODE_BROWSER_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(root).join("imprints");
    }
    let home = browse_core::files::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|path| path.is_absolute()).unwrap_or_else(|| home.join(".local").join("state"));
    state.join("browse").join("imprints")
}

/// Resolves the store directory: an explicit absolute override, else [`default_imprint_dir`]. A
/// relative override is refused rather than silently anchored who-knows-where.
pub fn resolve_imprint_dir(dir_env: Option<&str>) -> anyhow::Result<PathBuf> {
    match dir_env.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(default_imprint_dir()),
        Some(value) => {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                bail!("OPENCODE_BROWSER_IMPRINT_DIR must be an absolute path");
            }
            Ok(path)
        }
    }
}

/// The store directory implied by the current environment ([`resolve_imprint_dir`] over
/// `OPENCODE_BROWSER_IMPRINT_DIR`).
pub fn imprint_dir_from_env() -> anyhow::Result<PathBuf> {
    resolve_imprint_dir(std::env::var("OPENCODE_BROWSER_IMPRINT_DIR").ok().as_deref())
}

/// The persistent store decision used by the tools: `Some` only with a stable env key (see
/// [`imprint_persistence_enabled`]); the directory comes from the
/// `OPENCODE_BROWSER_IMPRINT_DIR` override or the state default ([`resolve_imprint_dir`]).
pub fn persistent_store_decision(has_env_key: bool, dir_env: Option<&str>) -> anyhow::Result<Option<ImprintFileStore>> {
    if !imprint_persistence_enabled(has_env_key) {
        return Ok(None);
    }
    Ok(Some(ImprintFileStore::new(resolve_imprint_dir(dir_env)?)))
}

/// The persistent store implied by the current environment, if persistence is enabled.
pub fn persistent_imprint_store() -> anyhow::Result<Option<ImprintFileStore>> {
    persistent_store_decision(imprint_key_source() == ImprintKeySource::Env, std::env::var("OPENCODE_BROWSER_IMPRINT_DIR").ok().as_deref())
}

/// The on-disk imprint store: one `<imprint_id>.json` envelope per file, written atomically
/// (0600 temp file, fsync, rename; directory 0700) holding only ciphertext + sha256 + metadata.
/// Plaintext never touches disk; the key is never written either.
///
/// Concurrency: writes go through unique temp files renamed into place, so concurrent saves
/// never leave a torn envelope (last rename wins for a repeated id). The stored-count cap is
/// checked before writing without a lock, so racing distinct saves can overshoot
/// [`MAX_STORED_IMPRINTS`] by the number of racers — acceptable for a local single-relay store,
/// and each file remains individually valid.
#[derive(Debug, Clone)]
pub struct ImprintFileStore {
    dir: PathBuf,
}

impl ImprintFileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file path for an id (validated; the result always has the store dir as its parent).
    pub fn path_for(&self, imprint_id: &str) -> anyhow::Result<PathBuf> {
        let id = validate_imprint_id(imprint_id)?;
        let path = self.dir.join(format!("{id}.json"));
        if path.parent() != Some(self.dir.as_path()) {
            bail!("imprint_id is invalid: it would escape the imprint store directory");
        }
        Ok(path)
    }

    pub fn exists(&self, imprint_id: &str) -> anyhow::Result<bool> {
        Ok(self.path_for(imprint_id)?.is_file())
    }

    /// Persists an envelope atomically. Caps (and full envelope validation) are enforced before
    /// anything is written; a failure mid-write leaves no partial file behind (the temp file is
    /// removed by `write_private`) and never a half-written envelope.
    pub fn save(&self, envelope: &ImprintEnvelope) -> anyhow::Result<()> {
        let id = validate_imprint_id(&envelope.imprint_id)?;
        if envelope.version != 1 {
            bail!("imprint {id} has unsupported version {}; refusing to persist it", envelope.version);
        }
        if envelope.bytes > MAX_IMPRINT_BYTES {
            bail!("ResourceExhausted: imprint {id} exceeds MAX_IMPRINT_BYTES ({MAX_IMPRINT_BYTES} ciphertext bytes)");
        }
        if envelope.entries > MAX_IMPRINT_ENTRIES {
            bail!("ResourceExhausted: imprint {id} exceeds MAX_IMPRINT_ENTRIES ({MAX_IMPRINT_ENTRIES} entries)");
        }
        envelope.validate()?;
        let serialized = serde_json::to_vec(envelope)?;
        if serialized.len() > max_imprint_file_bytes() {
            bail!("ResourceExhausted: imprint {id} exceeds the maximum stored envelope size (MAX_IMPRINT_BYTES {MAX_IMPRINT_BYTES})");
        }
        let path = self.path_for(&id)?;
        if !path.exists() {
            let stored = std::fs::read_dir(&self.dir)
                .map(|entries| entries.flatten().filter(|e| e.path().extension().is_some_and(|ext| ext == "json")).count())
                .unwrap_or(0);
            if stored >= MAX_STORED_IMPRINTS {
                bail!("ResourceExhausted: the imprint store already holds {MAX_STORED_IMPRINTS} imprints ({MAX_STORED_IMPRINTS} max); refusing another");
            }
        }
        browse_core::files::write_private(&path, &serialized).map_err(|_| anyhow!("couldn't persist imprint {id} to the imprint store"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .map_err(|_| anyhow!("couldn't set the imprint store file permissions for imprint {id}"))?;
        }
        Ok(())
    }

    /// Loads an envelope by id. Missing file => `Ok(None)`; corruption (bad JSON, oversize,
    /// id/filename mismatch, sha256 or nonce mismatch) fails closed with an error — never a
    /// best-effort envelope.
    pub fn load(&self, imprint_id: &str) -> anyhow::Result<Option<ImprintEnvelope>> {
        let id = validate_imprint_id(imprint_id)?;
        let path = self.path_for(&id)?;
        if !path.is_file() {
            return Ok(None);
        }
        let metadata = std::fs::metadata(&path).map_err(|_| anyhow!("couldn't read imprint {id} from the imprint store"))?;
        if metadata.len() > max_imprint_file_bytes() as u64 {
            bail!("imprint {id} in the store exceeds the maximum stored envelope size; refusing to read it");
        }
        let bytes = std::fs::read(&path).map_err(|_| anyhow!("couldn't read imprint {id} from the imprint store"))?;
        let envelope: ImprintEnvelope =
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("imprint {id} in the store is unreadable (corrupted or tampered envelope)"))?;
        if envelope.imprint_id != id {
            bail!("imprint {id} in the store carries a different imprint_id; refusing a swapped envelope");
        }
        envelope.validate().map_err(|error| anyhow!("imprint {id} in the store is corrupted or tampered ({error}); refusing it"))?;
        // validate() already checked sha256/nonce/ciphertext; keep the decoded-length checks
        // explicit here so a future validate() refactor cannot quietly drop them.
        let ciphertext = decode_b64_any(&envelope.ciphertext)
            .map_err(|_| anyhow!("imprint {id} in the store failed its ciphertext decoding; refusing a corrupted envelope"))?;
        if ciphertext.len() != envelope.bytes {
            bail!("imprint {id} in the store failed its size check; refusing a corrupted envelope");
        }
        if decode_b64_any(&envelope.nonce).map_err(|_| anyhow!("imprint {id} in the store failed its nonce decoding; refusing a corrupted envelope"))?.len()
            != 12
        {
            bail!("imprint {id} in the store has a nonce of the wrong length; refusing a corrupted envelope");
        }
        Ok(Some(envelope))
    }
}
