//! P2-03: storage parsing (CDP nesting/direct), caps, scope, restore-expression escaping.

use rowser_imprint::{
    ImprintSnapshot, MAX_STORAGE_BYTES, origin_in_scope, parse_storage_result, storage_restore_expression, validate_storage_caps, validate_storage_scope,
};
use serde_json::json;

fn snapshot() -> ImprintSnapshot {
    ImprintSnapshot {
        origins: vec!["https://example.com".into()],
        local_storage: vec![["k1".into(), "v1".into()]],
        session_storage: vec![["s1".into(), "sv".into()]],
        ..ImprintSnapshot::default()
    }
}

#[test]
fn parse_roundtrip_cdp_nested_and_direct() {
    let payload = json!({ "local": [["k1", "v1"]], "session": [["s1", 42], ["s2", true]] });
    let nested = json!({ "result": { "result": { "type": "string", "value": payload.to_string() } } });
    let (local, session) = parse_storage_result(&nested).unwrap();
    assert_eq!(local, vec![["k1".to_string(), "v1".to_string()]]);
    assert_eq!(session, vec![["s1".to_string(), "42".to_string()], ["s2".to_string(), "true".to_string()]]);

    let direct = json!({ "result": { "value": payload } });
    let (local, session) = parse_storage_result(&direct).unwrap();
    assert_eq!(local, vec![["k1".to_string(), "v1".to_string()]]);
    assert_eq!(session.len(), 2);

    assert!(parse_storage_result(&json!({})).is_err());
    assert!(parse_storage_result(&json!({ "result": { "value": "not json" } })).is_err());
}

#[test]
fn cap_exceeded_is_refused_without_truncation() {
    let mut snap = snapshot();
    snap.local_storage = vec![["big".into(), "x".repeat(MAX_STORAGE_BYTES + 1)]];
    let error = validate_storage_caps(&snap).unwrap_err().to_string();
    assert!(error.starts_with("ResourceExhausted:"), "{error}");
    assert!(error.contains("MAX_STORAGE_BYTES"), "{error}");
    assert!(storage_restore_expression(&snap).is_err());

    // Exactly at the neighborhood of the cap still passes when small.
    validate_storage_caps(&snapshot()).unwrap();
}

#[test]
fn scope_outside_origins_is_refused() {
    let snap = snapshot();
    assert!(origin_in_scope(&snap.origins, "https://example.com"));
    assert!(origin_in_scope(&snap.origins, "https://example.com/some/path?q=1"));
    assert!(!origin_in_scope(&snap.origins, "https://evil.example"));
    assert!(!origin_in_scope(&snap.origins, "http://example.com"));
    assert!(!origin_in_scope(&[], "https://example.com"));
    validate_storage_scope(&snap, "https://example.com/page").unwrap();
    let error = validate_storage_scope(&snap, "https://evil.example").unwrap_err().to_string();
    assert!(error.contains("outside the imprint origins"), "{error}");
}

#[test]
fn restore_expression_escapes_script_quotes_and_json() {
    let mut snap = snapshot();
    snap.local_storage = vec![["k\"q".into(), "</script><script>alert(1)</script>".into()], ["amp".into(), "a & b \"quoted\" \\ slash\nnewline".into()]];
    snap.session_storage = vec![["s".into(), "line\u{2028}sep".into()]];
    let expression = storage_restore_expression(&snap).unwrap();
    assert!(expression.starts_with("(()=>{const d=JSON.parse("), "{expression}");
    assert!(!expression.contains("</script"), "expression must not contain a literal </script>: {expression}");
    assert!(expression.contains("\\u003c/script\\u003e"), "{expression}");
    assert!(expression.contains("\\u0026"), "{expression}");
    assert!(expression.contains("\\u2028"), "{expression}");
    // The payload is one JSON string literal: no raw quote can break out of it.
    assert!(!expression.contains("a & b"));
}
