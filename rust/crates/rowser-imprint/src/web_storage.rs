//! Web storage (local/session pairs) parsing, scope and caps (P2-03).
//!
//! [`parse_storage_result`] tolerates CDP nesting and a direct object. The restore expression
//! injects pairs as JSON (never string-spliced into JS) and escapes `<`, `>`, `&` and the JS
//! line separators so a value containing `</script>` cannot break out. [`validate_storage_scope`]
//! refuses a restore whose current origin is outside the snapshot origins, and
//! [`validate_storage_caps`] refuses oversize storage instead of truncating it.

use anyhow::{Context, bail};
use serde_json::{Value, json};

use crate::cookies::origin_of;
use crate::envelope::ImprintSnapshot;

/// Per-snapshot web-storage cap: the serialized JSON of `{local, session}` pairs may not exceed
/// this many bytes. Excess is refused (fail-closed), never truncated.
pub const MAX_STORAGE_BYTES: usize = 2 * 1024 * 1024;

/// Storage pairs read back from a page: `[key, value]` rows for local and session storage.
pub type StoragePairs = Vec<[String; 2]>;

/// Parses a `Runtime.evaluate` storage result (`JSON.stringify({local, session})`): the CDP
/// nesting and a direct object are both accepted.
pub fn parse_storage_result(result: &Value) -> anyhow::Result<(StoragePairs, StoragePairs)> {
    let direct = result.get("result").and_then(|value| value.get("value").or_else(|| value.get("result").and_then(|inner| inner.get("value")))).cloned();
    let payload = match direct {
        Some(Value::String(text)) => serde_json::from_str::<Value>(&text).context("the page returned storage that isn't JSON")?,
        Some(value @ Value::Object(_)) => value,
        _ => bail!("the page didn't return readable localStorage/sessionStorage"),
    };
    let pairs = |key: &str| -> Vec<[String; 2]> {
        payload
            .get(key)
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let pair = entry.as_array()?;
                        let text = |value: &Value| match value {
                            Value::String(text) => Some(text.clone()),
                            Value::Number(number) => Some(number.to_string()),
                            Value::Bool(flag) => Some(flag.to_string()),
                            _ => None,
                        };
                        Some([text(pair.first()?)?, text(pair.get(1)?)?])
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok((pairs("local"), pairs("session")))
}

/// Serialized size of the `{local, session}` payload, the quantity [`MAX_STORAGE_BYTES`] caps.
pub fn storage_payload_bytes(local: &StoragePairs, session: &StoragePairs) -> anyhow::Result<usize> {
    Ok(serde_json::to_vec(&json!({ "local": local, "session": session }))?.len())
}

/// Refuses storage whose serialized payload exceeds [`MAX_STORAGE_BYTES`] (no truncation).
pub fn validate_storage_caps_for(local: &StoragePairs, session: &StoragePairs) -> anyhow::Result<()> {
    let bytes = storage_payload_bytes(local, session)?;
    if bytes > MAX_STORAGE_BYTES {
        bail!("ResourceExhausted: web storage exceeds MAX_STORAGE_BYTES ({MAX_STORAGE_BYTES} bytes); refusing it instead of truncating");
    }
    Ok(())
}

/// Refuses a snapshot whose web storage exceeds [`MAX_STORAGE_BYTES`] (no truncation).
pub fn validate_storage_caps(snapshot: &ImprintSnapshot) -> anyhow::Result<()> {
    validate_storage_caps_for(&snapshot.local_storage, &snapshot.session_storage)
}

/// Whether `current_origin` is one of `origins` (exact origin match after normalization;
/// paths/queries on the current value are stripped by [`origin_of`]).
pub fn origin_in_scope(origins: &[String], current_origin: &str) -> bool {
    let current = origin_of(current_origin).unwrap_or_else(|| current_origin.trim().to_string());
    origins.iter().any(|origin| origin_of(origin).unwrap_or_else(|| origin.trim().to_string()) == current)
}

/// Refuses a restore when the current origin is outside the snapshot's origins — storage
/// restored on the wrong origin would land in a stranger's localStorage.
pub fn validate_storage_scope_for(origins: &[String], current_origin: &str) -> anyhow::Result<()> {
    if !origin_in_scope(origins, current_origin) {
        bail!("web storage scope: the current origin is outside the imprint origins; refusing to restore storage here");
    }
    Ok(())
}

/// Refuses a restore of `snapshot` when the current origin is outside `snapshot.origins`.
pub fn validate_storage_scope(snapshot: &ImprintSnapshot, current_origin: &str) -> anyhow::Result<()> {
    validate_storage_scope_for(&snapshot.origins, current_origin)
}

fn escape_js_string_literal(literal: &str) -> String {
    // The literal is a JSON string; escaping `<`/`>`/`&` as \uXXXX keeps `</script>` (and HTML
    // comment tricks) from terminating an enclosing script block, and JSON.parse in the page
    // decodes them back to the original characters.
    literal.replace('&', "\\u0026").replace('<', "\\u003c").replace('>', "\\u003e").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

/// The expression restoring a snapshot's storage on its origin, pairs injected as JSON (never
/// string-spliced). Fails closed when the snapshot is malformed or over
/// [`MAX_STORAGE_BYTES`].
pub fn storage_restore_expression(snapshot: &ImprintSnapshot) -> anyhow::Result<String> {
    snapshot.validate()?;
    validate_storage_caps(snapshot)?;
    let payload = serde_json::to_string(&json!({ "local": snapshot.local_storage, "session": snapshot.session_storage }))?;
    let literal = escape_js_string_literal(&serde_json::to_string(&payload)?);
    Ok(format!(
        "(()=>{{const d=JSON.parse({literal}); for(const [k,v] of d.local) localStorage.setItem(k,v); for(const [k,v] of d.session) sessionStorage.setItem(k,v);}})()"
    ))
}
