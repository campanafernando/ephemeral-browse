//! P2-06: private file store — perms, canary scan, reload, tamper, caps, traversal, atomic
//! failure, concurrency, persistence decision/dir resolution.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rowser_imprint::{
    ImprintEnvelope, ImprintFileStore, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, default_imprint_dir, encrypt_imprint,
    persistent_store_decision, resolve_imprint_dir, validate_imprint_id,
};
use serde_json::json;

const CANARY: &str = "CANARY-STORE-PLAINTEXT-98765";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("rowser-imprint-store-{}-{name}-{unique}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key() -> [u8; 32] {
    [9u8; 32]
}

fn envelope(id: &str) -> ImprintEnvelope {
    let snapshot = ImprintSnapshot {
        origins: vec!["https://example.com".into()],
        cookies: vec![json!({ "name": "sid", "value": CANARY, "domain": "example.com" })],
        local_storage: vec![["k".into(), CANARY.into()]],
        ..ImprintSnapshot::default()
    };
    let plaintext = serde_json::to_vec(&snapshot).unwrap();
    encrypt_imprint(&plaintext, &key(), id, "https://example.com", None, snapshot.origins.clone(), snapshot.entries()).unwrap()
}

fn dir_entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|entries| entries.flatten().map(|entry| entry.path()).collect()).unwrap_or_default()
}

