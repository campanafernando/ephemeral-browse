//! Per-Raptor/per-tab secret registry for output scrubbing (P5-09).
//!
//! Values are scoped by `(raptor_id, tab_id)`: a value registered for one tab
//! never scrubs (or leaks into) another tab or Raptor. Entries are
//! [`SecretValue`]s, so removal, `clear_*` and dropping the registry wipe the
//! backing buffers with zeros instead of merely freeing them.
//!
//! **Durability decision (explicit): memory-only.** Nothing is persisted to
//! disk, by design: a process restart (or dropping the registry) loses every
//! entry and closes the scrub window for values filled before it. The accepted
//! risk is that after a restart, output for a still-open tab is no longer
//! scrubbed by this registry until the value is filled (and registered) again;
//! callers that need continuity must re-fill/re-register, never read a value
//! back from disk. Consumers can detect the contract via
//! [`REGISTRY_DURABILITY`].
//!
//! Wiring note: the live path plugs this registry in through
//! `browse_core::secrets::SecretRegistry`, which keeps one scoped registry per
//! tab instance (its `(raptor_id, tab_id)` key component for the Raptor is the
//! fixed `"tab"`, because neither `TabState` nor the `Browser` trait exposes a
//! Raptor id) and applies `forms_of` (JSON/URL spellings) on top of
//! [`ScopedSecretRegistry::values_text`]. Storage, quotas and zeroizing
//! (`clear_*`/`Drop`) are this type's. Its `Debug`/errors never carry a value.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use thiserror::Error;

use crate::secret::SecretValue;

/// Durability contract of [`ScopedSecretRegistry`]: in-memory only, lost on
/// process restart/drop. See the module docs for the accepted risk.
pub const REGISTRY_DURABILITY: &str = "memory-only-lost-on-process-restart";

/// Largest scope id (`raptor_id`/`tab_id`) accepted, in bytes.
pub const MAX_SCOPE_ID_LEN: usize = 128;
/// Cap on registered values per (Raptor, tab) scope.
pub const MAX_ENTRIES_PER_TAB: usize = 64;
/// Cap on distinct (Raptor, tab) scopes held at once.
pub const MAX_SCOPES: usize = 4096;

/// Redaction marker substituted for a registered value.
pub const REGISTRY_REDACTED: &str = "[redacted]";

/// Registry failures. Static labels only: no variant carries a scope id or a
/// value, so `Display`/`Debug` are safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RegistryError {
    /// A scope id (`raptor_id`/`tab_id`) is empty, too long or off-charset.
    #[error("the registry scope is invalid: {0}")]
    InvalidScope(&'static str),
    /// The value to register is empty.
    #[error("the registry value is empty")]
    EmptyValue,
    /// A per-tab or total scope quota is exhausted (fail closed, no eviction
    /// of live entries).
    #[error("the secret registry quota is exceeded")]
    QuotaExceeded,
}

/// Zeroizing secret registry scoped by (Raptor, tab). See module docs.
pub struct ScopedSecretRegistry {
    scopes: Mutex<HashMap<(String, String), Vec<SecretValue>>>,
}

