//! The relay's operational log, one line per lifecycle event, in <state root>/logs/relay.log (rotated at 1 MB).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::Value;

static LOG: Mutex<Option<PathBuf>> = Mutex::new(None);
const MAX_BYTES: u64 = 1_000_000;

pub fn set_path(path: PathBuf) {
    *LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(path);
}

/// `relay_log("extension.connected", &[("browser", id.into())])`
pub fn relay_log(event: &str, fields: &[(&str, Value)]) {
    let detail = fields
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, value)| match value {
            Value::String(text) if !text.chars().any(char::is_whitespace) => format!("{key}={text}"),
            other => format!("{key}={other}"),
        })
        .collect::<Vec<_>>()
        .join(" ");
    let line = if detail.is_empty() { event.to_string() } else { format!("{event} {detail}") };
    if std::env::var_os("OPENCODE_BROWSER_DEBUG").is_some() {
        eprintln!("[browse relay] {line}");
    }
    let Some(path) = LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone() else { return };
    let entry = format!("{} {}\n", browse_core::time::now_iso(), line.chars().take(64_000).collect::<String>());
    let _ = (|| -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            crate::paths::ensure_private_dir(parent)?;
        }
        if fs::metadata(&path).map(|m| m.len() + entry.len() as u64 > MAX_BYTES).unwrap_or(false) {
            fs::rename(&path, path.with_extension("log.1"))?;
        }
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path)?.write_all(entry.as_bytes())
    })();
}

/// P5-10: one closed-field vault audit line (`vault_audit event=… raptor_id=…`).
///
/// The record's field set is closed in `rowser_vault::VaultAuditRecord`
/// (Swarm ids, tab/jti truncated hashes, closed reason codes): no secret
/// value, TOTP code, text, cookie or token can reach this line through the
/// type. Values are validated log-safe tokens or hex hashes, so they render
/// bare like every other `relay_log` string field.
pub fn relay_audit(record: &rowser_vault::VaultAuditRecord) {
    let pairs = record.field_pairs();
    let fields: Vec<(&str, Value)> = pairs.iter().map(|(key, value)| (*key, Value::String(value.clone()))).collect();
    relay_log("vault_audit", &fields);
}

/// The Swarm/correlation ids available to one vault outcome, each already validated by its producer
/// (or omitted here when the closed audit setter refuses it: an id outside the log-safe charset or
/// over the audit limit is dropped, never echoed and never fatal to the record). Session ids are
/// valid up to 256 bytes (`browse_core::valid_session_id`); `jti_hash` is an already-computed
/// 16-lowercase-hex correlation hash.
#[derive(Clone, Copy, Default)]
pub struct VaultAuditContext<'a> {
    pub raptor_id: Option<&'a str>,
    pub session_id: Option<&'a str>,
    pub hunt_id: Option<&'a str>,
    pub imprint_id: Option<&'a str>,
    /// An already-computed `jti_hash` (16 lowercase hex), when the path carries a capability `jti`.
    pub jti_hash: Option<&'a str>,
}

/// Builds the closed record for one vault outcome: `tab` (when known) is hashed, never carried raw,
/// and every id above is applied only through its validating setter.
pub fn vault_outcome_record(
    event: rowser_vault::VaultAuditEvent,
    tab: Option<i64>,
    context: &VaultAuditContext<'_>,
    reason: Option<rowser_vault::VaultAuditReason>,
) -> rowser_vault::VaultAuditRecord {
    // Each setter consumes the record, so it is applied to a clone and only kept on success: an
    // invalid id drops just that field instead of losing the whole record to the move.
    let mut record = rowser_vault::VaultAuditRecord::new(event);
    if let Some(tab) = tab
        && let Ok(next) = record.clone().with_tab_ref(&tab.to_string())
    {
        record = next;
    }
    if let Some(value) = context.raptor_id
        && let Ok(next) = record.clone().with_raptor_id(value)
    {
        record = next;
    }
    if let Some(value) = context.session_id
        && let Ok(next) = record.clone().with_session_id(value)
    {
        record = next;
    }
    if let Some(value) = context.hunt_id
        && let Ok(next) = record.clone().with_hunt_id(value)
    {
        record = next;
    }
    if let Some(value) = context.imprint_id
        && let Ok(next) = record.clone().with_imprint_id(value)
    {
        record = next;
    }
    if let Some(value) = context.jti_hash
        && let Ok(next) = record.clone().with_jti_hash(value)
    {
        record = next;
    }
    if let Some(reason) = reason {
        record = record.with_reason(reason);
    }
    record
}

/// Emits one vault outcome through [relay_audit]. The dispatch in `serve.rs` calls this for every
/// `fill_secret`/`vault_fill`/`vault_totp` outcome (and for registry wipes on tab/Raptor close), so
/// the trail is one line per operation, success and refusal alike, with no value-bearing field.
pub fn relay_vault_outcome(
    event: rowser_vault::VaultAuditEvent,
    tab: Option<i64>,
    context: &VaultAuditContext<'_>,
    reason: Option<rowser_vault::VaultAuditReason>,
) {
    relay_audit(&vault_outcome_record(event, tab, context, reason));
}

#[macro_export]
macro_rules! rlog {
    ($event:expr $(, $key:ident = $value:expr)* $(,)?) => {
        $crate::log::relay_log($event, &[$((stringify!($key), serde_json::json!($value))),*])
    };
}
