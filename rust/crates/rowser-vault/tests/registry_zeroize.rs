//! P5-09: `ScopedSecretRegistry` scoping + zeroize proof (black-box).
//!
//! Canary values are fake test strings. The registry must keep values apart
//! per (Raptor, tab), wipe them on tab/Raptor clear and on drop, and never
//! echo a value through `Debug`, an error or a return value other than the
//! `[redacted]` substitution.

use rowser_vault::{REGISTRY_DURABILITY, RegistryError, ScopedSecretRegistry, SecretValue};

const CANARY_A: &str = "CANARY-tab-a-secret";
const CANARY_B: &str = "CANARY-tab-b-secret";
const CANARY_C: &str = "CANARY-other-raptor-secret";

#[test]
fn registry_zeroize_scoped_by_raptor_and_tab() {
    let registry = ScopedSecretRegistry::new();
    assert_eq!(REGISTRY_DURABILITY, "memory-only-lost-on-process-restart");

    registry.register("raptor-1", "tab-1", SecretValue::from(CANARY_A)).unwrap();
    registry.register("raptor-1", "tab-2", SecretValue::from(CANARY_B)).unwrap();
    registry.register("raptor-2", "tab-1", SecretValue::from(CANARY_C)).unwrap();
    // Duplicate registration in the same scope is a no-op.
    registry.register("raptor-1", "tab-1", SecretValue::from(CANARY_A)).unwrap();

    assert_eq!(registry.entry_count("raptor-1", "tab-1").unwrap(), 1);
    assert_eq!(registry.entry_count("raptor-1", "tab-2").unwrap(), 1);
    assert_eq!(registry.entry_count("raptor-2", "tab-1").unwrap(), 1);
    assert_eq!(registry.scope_count(), 3);

    // Each scope redacts only its own value; nothing leaks across scopes.
    let text = format!("{CANARY_A} {CANARY_B} {CANARY_C}");
    assert_eq!(registry.redact_text("raptor-1", "tab-1", &text).unwrap(), format!("[redacted] {CANARY_B} {CANARY_C}"));
    assert_eq!(registry.redact_text("raptor-1", "tab-2", &text).unwrap(), format!("{CANARY_A} [redacted] {CANARY_C}"));
    assert_eq!(registry.redact_text("raptor-2", "tab-1", &text).unwrap(), format!("{CANARY_A} {CANARY_B} [redacted]"));
    assert_eq!(registry.redact_text("raptor-9", "tab-9", &text).unwrap(), text);

    // Debug carries counts/durability only — never a value or a scope id.
    let debug = format!("{registry:?}");
    for canary in [CANARY_A, CANARY_B, CANARY_C] {
        assert!(!debug.contains(canary), "{debug}");
    }

    // Tab close: wipes exactly that scope; the value is unrecoverable through
    // the registry (text passes through untouched) while others stay live.
    assert_eq!(registry.clear_tab("raptor-1", "tab-1").unwrap(), 1);
    assert_eq!(registry.entry_count("raptor-1", "tab-1").unwrap(), 0);
    assert_eq!(registry.redact_text("raptor-1", "tab-1", CANARY_A).unwrap(), CANARY_A);
    assert_eq!(registry.redact_text("raptor-1", "tab-2", CANARY_B).unwrap(), "[redacted]");

    // Raptor close: wipes its remaining tabs, leaves other Raptors intact.
    assert_eq!(registry.clear_raptor("raptor-1").unwrap(), 1);
    assert!(!registry.is_empty(), "raptor-2 scope must survive");
    assert_eq!(registry.redact_text("raptor-2", "tab-1", CANARY_C).unwrap(), "[redacted]");
    assert_eq!(registry.clear_raptor("raptor-2").unwrap(), 1);
    assert!(registry.is_empty());
}

#[test]
fn registry_zeroize_drop_loses_everything() {
    {
        let registry = ScopedSecretRegistry::new();
        registry.register("raptor-1", "tab-1", SecretValue::from(CANARY_A)).unwrap();
        assert_eq!(registry.entry_count("raptor-1", "tab-1").unwrap(), 1);
        // Registry dropped here: entries wiped (SecretValue drop zeroizes).
    }
    // A fresh registry (the post-restart shape) starts empty by contract.
    let restarted = ScopedSecretRegistry::new();
    assert!(restarted.is_empty());
    assert_eq!(restarted.redact_text("raptor-1", "tab-1", CANARY_A).unwrap(), CANARY_A);
}

#[test]
fn registry_zeroize_rejects_bad_scope_and_empty_value_without_echo() {
    let registry = ScopedSecretRegistry::new();
    let error = registry.register(&format!("bad id {CANARY_A}"), "tab-1", SecretValue::from(CANARY_A)).unwrap_err();
    assert_eq!(error, RegistryError::InvalidScope("raptor_id"));
    let shown = format!("{error} {error:?}");
    assert!(!shown.contains(CANARY_A), "{shown}");

    assert_eq!(registry.register("raptor-1", "tab-1", SecretValue::from("")).unwrap_err(), RegistryError::EmptyValue);
    assert!(registry.is_empty());
}
