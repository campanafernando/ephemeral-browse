//! Cookie normalization (P2-02): CHIPS/partitioned cookies preserved, expired cookies dropped.
//!
//! Normalization keeps `name`, `value`, `domain`, `path`, `sameSite`, `httpOnly`, `secure`,
//! `expires`, `partitionKey` (`{topLevelSite, hasCrossSiteAncestor}` when present as an object),
//! `sourceScheme`, `sourcePort`, `sourceType`, `priority` and `sameParty` — CHIPS fields are
//! never silently discarded. Expiration follows the capture rule: a cookie with
//! `expires > 0 && expires <= now_unix` is dropped; session cookies (`expires` absent or `-1`)
//! stay.

use serde_json::{Value, json};

/// The origin (`scheme://host[:port]`) of a URL or origin string, when it parses with one.
pub fn origin_of(text: &str) -> Option<String> {
    let parsed = url::Url::parse(text.trim()).ok()?;
    let origin = parsed.origin().ascii_serialization();
    (parsed.scheme() == "http" || parsed.scheme() == "https").then_some(origin).filter(|origin| origin != "null")
}

/// The host of an origin-ish string: `https://sub.example.com:8443`, `example.com`, `*.example.com`.
pub fn host_of_origin(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches("*.").to_ascii_lowercase();
    if let Some(origin) = origin_of(&text) {
        return url::Url::parse(&origin).ok().and_then(|url| url.host_str().map(str::to_string));
    }
    let host = text.split('/').next().unwrap_or_default().split(':').next().unwrap_or_default().trim_matches(|c| c == '[' || c == ']');
    (!host.is_empty()).then(|| host.to_string())
}

/// A cookie for `domain` applies to `origin` when the origin host is the domain or a subdomain of it.
pub fn cookie_matches_origin(domain: &str, origin: &str) -> bool {
    let Some(host) = host_of_origin(origin) else { return false };
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
}

fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Normalizes one raw CDP cookie, preserving CHIPS partitioning fields. Returns `None` only for
/// a cookie with no usable `name`. Expiration/origin filtering lives in [`normalize_cookies`].
pub fn normalize_cookie(raw: &Value) -> Option<Value> {
    let name = raw.get("name").and_then(Value::as_str)?;
    if name.is_empty() {
        return None;
    }
    let value = raw.get("value").and_then(scalar_text).unwrap_or_default();
    let mut cookie = json!({ "name": name, "value": value });
    for key in ["domain", "path", "sameSite", "sourceScheme", "sourceType", "priority"] {
        if let Some(value) = raw.get(key).and_then(Value::as_str) {
            cookie[key] = json!(value);
        }
    }
    for key in ["httpOnly", "secure"] {
        cookie[key] = json!(raw.get(key).and_then(Value::as_bool).unwrap_or(false));
    }
    if let Some(same_party) = raw.get("sameParty").and_then(Value::as_bool) {
        cookie["sameParty"] = json!(same_party);
    }
    if let Some(partition_key) = raw.get("partitionKey").filter(|value| value.is_object()) {
        let mut partition = serde_json::Map::new();
        if let Some(site) = partition_key.get("topLevelSite").and_then(Value::as_str) {
            partition.insert("topLevelSite".into(), json!(site));
        }
        if let Some(ancestor) = partition_key.get("hasCrossSiteAncestor").and_then(Value::as_bool) {
            partition.insert("hasCrossSiteAncestor".into(), json!(ancestor));
        }
        if !partition.is_empty() {
            cookie["partitionKey"] = Value::Object(partition);
        }
    }
    if let Some(expires) = raw.get("expires").and_then(Value::as_f64) {
        cookie["expires"] = json!(expires);
    }
    if let Some(source_port) = raw.get("sourcePort").filter(|value| value.is_number()) {
        cookie["sourcePort"] = source_port.clone();
    }
    Some(cookie)
}

/// Whether a (normalized) cookie is expired at `now_unix`: `expires > 0 && expires <= now_unix`.
/// Session cookies (`expires` absent, `-1` or `0`) never expire here.
pub fn is_cookie_expired(cookie: &Value, now_unix: i64) -> bool {
    cookie.get("expires").and_then(Value::as_f64).is_some_and(|expires| expires > 0.0 && expires <= now_unix as f64)
}

/// Drops expired cookies (see [`is_cookie_expired`]), keeping the rest in order.
pub fn drop_expired_cookies(cookies: Vec<Value>, now_unix: i64) -> Vec<Value> {
    cookies.into_iter().filter(|cookie| !is_cookie_expired(cookie, now_unix)).collect()
}

/// Normalizes raw CDP cookies for capture: CHIPS fields preserved, expired cookies dropped,
/// and — when `origins` is non-empty — only cookies whose domain matches one of the origins
/// (host-suffix match) are kept. An empty `origins` keeps every non-expired cookie.
pub fn normalize_cookies(raw_cookies: &[Value], origins: &[String], now_unix: i64) -> Vec<Value> {
    raw_cookies
        .iter()
        .filter_map(normalize_cookie)
        .filter(|cookie| !is_cookie_expired(cookie, now_unix))
        .filter(|cookie| {
            if origins.is_empty() {
                return true;
            }
            let domain = cookie.get("domain").and_then(Value::as_str).unwrap_or_default();
            origins.iter().any(|origin| cookie_matches_origin(domain, origin))
        })
        .collect()
}
