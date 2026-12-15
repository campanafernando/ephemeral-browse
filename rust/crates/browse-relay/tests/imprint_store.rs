//! P2-06 (atomic 0600 encrypted store) + P2-04 (IndexedDB explicit PartialCapture) tests.
//!
//! Covers: temp+rename persistence of ciphertext-only envelopes (0600 file / 0700 dir), plaintext canary
//! scan over the whole store directory = 0 hits, reload through a brand-new store instance under the same
//! (test/env-equivalent) key, wrong-key/AAD/sha256/tamper/corruption fail-closed, caps
//! (`MAX_IMPRINT_BYTES`/`MAX_IMPRINT_ENTRIES`/stored count) enforced before writing, path-traversal ids
//! refused, atomic-write failure leaving no partial file, concurrent saves, the persistence decision
//! (disk only with a stable env key), and the never-silent PartialCapture marker — including one real
//! headless-Chrome probe (CDP + JS IndexedDB) justifying the exclusion instead of a full dump.
//!
//! Equivalent of the roadmap's `T1 rowser-imprint store` / `T1 rowser-imprint idb` in this crate:
//! `cargo test -p browse-relay --test imprint_store --locked -- --test-threads=1`
//! No canary value, cookie, or key here is a real secret; all constants are test-only.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use browse_relay::rowse::{
    CaptureInfo, ImprintEnvelope, ImprintFileStore, ImprintSnapshot, IndexedDbCapture,
    MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, MAX_STORED_IMPRINTS, decrypt_snapshot, encrypt_imprint,
    encrypt_imprint_with_capture, imprint_key_from_base64, imprint_persistence_enabled,
    max_imprint_file_bytes, persistent_store_decision, resolve_imprint_dir, validate_imprint_id,
};
use serde_json::{Value, json};