#[test]
fn save_load_roundtrip_and_missing() {
    let root = temp_dir("roundtrip");
    let dir = root.join("imprints");
    let store = ImprintFileStore::new(&dir);
    assert_eq!(store.load("imp-a1").unwrap(), None);
    assert!(!store.exists("imp-a1").unwrap());

    let envelope = envelope("imp-a1");
    store.save(&envelope).unwrap();
    assert!(store.exists("imp-a1").unwrap());
    assert_eq!(store.load("imp-a1").unwrap(), Some(envelope.clone()));

    // Reload through a fresh store over the same dir.
    let reopened = ImprintFileStore::new(&dir);
    assert_eq!(reopened.load("imp-a1").unwrap(), Some(envelope));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn canary_never_touches_disk() {
    let root = temp_dir("canary");
    let store = ImprintFileStore::new(root.join("imprints"));
    store.save(&envelope("imp-canary1")).unwrap();
    let mut hits = 0usize;
    for path in dir_entries(&root.join("imprints")) {
        let bytes = std::fs::read(&path).unwrap();
        hits += bytes.windows(CANARY.len()).filter(|window| *window == CANARY.as_bytes()).count();
        assert!(!path.to_string_lossy().contains(".partial"), "leftover partial file: {}", path.display());
    }
    assert_eq!(hits, 0, "plaintext canary found on disk");
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn dir_is_0700_and_file_is_0600() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_dir("perms");
    let dir = root.join("imprints");
    let store = ImprintFileStore::new(&dir);
    store.save(&envelope("imp-perm1")).unwrap();
    assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    let file = store.path_for("imp-perm1").unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn tamper_corruption_and_id_swap_fail_closed() {
    let root = temp_dir("tamper");
    let dir = root.join("imprints");
    let store = ImprintFileStore::new(&dir);
    let envelope = envelope("imp-a1");
    store.save(&envelope).unwrap();
    let path = store.path_for("imp-a1").unwrap();
    let good_text = std::fs::read_to_string(&path).unwrap();

    // Corrupted JSON.
    std::fs::write(&path, b"{not json").unwrap();
    assert!(store.load("imp-a1").is_err());

    // Tampered sha256.
    let mut value: serde_json::Value = serde_json::from_str(&good_text).unwrap();
    value["sha256"] = json!("00".repeat(32));
    std::fs::write(&path, serde_json::to_string(&value).unwrap()).unwrap();
    assert!(store.load("imp-a1").is_err());

    // Oversize claim inside an otherwise small file.
    let mut value: serde_json::Value = serde_json::from_str(&good_text).unwrap();
    value["bytes"] = json!(MAX_IMPRINT_BYTES + 1);
    std::fs::write(&path, serde_json::to_string(&value).unwrap()).unwrap();
    let error = store.load("imp-a1").unwrap_err().to_string();
    assert!(error.contains("MAX_IMPRINT_BYTES"), "{error}");

    // Swapped envelope: imp-a1's file copied under imp-b2's name must be refused.
    std::fs::write(&path, &good_text).unwrap();
    let other = store.path_for("imp-b2").unwrap();
    std::fs::write(&other, &good_text).unwrap();
    assert!(store.load("imp-b2").is_err());
    assert_eq!(store.load("imp-a1").unwrap(), Some(envelope));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn caps_refuse_before_writing() {
    let root = temp_dir("caps");
    let dir = root.join("imprints");
    let store = ImprintFileStore::new(&dir);

    let mut oversize = envelope("imp-big1");
    oversize.bytes = MAX_IMPRINT_BYTES + 1;
    let error = store.save(&oversize).unwrap_err().to_string();
    assert!(error.contains("MAX_IMPRINT_BYTES"), "{error}");
    assert!(!store.path_for("imp-big1").unwrap().exists());

    let mut many = envelope("imp-many1");
    many.entries = MAX_IMPRINT_ENTRIES + 1;
    let error = store.save(&many).unwrap_err().to_string();
    assert!(error.contains("MAX_IMPRINT_ENTRIES"), "{error}");
    assert!(!store.path_for("imp-many1").unwrap().exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn id_whitelist_refuses_traversal() {
    for bad in ["", "../escape", "a/b", "..", ".hidden", "-lead", "_lead", "a.b", "a b", &"x".repeat(65)] {
        assert!(validate_imprint_id(bad).is_err(), "{bad:?} must be refused");
    }
    for good in ["a", "imp-a1", "A-9_z"] {
        assert_eq!(validate_imprint_id(good).unwrap(), good);
    }
    let store = ImprintFileStore::new(temp_dir("traversal"));
    assert!(store.path_for("../escape").is_err());
    assert!(store.load("../../etc/passwd").is_err());
    std::fs::remove_dir_all(store.dir()).unwrap();
}

#[test]
fn failed_save_is_atomic_and_leaves_no_partial() {
    let root = temp_dir("atomic");
    let dir = root.join("imprints");
    let store = ImprintFileStore::new(&dir);

    let mut bad = envelope("imp-atomic1");
    bad.version = 2;
    assert!(store.save(&bad).is_err());
    assert!(dir_entries(&dir).is_empty(), "failed save must leave nothing behind");

    let good = envelope("imp-atomic1");
    store.save(&good).unwrap();

    // A failing overwrite keeps the previously stored envelope intact.
    let mut oversize = envelope("imp-atomic1");
    oversize.bytes = MAX_IMPRINT_BYTES + 1;
    assert!(store.save(&oversize).is_err());
    assert_eq!(store.load("imp-atomic1").unwrap(), Some(good));
    for path in dir_entries(&dir) {
        assert!(!path.to_string_lossy().contains(".partial"), "leftover partial file: {}", path.display());
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn concurrent_saves_all_load() {
    let root = temp_dir("concurrent");
    let store = Arc::new(ImprintFileStore::new(root.join("imprints")));
    std::thread::scope(|scope| {
        for thread in 0..8 {
            let store = Arc::clone(&store);
            scope.spawn(move || {
                for index in 0..10 {
                    let id = format!("imp-t{thread}-{index}");
                    store.save(&envelope(&id)).unwrap();
                }
            });
        }
    });
    for thread in 0..8 {
        for index in 0..10 {
            let id = format!("imp-t{thread}-{index}");
            assert_eq!(store.load(&id).unwrap().map(|loaded| loaded.imprint_id), Some(id));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn persistence_decision_and_dir_resolution() {
    // No env key => memory only, and a bad relative dir is not even consulted.
    assert!(persistent_store_decision(false, None).unwrap().is_none());
    assert!(persistent_store_decision(false, Some("relative/dir")).unwrap().is_none());

    let root = temp_dir("decision");
    let abs = root.join("custom");
    let store = persistent_store_decision(true, Some(abs.to_str().unwrap())).unwrap().unwrap();
    assert_eq!(store.dir(), abs.as_path());
    assert!(persistent_store_decision(true, Some("relative/dir")).is_err());

    assert_eq!(resolve_imprint_dir(Some("/tmp/rowser-imprint-abs")).unwrap(), PathBuf::from("/tmp/rowser-imprint-abs"));
    assert!(resolve_imprint_dir(Some("relative")).is_err());
    assert!(resolve_imprint_dir(Some("   ")).unwrap().ends_with("imprints"));
    assert!(resolve_imprint_dir(None).unwrap().ends_with("imprints"));
    assert!(!rowser_imprint::imprint_persistence_enabled(false));
    assert!(rowser_imprint::imprint_persistence_enabled(true));
    std::fs::remove_dir_all(root).unwrap();
}

/// Edition 2024 makes env mutation unsafe; this single test owns these vars and the crate gate
// runs `--test-threads=1`, so no concurrent reader races the writes.
fn set_env(var: &str, value: Option<&str>) {
    unsafe {
        match value {
            Some(value) => std::env::set_var(var, value),
            None => std::env::remove_var(var),
        }
    }
}

#[test]
fn default_dir_mirrors_paths_from_env_without_relay_dependency() {
    let saved_home = std::env::var_os("OPENCODE_BROWSER_HOME");
    let saved_xdg = std::env::var_os("XDG_STATE_HOME");
    let saved_dir = std::env::var_os("OPENCODE_BROWSER_IMPRINT_DIR");
    let saved_home_dir = std::env::var_os("HOME");

    let root = temp_dir("defaultdir");
    // Isolated relay root: OPENCODE_BROWSER_HOME wins outright.
    set_env("OPENCODE_BROWSER_HOME", Some(root.to_str().unwrap()));
    assert_eq!(default_imprint_dir(), root.join("imprints"));
    // XDG state: <xdg>/browse/imprints.
    set_env("OPENCODE_BROWSER_HOME", None);
    let xdg = root.join("xdgstate");
    set_env("XDG_STATE_HOME", Some(xdg.to_str().unwrap()));
    assert_eq!(default_imprint_dir(), xdg.join("browse").join("imprints"));
    // HOME fallback: ~/.local/state/browse/imprints.
    set_env("XDG_STATE_HOME", None);
    let home = root.join("home");
    set_env("HOME", Some(home.to_str().unwrap()));
    assert_eq!(default_imprint_dir(), home.join(".local").join("state").join("browse").join("imprints"));

    // Restore exactly (None removes).
    match &saved_xdg {
        Some(value) => set_env("XDG_STATE_HOME", Some(value.to_str().unwrap_or_default())),
        None => set_env("XDG_STATE_HOME", None),
    }
    match &saved_dir {
        Some(value) => set_env("OPENCODE_BROWSER_IMPRINT_DIR", Some(value.to_str().unwrap_or_default())),
        None => set_env("OPENCODE_BROWSER_IMPRINT_DIR", None),
    }
    match &saved_home_dir {
        Some(value) => set_env("HOME", Some(value.to_str().unwrap_or_default())),
        None => set_env("HOME", None),
    }
    match &saved_home {
        Some(value) => set_env("OPENCODE_BROWSER_HOME", Some(value.to_str().unwrap_or_default())),
        None => set_env("OPENCODE_BROWSER_HOME", None),
    }
    std::fs::remove_dir_all(root).unwrap();
}