impl ScopedSecretRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self { scopes: Mutex::new(HashMap::new()) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), Vec<SecretValue>>> {
        self.scopes.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Registers `value` for scrubbing in exactly the `(raptor_id, tab_id)`
    /// scope. Registering the same bytes twice in a scope is a no-op.
    pub fn register(&self, raptor_id: &str, tab_id: &str, value: SecretValue) -> Result<(), RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        validate_scope(tab_id, "tab_id")?;
        if value.is_empty() {
            return Err(RegistryError::EmptyValue);
        }
        let mut scopes = self.lock();
        let key = (raptor_id.to_string(), tab_id.to_string());
        if let Some(entries) = scopes.get(&key) {
            if entries.iter().any(|held| held.expose_secret() == value.expose_secret()) {
                return Ok(());
            }
            if entries.len() >= MAX_ENTRIES_PER_TAB {
                return Err(RegistryError::QuotaExceeded);
            }
        } else if scopes.len() >= MAX_SCOPES {
            return Err(RegistryError::QuotaExceeded);
        }
        scopes.entry(key).or_default().push(value);
        Ok(())
    }

    /// Removes and zeroizes every value of one (Raptor, tab) scope — the
    /// tab close/eviction path. Returns how many values were wiped.
    pub fn clear_tab(&self, raptor_id: &str, tab_id: &str) -> Result<usize, RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        validate_scope(tab_id, "tab_id")?;
        let mut scopes = self.lock();
        Ok(wipe_scopes(&mut scopes, &|(raptor, tab)| raptor == raptor_id && tab == tab_id))
    }

    /// Removes and zeroizes every value of one Raptor (all its tabs) — the
    /// Raptor close/eviction path. Returns how many values were wiped.
    pub fn clear_raptor(&self, raptor_id: &str) -> Result<usize, RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        let mut scopes = self.lock();
        Ok(wipe_scopes(&mut scopes, &|(raptor, _tab)| raptor == raptor_id))
    }

    /// Number of values currently registered in one scope (never the values).
    pub fn entry_count(&self, raptor_id: &str, tab_id: &str) -> Result<usize, RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        validate_scope(tab_id, "tab_id")?;
        Ok(self.lock().get(&(raptor_id.to_string(), tab_id.to_string())).map_or(0, Vec::len))
    }

    /// Number of distinct (Raptor, tab) scopes currently held.
    pub fn scope_count(&self) -> usize {
        self.lock().len()
    }

    /// Whether no value is registered anywhere.
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Replaces every value registered for exactly this scope with
    /// [`REGISTRY_REDACTED`]. Non-UTF-8 values cannot appear in text and are
    /// skipped. Other scopes' text is returned unchanged.
    pub fn redact_text(&self, raptor_id: &str, tab_id: &str, text: &str) -> Result<String, RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        validate_scope(tab_id, "tab_id")?;
        let scopes = self.lock();
        let Some(entries) = scopes.get(&(raptor_id.to_string(), tab_id.to_string())) else {
            return Ok(text.to_string());
        };
        let mut forms: Vec<&str> = entries.iter().filter_map(|value| std::str::from_utf8(value.expose_secret()).ok()).filter(|form| !form.is_empty()).collect();
        forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
        let mut output = text.to_string();
        for form in forms {
            if output.contains(form) {
                output = output.replace(form, REGISTRY_REDACTED);
            }
        }
        Ok(output)
    }

    /// The UTF-8 values registered for exactly this scope, as owned text.
    ///
    /// This is the read-back the live `browse-core` adapter needs for its
    /// preserved `values()` API and for deriving escaped spellings (JSON/URL)
    /// that this crate's [`ScopedSecretRegistry::redact_text`] does not build.
    /// Non-UTF-8 entries cannot appear in tool text and are skipped. The
    /// returned copies are the caller's to zeroize: the scoped originals stay
    /// zeroizing values that are wiped by `clear_*`/`Drop`.
    pub fn values_text(&self, raptor_id: &str, tab_id: &str) -> Result<Vec<String>, RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        validate_scope(tab_id, "tab_id")?;
        let scopes = self.lock();
        Ok(scopes
            .get(&(raptor_id.to_string(), tab_id.to_string()))
            .map(|entries| {
                entries.iter().filter_map(|value| std::str::from_utf8(value.expose_secret()).ok()).filter(|text| !text.is_empty()).map(str::to_string).collect()
            })
            .unwrap_or_default())
    }

    /// Runs `read` over the UTF-8 text of exactly this scope's entries while the registry lock is
    /// held. The texts are borrowed, never copied out, so a caller that derives escaped spellings
    /// (JSON/URL forms) does not first materialize clear-text `String` copies of the secrets
    /// themselves; whatever it derives is its own to zeroize. Non-UTF-8 entries are skipped (they
    /// cannot appear in tool text).
    pub fn with_text_values<R>(&self, raptor_id: &str, tab_id: &str, read: impl FnOnce(&[&str]) -> R) -> Result<R, RegistryError> {
        validate_scope(raptor_id, "raptor_id")?;
        validate_scope(tab_id, "tab_id")?;
        let scopes = self.lock();
        let texts: Vec<&str> = scopes
            .get(&(raptor_id.to_string(), tab_id.to_string()))
            .map(|entries| entries.iter().filter_map(|value| std::str::from_utf8(value.expose_secret()).ok()).filter(|text| !text.is_empty()).collect())
            .unwrap_or_default();
        Ok(read(&texts))
    }
}

