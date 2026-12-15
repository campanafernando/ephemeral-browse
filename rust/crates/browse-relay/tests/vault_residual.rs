//! P5 residual (G1-b/G2-a sink): the zeroizing scrub keeps every form and the longest match first,
//! the resolved secret validates its jti correlation hash and never carries the raw jti, and the
//! fill audit sink keeps the reason decided at the refusal point across later success/retry markers.
//!
//! All values are fake test canaries.

use browse_core::secrets::{FillAuditSink, ResolvedSecret, SecretRegistry, SecretValue};
use rowser_vault::VaultAuditReason;

const CANARY_SHORT: &str = "abc";
const CANARY_LONG: &str = "abc-def";
const JTI_HASH: &str = "0123456789abcdef";

#[test]
fn vault_residual_registry_scrubs_longest_form_first_and_every_occurrence() {
    let registry = SecretRegistry::new();
    // The short value is a prefix of the long one: longest-first means the long one is replaced whole.
    registry.try_register(CANARY_SHORT).unwrap();
    registry.try_register(CANARY_LONG).unwrap();
    assert_eq!(registry.redact_text(&format!("{CANARY_LONG} {CANARY_SHORT} {CANARY_LONG}")), "[redacted] [redacted] [redacted]");
    // Structured output takes the same forms (arrays/objects recurse, numbers compare as text).
    registry.try_register("4821").unwrap();
    let mut value = serde_json::json!({ "pin": 4821, "list": [CANARY_LONG, "safe"], "nested": { "v": CANARY_SHORT } });
    registry.redact_value(&mut value);
    assert_eq!(value, serde_json::json!({ "pin": "[redacted]", "list": ["[redacted]", "safe"], "nested": { "v": "[redacted]" } }));
    // Wipe: after clear the same text passes through.
    assert!(registry.clear() > 0);
    assert_eq!(registry.redact_text(CANARY_LONG), CANARY_LONG);
}

#[test]
fn vault_residual_jti_hash_is_validated_and_never_raw() {
    let resolved = ResolvedSecret::new(SecretValue::new("CANARY-secret").unwrap(), vec!["https://app.example".to_string()]).unwrap();
    assert_eq!(resolved.jti_hash(), None, "a resolve without a mint carries no jti hash");
    let with_hash = resolved.with_jti_hash(Some(JTI_HASH)).unwrap();
    assert_eq!(with_hash.jti_hash(), Some(JTI_HASH));
    // The hash field accepts only 16 lowercase hex: a raw jti, an uppercase or short value refuses.
    for bad in ["s3cr3t-jti-canary", "0123456789ABCDEF", "0123456789abcde", ""] {
        let resolved = ResolvedSecret::new(SecretValue::new("CANARY-secret").unwrap(), vec!["https://app.example".to_string()]).unwrap();
        assert!(resolved.with_jti_hash(Some(bad)).is_err(), "{bad:?} must be refused as a jti hash");
    }
    // Debug shows the correlation hash (metadata) but never the secret.
    let debug = format!("{with_hash:?}");
    assert!(debug.contains(JTI_HASH), "{debug}");
    assert!(!debug.contains("CANARY-secret"), "{debug}");
}

#[test]
fn vault_residual_fill_sink_keeps_the_first_reason_and_retry_clears_it() {
    let sink = FillAuditSink::new();
    assert!(sink.is_empty());
    let token = sink.begin(Some(7));
    // A later success marker never overwrites the refusal reason or sets a jti hash.
    sink.refused(token, VaultAuditReason::TargetMismatch);
    sink.succeeded(token, Some(JTI_HASH));
    let facts = sink.take();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].tab, Some(7));
    assert_eq!(facts[0].reason, Some(VaultAuditReason::TargetMismatch));
    assert_eq!(facts[0].jti_hash, None);
    assert!(sink.is_empty(), "take drains the sink");

    // A retried first attempt's reason is cleared; the retry's own outcome decides.
    let token = sink.begin(Some(8));
    sink.refused(token, VaultAuditReason::InvalidRequest);
    sink.retrying(token);
    sink.succeeded(token, Some(JTI_HASH));
    let facts = sink.take();
    assert_eq!(facts[0].reason, None);
    assert_eq!(facts[0].jti_hash.as_deref(), Some(JTI_HASH));
}
