//! P2-05: ChaCha20-Poly1305 roundtrip and fail-closed tamper matrix.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rowser_imprint::{
    CaptureInfo, IMPRINT_AEAD_TAG_BYTES, ImprintKeySource, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, MAX_IMPRINT_PLAINTEXT_BYTES,
    decrypt_imprint, decrypt_snapshot, encrypt_imprint, encrypt_imprint_with_capture, imprint_key, imprint_key_from_base64, imprint_key_source,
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

/// A1: the plaintext cap is the stored ciphertext cap minus the AEAD tag, so every plaintext
/// encryption accepts round-trips, and both caps are enforced fail-closed (no envelope is ever
/// emitted that its own `validate` would refuse).
#[test]
fn plaintext_and_ciphertext_caps_agree_at_the_boundary() {
    assert_eq!(MAX_IMPRINT_PLAINTEXT_BYTES, MAX_IMPRINT_BYTES - IMPRINT_AEAD_TAG_BYTES);
    assert_eq!(IMPRINT_AEAD_TAG_BYTES, 16);

    let at_cap = vec![0x5au8; MAX_IMPRINT_PLAINTEXT_BYTES];
    let envelope = encrypt_imprint(&at_cap, &key(7), "imp-cap-edge", "https://example.com", None, vec!["https://example.com".into()], 0)
        .expect("plaintext at the plaintext cap encrypts");
    assert_eq!(envelope.bytes, MAX_IMPRINT_BYTES, "tag reaches the stored ciphertext cap exactly");
    envelope.validate().expect("the envelope it produced validates");
    assert_eq!(decrypt_imprint(&envelope, &key(7)).expect("decrypts").len(), MAX_IMPRINT_PLAINTEXT_BYTES);
    assert_eq!(decrypt_imprint(&envelope, &key(7)).expect("decrypts"), at_cap);

    for oversize in [MAX_IMPRINT_PLAINTEXT_BYTES + 1, MAX_IMPRINT_BYTES - 15, MAX_IMPRINT_BYTES, MAX_IMPRINT_BYTES + 1] {
        let plaintext = vec![0u8; oversize];
        let error = encrypt_imprint(&plaintext, &key(7), "imp-cap-over", "https://example.com", None, vec![], 0).unwrap_err().to_string();
        assert!(error.starts_with("ResourceExhausted:"), "{oversize}: {error}");
        assert!(error.contains("MAX_IMPRINT_PLAINTEXT_BYTES"), "{oversize}: {error}");
        assert!(error.contains("MAX_IMPRINT_BYTES"), "{oversize}: {error}");
    }
}

/// B1: envelope metadata (`name`, `created_at`, `origins`, `entries`) is authenticated through
/// the AEAD AAD metadata digest; altering any field fails validate and decrypt.
#[test]
fn metadata_tamper_fails_closed() {
    let snap = snapshot();
    let plaintext = serde_json::to_vec(&snap).unwrap();
    let envelope =
        encrypt_imprint(&plaintext, &key(7), "imp-meta1", "https://example.com", Some("original".into()), snap.origins.clone(), snap.entries()).unwrap();
    assert!(envelope.metadata_sha256.as_deref().is_some_and(|digest| digest.len() == 64));

    let mut tampered_name = envelope.clone();
    tampered_name.name = Some("renamed".into());
    let mut tampered_created = envelope.clone();
    tampered_created.created_at = "1999-01-01T00:00:00Z".into();
    let mut tampered_origins = envelope.clone();
    tampered_origins.origins = vec!["https://evil.example".into()];
    let mut tampered_entries = envelope.clone();
    tampered_entries.entries += 1;
    let mut bad_digest = envelope.clone();
    bad_digest.metadata_sha256 = Some("00".repeat(32));
    let mut uppercase_digest = envelope.clone();
    uppercase_digest.metadata_sha256 = envelope.metadata_sha256.as_ref().map(|digest| digest.to_uppercase());
    let mut malformed_digest = envelope.clone();
    malformed_digest.metadata_sha256 = Some("zz".into());

    for (label, case) in [
        ("name", &tampered_name),
        ("created_at", &tampered_created),
        ("origins", &tampered_origins),
        ("entries", &tampered_entries),
        ("digest value", &bad_digest),
        ("uppercase digest", &uppercase_digest),
        ("malformed digest", &malformed_digest),
    ] {
        assert!(case.validate().is_err(), "{label} tamper must fail validate");
        assert!(decrypt_imprint(case, &key(7)).is_err(), "{label} tamper must fail decrypt_imprint");
        assert!(decrypt_snapshot(case, &key(7)).is_err(), "{label} tamper must fail decrypt_snapshot");
        let error = decrypt_snapshot(case, &key(7)).unwrap_err().to_string();
        assert!(!error.contains(CANARY), "{label} error leaked canary: {error}");
    }

    // Even with a digest consistent with the tampered metadata (copied from an envelope sealed
    // with that metadata), the AEAD refuses it: the ciphertext is bound to the original digest.
    let renamed =
        encrypt_imprint(&plaintext, &key(7), "imp-meta1", "https://example.com", Some("renamed".into()), snap.origins.clone(), snap.entries()).unwrap();
    let mut forged = envelope.clone();
    forged.name = Some("renamed".into());
    forged.created_at = renamed.created_at.clone();
    forged.metadata_sha256 = renamed.metadata_sha256.clone();
    assert_ne!(forged.metadata_sha256, envelope.metadata_sha256);
    forged.validate().expect("digest matches the tampered metadata");
    assert!(decrypt_imprint(&forged, &key(7)).is_err(), "metadata digest is bound to the ciphertext through the AEAD");
    assert!(decrypt_snapshot(&forged, &key(7)).is_err());

    // Dropping the digest (downgrade to legacy shape) also fails the AEAD for a new envelope.
    let mut downgraded = envelope.clone();
    downgraded.metadata_sha256 = None;
    downgraded.validate().expect("legacy shape still validates structurally");
    assert!(decrypt_imprint(&downgraded, &key(7)).is_err(), "stripping the digest must fail the AEAD");
}