impl Default for ScopedSecretRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedSecretRegistry {
    fn drop(&mut self) {
        let mut scopes = self.lock();
        wipe_scopes(&mut scopes, &|_| true);
    }
}

impl fmt::Debug for ScopedSecretRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scopes = self.lock();
        let entries: usize = scopes.values().map(Vec::len).sum();
        f.debug_struct("ScopedSecretRegistry").field("scopes", &scopes.len()).field("entries", &entries).field("durability", &REGISTRY_DURABILITY).finish()
    }
}

/// Zeroizes (in place) and removes every scope matching `matches`.
fn wipe_scopes(scopes: &mut HashMap<(String, String), Vec<SecretValue>>, matches: &dyn Fn(&(String, String)) -> bool) -> usize {
    let mut wiped = 0usize;
    scopes.retain(|key, entries| {
        if matches(key) {
            for entry in entries.iter_mut() {
                entry.zeroize();
            }
            wiped += entries.len();
            false
        } else {
            true
        }
    });
    wiped
}

/// Scope ids are log-safe tokens: 1..=128 bytes of `[A-Za-z0-9._:-]`. The
/// offending value is never echoed into the error.
fn validate_scope(id: &str, field: &'static str) -> Result<(), RegistryError> {
    let valid =
        !id.is_empty() && id.len() <= MAX_SCOPE_ID_LEN && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b':'));
    if valid { Ok(()) } else { Err(RegistryError::InvalidScope(field)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANARY: &str = "CANARY-registry-value";

    #[test]
    fn registry_zeroize_unit_clear_wipes_and_unregisters() {
        let registry = ScopedSecretRegistry::new();
        registry.register("raptor-1", "tab-1", SecretValue::from(CANARY)).unwrap();
        assert_eq!(registry.entry_count("raptor-1", "tab-1").unwrap(), 1);
        assert_eq!(registry.redact_text("raptor-1", "tab-1", CANARY).unwrap(), REGISTRY_REDACTED);
        assert_eq!(registry.clear_tab("raptor-1", "tab-1").unwrap(), 1);
        assert_eq!(registry.entry_count("raptor-1", "tab-1").unwrap(), 0);
        // After the wipe the value is gone: text passes through untouched.
        assert_eq!(registry.redact_text("raptor-1", "tab-1", CANARY).unwrap(), CANARY);
    }

    #[test]
    fn registry_errors_never_echo_scope_or_value() {
        let registry = ScopedSecretRegistry::new();
        let error = registry.register(&format!("bad id {CANARY}"), "tab-1", SecretValue::from(CANARY)).unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(CANARY), "{shown}");
        assert_eq!(error, RegistryError::InvalidScope("raptor_id"));
    }

    #[test]
    fn registry_with_text_values_borrows_entries_without_copying_them_out() {
        let registry = ScopedSecretRegistry::new();
        registry.register("raptor-1", "tab-1", SecretValue::from(CANARY)).unwrap();
        let seen = registry
            .with_text_values("raptor-1", "tab-1", |values| {
                // Borrowed UTF-8 text of the zeroizing entries: nothing was copied out.
                assert_eq!(values, [CANARY]);
                values.len()
            })
            .unwrap();
        assert_eq!(seen, 1);
        // An empty scope reads as no values; an invalid scope fails with a static label.
        assert_eq!(registry.with_text_values("raptor-1", "tab-2", |values| values.len()).unwrap(), 0);
        assert_eq!(registry.with_text_values("", "tab-1", |_| ()).unwrap_err(), RegistryError::InvalidScope("raptor_id"));
    }
}
