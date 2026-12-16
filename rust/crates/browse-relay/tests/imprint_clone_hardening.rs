//! Imprint relay hardening (no Chrome): CHIPS-aware capture/expiry, isolated-world realm, storage caps,
//! and the tool-level `ResourceExhausted` mapping for the imprint caps.
//!
//! Equivalent of the relay half of the roadmap's P2-02/P2-03/P2-08 in this crate:
//! `cargo test -p browse-relay --test imprint_clone_hardening --locked -- --test-threads=1`
//!
//! The last test re-runs itself in a child process with the imprint env key set (edition 2024 has no
//! safe `set_var`), so this file assumes one test thread like every other env-sensitive relay test.
//!
//! No canary value, cookie, or key here is a real secret; all constants are test-only.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::anyhow;
use async_trait::async_trait;
use browse_core::{
    Arg, BodyKind, Browser, CallOptions, CaptureDriver, ConsoleEvent, DocumentId, DragOutcome, DriverError, DriverResult, Eval, Evaluated, Frame, FrameId,
    HandoffResult, Image, KeyEvent, Modifiers, NavigationId, NetworkEvent, NetworkOptions, PageEvent, PointerEvent, PointerStep, Realm, Receiver, RemoteRef,
    Screenshot, Subscription, TabDriver, TabId, TabInfo, TabOptions, TabState, ToolContext, Viewport, World,
};
use browse_relay::rowse;
use serde_json::{Value, json};
use tokio::sync::broadcast;

// ---------------------------------------------------------------------------
// Minimal driver/browser doubles: only the imprint seams are real.

struct MiniCapture;

#[async_trait]
impl CaptureDriver for MiniCapture {
    async fn console(&self) -> DriverResult<Subscription<ConsoleEvent>> {
        Err(DriverError::Unsupported("console"))
    }
    async fn network(&self, _opts: NetworkOptions) -> DriverResult<Subscription<NetworkEvent>> {
        Err(DriverError::Unsupported("network"))
    }
    async fn body(&self, _request: &browse_core::RequestId, _kind: BodyKind) -> DriverResult<Option<Vec<u8>>> {
        Ok(None)
    }
}

#[derive(Default)]
struct MiniDriver {
    url: String,
    cookies: Vec<Value>,
    storage: Mutex<Value>,
    events: Option<broadcast::Sender<PageEvent>>,
    evaluations: Mutex<Vec<(Realm, String)>>,
    protocol_calls: Mutex<Vec<(String, Value)>>,
    set_cookies: Mutex<Vec<Value>>,
}

impl MiniDriver {
    fn new(url: &str) -> Arc<Self> {
        Arc::new(Self {
            url: url.into(),
            storage: Mutex::new(json!({ "local": [], "session": [] })),
            events: Some(broadcast::channel(8).0),
            ..Default::default()
        })
    }

    fn with_cookies(url: &str, cookies: Vec<Value>) -> Arc<Self> {
        Arc::new(Self {
            url: url.into(),
            cookies,
            storage: Mutex::new(json!({ "local": [], "session": [] })),
            events: Some(broadcast::channel(8).0),
            ..Default::default()
        })
    }

    fn set_storage(&self, storage: Value) {
        *self.storage.lock().unwrap() = storage;
    }

    fn evaluations(&self) -> Vec<(Realm, String)> {
        self.evaluations.lock().unwrap().clone()
    }

    fn set_cookies(&self) -> Vec<Value> {
        self.set_cookies.lock().unwrap().clone()
    }
}

