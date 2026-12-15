//! Rowser tools behind the flag, against fake `Browser`/`TabDriver` doubles: no Chrome, no relay process.
//! Real headless Raptor launching lives in `spawn_raptor.rs` and `rowse_e2e.rs`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use browse_core::{
    Arg, BodyKind, Browser, CallOptions, CaptureDriver, ConsoleEvent, DocumentId, DragOutcome, DriverError, DriverResult, Eval, Evaluated,
    Frame, FrameId, HandoffResult, Image, KeyEvent, Modifiers, NavigationId, NetworkEvent, NetworkOptions, PageEvent, PointerEvent,
    PointerStep, Realm, Receiver, RemoteRef, Screenshot, Subscription, TabDriver, TabId, TabInfo, TabOptions, TabState, Tool,
    ToolContext, ToolOutput, ToolSpec, Viewport, World,
};
use browse_relay::rowse;
use serde_json::{Value, json};
use tokio::sync::broadcast;

fn text_of(output: &ToolOutput) -> String {
    match output.content.first() {
        Some(browse_core::Content::Text { text }) => text.clone(),
        other => panic!("expected text output, got {other:?}"),
    }
}

fn tool_named<'a>(tools: &'a [Arc<dyn Tool>], name: &str) -> &'a Arc<dyn Tool> {
    tools.iter().find(|tool| tool.spec().name == name).unwrap_or_else(|| panic!("tool {name} missing"))
}

// ---------------------------------------------------------------------------
// Fakes

struct FakeCapture;

