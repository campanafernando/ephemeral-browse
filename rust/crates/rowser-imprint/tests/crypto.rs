//! P2-05: ChaCha20-Poly1305 roundtrip and fail-closed tamper matrix.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rowser_imprint::{
    CaptureInfo, ImprintKeySource, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, decrypt_imprint, decrypt_snapshot, encrypt_imprint,
    encrypt_imprint_with_capture, imprint_key, imprint_key_from_base64, imprint_key_source,
};
use serde_json::json;

const CANARY: &str = "CANARY-PLAINTEXT-DO-NOT-LEAK-12345";

fn key(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn snapshot() -> ImprintSnapshot {
    ImprintSnapshot {
        origins: vec!["https://example.com".into()],
        cookies: vec![json!({ "name": "sid", "value": CANARY, "domain": "example.com" })],
        local_storage: vec![["k".into(), CANARY.into()]],
        ..ImprintSnapshot::default()
    }
}

fn encrypt() -> (Vec<u8>, rowser_imprint::ImprintEnvelope) {
    let snap = snapshot();
    let plaintext = serde_json::to_vec(&snap).unwrap();
    let envelope = encrypt_imprint(&plaintext, &key(7), "imp-crypto1", "https://example.com", None, snap.origins.clone(), snap.entries()).unwrap();
    (plaintext, envelope)
}

fn flip_first_char(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().unwrap_or('A');
    let replacement = if first == 'A' { 'B' } else { 'A' };
    replacement.to_string() + chars.as_str()
}

#[test]
fn roundtrip_and_plaintext_never_in_envelope() {
    let (plaintext, envelope) = encrypt();
    assert_eq!(envelope.version, 1);
    assert_eq!(envelope.aad, "imp-crypto1|https://example.com|1");
    assert_eq!(STANDARD.decode(&envelope.nonce).unwrap().len(), 12);
    assert_eq!(decrypt_imprint(&envelope, &key(7)).unwrap(), plaintext);
    assert_eq!(decrypt_snapshot(&envelope, &key(7)).unwrap(), snapshot());

    let serialized = serde_json::to_string(&envelope).unwrap();
    assert!(!serialized.contains(CANARY), "plaintext canary leaked into the envelope");
    assert!(!serialized.contains("sid"));
}

#[test]
fn wrong_key_fails_closed() {
    let (_, envelope) = encrypt();
    assert!(decrypt_imprint(&envelope, &key(8)).is_err());
    assert!(decrypt_snapshot(&envelope, &key(8)).is_err());
}

#[test]
fn tamper_matrix_fails_closed() {
    let (_, envelope) = encrypt();

    let mut cases: Vec<rowser_imprint::ImprintEnvelope> = Vec::new();

    let mut tampered = envelope.clone();
    tampered.ciphertext = flip_first_char(&tampered.ciphertext);
    cases.push(tampered);

    let mut tampered = envelope.clone();
    tampered.sha256 = flip_first_char(&tampered.sha256);
    cases.push(tampered);

    let mut tampered = envelope.clone();
    tampered.nonce = STANDARD.encode([0u8; 12]);
    cases.push(tampered);

    let mut tampered = envelope.clone();
    tampered.aad = "imp-crypto1|https://evil.example|1".into();
    cases.push(tampered);

    let mut tampered = envelope.clone();
    tampered.aad = "imp-crypto1|https://example.com|2".into();
    cases.push(tampered);

    let mut tampered = envelope.clone();
    tampered.imprint_id = "imp-other99".into();
    cases.push(tampered);

    let mut tampered = envelope.clone();
    tampered.capture.indexed_db.included = true; // included=true + explicit_partial=true: inconsistent
    cases.push(tampered);

    for (index, case) in cases.iter().enumerate() {
        assert!(decrypt_imprint(case, &key(7)).is_err(), "tamper case {index} must fail decrypt_imprint");
        assert!(decrypt_snapshot(case, &key(7)).is_err(), "tamper case {index} must fail decrypt_snapshot");
    }

    // AAD shape is bound before the cipher: the message names the binding, not the values.
    let mut tampered = envelope.clone();
    tampered.aad = "imp-crypto1|https://example.com|2".into();
    let error = decrypt_imprint(&tampered, &key(7)).unwrap_err().to_string();
    assert!(error.contains("AAD"), "{error}");
}

#[test]
fn capture_divergence_between_envelope_and_ciphertext_is_refused() {
    // Envelope claims complete IndexedDB coverage; the ciphertext-bound snapshot says partial.
    let snap = snapshot();
    let plaintext = serde_json::to_vec(&snap).unwrap();
    let envelope = encrypt_imprint_with_capture(
        &plaintext,
        &key(7),
        "imp-crypto1",
        "https://example.com",
        None,
        snap.origins.clone(),
        snap.entries(),
        CaptureInfo::complete(),
    )
    .unwrap();
    // Raw decrypt succeeds (capture is metadata), snapshot decrypt refuses the divergence.
    assert!(decrypt_imprint(&envelope, &key(7)).is_ok());
    let error = decrypt_snapshot(&envelope, &key(7)).unwrap_err().to_string();
    assert!(error.contains("diverges"), "{error}");
}

#[test]
fn non_snapshot_plaintext_fails_snapshot_decrypt_but_not_raw() {
    let envelope = encrypt_imprint(b"not a snapshot", &key(7), "imp-crypto1", "https://example.com", None, vec![], 0).unwrap();
    assert_eq!(decrypt_imprint(&envelope, &key(7)).unwrap(), b"not a snapshot");
    assert!(decrypt_snapshot(&envelope, &key(7)).is_err());
}

#[test]
fn caps_and_key_decoding_fail_closed() {
    let oversize = vec![0u8; MAX_IMPRINT_BYTES + 1];
    let error = encrypt_imprint(&oversize, &key(7), "imp-crypto1", "https://example.com", None, vec![], 0).unwrap_err().to_string();
    assert!(error.contains("MAX_IMPRINT_BYTES"), "{error}");

    let error = encrypt_imprint(b"x", &key(7), "imp-crypto1", "https://example.com", None, vec![], MAX_IMPRINT_ENTRIES + 1).unwrap_err().to_string();
    assert!(error.contains("MAX_IMPRINT_ENTRIES"), "{error}");

    let encoded = STANDARD.encode([3u8; 32]);
    assert_eq!(imprint_key_from_base64(&encoded).unwrap(), [3u8; 32]);
    let short = STANDARD.encode([3u8; 5]);
    let error = imprint_key_from_base64(&short).unwrap_err().to_string();
    assert!(error.contains("exactly 32 bytes"), "{error}");
    assert!(!error.contains(&short), "error must not echo key material: {error}");
    assert!(imprint_key_from_base64("!!!not-base64!!!").is_err());
    assert!(encrypt_imprint(b"x", &key(7), "../escape", "https://example.com", None, vec![], 0).is_err());
    assert!(encrypt_imprint(b"x", &key(7), "imp-crypto1", "", None, vec![], 0).is_err());
}

/// Edition 2024 makes env mutation unsafe; this single test owns the imprint-key var (the crate
/// gate runs `--test-threads=1`, and no other test in this binary reads it).
fn set_env(value: Option<&str>) {
    unsafe {
        match value {
            Some(value) => std::env::set_var("OPENCODE_BROWSER_IMPRINT_KEY", value),
            None => std::env::remove_var("OPENCODE_BROWSER_IMPRINT_KEY"),
        }
    }
}

#[test]
fn key_source_env_vs_process_local() {
    let saved = std::env::var_os("OPENCODE_BROWSER_IMPRINT_KEY");
    let encoded = STANDARD.encode([5u8; 32]);

    set_env(Some(&encoded));
    assert_eq!(imprint_key_source(), ImprintKeySource::Env);
    assert_eq!(imprint_key().unwrap(), [5u8; 32]);

    // Invalid env value still counts as Env for the persistence decision; imprint_key refuses.
    set_env(Some("AAAA"));
    assert_eq!(imprint_key_source(), ImprintKeySource::Env);
    assert!(imprint_key().is_err());

    set_env(None);
    assert_eq!(imprint_key_source(), ImprintKeySource::ProcessLocal);
    let first = imprint_key().unwrap();
    assert_eq!(imprint_key().unwrap(), first, "process-local key is stable within the process");

    match &saved {
        Some(value) => set_env(Some(value.to_str().unwrap_or_default())),
        None => set_env(None),
    }
}