#[async_trait]
impl TabDriver for MiniDriver {
    fn events(&self) -> broadcast::Receiver<PageEvent> {
        self.events.as_ref().expect("mini driver has an event channel").subscribe()
    }
    async fn frames(&self) -> DriverResult<Vec<Frame>> {
        Ok(vec![Frame { id: FrameId::from("main"), parent: None, url: self.url.clone(), name: String::new(), document: DocumentId(1) }])
    }
    async fn navigate(&self, _url: &str, _referrer: Option<&str>) -> DriverResult<Option<NavigationId>> {
        Ok(Some(NavigationId::from("nav")))
    }
    async fn reload(&self, _bypass_cache: bool) -> DriverResult<()> {
        Ok(())
    }
    async fn traverse_history(&self, _delta: i32) -> DriverResult<bool> {
        Ok(false)
    }
    async fn evaluate(&self, realm: &Realm, expression: &str, _opts: CallOptions) -> Eval {
        self.evaluations.lock().unwrap().push((realm.clone(), expression.to_string()));
        if expression.contains("Object.entries(localStorage)") {
            let storage = self.storage.lock().unwrap().clone();
            return Ok(Ok(Evaluated::Json(Value::String(serde_json::to_string(&storage).unwrap()))));
        }
        Ok(Ok(Evaluated::Json(Value::Null)))
    }
    async fn call(&self, _on: &Receiver, _function: &str, _args: &[Arg], _opts: CallOptions) -> Eval {
        Err(DriverError::Unsupported("call"))
    }
    async fn release(&self, _refs: Vec<RemoteRef>) {}
    async fn adopt(&self, _node: &RemoteRef, _world: World) -> DriverResult<RemoteRef> {
        Err(DriverError::Unsupported("adopt"))
    }
    async fn frame_element(&self, _frame: &FrameId) -> DriverResult<RemoteRef> {
        Err(DriverError::Unsupported("frame_element"))
    }
    async fn content_frame(&self, _node: &RemoteRef) -> DriverResult<Option<FrameId>> {
        Ok(None)
    }
    async fn set_files(&self, _input: &RemoteRef, _paths: &[PathBuf]) -> DriverResult<()> {
        Ok(())
    }
    async fn pointer(&self, _event: PointerEvent) -> DriverResult<()> {
        Ok(())
    }
    async fn key(&self, _event: KeyEvent) -> DriverResult<()> {
        Ok(())
    }
    async fn insert_text(&self, _text: &str) -> DriverResult<()> {
        Ok(())
    }
    async fn drag(&self, _from: (f64, f64), _to: (f64, f64), _steps: &[PointerStep], _modifiers: Modifiers) -> DriverResult<DragOutcome> {
        Ok(DragOutcome::Dropped)
    }
    async fn answer_dialog(&self, _accept: bool, _text: Option<&str>) -> DriverResult<()> {
        Ok(())
    }
    async fn viewport(&self) -> DriverResult<Viewport> {
        Err(DriverError::Unsupported("viewport"))
    }
    async fn screenshot(&self, _shot: Screenshot) -> DriverResult<Image> {
        Err(DriverError::Unsupported("screenshot"))
    }
    async fn protocol_send(&self, method: &str, params: Value) -> DriverResult<Value> {
        self.protocol_calls.lock().unwrap().push((method.to_string(), params.clone()));
        match method {
            "Storage.getCookies" | "Network.getAllCookies" => Ok(json!({ "cookies": self.cookies })),
            "Storage.setCookies" => {
                self.set_cookies.lock().unwrap().extend(params.get("cookies").and_then(Value::as_array).cloned().unwrap_or_default());
                Ok(json!({}))
            }
            "Runtime.evaluate" => Ok(json!({ "result": { "result": { "type": "string", "value": "complete" } } })),
            other => Err(DriverError::Protocol(format!("unexpected {other}"))),
        }
    }
    fn capture(&self) -> &dyn CaptureDriver {
        &MiniCapture
    }
}

/// A browser that must never be reached: the cap is refused while loading the envelope, before any tab.
struct NeverBrowser;