/// B1 back-compat: an envelope written before the metadata digest existed (legacy AAD
/// `{id}|{origin}|1`, no `metadata_sha256`) still decrypts, and the decrypted snapshot's
/// `origins`/`entries` are compared against the envelope metadata so a relabeled legacy envelope
/// is refused.
#[test]
fn legacy_envelope_without_metadata_digest_decrypts_and_cross_checks_snapshot() {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

    let snap = snapshot();
    let plaintext = serde_json::to_vec(&snap).unwrap();
    let nonce = [3u8; 12];
    let aad = "imp-legacy1|https://example.com|1";
    let cipher = ChaCha20Poly1305::new(&Key::from(key(7)));
    let ciphertext = cipher.encrypt(&Nonce::from(nonce), Payload { msg: &plaintext, aad: aad.as_bytes() }).unwrap();
    let legacy = rowser_imprint::ImprintEnvelope {
        version: 1,
        imprint_id: "imp-legacy1".into(),
        name: Some("legacy".into()),
        created_at: "2026-01-01T00:00:00Z".into(),
        origins: snap.origins.clone(),
        entries: snap.entries(),
        bytes: ciphertext.len(),
        sha256: browse_core::sha256_hex(&ciphertext),
        aad: aad.into(),
        metadata_sha256: None,
        ciphertext: STANDARD.encode(&ciphertext),
        nonce: STANDARD.encode(nonce),
        capture: CaptureInfo::default(),
    };
    legacy.validate().unwrap();
    assert_eq!(decrypt_snapshot(&legacy, &key(7)).unwrap(), snap);

    let mut wrong_origins = legacy.clone();
    wrong_origins.origins = vec!["https://evil.example".into()];
    let error = decrypt_snapshot(&wrong_origins, &key(7)).unwrap_err().to_string();
    assert!(error.contains("origins diverge"), "{error}");

    let mut wrong_entries = legacy.clone();
    wrong_entries.entries += 1;
    let error = decrypt_snapshot(&wrong_entries, &key(7)).unwrap_err().to_string();
    assert!(error.contains("entries diverge"), "{error}");

    // A new envelope whose metadata claims origins different from the ciphertext snapshot is
    // refused by the snapshot cross-check too (the digest is self-consistent here).
    let mismatched =
        encrypt_imprint(&plaintext, &key(7), "imp-mismatch", "https://example.com", None, vec!["https://evil.example".into()], snap.entries()).unwrap();
    assert!(mismatched.validate().is_ok());
    let error = decrypt_snapshot(&mismatched, &key(7)).unwrap_err().to_string();
    assert!(error.contains("origins diverge"), "{error}");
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