#[async_trait]
impl CaptureDriver for FakeCapture {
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

struct FakeDriver {
    ax_nodes: Value,
    boxes: HashMap<i64, Vec<f64>>,
    cookies: Vec<Value>,
    storage: Value,
    main_url: String,
    events: broadcast::Sender<PageEvent>,
    capture: FakeCapture,
    protocol_calls: Mutex<Vec<(String, Value)>>,
    set_cookies: Mutex<Vec<Value>>,
    navigated: Mutex<Vec<String>>,
}

impl FakeDriver {
    fn new(ax_nodes: Value, boxes: HashMap<i64, Vec<f64>>) -> Arc<Self> {
        Arc::new(Self {
            ax_nodes,
            boxes,
            cookies: vec![
                json!({ "name": "sid", "value": "CANARY_COOKIE", "domain": "example.com", "path": "/", "httpOnly": true, "secure": true, "expires": 999.0 }),
                json!({ "name": "other", "value": "x", "domain": "other.com", "path": "/", "httpOnly": false, "secure": false }),
                json!({ "name": "sub", "value": "y", "domain": ".example.com", "path": "/", "httpOnly": false, "secure": true }),
            ],
            storage: json!({ "local": [["token", "CANARY_TOKEN"], ["theme", "dark"]], "session": [["tab", "1"]] }),
            main_url: "https://app.example.com/home".into(),
            events: broadcast::channel(64).0,
            capture: FakeCapture,
            protocol_calls: Mutex::new(Vec::new()),
            set_cookies: Mutex::new(Vec::new()),
            navigated: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self, method: &str) -> Vec<Value> {
        self.protocol_calls.lock().unwrap().iter().filter(|(name, _)| name == method).map(|(_, params)| params.clone()).collect()
    }
}

#[async_trait]
impl TabDriver for FakeDriver {
    fn events(&self) -> broadcast::Receiver<PageEvent> {
        self.events.subscribe()
    }
    async fn frames(&self) -> DriverResult<Vec<Frame>> {
        Ok(vec![Frame { id: FrameId::from("main"), parent: None, url: self.main_url.clone(), name: String::new(), document: DocumentId(1) }])
    }
    async fn navigate(&self, url: &str, _referrer: Option<&str>) -> DriverResult<Option<NavigationId>> {
        self.navigated.lock().unwrap().push(url.to_string());
        Ok(Some(NavigationId::from("nav")))
    }
    async fn reload(&self, _bypass_cache: bool) -> DriverResult<()> {
        Ok(())
    }
    async fn traverse_history(&self, _delta: i32) -> DriverResult<bool> {
        Ok(false)
    }
    async fn evaluate(&self, _realm: &Realm, _expression: &str, _opts: CallOptions) -> Eval {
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
            "Accessibility.getFullAXTree" => Ok(json!({ "nodes": self.ax_nodes })),
            "DOM.getBoxModel" => {
                let id = params.get("backendNodeId").and_then(Value::as_i64).unwrap_or(-1);
                match self.boxes.get(&id) {
                    Some(content) => Ok(json!({ "model": { "content": content } })),
                    None => Err(DriverError::Protocol("no box".into())),
                }
            }
            "DOM.getContentQuads" => Err(DriverError::Protocol("no quads".into())),
            "Storage.getCookies" | "Network.getAllCookies" => Ok(json!({ "cookies": self.cookies })),
            "Storage.setCookies" => {
                self.set_cookies.lock().unwrap().extend(params.get("cookies").and_then(Value::as_array).cloned().unwrap_or_default());
                Ok(json!({}))
            }
            "Runtime.evaluate" => {
                let expression = params.get("expression").and_then(Value::as_str).unwrap_or_default();
                if expression.contains("Object.entries(localStorage)") {
                    let value = serde_json::to_string(&self.storage).unwrap();
                    Ok(json!({ "result": { "result": { "type": "string", "value": value } } }))
                } else if expression.contains("document.readyState") {
                    Ok(json!({ "result": { "result": { "type": "string", "value": "complete" } } }))
                } else {
                    Ok(json!({ "result": { "result": { "type": "undefined" } } }))
                }
            }
            other => Err(DriverError::Protocol(format!("unexpected {other}"))),
        }
    }
    fn capture(&self) -> &dyn CaptureDriver {
        &self.capture
    }
}

struct FakeBrowser {
    driver: Arc<dyn TabDriver>,
    state: Arc<TabState>,
    handoff_outcome: String,
    handoffs: Mutex<Vec<(i64, String)>>,
}

impl FakeBrowser {
    fn new(driver: Arc<dyn TabDriver>, handoff_outcome: &str) -> Arc<Self> {
        Arc::new(Self { driver, state: Arc::default(), handoff_outcome: handoff_outcome.into(), handoffs: Mutex::new(Vec::new()) })
    }
}

#[async_trait]
impl Browser for FakeBrowser {
    async fn open_tab(&self, _url: Option<&str>, _options: &TabOptions) -> anyhow::Result<TabInfo> {
        anyhow::bail!("not in tests")
    }
    async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>> {
        Ok(vec![TabInfo::simple(1)])
    }
    async fn close_tab(&self, _tab: TabId) -> anyhow::Result<()> {
        Ok(())
    }
    async fn tab_driver(&self, _tab: TabId) -> anyhow::Result<Arc<dyn TabDriver>> {
        Ok(self.driver.clone())
    }
    async fn state(&self, _tab: TabId) -> anyhow::Result<Arc<TabState>> {
        Ok(self.state.clone())
    }
    async fn handoff(&self, tab: TabId, message: &str) -> anyhow::Result<HandoffResult> {
        self.handoffs.lock().unwrap().push((tab, message.to_string()));
        Ok(HandoffResult { outcome: self.handoff_outcome.clone(), note: None })
    }
    async fn read_only(&self, _tab: TabId) -> bool {
        false
    }
}

fn ctx(browser: Arc<FakeBrowser>) -> ToolContext {
    ToolContext { browser: browser as Arc<dyn Browser>, file_roots: Vec::new() }
}

fn ax_driver() -> Arc<FakeDriver> {
    let nodes = json!([
        { "nodeId": 1, "ignored": true, "role": { "value": "button" }, "name": { "value": "Ignored" }, "backendDOMNodeId": 99 },
        { "nodeId": 2, "role": { "value": "button" }, "name": { "value": "Save" }, "backendDOMNodeId": 11,
          "properties": [{ "name": "disabled", "value": { "value": true } }] },
        { "nodeId": 3, "role": { "value": "textbox" }, "name": { "value": "Email" }, "value": { "value": "CANARY_SECRET_VALUE" }, "backendDOMNodeId": 12 },
        { "nodeId": 4, "role": { "value": "textbox" }, "name": { "value": "Password" }, "value": { "value": "CANARY_PASSWORD" }, "backendDOMNodeId": 13 },
        { "nodeId": 5, "role": { "value": "link" }, "name": { "value": "Docs" }, "backendDOMNodeId": 14,
          "properties": [{ "name": "focused", "value": { "value": true } }] },
        { "nodeId": 6, "role": { "value": "generic" }, "name": { "value": "hello" }, "backendDOMNodeId": 15 },
    ]);
    let boxes = HashMap::from([
        (11, vec![10.0, 20.0, 110.0, 20.0, 110.0, 50.0, 10.0, 50.0]),
        (12, vec![0.0, 0.0, 200.0, 0.0, 200.0, 30.0, 0.0, 30.0]),
        (14, vec![5.0, 5.0, 45.0, 5.0, 45.0, 25.0, 5.0, 25.0]),
    ]);
    FakeDriver::new(nodes, boxes)
}

// ---------------------------------------------------------------------------
// Flag / tool surface

#[test]
fn flag_defaults_off_and_explicit_tools_are_the_new_seven() {
    assert!(!rowse::rowse_enabled_from(None));
    assert!(!rowse::rowse_enabled_from(Some("0")));
    assert!(!rowse::rowse_enabled_from(Some("off")));
    for on in ["1", "true", " TRUE ", "On", "yes"] {
        assert!(rowse::rowse_enabled_from(Some(on)), "{on:?} must be truthy");
    }
    // This test process runs without the env flag: the default surface stays exactly the six relay tools.
    assert!(!browse_relay::rowse_enabled(), "test env must not set OPENCODE_BROWSER_ROWSER_TOOLS/ROWSER_TOOLS");
    let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(names, ["status", "tabs", "handoff", "demonstrate", "settings", "lease"]);

    let names: Vec<String> = browse_relay::rowse_tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(
        names,
        ["spawn_raptor", "destroy_raptor", "ax_snapshot", "imprint_save", "imprint_clone", "request_flare", "vault_fill"]
    );
    for tool in browse_relay::rowse_tools() {
        let spec = tool.spec();
        assert_eq!(spec.input_schema["type"], "object", "{} schema must be an object", spec.name);
        assert!(spec.input_schema.get("properties").is_some(), "{} schema needs properties", spec.name);
    }
}

// ---------------------------------------------------------------------------
// ax_snapshot

#[tokio::test]
async fn ax_snapshot_compact_ax_filters_and_budgets() {
    let tools = browse_relay::rowse_tools();
    let ax = tool_named(&tools, "ax_snapshot").clone();
    let driver = ax_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");
    let call = |args: Value| {
        let ax = ax.clone();
        let ctx = ctx(browser.clone());
        async move { ax.call(ctx, args).await }
    };

    let output = call(json!({ "tab": 1 })).await.unwrap();
    let text = text_of(&output);
    assert!(text.contains("- e1 button \"Save\" [disabled] @10,20 100x30"), "{text}");
    assert!(text.contains("textbox \"Email\""), "{text}");
    assert!(text.contains("link \"Docs\" [focused] @5,5 40x20"), "{text}");
    assert!(!text.contains("Ignored"), "{text}");
    assert!(!text.contains("CANARY"), "field values must never appear: {text}");
    assert!(!text.contains("truncated"), "{text}");

    let output = call(json!({ "tab": 1, "mode": "ax" })).await.unwrap();
    let text = text_of(&output);
    assert!(!text.contains("CANARY"), "{text}");
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["count"], 5);
    assert_eq!(parsed["truncated"], false);
    let button = &parsed["nodes"][0];
    assert_eq!(button["ref"], "e1");
    assert_eq!(button["backend_node_id"], 11);
    assert_eq!(button["role"], "button");
    assert_eq!(button["name"], "Save");
    assert_eq!(button["state"], json!(["disabled"]));
    assert_eq!(button["bounds"]["x"].as_f64(), Some(10.0));
    assert_eq!(button["bounds"]["width"].as_f64(), Some(100.0));
    for node in parsed["nodes"].as_array().unwrap() {
        assert!(node.get("value").is_none(), "AX JSON must not carry a node value: {node}");
    }
    let password = parsed["nodes"].as_array().unwrap().iter().find(|node| node["name"] == "Password").unwrap();
    assert!(password.get("bounds").is_none() || password["bounds"].is_null(), "no-box node gets no bounds: {password}");

