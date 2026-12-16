//! P2-01: envelope/snapshot schema, fail-closed parsing, deterministic mutation loop.

use rowser_imprint::{
    CaptureInfo, ImprintEnvelope, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, decrypt_imprint, decrypt_snapshot, encrypt_imprint,
};
use serde_json::{Value, json};

fn key() -> [u8; 32] {
    [7u8; 32]
}

fn sample_snapshot() -> ImprintSnapshot {
    ImprintSnapshot {
        version: 1,
        origins: vec!["https://example.com".into()],
        cookies: vec![json!({ "name": "sid", "value": "abc", "domain": "example.com" })],
        local_storage: vec![["k".into(), "v".into()]],
        session_storage: Vec::new(),
        capture: CaptureInfo::default(),
    }
}

fn sample_envelope() -> ImprintEnvelope {
    let snapshot = sample_snapshot();
    let plaintext = serde_json::to_vec(&snapshot).unwrap();
    encrypt_imprint(&plaintext, &key(), "imp-test1", "https://example.com", Some("n".into()), snapshot.origins.clone(), snapshot.entries()).unwrap()
}

#[test]
fn roundtrip_envelope_and_snapshot() {
    let envelope = sample_envelope();
    envelope.validate().unwrap();
    let restored = serde_json::from_str::<ImprintEnvelope>(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert_eq!(restored, envelope);
    assert_eq!(decrypt_snapshot(&envelope, &key()).unwrap(), sample_snapshot());
}

#[test]
fn invalid_version_is_refused() {
    for version in [0u32, 2, 999] {
        let mut envelope = sample_envelope();
        envelope.version = version;
        let error = envelope.validate().unwrap_err().to_string();
        assert!(error.contains("unsupported version"), "{version}: {error}");
    }
    let mut snapshot = sample_snapshot();
    snapshot.version = 2;
    assert!(snapshot.validate().is_err());
}

#[test]
fn missing_required_fields_fail_closed() {
    let value = serde_json::to_value(sample_envelope()).unwrap();
    for field in ["version", "imprint_id", "created_at", "origins", "entries", "bytes", "sha256", "aad", "ciphertext", "nonce"] {
        let mut mutated = value.clone();
        mutated.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ImprintEnvelope>(mutated).is_err(), "missing {field} must fail");
    }
    // `name`, `capture` and `metadata_sha256` are the only optional/defaulted fields.
    for field in ["name", "capture", "metadata_sha256"] {
        let mut mutated = value.clone();
        mutated.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ImprintEnvelope>(mutated).is_ok(), "missing {field} must default");
    }
    // A new envelope without its metadata digest still parses (legacy shape) but fails the AEAD
    // at decrypt; see tests/crypto.rs.
}

#[test]
fn legacy_json_without_capture_defaults_to_partial() {
    let mut envelope_value = serde_json::to_value(sample_envelope()).unwrap();
    envelope_value.as_object_mut().unwrap().remove("capture");
    let envelope: ImprintEnvelope = serde_json::from_value(envelope_value).unwrap();
    assert_eq!(envelope.capture, CaptureInfo::partial_without_indexed_db());
    envelope.validate().unwrap();

    let mut snapshot_value = serde_json::to_value(sample_snapshot()).unwrap();
    snapshot_value.as_object_mut().unwrap().remove("capture");
    let snapshot: ImprintSnapshot = serde_json::from_value(snapshot_value).unwrap();
    assert_eq!(snapshot.capture, CaptureInfo::partial_without_indexed_db());
    snapshot.validate().unwrap();
}

#[test]
fn caps_are_refused_with_resource_exhausted_prefix() {
    let mut envelope = sample_envelope();
    envelope.bytes = MAX_IMPRINT_BYTES + 1;
    let error = envelope.validate().unwrap_err().to_string();
    assert!(error.starts_with("ResourceExhausted:"), "{error}");
    assert!(error.contains("MAX_IMPRINT_BYTES"), "{error}");

    let mut envelope = sample_envelope();
    envelope.entries = MAX_IMPRINT_ENTRIES + 1;
    let error = envelope.validate().unwrap_err().to_string();
    assert!(error.starts_with("ResourceExhausted:"), "{error}");
    assert!(error.contains("MAX_IMPRINT_ENTRIES"), "{error}");
}

/// Tiny deterministic PRNG (LCG) — no new dev-dependency.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 11
    }
}

#[test]
fn mutated_json_never_panics_and_fails_closed() {
    let base = serde_json::to_value(sample_envelope()).unwrap();
    let base_text = serde_json::to_string(&base).unwrap();
    let mut rng = Lcg(0x5eed_2026_1215);
    let mut accepted = 0usize;
    for _ in 0..400 {
        match rng.next() % 5 {
            0 => {
                // Field-level mutation on the JSON value.
                let mut mutated: Value = base.clone();
                let keys: Vec<String> = mutated.as_object().unwrap().keys().cloned().collect();
                let field = &keys[(rng.next() as usize) % keys.len()];
                match rng.next() % 4 {
                    0 => {
                        mutated.as_object_mut().unwrap().remove(field);
                    }
                    1 => {
                        mutated[field] = json!(rng.next() % 1000);
                    }
                    2 => {
                        if let Some(text) = mutated[field].as_str() {
                            let mut chars: Vec<char> = text.chars().collect();
                            if !chars.is_empty() {
                                let idx = (rng.next() as usize) % chars.len();
                                chars[idx] = if chars[idx] == 'A' { 'B' } else { 'A' };
                                mutated[field] = json!(chars.into_iter().collect::<String>());
                            }
                        }
                    }
                    _ => {
                        mutated[field] = Value::Null;
                    }
                }
                if let Ok(envelope) = serde_json::from_value::<ImprintEnvelope>(mutated) {
                    accepted += 1;
                    // Anything that still parses must still validate or be a known no-op
                    // mutation (e.g. flipping `name`); validate must never panic.
                    let _ = envelope.validate();
                }
            }
            1 => {
                // Byte-level mutation of the serialized form.
                let mut bytes = base_text.clone().into_bytes();
                let idx = (rng.next() as usize) % bytes.len();
                bytes[idx] ^= 0xFF;
                if let Ok(envelope) = serde_json::from_slice::<ImprintEnvelope>(&bytes) {
                    let _ = envelope.validate();
                }
            }
            2 => {
                // Truncated serialized form.
                let cut = (rng.next() as usize) % base_text.len();
                let _ = serde_json::from_str::<ImprintEnvelope>(&base_text[..cut]);
            }
            _ => {
                // Targeted ciphertext-bound tampering must be refused. A swapped nonce of the
                // right length is structurally valid, so it is caught by the AEAD at decrypt
                // time instead of by validate(); the rest fail validate() itself.
                let mut mutated: Value = base.clone();
                let kind = rng.next() % 4;
                match kind {
                    0 => mutated["sha256"] = json!("00".repeat(32)),
                    1 => mutated["nonce"] = json!("AAAAAAAAAAAAAAAA"),
                    2 => mutated["aad"] = json!("imp-test1|https://evil.example|1"),
                    _ => mutated["bytes"] = json!(1),
                }
                let envelope: ImprintEnvelope = serde_json::from_value(mutated).unwrap();
                if kind == 1 || kind == 2 {
                    envelope.validate().unwrap();
                    assert!(decrypt_imprint(&envelope, &key()).is_err(), "swapped nonce/AAD must fail decrypt");
                } else {
                    assert!(envelope.validate().is_err(), "tampered envelope must fail validation");
                }
            }
        }
    }
    let _ = accepted;
}