const TEST_KEY: [u8; 32] = [7u8; 32];
const TEST_KEY_B64: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";
const WRONG_KEY: [u8; 32] = [9u8; 32];
const ORIGIN: &str = "https://example.com";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|e| e.as_nanos())
        .unwrap_or_default();
    let root = std::env::temp_dir().join(format!(
        "browse-imprint-store-{}-{name}-{}-{nanos}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&root).expect("scratch root");
    Scratch(root)
}

fn snapshot_with(marker: &str) -> ImprintSnapshot {
    ImprintSnapshot {
        version: 1,
        origins: vec![ORIGIN.into()],
        cookies: vec![
            json!({"name": "sid", "value": format!("CANARY-COOKIE-{marker}"), "domain": "example.com", "path": "/"}),
        ],
        local_storage: vec![["ls-key".into(), format!("CANARY-LS-{marker}")]],
        session_storage: vec![["ss-key".into(), format!("CANARY-SS-{marker}")]],
        capture: CaptureInfo::default(),
    }
}

fn envelope_for(id: &str, marker: &str, key: &[u8; 32]) -> (ImprintEnvelope, ImprintSnapshot) {
    let snapshot = snapshot_with(marker);
    let plaintext = serde_json::to_vec(&snapshot).unwrap();
    let envelope = encrypt_imprint_with_capture(
        &plaintext,
        key,
        id,
        ORIGIN,
        Some(format!("label-{marker}")),
        snapshot.origins.clone(),
        3,
        snapshot.capture.clone(),
    )
    .unwrap();
    (envelope, snapshot)
}

/// A fresh store dir with one saved envelope; returns the scratch guard plus store/envelope.
fn saved_store(
    id: &str,
    marker: &str,
) -> (Scratch, ImprintFileStore, ImprintEnvelope, ImprintSnapshot) {
    let scratch = scratch("saved");
    let store = ImprintFileStore::new(scratch.0.join("store"));
    let (envelope, snapshot) = envelope_for(id, marker, &TEST_KEY);
    store.save(&envelope).unwrap();
    (scratch, store, envelope, snapshot)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn all_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

/// Byte-scan every file under `dir` for each needle; returns total hits.
fn scan_hits(dir: &Path, needles: &[&str]) -> usize {
    let mut hits = 0;
    for file in all_files(dir) {
        let bytes = std::fs::read(&file).unwrap_or_default();
        for needle in needles {
            let needle = needle.as_bytes();
            if needle.is_empty() || bytes.len() < needle.len() {
                continue;
            }
            hits += bytes
                .windows(needle.len())
                .filter(|window| *window == needle)
                .count();
        }
    }
    hits
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn store_save_load_roundtrip_reload_new_instance_and_decrypt() {
    let (_scratch, store, envelope, snapshot) = saved_store("imp-reload-1", "reload");
    assert!(store.exists("imp-reload-1").unwrap());
    assert!(!store.exists("imp-absent-1").unwrap());
    assert!(
        store.load("imp-absent-1").unwrap().is_none(),
        "missing id loads as None, not an error"
    );

    // A brand-new store instance over the same directory (the restart/reload path) reads it back.
    let reloaded_store = ImprintFileStore::new(store.dir().to_path_buf());
    let loaded = reloaded_store
        .load("imp-reload-1")
        .unwrap()
        .expect("envelope on disk");
    assert_eq!(loaded.sha256, envelope.sha256);
    assert_eq!(loaded.aad, envelope.aad);
    let back = decrypt_snapshot(&loaded, &TEST_KEY).unwrap();
    assert_eq!(back.cookies, snapshot.cookies);
    assert_eq!(back.local_storage, snapshot.local_storage);
    assert_eq!(back.session_storage, snapshot.session_storage);
    assert_eq!(back.capture, snapshot.capture);
    assert!(
        back.capture.is_partial(),
        "round-tripped capture stays an explicit partial"
    );

    // The env-key equivalent: base64 of the test key decodes to exactly the key used above.
    assert_eq!(imprint_key_from_base64(TEST_KEY_B64).unwrap(), TEST_KEY);
}

#[test]
fn store_is_atomic_0600_ciphertext_only_and_canary_scan_is_zero() {
    let (_scratch, store, envelope, _snapshot) = saved_store("imp-scan-1", "scan");
    let path = store.path_for("imp-scan-1").unwrap();
    assert!(path.is_file());
    assert_eq!(path.file_name().unwrap(), "imp-scan-1.json");

    #[cfg(unix)]
    {
        assert_eq!(mode_of(store.dir()), 0o700, "store directory must be 0700");
        assert_eq!(mode_of(&path), 0o600, "envelope file must be 0600");
    }

    // Exactly one file in the store: the envelope. No temp/partial leftovers after a successful save.
    let files = all_files(store.dir());
    assert_eq!(files, vec![path.clone()]);

    // Plaintext scan: cookie value, storage values, keys, and the key itself never appear on disk.
    let hits = scan_hits(
        store.dir(),
        &[
            "CANARY-COOKIE-scan",
            "CANARY-LS-scan",
            "CANARY-SS-scan",
            "ls-key",
            "ss-key",
            "CANARY",
            TEST_KEY_B64,
        ],
    );
    assert_eq!(
        hits, 0,
        "plaintext/key canary leaked into the store directory"
    );

    // What IS on disk: ciphertext + sha256 + metadata only.
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();
    for field in [
        "version",
        "imprint_id",
        "created_at",
        "origins",
        "entries",
        "bytes",
        "sha256",
        "aad",
        "ciphertext",
        "nonce",
        "capture",
    ] {
        assert!(
            parsed.get(field).is_some(),
            "stored envelope missing {field}: {text}"
        );
    }
    assert_eq!(parsed["imprint_id"], "imp-scan-1");
    assert_eq!(parsed["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(parsed["ciphertext"].as_str().unwrap(), envelope.ciphertext);
}

#[test]
fn store_wrong_key_and_every_tamper_fails_closed() {
    // Wrong key: structural load is fine, decryption refuses.
    let (_s, store, envelope, _snap) = saved_store("imp-tamper-key", "wk");
    let loaded = store.load("imp-tamper-key").unwrap().unwrap();
    assert!(
        decrypt_snapshot(&loaded, &WRONG_KEY).is_err(),
        "wrong key must fail to decrypt"
    );
    assert_eq!(
        decrypt_snapshot(&loaded, &TEST_KEY).unwrap().cookies.len(),
        1
    );
    assert_eq!(loaded.sha256, envelope.sha256);

    // Tamper helper: rewrite the stored file with a mutated envelope, then reload.
    fn tampered_load(
        mutate: impl Fn(&mut ImprintEnvelope),
    ) -> anyhow::Result<Option<ImprintEnvelope>> {
        let (_scratch, store, mut envelope, _snap) = saved_store("imp-tamper-1", "tm");
        mutate(&mut envelope);
        let path = store.path_for("imp-tamper-1").unwrap();
        std::fs::write(&path, serde_json::to_string(&envelope).unwrap()).unwrap();
        store.load("imp-tamper-1")
    }

    // Ciphertext flip -> sha256 mismatch at load.
    let err = tampered_load(|env| {
        let first = env.ciphertext.chars().next().unwrap();
        let flipped = if first == 'A' { 'B' } else { 'A' };
        env.ciphertext = format!("{flipped}{}", &env.ciphertext[1..]);
    })
    .unwrap_err()
    .to_string();
    assert!(err.contains("sha256"), "{err}");

    // sha256 field tamper -> load refuses.
    let err = tampered_load(|env| env.sha256 = "00".repeat(32))
        .unwrap_err()
        .to_string();
    assert!(err.contains("sha256"), "{err}");

    // imprint_id swap -> load refuses (filename/id mismatch).
    let err = tampered_load(|env| env.imprint_id = "imp-other-9".into())
        .unwrap_err()
        .to_string();
    assert!(err.contains("different imprint_id"), "{err}");

    // Capture tamper on the envelope alone (claims IndexedDB included) -> load refuses inconsistent metadata.
    let err = tampered_load(|env| env.capture.indexed_db.included = true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("capture"), "{err}");

    // AAD tamper: structural load passes (sha still matches the ciphertext), AEAD decryption refuses.
    let (_s, store, mut envelope, _snap) = saved_store("imp-tamper-aad", "aad");
    envelope.aad = "imp-tamper-aad|https://evil.example|1".into();
    std::fs::write(
        store.path_for("imp-tamper-aad").unwrap(),
        serde_json::to_string(&envelope).unwrap(),
    )
    .unwrap();
    let loaded = store
        .load("imp-tamper-aad")
        .unwrap()
        .expect("sha-valid envelope loads structurally");
    assert!(
        decrypt_snapshot(&loaded, &TEST_KEY).is_err(),
        "tampered AAD must fail the AEAD"
    );

    // Truncated/corrupt JSON and an oversized file -> load refuses.
    let (_s, store, _env, _snap) = saved_store("imp-corrupt-1", "bad");
    std::fs::write(
        store.path_for("imp-corrupt-1").unwrap(),
        b"{\"imprint_id\":",
    )
    .unwrap();
    assert!(
        store.load("imp-corrupt-1").is_err(),
        "corrupt JSON must fail closed"
    );
    std::fs::write(
        store.path_for("imp-corrupt-1").unwrap(),
        vec![b'x'; max_imprint_file_bytes() + 1],
    )
    .unwrap();
    let err = store.load("imp-corrupt-1").unwrap_err().to_string();
    assert!(err.contains("maximum"), "{err}");
}

#[test]
fn store_caps_are_enforced_before_writing() {
    let (_scratch, store, envelope, _snap) = saved_store("imp-cap-base", "cap");

    // Plaintext over MAX_IMPRINT_BYTES refused at encryption time (before any ciphertext exists).
    let oversized = vec![0u8; MAX_IMPRINT_BYTES + 1];
    let err = encrypt_imprint(
        &oversized,
        &TEST_KEY,
        "imp-cap-big",
        ORIGIN,
        None,
        vec![ORIGIN.into()],
        1,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("MAX_IMPRINT_BYTES"), "{err}");

    // Entries over MAX_IMPRINT_ENTRIES refused at encryption time.
    let err = encrypt_imprint(
        b"{}",
        &TEST_KEY,
        "imp-cap-many",
        ORIGIN,
        None,
        vec![ORIGIN.into()],
        MAX_IMPRINT_ENTRIES + 1,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("MAX_IMPRINT_ENTRIES"), "{err}");

    // Store-level: an envelope claiming oversize bytes/entries is refused and leaves no file behind.
    let mut big = envelope.clone();
    big.imprint_id = "imp-cap-big".into();
    big.bytes = MAX_IMPRINT_BYTES + 1;
    let err = store.save(&big).unwrap_err().to_string();
    assert!(err.contains("MAX_IMPRINT_BYTES"), "{err}");
    assert!(
        !store.path_for("imp-cap-big").unwrap().exists(),
        "oversized save must not create a file"
    );

    let mut many = envelope.clone();
    many.imprint_id = "imp-cap-many".into();
    many.entries = MAX_IMPRINT_ENTRIES + 1;
    assert!(store.save(&many).is_err());
    assert!(!store.path_for("imp-cap-many").unwrap().exists());

    // Stored-count cap: a full store refuses another envelope and writes nothing.
    let full_scratch = scratch("full");
    let full = ImprintFileStore::new(full_scratch.0.join("store"));
    std::fs::create_dir_all(full.dir()).unwrap();
    for i in 0..MAX_STORED_IMPRINTS {
        std::fs::write(full.dir().join(format!("filler-{i}.json")), b"{}").unwrap();
    }
    let (extra, _snap) = envelope_for("imp-cap-extra", "extra", &TEST_KEY);
    let err = full.save(&extra).unwrap_err().to_string();
    assert!(err.contains("already holds"), "{err}");
    assert!(!full.path_for("imp-cap-extra").unwrap().exists());
}

#[test]
fn store_refuses_path_traversal_ids() {
    for good in ["imp-abc123", "a", "imp_test-1", "imp-0123456789abcdef"] {
        assert_eq!(validate_imprint_id(good).unwrap(), good);
    }
    for bad in [
        "",
        ".",
        "..",
        "../evil",
        "a/b",
        "a\\b",
        ".hidden",
        "-lead",
        "_lead",
        "has space",
        "imp..x",
        "imp/x.json",
        "imp?.json",
    ] {
        assert!(validate_imprint_id(bad).is_err(), "{bad:?} must be refused");
    }
    let too_long = "a".repeat(65);
    assert!(
        validate_imprint_id(&too_long).is_err(),
        "65-char id must be refused"
    );

    let scratch = scratch("traversal");
    let store = ImprintFileStore::new(scratch.0.join("store"));
    for bad in ["../evil", "..", "a/b", ".hidden"] {
        assert!(store.path_for(bad).is_err(), "{bad:?} path_for must fail");
        assert!(store.load(bad).is_err(), "{bad:?} load must fail");
    }
    // Saving an envelope carrying a traversal id writes nothing anywhere (in particular not outside).
    let (mut envelope, _snap) = envelope_for("imp-evil-base", "evil", &TEST_KEY);
    envelope.imprint_id = "../evil".into();
    assert!(store.save(&envelope).is_err());
    assert!(
        !scratch.0.join("evil.json").exists(),
        "traversal save escaped the store dir"
    );
    assert!(
        all_files(&scratch.0).is_empty(),
        "traversal attempts left files behind: {:?}",
        all_files(&scratch.0)
    );
}

#[test]
fn store_atomic_failure_leaves_no_partial_file() {
    let scratch = scratch("atomic-fail");
    let store = ImprintFileStore::new(scratch.0.join("store"));
    std::fs::create_dir_all(store.dir()).unwrap();
    // Failure injection: the target path is an existing directory, so the rename must fail.
    let target = store.path_for("imp-fail-1").unwrap();
    std::fs::create_dir(&target).unwrap();

    let (envelope, _snap) = envelope_for("imp-fail-1", "atomic", &TEST_KEY);
    assert!(
        store.save(&envelope).is_err(),
        "rename over a directory must fail"
    );

    // No partial/temp file anywhere; the blocking directory is untouched and still empty.
    let mut entries: Vec<String> = std::fs::read_dir(store.dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        vec!["imp-fail-1.json".to_string()],
        "only the blocking dir may remain, no .partial-* temp"
    );
    assert!(
        std::fs::read_dir(&target).unwrap().next().is_none(),
        "blocking dir must stay empty"
    );

    // Once the blocker is gone the same save succeeds cleanly.
    std::fs::remove_dir(&target).unwrap();
    store.save(&envelope).unwrap();
    let loaded = store.load("imp-fail-1").unwrap().unwrap();
    assert_eq!(
        decrypt_snapshot(&loaded, &TEST_KEY).unwrap().local_storage[0][1],
        "CANARY-LS-atomic"
    );
}

#[test]
fn store_concurrent_saves_never_corrupt() {
    let scratch = scratch("concurrent");
    let store = Arc::new(ImprintFileStore::new(scratch.0.join("store")));

    // Distinct ids in parallel: every envelope lands whole and decrypts to its own marker.
    let mut handles = Vec::new();
    for i in 0..4 {
        let store = Arc::clone(&store);
        handles.push(std::thread::spawn(move || {
            let id = format!("imp-conc-{i}");
            let (envelope, _snap) = envelope_for(&id, &format!("conc{i}"), &TEST_KEY);
            store.save(&envelope).unwrap();
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    for i in 0..4 {
        let loaded = store
            .load(&format!("imp-conc-{i}"))
            .unwrap()
            .expect("concurrent envelope");
        let back = decrypt_snapshot(&loaded, &TEST_KEY).unwrap();
        assert_eq!(back.local_storage[0][1], format!("CANARY-LS-conc{i}"));
    }
    assert_eq!(
        scan_hits(store.dir(), &["CANARY"]),
        0,
        "concurrent saves leaked plaintext"
    );
    assert_eq!(
        all_files(store.dir()).len(),
        4,
        "no temp files after concurrent saves"
    );

    // Same id racing: the surviving file is one whole envelope (atomic rename), never interleaved bytes.
    let mut handles = Vec::new();
    for marker in ["raceA", "raceB"] {
        let store = Arc::clone(&store);
        handles.push(std::thread::spawn(move || {
            let (envelope, _snap) = envelope_for("imp-conc-race", marker, &TEST_KEY);
            store.save(&envelope).unwrap();
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    let loaded = store
        .load("imp-conc-race")
        .unwrap()
        .expect("race winner must load");
    let back = decrypt_snapshot(&loaded, &TEST_KEY).unwrap();
    assert!(
        ["CANARY-LS-raceA", "CANARY-LS-raceB"].contains(&back.local_storage[0][1].as_str()),
        "same-id race left a torn envelope: {:?}",
        back.local_storage
    );
    assert_eq!(all_files(store.dir()).len(), 5);
}

#[test]
fn persistence_decision_and_dir_resolution_are_explicit() {
    assert!(
        !imprint_persistence_enabled(false),
        "no env key -> memory-only, never unreadable-on-disk"
    );
    assert!(imprint_persistence_enabled(true));

    let scratch = scratch("decision");
    let explicit = scratch.0.join("custom-store");
    let explicit_str = explicit.to_string_lossy().to_string();

    // Without an env key there is no store, even with an explicit dir (persisted:false by design).
    assert!(
        persistent_store_decision(false, Some(&explicit_str))
            .unwrap()
            .is_none()
    );
    // With an env key the explicit absolute dir is used as-is.
    let store = persistent_store_decision(true, Some(&explicit_str))
        .unwrap()
        .expect("env key enables the store");
    assert_eq!(store.dir(), explicit.as_path());
    // A relative override is refused, not silently anchored.
    let err = persistent_store_decision(true, Some("relative/imprints"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("absolute"), "{err}");
    assert!(resolve_imprint_dir(Some("relative/imprints")).is_err());
    assert_eq!(resolve_imprint_dir(Some(&explicit_str)).unwrap(), explicit);
    // No override -> the state default (`.../imprints`), never the repo or a shared temp dir.
    let default_dir = persistent_store_decision(true, None)
        .unwrap()
        .expect("default store");
    assert_eq!(default_dir.dir().file_name().unwrap(), "imprints");
    assert_eq!(
        resolve_imprint_dir(None).unwrap().file_name().unwrap(),
        "imprints"
    );
    assert_eq!(
        resolve_imprint_dir(Some("")).unwrap().file_name().unwrap(),
        "imprints"
    );
}

#[test]
fn partial_capture_marker_is_explicit_and_never_silent() {
    let capture = CaptureInfo::default();
    assert!(capture.is_partial());
    assert!(capture.cookies && capture.local_storage && capture.session_storage);
    assert!(
        !capture.indexed_db.included,
        "IndexedDB must declare itself excluded"
    );
    assert_eq!(
        capture.indexed_db.reason.as_deref(),
        Some("not_implemented")
    );
    assert!(
        capture.indexed_db.explicit_partial,
        "IndexedDB exclusion must be flagged explicit_partial"
    );

    // Wire shape (tool output + envelope JSON): JS-style key names.
    let wire = serde_json::to_value(&capture).unwrap();
    assert_eq!(wire["cookies"], true);
    assert_eq!(wire["localStorage"], true);
    assert_eq!(wire["sessionStorage"], true);
    assert_eq!(wire["indexedDB"]["included"], false);
    assert_eq!(wire["indexedDB"]["reason"], "not_implemented");
    assert_eq!(wire["indexedDB"]["explicit_partial"], true);
    assert!(
        wire.get("indexed_db").is_none(),
        "wire name is indexedDB, not indexed_db"
    );

    // Inconsistent coverage claims are refused (included+partial, or excluded without the flag).
    let both = CaptureInfo {
        indexed_db: IndexedDbCapture {
            included: true,
            reason: None,
            explicit_partial: true,
        },
        ..capture.clone()
    };
    assert!(
        both.validate().is_err(),
        "included && explicit_partial is a lie and must fail"
    );
    let neither = CaptureInfo {
        indexed_db: IndexedDbCapture {
            included: false,
            reason: Some("not_implemented".into()),
            explicit_partial: false,
        },
        ..capture.clone()
    };
    assert!(
        neither.validate().is_err(),
        "excluded without explicit_partial is a silent partial and must fail"
    );

    // Envelope metadata diverging from the ciphertext-bound coverage fails closed at decrypt time.
    let snapshot = snapshot_with("diverge");
    let plaintext = serde_json::to_vec(&snapshot).unwrap();
    let lying = CaptureInfo {
        indexed_db: IndexedDbCapture {
            included: true,
            reason: None,
            explicit_partial: false,
        },
        ..CaptureInfo::default()
    };
    let env = encrypt_imprint_with_capture(
        &plaintext,
        &TEST_KEY,
        "imp-diverge-1",
        ORIGIN,
        None,
        snapshot.origins.clone(),
        3,
        lying,
    )
    .unwrap();
    let err = decrypt_snapshot(&env, &TEST_KEY).unwrap_err().to_string();
    assert!(err.contains("capture"), "{err}");

    // Back-compat: pre-capture snapshot/envelope JSON (no `capture` field) reads as the explicit exclusion.
    let mut snap_wire = serde_json::to_value(snapshot_with("old")).unwrap();
    snap_wire.as_object_mut().unwrap().remove("capture");
    let old_snapshot: ImprintSnapshot = serde_json::from_str(&snap_wire.to_string()).unwrap();
    assert_eq!(old_snapshot.capture, CaptureInfo::default());

    let (envelope, _snap) = envelope_for("imp-old-env", "old", &TEST_KEY);
    let mut env_wire = serde_json::to_value(&envelope).unwrap();
    env_wire.as_object_mut().unwrap().remove("capture");
    let old_envelope: ImprintEnvelope = serde_json::from_str(&env_wire.to_string()).unwrap();
    assert_eq!(old_envelope.capture, CaptureInfo::default());
    assert!(old_envelope.capture.is_partial());
}

// ---------------------------------------------------------------------------
// Real-Chrome spike (P2-04 evidence, compact): CDP IndexedDB metadata works, but
// `requestData` refused every shape tried during the lane spike and a naive JS
// JSON dump silently empties Blob/ArrayBuffer values — hence PartialCapture above
// instead of a lossy "full" dump. Skips only when no Chrome is available anywhere.

fn spike_chrome() -> Option<PathBuf> {
    for var in ["OPENCODE_BROWSER_CHROME", "BROWSE_TEST_CHROME"] {
        if let Some(path) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(path));
        }
    }
    let container = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    if container.is_file() {
        return Some(container);
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        for name in ["google-chrome", "chromium", "chromium-browser", "chrome"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn idb_spike_real_chrome_metadata_works_but_dump_is_lossy() {
    use browse_cdp::browser::{FlankConfig, launch_raptor};
    use browse_core::{CallOptions, Evaluated, FrameId, Realm, TabOptions, World};

    let Some(exe) = spike_chrome() else {
        eprintln!("skipping IDB spike: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };

    // Loopback fixture origin (ephemeral port), same shape as the other real-Chrome tests.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("fixture binds");
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{origin}/");
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = "<!doctype html><html><body><p>idb-spike</p></body></html>";
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    let driver = launch_raptor(FlankConfig {
        executable: Some(exe),
        ..Default::default()
    })
    .await
    .expect("a Raptor launches");
    let target = driver
        .open(Some(&url), &TabOptions::default())
        .await
        .expect("opening a tab");
    let tab = driver.attach(&target).await.expect("attaching");
    let frame: FrameId = {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            if let Ok(frames) = tab.frames().await
                && let Some(main) = frames.first()
            {
                let realm = Realm {
                    frame: main.id.clone(),
                    world: World::Main,
                };
                // `readyState == complete` alone also matches the initial about:blank; require the fixture URL.
                let ready = matches!(
                    tab.evaluate(&realm, "document.readyState", CallOptions::default()).await,
                    Ok(Ok(Evaluated::Json(ref value))) if value.as_str() == Some("complete")
                );
                let at_fixture = matches!(
                    tab.evaluate(&realm, "location.href", CallOptions::default()).await,
                    Ok(Ok(Evaluated::Json(ref value))) if value.as_str() == Some(url.as_str())
                );
                if ready && at_fixture {
                    break main.id.clone();
                }
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "fixture page never finished loading"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let _ = frame; // frames/evaluate only warmed the load poll; CDP below drives the probe.

    let cdp_eval = |expression: &'static str| {
        let tab = tab.clone();
        async move {
            tab.protocol_send(
                "Runtime.evaluate",
                json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
            )
            .await
        }
    };

    // Write a database holding structured values a naive dump cannot represent.
    let written = cdp_eval(
        r#"new Promise((resolve, reject) => {
          const req = indexedDB.open('probe-db', 1);
          req.onupgradeneeded = () => { req.result.createObjectStore('kv', {keyPath: 'id'}); };
          req.onsuccess = () => {
            const tx = req.result.transaction('kv', 'readwrite');
            tx.objectStore('kv').put({id:'k1', text:'hello', buf:new Uint8Array([1,2,255]).buffer, blob:new Blob(['blobbytes'], {type:'text/plain'}), when:new Date('2020-01-02T03:04:05Z')});
            tx.oncomplete = () => resolve('written');
            tx.onerror = () => reject(String(tx.error));
          };
          req.onerror = () => reject(String(req.error));
        })"#,
    )
    .await
    .expect("writing the probe database");
    assert_eq!(
        written.pointer("/result/value").and_then(Value::as_str),
        Some("written"),
        "{written}"
    );

    // JS enumeration works: indexedDB.databases() lists the database.
    let databases = cdp_eval("indexedDB.databases()")
        .await
        .expect("indexedDB.databases()");
    let names: Vec<String> = databases
        .pointer("/result/value")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(names, vec!["probe-db".to_string()], "{databases}");

    // CDP metadata path works (enable + names + schema) on the pinned Chrome.
    tab.protocol_send("IndexedDB.enable", json!({}))
        .await
        .expect("IndexedDB.enable");
    let cdp_names = tab
        .protocol_send(
            "IndexedDB.requestDatabaseNames",
            json!({ "securityOrigin": origin.clone() }),
        )
        .await
        .expect("IndexedDB.requestDatabaseNames");
    assert_eq!(
        cdp_names["databaseNames"],
        json!(["probe-db"]),
        "{cdp_names}"
    );
    let schema = tab
        .protocol_send(
            "IndexedDB.requestDatabase",
            json!({ "securityOrigin": origin.clone(), "databaseName": "probe-db" }),
        )
        .await
        .expect("IndexedDB.requestDatabase");
    let stores: Vec<String> = schema
        .pointer("/databaseWithObjectStores/objectStores")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(stores, vec!["kv".to_string()], "{schema}");

    // ...but the naive JSON dump is lossy: Blob/ArrayBuffer serialize to {} and Date to a string.
    // (During the lane spike, CDP IndexedDB.requestData also refused every parameter shape tried
    // with `Invalid parameters`; a faithful dump would need a custom typed serializer + index/
    // version reconstruction — a separate large lane (P2-10 profile copy is the fallback).)
    let naive = cdp_eval(
        r#"(async () => {
          const db = await new Promise((res, rej) => { const r = indexedDB.open('probe-db', 1); r.onsuccess = () => res(r.result); r.onerror = () => rej(String(r.error)); });
          return JSON.stringify(await new Promise((res, rej) => { const q = db.transaction('kv').objectStore('kv').getAll(); q.onsuccess = () => res(q.result); q.onerror = () => rej(String(q.error)); }));
        })()"#,
    )
    .await
    .expect("naive getAll dump");
    let naive_text = naive
        .pointer("/result/value")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        naive_text.contains("\"blob\":{}"),
        "naive JSON must lose the Blob (proves the lossy path): {naive_text}"
    );
    assert!(
        naive_text.contains("\"buf\":{}"),
        "naive JSON must lose the ArrayBuffer: {naive_text}"
    );
    assert!(
        naive_text.contains("\"text\":\"hello\""),
        "plain fields survive the naive dump: {naive_text}"
    );

    driver.shutdown().await;
}
