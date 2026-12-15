//! P5-10: Swarm-id audit lines through `browse_relay::log::relay_audit`.
//!
//! Every line must carry the Swarm ids when present and the `jti_hash` on
//! mint, with zero canary/secret/TOTP/cookie/token material. All values are
//! fake test strings.

use std::time::Duration;

use rowser_vault::{AuditError, OpenBaoError, RetryPolicy, VaultAuditEvent, VaultAuditReason, VaultAuditRecord, jti_hash};

const CANARY_SECRET: &str = "CANARY-audit-secret-value";
const CANARY_JTI: &str = "s3cr3t-jti-canary-value";
const CANARY_TOTP: &str = "CANARY-totp-code";

#[test]
fn audit_ids_line_contains_swarm_ids_and_jti_hash_without_secrets() {
    let record = VaultAuditRecord::new(VaultAuditEvent::Mint)
        .with_raptor_id("raptor-7")
        .unwrap()
        .with_session_id("session-9")
        .unwrap()
        .with_hunt_id("hunt-3")
        .unwrap()
        .with_imprint_id("imprint-5")
        .unwrap()
        .with_tab_ref("tab-42")
        .unwrap()
        .with_jti(CANARY_JTI)
        .unwrap();

    // jti_hash on mint: truncated hex, deterministic, never the raw jti.
    let hash = record.jti_hash().unwrap();
    assert_eq!(hash, jti_hash(CANARY_JTI));
    assert_eq!(hash.len(), 16);
    assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()), "{hash}");
    assert_ne!(hash, CANARY_JTI);
    assert_ne!(jti_hash("other-jti"), hash);

    let line = record.render();
    for fragment in [
        "vault_audit",
        "event=vault.mint",
        "raptor_id=raptor-7",
        "session_id=session-9",
        "hunt_id=hunt-3",
        "imprint_id=imprint-5",
        "tab_hash=",
        &format!("jti_hash={hash}"),
    ] {
        assert!(line.contains(fragment), "{line}");
    }
    // The raw tab ref is hashed, not carried.
    assert!(!line.contains("tab-42"), "{line}");
    for canary in [CANARY_SECRET, CANARY_JTI, CANARY_TOTP] {
        assert!(!line.contains(canary), "{line}");
    }
    assert!(line.chars().count() <= 64_000, "audit line must stay under the relay log cap");
}

#[test]
fn audit_ids_relay_helper_writes_the_closed_line_to_the_log_file() {
    let path = std::env::temp_dir().join(format!("p5-vault-audit-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&path);
    browse_relay::log::set_path(path.clone());

    let record = VaultAuditRecord::new(VaultAuditEvent::FillSucceeded)
        .with_raptor_id("raptor-7")
        .unwrap()
        .with_session_id("session-9")
        .unwrap()
        .with_hunt_id("hunt-3")
        .unwrap()
        .with_imprint_id("imprint-5")
        .unwrap()
        .with_tab_ref("tab-42")
        .unwrap()
        .with_jti(CANARY_JTI)
        .unwrap();
    browse_relay::log::relay_audit(&record);

    let logged = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    for fragment in
        ["vault_audit", "event=vault.fill_succeeded", "raptor_id=raptor-7", "session_id=session-9", "hunt_id=hunt-3", "imprint_id=imprint-5", "jti_hash="]
    {
        assert!(logged.contains(fragment), "{logged}");
    }
    for canary in [CANARY_SECRET, CANARY_JTI, CANARY_TOTP] {
        assert!(!logged.contains(canary), "{logged}");
    }
}

#[test]
fn audit_ids_rejects_extra_fields_and_bad_ids_without_echo() {
    for extra in ["secret", "value", "token", "password", "totp", "cookie", "code", "text"] {
        let error = VaultAuditRecord::from_field_pairs(&[("event", "vault.mint"), ("raptor_id", "raptor-7"), (extra, CANARY_SECRET)]).unwrap_err();
        assert_eq!(error, AuditError::UnknownField, "{extra}");
        assert!(!format!("{error} {error:?}").contains(CANARY_SECRET));
    }
    // A round trip through the closed pair set keeps exactly the known fields.
    let record = VaultAuditRecord::from_field_pairs(&[
        ("event", "vault.mint"),
        ("raptor_id", "raptor-7"),
        ("session_id", "session-9"),
        ("hunt_id", "hunt-3"),
        ("imprint_id", "imprint-5"),
        ("jti_hash", &jti_hash(CANARY_JTI)),
    ])
    .unwrap();
    let line = record.render();
    assert!(line.contains("raptor_id=raptor-7"), "{line}");
    assert!(!line.contains(CANARY_JTI), "{line}");

    // Whitespace-bearing / over-long ids are refused, value never echoed.
    let error = VaultAuditRecord::new(VaultAuditEvent::Mint).with_hunt_id(&format!("bad id {CANARY_SECRET}")).unwrap_err();
    assert_eq!(error, AuditError::InvalidField("hunt_id"));
    assert!(!format!("{error} {error:?}").contains(CANARY_SECRET));
}

#[test]
fn audit_ids_accepts_a_core_valid_session_between_129_and_256_chars() {
    // browse_core::valid_session_id accepts up to 256 bytes; the audit used to drop anything over 128.
    let session = "s".repeat(200);
    let record = VaultAuditRecord::new(VaultAuditEvent::FillSucceeded).with_session_id(&session).unwrap();
    let line = record.render();
    assert!(line.contains(&format!("session_id={session}")), "{line}");
    assert!(VaultAuditRecord::new(VaultAuditEvent::FillSucceeded).with_session_id(&"s".repeat(257)).is_err());
}

#[test]
fn audit_ids_vault_unavailable_reason_and_backoff_are_metadata_only() {
    // Cheap local backoff proof (policy-level; the fake-vault retry loop is
    // covered by `openbao_retries_with_backoff_and_then_succeeds` in-crate).
    let policy = RetryPolicy::new(3, Duration::from_millis(20), Duration::from_millis(50)).unwrap();
    assert_eq!(policy.backoff_after(1), Duration::from_millis(20));
    assert_eq!(policy.backoff_after(2), Duration::from_millis(40));
    assert_eq!(policy.backoff_after(3), Duration::from_millis(50), "backoff is capped");

    let record = VaultAuditRecord::new(VaultAuditEvent::VaultUnavailable)
        .with_raptor_id("raptor-7")
        .unwrap()
        .with_reason(VaultAuditReason::from_openbao(OpenBaoError::VaultUnavailable));
    let line = record.render();
    assert!(line.contains("event=vault.unavailable"), "{line}");
    assert!(line.contains("reason=vault_unavailable"), "{line}");
    assert!(!line.contains(CANARY_SECRET), "{line}");
    assert!(!line.contains(CANARY_JTI), "{line}");
}