#[async_trait]
impl Browser for NeverBrowser {
    async fn open_tab(&self, _url: Option<&str>, _options: &TabOptions) -> anyhow::Result<TabInfo> {
        Err(anyhow!("NeverBrowser: no tab may be opened for a capped imprint"))
    }
    async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>> {
        Ok(Vec::new())
    }
    async fn close_tab(&self, _tab: TabId) -> anyhow::Result<()> {
        Ok(())
    }
    async fn tab_driver(&self, _tab: TabId) -> anyhow::Result<Arc<dyn TabDriver>> {
        Err(anyhow!("NeverBrowser: no driver may be reached for a capped imprint"))
    }
    async fn state(&self, _tab: TabId) -> anyhow::Result<Arc<TabState>> {
        Ok(Arc::default())
    }
    async fn handoff(&self, _tab: TabId, _message: &str) -> anyhow::Result<HandoffResult> {
        Err(anyhow!("NeverBrowser: no handoff may be requested for a capped imprint"))
    }
    async fn read_only(&self, _tab: TabId) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// P2-02/P2-03 at the relay seam

const CHIPS_ORIGIN: &str = "https://app.example.com";

fn now_unix() -> i64 {
    (browse_core::time::now_ms() / 1000) as i64
}

#[tokio::test]
async fn capture_preserves_chips_fields_and_drops_expired_cookies() {
    let now = now_unix();
    let chips = json!({
        "name": "sid", "value": "v-chips", "domain": "app.example.com", "path": "/",
        "httpOnly": true, "secure": true, "sameSite": "None", "expires": (now + 3600) as f64,
        "partitionKey": { "topLevelSite": CHIPS_ORIGIN, "hasCrossSiteAncestor": false },
        "sourceScheme": "Secure", "sourcePort": 443, "sameParty": true, "priority": "High",
    });
    let expired = json!({ "name": "old", "value": "x", "domain": "app.example.com", "path": "/", "expires": 1.0 });
    let session = json!({ "name": "sess", "value": "y", "domain": "app.example.com", "path": "/" });
    let driver = MiniDriver::with_cookies(&format!("{CHIPS_ORIGIN}/home"), vec![chips, expired, session]);

    let snapshot = rowse::capture_imprint(&*driver, &[]).await.unwrap();
    assert_eq!(snapshot.cookies.len(), 2, "the expired cookie is dropped, the session one stays: {:?}", snapshot.cookies);
    let captured = &snapshot.cookies[0];
    assert_eq!(captured["partitionKey"]["topLevelSite"], CHIPS_ORIGIN, "CHIPS topLevelSite preserved: {captured}");
    assert_eq!(captured["partitionKey"]["hasCrossSiteAncestor"], false, "{captured}");
    assert_eq!(captured["sourceScheme"], "Secure", "{captured}");
    assert_eq!(captured["sourcePort"], 443, "{captured}");
    assert_eq!(captured["sameParty"], true, "{captured}");
    assert_eq!(captured["priority"], "High", "{captured}");
    assert!(captured["expires"].as_f64().unwrap() > now as f64, "future expiry preserved: {captured}");
    assert_eq!(snapshot.origins, [CHIPS_ORIGIN.to_string()], "no filter -> the main frame origin");

    // Capture read storage in the isolated world (the realm is the whole point of P2-03).
    let evaluations = driver.evaluations();
    assert_eq!(evaluations.len(), 1);
    assert_eq!(evaluations[0].0, Realm { frame: FrameId::from("main"), world: World::Isolated });
}

#[tokio::test]
async fn capture_refuses_out_of_scope_origin_before_reading_storage() {
    let driver = MiniDriver::new(&format!("{CHIPS_ORIGIN}/"));
    let err = rowse::capture_imprint(&*driver, &["https://other.example".into()]).await.unwrap_err().to_string();
    assert!(err.contains("scope") && err.contains("outside"), "{err}");
    assert!(driver.evaluations().is_empty(), "storage must not be read when the origin is out of scope");
}

#[tokio::test]
async fn capture_refuses_oversize_storage_and_too_many_entries() {
    let driver = MiniDriver::new(&format!("{CHIPS_ORIGIN}/"));
    driver.set_storage(json!({ "local": [["big", "x".repeat(rowse::MAX_STORAGE_BYTES)]], "session": [] }));
    let err = rowse::capture_imprint(&*driver, &[]).await.unwrap_err().to_string();
    assert!(err.contains("ResourceExhausted") && err.contains("MAX_STORAGE_BYTES"), "{err}");

    let many: Vec<Value> = (0..=rowse::MAX_IMPRINT_ENTRIES).map(|index| json!([format!("k{index}"), "v"])).collect();
    let driver = MiniDriver::new(&format!("{CHIPS_ORIGIN}/"));
    driver.set_storage(json!({ "local": many, "session": [] }));
    let err = rowse::capture_imprint(&*driver, &[]).await.unwrap_err().to_string();
    assert!(err.contains("ResourceExhausted") && err.contains("MAX_IMPRINT_ENTRIES"), "{err}");
}

#[tokio::test]
async fn restore_uses_the_isolated_world_and_drops_expired_cookies() {
    let driver = MiniDriver::new(CHIPS_ORIGIN);
    let snapshot = rowse::ImprintSnapshot {
        version: 1,
        origins: vec![CHIPS_ORIGIN.into()],
        cookies: vec![
            json!({ "name": "live", "value": "v", "domain": "app.example.com", "expires": (now_unix() + 60) as f64 }),
            json!({ "name": "old", "value": "x", "domain": "app.example.com", "expires": 1.0 }),
        ],
        local_storage: vec![["k".into(), "v-local".into()]],
        session_storage: vec![["s".into(), "v-session".into()]],
        capture: rowse::CaptureInfo::default(),
    };
    rowse::set_imprint_cookies(&*driver, &snapshot.cookies).await.unwrap();
    let set = driver.set_cookies();
    assert_eq!(set.len(), 1, "an expired cookie is never set: {set:?}");
    assert_eq!(set[0]["name"], "live");

    rowse::restore_imprint_storage(&*driver, &snapshot).await.unwrap();
    let evaluations = driver.evaluations();
    assert_eq!(evaluations.len(), 1);
    assert_eq!(evaluations[0].0, Realm { frame: FrameId::from("main"), world: World::Isolated }, "restore runs isolated");
    assert!(evaluations[0].1.contains("localStorage.setItem") && evaluations[0].1.contains("sessionStorage.setItem"), "{}", evaluations[0].1);

    // Wrong origin: the storage half refuses before evaluating anything.
    let foreign = MiniDriver::new("https://evil.example/");
    let err = rowse::restore_imprint_storage(&*foreign, &snapshot).await.unwrap_err().to_string();
    assert!(err.contains("scope"), "{err}");
    assert!(foreign.evaluations().is_empty(), "no storage written on a foreign origin");
}

// ---------------------------------------------------------------------------
// P2-08 cap mapping at the tool layer (child process carries the env key)

const PROBE_ENV: &str = "P2_IMPRINT_CLONE_CAP_PROBE";
const TEST_KEY_B64: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

fn scratch(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let path = std::env::temp_dir().join(format!("browse-imprint-hardening-{}-{name}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&path).expect("scratch dir");
    path
}

/// Re-runs this test in a child process with the given environment (edition 2024 has no safe `set_var`).
fn run_self(test: &str, env: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().expect("the test binary path");
    let mut command = std::process::Command::new(exe);
    command.arg("--exact").arg(test).arg("--nocapture").arg("--test-threads=1").env(PROBE_ENV, "1");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the clone-cap probe failed:\n{combined}");
    combined
}

#[test]
fn clone_maps_store_caps_to_resource_exhausted() {
    if std::env::var(PROBE_ENV).is_ok() {
        // Child: an env-dependent process with the imprint key + store dir set. A crafted on-disk envelope
        // over MAX_IMPRINT_ENTRIES must be refused with the stable prefix, before any Raptor is considered.
        let dir = std::env::var("OPENCODE_BROWSER_IMPRINT_DIR").expect("the parent passes the store dir");
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let envelope = json!({
            "version": 1,
            "imprint_id": "imp-capped",
            "created_at": browse_core::time::now_iso(),
            "origins": [CHIPS_ORIGIN],
            "entries": rowse::MAX_IMPRINT_ENTRIES + 1,
            "bytes": 1,
            "sha256": "00".repeat(32),
            "aad": format!("imp-capped|{CHIPS_ORIGIN}|1"),
            "ciphertext": "AA==",
            "nonce": "AAAAAAAAAAAAAAAA",
            "capture": rowse::CaptureInfo::default(),
        });
        std::fs::write(dir.join("imp-capped.json"), serde_json::to_vec(&envelope).unwrap()).unwrap();

        let tool = browse_relay::rowse_tools().into_iter().find(|tool| tool.spec().name == "imprint_clone").expect("imprint_clone registered");
        let ctx = ToolContext { browser: Arc::new(NeverBrowser), file_roots: Vec::new() };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let err = runtime.block_on(tool.call(ctx, json!({ "imprint_id": "imp-capped" }))).unwrap_err().to_string();
        assert!(err.contains("ResourceExhausted") && err.contains("MAX_IMPRINT_ENTRIES"), "{err}");
        return;
    }

    // Parent: no imprint env in this process; the child gets a test-only key and a scratch store dir.
    assert!(std::env::var("OPENCODE_BROWSER_IMPRINT_KEY").is_err(), "the test env must not carry an imprint key");
    let dir = scratch("clone-cap");
    let _scratch = Scratch(dir.clone());
    run_self(
        "clone_maps_store_caps_to_resource_exhausted",
        &[("OPENCODE_BROWSER_IMPRINT_KEY", TEST_KEY_B64), ("OPENCODE_BROWSER_IMPRINT_DIR", dir.to_str().unwrap())],
    );
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
