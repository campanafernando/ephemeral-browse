//! Fase 7 (`p7-engine-stress`): imprint crypto/store stress, perf, tamper matrix and web-storage
//! escaping. Canaries are fake test strings; no real cookie/session value is used.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use rowser_imprint::{
    ImprintFileStore, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_PLAINTEXT_BYTES, MAX_STORAGE_BYTES, decrypt_imprint, decrypt_snapshot, encrypt_imprint,
    imprint_key_from_base64, storage_restore_expression, validate_storage_caps, validate_storage_scope,
};
use serde_json::json;

const CANARY: &str = "CANARY-P7-IMPRINT-PLAINTEXT-4e19";
const KEY: [u8; 32] = [11u8; 32];
static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn key() -> [u8; 32] {
    KEY
}

fn snapshot(entries: usize) -> ImprintSnapshot {
    let mut local = vec![["k".to_string(), CANARY.to_string()]];
    for index in 1..entries {
        local.push([format!("k{index}"), format!("v{index}")]);
    }
    ImprintSnapshot {
        origins: vec!["https://example.com".into()],
        cookies: vec![json!({"name": "sid", "value": CANARY, "domain": "example.com"})],
        local_storage: local,
        ..ImprintSnapshot::default()
    }
}

fn envelope_for(id: &str) -> rowser_imprint::ImprintEnvelope {
    let snap = snapshot(2);
    let plaintext = serde_json::to_vec(&snap).expect("snapshot serializes");
    encrypt_imprint(&plaintext, &key(), id, "https://example.com", None, snap.origins.clone(), snap.entries()).expect("encrypt")
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("p7-imprint-{}-{name}-{unique}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn p95(values: &[Duration]) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    sorted[((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1).min(sorted.len() - 1)]
}

/// 64 encryptions of the same plaintext yield 64 distinct random nonces and ciphertexts; no
/// envelope serialization carries the canary; key-parse errors never echo the input value;
/// concurrent encryption across 16 threads preserves uniqueness and correct decrypt.
#[test]
fn p7_imprint_crypto_stress_unique_nonces_canary_and_key_errors() {
    let plaintext = serde_json::to_vec(&snapshot(4)).expect("snapshot serializes");
    let mut nonces = std::collections::HashSet::new();
    let mut ciphertexts = std::collections::HashSet::new();
    for index in 0..64 {
        let envelope = encrypt_imprint(&plaintext, &key(), &format!("imp-n{index:02}"), "https://example.com", None, vec!["https://example.com".into()], 5)
            .expect("encrypt");
        assert!(nonces.insert(envelope.nonce.clone()), "nonce reused at {index}");
        assert!(ciphertexts.insert(envelope.ciphertext.clone()), "ciphertext reused at {index}");
        let serialized = serde_json::to_string(&envelope).expect("serialize");
        assert!(!serialized.contains(CANARY), "plaintext canary leaked into envelope");
        assert!(!serialized.contains("\"sid\""), "cookie name leaked into envelope");
        assert_eq!(decrypt_imprint(&envelope, &key()).expect("decrypt"), plaintext);
    }
    assert_eq!(nonces.len(), 64);

    // Key parsing: wrong sizes and garbage are refused without echoing the value.
    for bad in ["CANARY-not-base64-key-value", "AAAA", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"] {
        let error = imprint_key_from_base64(bad).expect_err("bad key must fail").to_string();
        assert!(!error.contains("CANARY"), "key input echoed: {error}");
        assert!(!error.contains(bad), "key input echoed: {error}");
        assert!(!error.contains("AAAAAAAA"), "key input echoed: {error}");
    }
    let valid = base64_key(&[5u8; 32]);
    assert_eq!(imprint_key_from_base64(&valid).expect("valid key"), [5u8; 32]);
    let debug = format!("{:?}", rowser_imprint::ImprintKeySource::Env);
    assert!(debug.contains("Env"), "{debug}");

    // 16 threads × 8 encryptions: every id unique, every nonce unique, every envelope decrypts.
    let barrier = Arc::new(Barrier::new(16));
    let mut handles = Vec::new();
    for thread_index in 0..16 {
        let barrier = Arc::clone(&barrier);
        let plaintext = plaintext.clone();
        handles.push(thread::spawn(move || {
            barrier.wait();
            let mut nonces = Vec::new();
            for round in 0..8 {
                let id = format!("imp-t{thread_index:02}-{round}");
                let envelope =
                    encrypt_imprint(&plaintext, &key(), &id, "https://example.com", None, vec!["https://example.com".into()], 5).expect("encrypt concurrent");
                nonces.push(envelope.nonce.clone());
                assert_eq!(decrypt_imprint(&envelope, &key()).expect("decrypt concurrent"), plaintext);
                assert!(!serde_json::to_string(&envelope).expect("serialize").contains(CANARY));
            }
            nonces
        }));
    }
    let mut all_nonces = std::collections::HashSet::new();
    for handle in handles {
        for nonce in handle.join().expect("thread joins") {
            assert!(all_nonces.insert(nonce), "nonce collision across threads");
        }
    }
    assert_eq!(all_nonces.len(), 16 * 8);
}

fn base64_key(bytes: &[u8]) -> String {
    // Minimal base64 encoder for a 32-byte key without importing another crate API in tests.
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { ALPHABET[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Perf + concurrent store: encrypt/decrypt 1 MiB and 8 MiB (max cap) timings; 4 threads save and
/// reload distinct imprints concurrently; every file stays `0600` and no canary byte reaches disk.
#[test]
fn p7_imprint_perf_and_concurrent_store() {
    // 1 MiB payload: 20 samples; 8 MiB cap: 5 samples (kept short for CI).
    let mut encrypt_1m = Vec::new();
    let mut decrypt_1m = Vec::new();
    let one_mib = vec![b'a'; 1024 * 1024];
    for index in 0..20 {
        let started = Instant::now();
        let envelope = encrypt_imprint(&one_mib, &key(), &format!("imp-p1-{index}"), "https://example.com", None, vec![], 0).expect("encrypt 1 MiB");
        encrypt_1m.push(started.elapsed());
        let started = Instant::now();
        let plaintext = decrypt_imprint(&envelope, &key()).expect("decrypt 1 MiB");
        decrypt_1m.push(started.elapsed());
        assert_eq!(plaintext.len(), one_mib.len());
    }
    let mut encrypt_8m = Vec::new();
    // A1 fix: plaintext cap = ciphertext cap - 16-byte AEAD tag, so MAX-16 plaintext seals to
    // exactly MAX_IMPRINT_BYTES of ciphertext and the envelope validates/decrypts again.
    let eight_mib = vec![b'b'; MAX_IMPRINT_PLAINTEXT_BYTES];
    for index in 0..5 {
        let started = Instant::now();
        let envelope = encrypt_imprint(&eight_mib, &key(), &format!("imp-p8-{index}"), "https://example.com", None, vec![], 0).expect("encrypt 8 MiB");
        encrypt_8m.push(started.elapsed());
        assert_eq!(envelope.bytes, MAX_IMPRINT_BYTES);
        let plaintext = decrypt_imprint(&envelope, &key()).expect("decrypt 8 MiB");
        assert_eq!(plaintext.len(), eight_mib.len());
    }
    // MAX-16, MAX-15, MAX and MAX+1 plaintexts: MAX-16 ok, everything above refused fail-closed
    // with the ResourceExhausted prefix so no unusable envelope can ever be produced.
    assert!(
        encrypt_imprint(&vec![b'c'; MAX_IMPRINT_BYTES - 16], &key(), "imp-boundary-ok", "https://example.com", None, vec![], 0)
            .expect("encrypt accepts plaintext at MAX-16")
            .validate()
            .is_ok()
    );
    for (label, size) in [("MAX-15", MAX_IMPRINT_BYTES - 15), ("MAX", MAX_IMPRINT_BYTES), ("MAX+1", MAX_IMPRINT_BYTES + 1)] {
        let plaintext = vec![0u8; size];
        let error = encrypt_imprint(&plaintext, &key(), "imp-over", "https://example.com", None, vec![], 0)
            .expect_err("plaintext above the plaintext cap must be refused")
            .to_string();
        assert!(error.starts_with("ResourceExhausted:"), "{label}: {error}");
        assert!(error.contains("MAX_IMPRINT_PLAINTEXT_BYTES"), "{label}: {error}");
        assert!(error.contains("MAX_IMPRINT_BYTES"), "{label}: {error}");
    }
    eprintln!(
        "P7_IMPRINT_PERF encrypt_1m_p50={:?} p95={:?} decrypt_1m_p50={:?} p95={:?} encrypt_8m_p50={:?} p95={:?}",
        {
            let mut s = encrypt_1m.clone();
            s.sort();
            s[s.len() / 2]
        },
        p95(&encrypt_1m),
        {
            let mut s = decrypt_1m.clone();
            s.sort();
            s[s.len() / 2]
        },
        p95(&decrypt_1m),
        {
            let mut s = encrypt_8m.clone();
            s.sort();
            s[s.len() / 2]
        },
        p95(&encrypt_8m)
    );

    // Concurrent store save/load of distinct ids; perms and canary scan from all files.
    let root = temp_dir("concurrent");
    let dir = root.join("imprints");
    let store = Arc::new(ImprintFileStore::new(&dir));
    let barrier = Arc::new(Barrier::new(4));
    let mut handles = Vec::new();
    for thread_index in 0..4 {
        let store = Arc::clone(&store);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            for round in 0..8 {
                let id = format!("imp-c{thread_index}-{round}");
                let envelope = envelope_for(&id);
                store.save(&envelope).expect("concurrent save");
                let loaded = store.load(&id).expect("load").expect("present");
                assert_eq!(loaded, envelope);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("store thread joins");
    }
    let mut files = 0usize;
    for entry in std::fs::read_dir(&dir).expect("store dir").flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            assert!(!path.to_string_lossy().contains(".partial"), "leftover partial file {}", path.display());
            continue;
        }
        files += 1;
        let bytes = std::fs::read(&path).expect("read stored envelope");
        assert!(!bytes.windows(CANARY.len()).any(|window| window == CANARY.as_bytes()), "plaintext canary found in {}", path.display());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777, 0o600);
        }
    }
    assert_eq!(files, 32);
    let _ = std::fs::remove_dir_all(root);
}

/// Extended tamper/injection matrix: envelope metadata/b64/nonce mutations fail closed, a
/// ciphertext from another imprint/origin cannot be transplanted, and the web-storage restore
/// expression escapes `</script>` / caps oversize storage / refuses foreign origins.
#[test]
fn p7_imprint_tamper_and_web_storage_injection_matrix() {
    let envelope = envelope_for("imp-tamper1");
    let other = envelope_for("imp-tamper2");
    let mut cases = Vec::new();
    let mut swapped = envelope.clone();
    swapped.ciphertext = other.ciphertext.clone();
    swapped.sha256 = other.sha256.clone();
    swapped.bytes = other.bytes;
    cases.push(("ciphertext transplanted from another imprint", swapped));
    let mut bad_b64 = envelope.clone();
    bad_b64.ciphertext = "!!!not-base64!!!".into();
    cases.push(("invalid base64 ciphertext", bad_b64));
    let mut short_nonce = envelope.clone();
    short_nonce.nonce = "AAAA".into();
    cases.push(("short nonce", short_nonce));
    let mut bytes_mismatch = envelope.clone();
    bytes_mismatch.bytes += 1;
    cases.push(("bytes mismatch", bytes_mismatch));
    let mut bad_id = envelope.clone();
    bad_id.imprint_id = "../escape".into();
    cases.push(("path-like imprint id", bad_id));
    // B1: envelope metadata is authenticated by the AAD metadata digest; tampering or stripping
    // the digest fails closed at decrypt.
    let mut tampered_name = envelope.clone();
    tampered_name.name = Some("tampered-label".into());
    cases.push(("metadata name tampered", tampered_name));
    let mut tampered_created = envelope.clone();
    tampered_created.created_at = "1999-01-01T00:00:00Z".into();
    cases.push(("metadata created_at tampered", tampered_created));
    let mut tampered_origins = envelope.clone();
    tampered_origins.origins = vec!["https://evil.example".into()];
    cases.push(("metadata origins tampered", tampered_origins));
    let mut tampered_entries = envelope.clone();
    tampered_entries.entries += 1;
    cases.push(("metadata entries tampered", tampered_entries));
    let mut stripped_digest = envelope.clone();
    stripped_digest.metadata_sha256 = None;
    cases.push(("metadata digest stripped", stripped_digest));
    for (label, tampered) in &cases {
        assert!(decrypt_imprint(tampered, &key()).is_err(), "{label} must fail decrypt_imprint");
        assert!(decrypt_snapshot(tampered, &key()).is_err(), "{label} must fail decrypt_snapshot");
        let error = decrypt_imprint(tampered, &key()).expect_err("must fail").to_string();
        assert!(!error.contains(CANARY), "{label} error leaked canary: {error}");
    }
    // The store refuses the tampered envelope on save and load.
    let root = temp_dir("tamper");
    let store = ImprintFileStore::new(root.join("imprints"));
    assert!(store.save(&cases[1].1).is_err(), "invalid envelope refused on save");
    let _ = std::fs::remove_dir_all(root);

    // Web storage restore expression escapes script-closing sequences and cannot be injected.
    const INJECTION: &str = "</script><script>window.pwned=1</script>";
    let snap = ImprintSnapshot {
        origins: vec!["https://example.com".into()],
        cookies: vec![json!({"name": "sid", "value": "x"})],
        local_storage: vec![["k".into(), INJECTION.into()]],
        ..ImprintSnapshot::default()
    };
    let expression = storage_restore_expression(&snap).expect("restore expression");
    assert!(!expression.contains("</script>"), "raw </script> reached the expression: {expression}");
    assert!(!expression.contains("<script>"), "raw <script> reached the expression: {expression}");
    assert!(expression.contains("pwned"), "the payload value is preserved as data: {expression}");
    assert!(validate_storage_scope(&snap, "https://example.com/page").is_ok());
    assert!(validate_storage_scope(&snap, "https://evil.example/page").is_err());
    assert!(validate_storage_scope(&snap, "http://example.com").is_err(), "scheme is part of the origin");

    // Oversize web storage is refused (no truncation), with the ResourceExhausted prefix.
    let big = "x".repeat(MAX_STORAGE_BYTES);
    let bloated = ImprintSnapshot { origins: vec!["https://example.com".into()], local_storage: vec![["k".into(), big]], ..ImprintSnapshot::default() };
    let error = validate_storage_caps(&bloated).expect_err("oversize storage").to_string();
    assert!(error.starts_with("ResourceExhausted:"), "{error}");
    assert!(error.contains("MAX_STORAGE_BYTES"), "{error}");
    assert!(storage_restore_expression(&bloated).is_err());
}
