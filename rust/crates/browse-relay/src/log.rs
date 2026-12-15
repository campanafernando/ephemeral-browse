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

#[macro_export]
macro_rules! rlog {
    ($event:expr $(, $key:ident = $value:expr)* $(,)?) => {
        $crate::log::relay_log($event, &[$((stringify!($key), serde_json::json!($value))),*])
    };
}