    let output = call(json!({ "tab": 1, "mode": "ax", "interactive": true })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["count"], 4, "the generic node is not interactive: {parsed}");

    let output = call(json!({ "tab": 1, "mode": "ax", "find": "sav" })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["count"], 1);
    assert_eq!(parsed["nodes"][0]["name"], "Save");

    let output = call(json!({ "tab": 1, "mode": "ax", "maxItems": 2 })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["count"], 2);
    assert_eq!(parsed["truncated"], true);

    let output = call(json!({ "tab": 1, "maxItems": 2 })).await.unwrap();
    assert!(text_of(&output).contains("(truncated:"), "compact truncation note: {}", text_of(&output));

    let err = call(json!({ "tab": 1, "mode": "bogus" })).await.unwrap_err().to_string();
    assert!(err.contains("mode must be"), "{err}");

    // maxTokens budget: many long-named nodes, tiny budget.
    let many: Vec<Value> = (0..20)
        .map(|i| json!({ "nodeId": 100 + i, "role": { "value": "button" }, "name": { "value": format!("A very long button name number {i} with padding") }, "backendDOMNodeId": 200 + i }))
        .collect();
    let fat = FakeDriver::new(Value::Array(many), HashMap::new());
    let browser = FakeBrowser::new(fat, "continued");
    let output = ax.call(ctx(browser), json!({ "tab": 1, "mode": "ax", "maxTokens": 100, "includeBounds": false })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["truncated"], true, "{parsed}");
    assert!(parsed["count"].as_u64().unwrap() < 20, "{parsed}");
}

#[tokio::test]
async fn ax_snapshot_depth_and_aria_errors() {
    let tools = browse_relay::rowse_tools();
    let ax = tool_named(&tools, "ax_snapshot").clone();
    let nodes = json!([
        { "nodeId": 1, "role": { "value": "button" }, "name": { "value": "Root" }, "backendDOMNodeId": 1, "childIds": [2] },
        { "nodeId": 2, "role": { "value": "textbox" }, "name": { "value": "Child" }, "backendDOMNodeId": 2 },
    ]);
    let driver = FakeDriver::new(nodes, HashMap::new());
    let browser = FakeBrowser::new(driver, "continued");
    let output = ax.call(ctx(browser.clone()), json!({ "tab": 1, "mode": "ax", "depth": 0, "includeBounds": false })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["count"], 1, "depth 0 keeps roots only");
    assert_eq!(parsed["nodes"][0]["name"], "Root");

    // Without a relay registering snapshot, aria mode fails clearly.
    let err = ax.call(ctx(browser), json!({ "tab": 1, "mode": "aria" })).await.unwrap_err().to_string();
    assert!(err.contains("snapshot tool"), "{err}");
}

// ---------------------------------------------------------------------------
// Imprints

#[test]
fn imprint_encryption_roundtrip_tamper_and_wrong_key() {
    let key = [7u8; 32];
    let plaintext = br#"{"cookies":[{"name":"sid","value":"CANARY_PLAINTEXT"}],"origins":["https://example.com"]}"#;
    let envelope = rowse::encrypt_imprint(plaintext, &key, "imp-test", "https://example.com", Some("t".into()), vec!["https://example.com".into()], 1).unwrap();
    let wire = serde_json::to_string(&envelope).unwrap();
    assert!(!wire.contains("CANARY_PLAINTEXT"), "plaintext canary leaked into the envelope: {wire}");
    assert_eq!(envelope.version, 1);
    assert_eq!(envelope.aad, "imp-test|https://example.com|1");
    assert_eq!(rowse::decrypt_imprint(&envelope, &key).unwrap(), plaintext);

    assert!(rowse::decrypt_imprint(&envelope, &[9u8; 32]).is_err(), "wrong key must fail");

    let mut tampered = envelope.clone();
    tampered.aad = "imp-test|https://evil.example|1".into();
    assert!(rowse::decrypt_imprint(&tampered, &key).is_err(), "tampered AAD must fail");

    let mut tampered = envelope.clone();
    tampered.sha256 = "00".repeat(32);
    assert!(rowse::decrypt_imprint(&tampered, &key).is_err(), "tampered sha256 must fail");

    let mut tampered = envelope.clone();
    tampered.ciphertext = format!("A{}", &tampered.ciphertext[1..]);
    assert!(rowse::decrypt_imprint(&tampered, &key).is_err(), "tampered ciphertext must fail");
}

#[test]
fn imprint_key_decoding_and_raptor_validation() {
    // base64 of 32 zero bytes.
    let zeros = format!("{}=", "A".repeat(43));
    assert_eq!(rowse::imprint_key_from_base64(&zeros).unwrap(), [0u8; 32]);
    let err = rowse::imprint_key_from_base64("AAAA").unwrap_err().to_string();
    assert!(err.contains("32 bytes"), "{err}");
    assert!(rowse::imprint_key_from_base64("!!!not-base64!!!").is_err());

    assert!(rowse::is_raptor_entry("driver:cdp:r-ab12cd34", "cdp"));
    assert!(rowse::is_raptor_entry("driver:cdp:x", "anything"));
    assert!(rowse::is_raptor_entry("driver:other:x", "rowser-raptor"));
    assert!(!rowse::is_raptor_entry("driver:bidi:127.0.0.1:1", "webdriver-bidi"));
    assert!(rowse::require_raptor_entry("driver:cdp:x", "cdp").is_ok());
    assert!(rowse::require_raptor_entry("driver:bidi:x", "webdriver-bidi").is_err());

    assert_eq!(rowse::validate_raptor_id("work-mail").unwrap(), "work-mail");
    assert_eq!(rowse::validate_raptor_id("r-ab12cd34").unwrap(), "r-ab12cd34");
    for bad in ["", "9lives", "Has Space", "under_score", "-lead"] {
        assert!(rowse::validate_raptor_id(bad).is_err(), "{bad:?} must be refused");
    }
}

#[test]
fn flank_public_never_echoes_the_proxy() {
    let args = json!({ "flank": { "proxy": "http://user:passw0rd@proxy.example:8080", "timezone": "America/Sao_Paulo", "viewport": [800, 600] } });
    let flank = rowse::parse_flank(&args).unwrap();
    assert_eq!(flank.viewport, Some((800, 600)));
    let public = rowse::flank_public(&flank).unwrap();
    let wire = public.to_string();
    assert!(wire.contains("\"configured\""), "{wire}");
    assert!(!wire.contains("passw0rd") && !wire.contains("user@"), "proxy userinfo leaked: {wire}");
    assert_eq!(public["timezone"], "America/Sao_Paulo");

    let args = json!({ "flank": { "viewport": { "width": 1024, "height": 768 } } });
    assert_eq!(rowse::parse_flank(&args).unwrap().viewport, Some((1024, 768)));
    assert!(rowse::parse_flank(&json!({ "flank": { "viewport": [0, 10] } })).is_err());
    assert!(rowse::parse_flank(&json!({ "flank": "nope" })).is_err());
}

#[test]
fn flank_geolocation_parses_validates_and_is_reported_publicly() {
    let args = json!({ "flank": { "geolocation": { "latitude": -23.55052, "longitude": -46.633308 } } });
    let flank = rowse::parse_flank(&args).unwrap();
    let geo = flank.geolocation.expect("geolocation parsed");
    assert_eq!((geo.latitude, geo.longitude, geo.accuracy), (-23.55052, -46.633308, 50.0));
    let public = rowse::flank_public(&flank).unwrap();
    assert_eq!(public["geolocation"]["latitude"], json!(-23.55052));
    assert_eq!(public["geolocation"]["longitude"], json!(-46.633308));
    assert_eq!(public["geolocation"]["accuracy"], json!(50.0));

    let args = json!({ "flank": { "geolocation": { "latitude": 90.0, "longitude": -180.0, "accuracy": 0 } } });
    let flank = rowse::parse_flank(&args).unwrap();
    assert_eq!(flank.geolocation.map(|geo| (geo.latitude, geo.longitude, geo.accuracy)), Some((90.0, -180.0, 0.0)));

    for bad in [
        json!({ "flank": { "geolocation": { "latitude": 90.5, "longitude": 0 } } }),
        json!({ "flank": { "geolocation": { "latitude": -90.5, "longitude": 0 } } }),
        json!({ "flank": { "geolocation": { "latitude": 0, "longitude": 180.5 } } }),
        json!({ "flank": { "geolocation": { "latitude": 0, "longitude": -180.5 } } }),
        json!({ "flank": { "geolocation": { "latitude": 0, "longitude": 0, "accuracy": -1 } } }),
        json!({ "flank": { "geolocation": { "latitude": 0 } } }),
        json!({ "flank": { "geolocation": [0, 0] } }),
    ] {
        assert!(rowse::parse_flank(&bad).is_err(), "{bad} must be refused");
    }
}

#[tokio::test]
async fn imprint_capture_filters_and_restore_replays() {
    let driver = ax_driver();
    let snapshot = rowse::capture_imprint(&*driver, &["https://app.example.com".into()]).await.unwrap();
    assert_eq!(snapshot.cookies.len(), 2, "example.com + .example.com cookies match app.example.com; other.com is out");
    assert_eq!(snapshot.local_storage.len(), 2);
    assert_eq!(snapshot.session_storage.len(), 1);
    assert_eq!(snapshot.origins, ["https://app.example.com"]);

    let all = rowse::capture_imprint(&*driver, &[]).await.unwrap();
    assert_eq!(all.cookies.len(), 3);
    assert_eq!(all.origins, ["https://app.example.com"], "main frame origin when no filter is given");

    let clone = FakeDriver::new(json!([]), HashMap::new());
    rowse::set_imprint_cookies(&*clone, &snapshot.cookies).await.unwrap();
    assert_eq!(clone.set_cookies.lock().unwrap().len(), 2);
    assert_eq!(clone.calls("Storage.setCookies").len(), 1);
    rowse::restore_imprint_storage(&*clone, &snapshot).await.unwrap();
    let evaluations = clone.calls("Runtime.evaluate");
    assert_eq!(evaluations.len(), 1);
    let expression = evaluations[0]["expression"].as_str().unwrap();
    assert!(expression.contains("localStorage.setItem") && expression.contains("sessionStorage.setItem"), "{expression}");
    assert!(expression.contains("CANARY_TOKEN"), "the restore expression carries the pairs (JSON-injected): {expression}");
    rowse::wait_ready(&*clone, std::time::Duration::from_secs(1)).await.unwrap();
}

#[tokio::test]
async fn imprint_clone_requires_a_known_id_and_save_requires_the_relay() {
    let tools = browse_relay::rowse_tools();
    let clone_tool = tool_named(&tools, "imprint_clone").clone();
    let browser = FakeBrowser::new(ax_driver(), "continued");

    let err = clone_tool.call(ctx(browser.clone()), json!({})).await.unwrap_err().to_string();
    assert!(err.contains("imprint_id"), "{err}");
    let err = clone_tool.call(ctx(browser.clone()), json!({ "imprint_id": "imp-unknown" })).await.unwrap_err().to_string();
    assert!(err.contains("imp-unknown") && err.contains("no imprint"), "{err}");

    let save = tool_named(&tools, "imprint_save").clone();
    let err = save.call(ctx(browser), json!({ "tab": 1 })).await.unwrap_err().to_string();
    assert!(err.contains("only inside the browse relay"), "{err}");
}

// ---------------------------------------------------------------------------
// request_flare

#[tokio::test]
async fn request_flare_maps_every_handoff_outcome() {
    let tools = browse_relay::rowse_tools();
    let flare = tool_named(&tools, "request_flare").clone();
    for (handoff, expected) in [("continued", "resumed"), ("timeout", "timeout"), ("closed", "cancelled"), ("cancelled", "cancelled")] {
        let browser = FakeBrowser::new(ax_driver(), handoff);
        let output = flare.call(ctx(browser.clone()), json!({ "tab": 1 })).await.unwrap();
        let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
        assert_eq!(parsed, json!({ "outcome": expected }), "handoff {handoff}");
        assert_eq!(browser.handoffs.lock().unwrap().len(), 1);
    }
    assert_eq!(rowse::flare_outcome("continued"), "resumed");
    assert_eq!(rowse::flare_outcome("timeout"), "timeout");
    assert_eq!(rowse::flare_outcome("closed"), "cancelled");
    assert_eq!(rowse::flare_outcome("cancelled"), "cancelled");

    let browser = FakeBrowser::new(ax_driver(), "continued");
    let err = flare.call(ctx(browser), json!({ "tab": 1, "timeoutSeconds": 0 })).await.unwrap_err().to_string();
    assert!(err.contains("timeoutSeconds"), "{err}");
}

// ---------------------------------------------------------------------------
// vault_fill delegation + TOTP helper

struct FakeFillSecret {
    seen: Arc<Mutex<Vec<Value>>>,
}

#[async_trait]
impl Tool for FakeFillSecret {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "fill_secret".into(),
            description: "fake".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            output_schema: None,
        }
    }
    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        self.seen.lock().unwrap().push(args);
        Ok(ToolOutput::text("[hidden: 7 characters]"))
    }
}

#[tokio::test]
async fn vault_fill_delegates_args_and_returns_identical_output() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let tools: Vec<Arc<dyn Tool>> = vec![Arc::new(FakeFillSecret { seen: seen.clone() })];
    let browser = FakeBrowser::new(ax_driver(), "continued");
    let args = json!({ "tab": 1, "secret_ref": "vault://app/password", "selector": "#pw" });
    let output = rowse::delegate_vault_fill(&tools, ctx(browser.clone()), args.clone()).await.unwrap();
    assert_eq!(text_of(&output), "[hidden: 7 characters]");
    assert_eq!(seen.lock().unwrap().as_slice(), &[args]);

    let err = rowse::delegate_vault_fill(&[], ctx(browser.clone()), json!({ "tab": 1 })).await.unwrap_err().to_string();
    assert!(err.contains("fill_secret"), "{err}");

    // The tool itself, outside a relay, refuses clearly instead of inventing a fill.
    let tools = browse_relay::rowse_tools();
    let vault = tool_named(&tools, "vault_fill").clone();
    let err = vault.call(ctx(browser), json!({ "tab": 1, "secret_ref": "vault://app/password", "selector": "#pw" })).await.unwrap_err().to_string();
    assert!(err.contains("fill_secret"), "{err}");
}

#[test]
fn totp_helper_matches_the_rfc_counter_vector() {
    // RFC 4226 counter 1 = HOTP(secret, 1) = 287082; time 59s is step counter 1 at 30s steps.
    let code = rowse::rowse_totp_code_at(b"12345678901234567890", 59).unwrap();
    assert_eq!(code, "287082");
    assert_eq!(rowse::rowse_totp_code_at(b"12345678901234567890", 59).unwrap(), code, "deterministic at an injected time");
    assert_ne!(rowse::rowse_totp_code_at(b"09876543210987654321", 59).unwrap(), code);
}

// ---------------------------------------------------------------------------
// spawn/destroy validation without a relay (real launch waits for the I1 engine merge)

#[tokio::test]
async fn spawn_and_destroy_refuse_outside_the_relay() {
    let tools = browse_relay::rowse_tools();
    let browser = FakeBrowser::new(ax_driver(), "continued");
    let spawn = tool_named(&tools, "spawn_raptor").clone();
    let err = spawn.call(ctx(browser.clone()), json!({ "url": "https://example.com" })).await.unwrap_err().to_string();
    assert!(err.contains("only inside the browse relay"), "{err}");

    let destroy = tool_named(&tools, "destroy_raptor").clone();
    let err = destroy.call(ctx(browser), json!({ "raptor_id": "r-ab12cd34" })).await.unwrap_err().to_string();
    assert!(err.contains("only inside the browse relay"), "{err}");
}
