//! Rowser tools behind the flag, against fake `Browser`/`TabDriver` doubles: no Chrome, no relay process.
//! Real headless Raptor launching lives in `spawn_raptor.rs` and `rowse_e2e.rs`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use browse_core::{
    Arg, BodyKind, Browser, CallOptions, CaptureDriver, ConsoleEvent, DocumentId, DragOutcome, DriverError, DriverResult, Eval, Evaluated, Frame, FrameId,
    HandoffResult, Image, KeyEvent, Modifiers, MouseButton, NavigationId, NetworkEvent, NetworkOptions, PageEvent, PointerEvent, PointerStep, Realm, Receiver,
    RemoteRef, Screenshot, Subscription, TabDriver, TabId, TabInfo, TabOptions, TabState, Tool, ToolContext, ToolOutput, ToolSpec, Viewport, World,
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

#[derive(Debug, Clone, Default)]
struct FakeOption {
    value: String,
    label: String,
    disabled: bool,
}

/// What the fake page knows about one backend node: its tag/attributes (for DOM.describeNode), its options
/// (for a fake <select>), and its initial checked state. Absent info means the node is gone (describe fails).
#[derive(Debug, Clone, Default)]
struct FakeNodeInfo {
    tag: String,
    attrs: Vec<(String, String)>,
    options: Vec<FakeOption>,
    multiple: bool,
    checked: bool,
}

impl FakeNodeInfo {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
    fn has_attr(&self, name: &str) -> bool {
        self.attrs.iter().any(|(key, _)| key == name)
    }
    fn flat_attrs(&self) -> Vec<String> {
        self.attrs.iter().flat_map(|(key, value)| [key.clone(), value.clone()]).collect()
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
    evaluations: Mutex<Vec<(Realm, String)>>,
    set_cookies: Mutex<Vec<Value>>,
    navigated: Mutex<Vec<String>>,
    infos: Mutex<HashMap<i64, FakeNodeInfo>>,
    detached_nodes: Mutex<HashSet<i64>>,
    document_id: Mutex<u64>,
    focused_node: Mutex<Option<i64>>,
    select_all: Mutex<bool>,
    field_values: Mutex<HashMap<i64, String>>,
    checked_map: Mutex<HashMap<i64, bool>>,
    selected_map: Mutex<HashMap<i64, Vec<String>>>,
    pointer_events: Mutex<Vec<PointerEvent>>,
    key_events: Mutex<Vec<KeyEvent>>,
    inserts: Mutex<Vec<String>>,
}

impl FakeDriver {
    fn new(ax_nodes: Value, boxes: HashMap<i64, Vec<f64>>) -> Arc<Self> {
        Arc::new(Self {
            ax_nodes,
            boxes,
            cookies: vec![
                json!({ "name": "sid", "value": "CANARY_COOKIE", "domain": "example.com", "path": "/", "httpOnly": true, "secure": true }),
                json!({ "name": "other", "value": "x", "domain": "other.com", "path": "/", "httpOnly": false, "secure": false }),
                json!({ "name": "sub", "value": "y", "domain": ".example.com", "path": "/", "httpOnly": false, "secure": true }),
            ],
            storage: json!({ "local": [["token", "CANARY_TOKEN"], ["theme", "dark"]], "session": [["tab", "1"]] }),
            main_url: "https://app.example.com/home".into(),
            events: broadcast::channel(64).0,
            capture: FakeCapture,
            protocol_calls: Mutex::new(Vec::new()),
            evaluations: Mutex::new(Vec::new()),
            set_cookies: Mutex::new(Vec::new()),
            navigated: Mutex::new(Vec::new()),
            infos: Mutex::new(HashMap::new()),
            detached_nodes: Mutex::new(HashSet::new()),
            document_id: Mutex::new(1),
            focused_node: Mutex::new(None),
            select_all: Mutex::new(false),
            field_values: Mutex::new(HashMap::new()),
            checked_map: Mutex::new(HashMap::new()),
            selected_map: Mutex::new(HashMap::new()),
            pointer_events: Mutex::new(Vec::new()),
            key_events: Mutex::new(Vec::new()),
            inserts: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self, method: &str) -> Vec<Value> {
        self.protocol_calls.lock().unwrap().iter().filter(|(name, _)| name == method).map(|(_, params)| params.clone()).collect()
    }

    fn evaluations(&self) -> Vec<(Realm, String)> {
        self.evaluations.lock().unwrap().clone()
    }

    fn set_info(&self, id: i64, info: FakeNodeInfo) {
        self.infos.lock().unwrap().insert(id, info);
    }

    fn info(&self, id: i64) -> Option<FakeNodeInfo> {
        self.infos.lock().unwrap().get(&id).cloned()
    }

    fn detach(&self, id: i64) {
        self.detached_nodes.lock().unwrap().insert(id);
    }

    fn navigate_elsewhere(&self) {
        *self.document_id.lock().unwrap() += 1;
    }

    fn field_value(&self, id: i64) -> String {
        self.field_values.lock().unwrap().get(&id).cloned().unwrap_or_default()
    }

    fn set_field_value(&self, id: i64, value: &str) {
        self.field_values.lock().unwrap().insert(id, value.to_string());
    }

    fn focused(&self) -> Option<i64> {
        *self.focused_node.lock().unwrap()
    }

    fn checked_value(&self, id: i64) -> bool {
        if let Some(checked) = self.checked_map.lock().unwrap().get(&id) {
            return *checked;
        }
        self.info(id).map(|info| info.checked).unwrap_or(false)
    }

    fn pointer_events(&self) -> Vec<PointerEvent> {
        self.pointer_events.lock().unwrap().clone()
    }

    fn key_events(&self) -> Vec<KeyEvent> {
        self.key_events.lock().unwrap().clone()
    }

    fn clear_events(&self) {
        self.pointer_events.lock().unwrap().clear();
        self.key_events.lock().unwrap().clear();
        self.inserts.lock().unwrap().clear();
    }

    /// Types into the focused field: replaces it when a Ctrl+A selection is live, else appends.
    fn apply_typed(&self, text: &str) {
        let Some(id) = self.focused() else { return };
        let mut values = self.field_values.lock().unwrap();
        let entry = values.entry(id).or_default();
        if std::mem::take(&mut *self.select_all.lock().unwrap()) {
            *entry = text.to_string();
        } else {
            entry.push_str(text);
        }
    }

    fn apply_key_down(&self, event: &KeyEvent) {
        if !event.down {
            return;
        }
        if event.key == "Backspace" {
            if let Some(id) = self.focused() {
                let mut values = self.field_values.lock().unwrap();
                let entry = values.entry(id).or_default();
                if std::mem::take(&mut *self.select_all.lock().unwrap()) {
                    entry.clear();
                } else {
                    entry.pop();
                }
            }
            return;
        }
        if event.modifiers.contains(Modifiers::CONTROL) && event.key.eq_ignore_ascii_case("a") {
            *self.select_all.lock().unwrap() = true;
            return;
        }
        if !event.text.is_empty() {
            self.apply_typed(&event.text);
        }
    }

    /// The fake page side of Runtime.callFunctionOn, told apart by the marker comments in act's declarations.
    fn fake_call_function_on(&self, id: i64, declaration: &str, arg0: &Value) -> Value {
        let info = self.info(id).unwrap_or_default();
        if declaration.contains("rowse-act-select") {
            return self.fake_select(id, &info, arg0);
        }
        if declaration.contains("rowse-act-probe") {
            return json!({
                "tag": info.tag,
                "type": info.attr("type").unwrap_or_default().to_ascii_lowercase(),
                "disabled": info.has_attr("disabled"),
                "readOnly": info.has_attr("readonly"),
                "editable": matches!(info.tag.as_str(), "INPUT" | "TEXTAREA") || info.attr("contenteditable").is_some_and(|value| !value.eq_ignore_ascii_case("false")),
                "checked": self.checked_value(id),
                "multiple": info.multiple,
            });
        }
        if declaration.contains("rowse-act-verify") {
            return json!(self.field_value(id) == arg0.as_str().unwrap_or_default());
        }
        if declaration.contains("rowse-act-checked") {
            return json!(self.checked_value(id));
        }
        if declaration.contains("rowse-act-focus") {
            if info.has_attr("disabled") {
                return json!(false);
            }
            *self.focused_node.lock().unwrap() = Some(id);
            *self.select_all.lock().unwrap() = false;
            return json!(true);
        }
        json!(true)
    }

    fn fake_select(&self, id: i64, info: &FakeNodeInfo, arg0: &Value) -> Value {
        let options: Vec<Value> =
            info.options.iter().map(|option| json!({ "value": option.value, "label": option.label, "disabled": option.disabled })).collect();
        if info.tag != "SELECT" {
            return json!({ "status": "notselect", "selected": [], "options": options });
        }
        let by = arg0.get("by").and_then(Value::as_str).unwrap_or("valueOrLabel");
        let wanted: Vec<Value> = arg0.get("wanted").and_then(Value::as_array).cloned().unwrap_or_default();
        let normalize = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let matches_one = |option: &FakeOption, index: usize, wanted: &Value| -> bool {
            match by {
                "index" => wanted.as_u64() == Some(index as u64),
                "value" => wanted.as_str().is_some_and(|text| option.value == text),
                "label" => wanted.as_str().is_some_and(|text| normalize(&option.label) == normalize(text)),
                _ => wanted.as_str().is_some_and(|text| option.value == text || normalize(&option.label) == normalize(text)),
            }
        };
        let covered = |wanted: &Value| info.options.iter().enumerate().any(|(index, option)| matches_one(option, index, wanted));
        if wanted.iter().any(|wanted| !covered(wanted)) {
            return json!({ "status": "missing", "selected": [], "options": options });
        }
        let hits: Vec<usize> = info
            .options
            .iter()
            .enumerate()
            .filter(|(index, option)| wanted.iter().any(|wanted| matches_one(option, *index, wanted)))
            .map(|(index, _)| index)
            .collect();
        if hits.iter().any(|index| info.options[*index].disabled) {
            return json!({ "status": "disabled", "selected": [], "options": options });
        }
        let chosen: Vec<usize> = if info.multiple { hits.clone() } else { hits.into_iter().take(1).collect() };
        let selected: Vec<String> = chosen.iter().map(|index| info.options[*index].value.clone()).collect();
        self.selected_map.lock().unwrap().insert(id, selected.clone());
        json!({ "status": "ok", "selected": selected, "options": options })
    }
}

#[async_trait]
impl TabDriver for FakeDriver {
    fn events(&self) -> broadcast::Receiver<PageEvent> {
        self.events.subscribe()
    }
    async fn frames(&self) -> DriverResult<Vec<Frame>> {
        let document = *self.document_id.lock().unwrap();
        let url = if document == 1 { self.main_url.clone() } else { format!("{}/moved", self.main_url) };
        Ok(vec![Frame { id: FrameId::from("main"), parent: None, url, name: String::new(), document: DocumentId(document) }])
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
    async fn evaluate(&self, realm: &Realm, expression: &str, _opts: CallOptions) -> Eval {
        self.evaluations.lock().unwrap().push((realm.clone(), expression.to_string()));
        if expression.contains("Object.entries(localStorage)") {
            let value = serde_json::to_string(&self.storage).unwrap();
            return Ok(Ok(Evaluated::Json(Value::String(value))));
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
    async fn pointer(&self, event: PointerEvent) -> DriverResult<()> {
        self.pointer_events.lock().unwrap().push(event);
        if let PointerEvent::Up { x, y, button: MouseButton::Left, .. } = event {
            // A click toggles the checkbox/radio whose box holds the point, like the real page would.
            for (id, content) in &self.boxes {
                let Some(info) = self.info(*id) else { continue };
                let Some(input_type) = info.attr("type") else {
                    continue;
                };
                if !matches!(input_type, "checkbox" | "radio") {
                    continue;
                }
                let xs: Vec<f64> = content.iter().step_by(2).copied().collect();
                let ys: Vec<f64> = content.iter().skip(1).step_by(2).copied().collect();
                let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                    xs.iter().cloned().reduce(f64::min),
                    xs.iter().cloned().reduce(f64::max),
                    ys.iter().cloned().reduce(f64::min),
                    ys.iter().cloned().reduce(f64::max),
                ) else {
                    continue;
                };
                if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                    let current = self.checked_value(*id);
                    self.checked_map.lock().unwrap().insert(*id, if input_type == "radio" { true } else { !current });
                }
            }
        }
        Ok(())
    }
    async fn key(&self, event: KeyEvent) -> DriverResult<()> {
        self.key_events.lock().unwrap().push(event.clone());
        self.apply_key_down(&event);
        Ok(())
    }
    async fn insert_text(&self, text: &str) -> DriverResult<()> {
        self.inserts.lock().unwrap().push(text.to_string());
        self.apply_typed(text);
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
            "DOM.describeNode" | "DOM.getAttributes" | "DOM.resolveNode" => {
                let id = params.get("backendNodeId").and_then(Value::as_i64).unwrap_or(-1);
                if self.detached_nodes.lock().unwrap().contains(&id) || self.info(id).is_none() {
                    Err(DriverError::Protocol("Could not find node with given id".into()))
                } else {
                    let info = self.info(id).unwrap_or_default();
                    match method {
                        "DOM.describeNode" => {
                            Ok(json!({ "node": { "backendNodeId": id, "nodeType": 1, "nodeName": info.tag, "attributes": info.flat_attrs() } }))
                        }
                        "DOM.getAttributes" => Ok(json!({ "attributes": info.flat_attrs() })),
                        _ => Ok(json!({ "object": { "objectId": format!("obj-{id}") } })),
                    }
                }
            }
            "Page.createIsolatedWorld" => Ok(json!({ "executionContextId": 42 })),
            "Runtime.releaseObject" => Ok(json!({})),
            "Runtime.callFunctionOn" => {
                let object_id = params.get("objectId").and_then(Value::as_str).unwrap_or_default();
                let id = object_id.strip_prefix("obj-").and_then(|digits| digits.parse::<i64>().ok()).unwrap_or(-1);
                if self.detached_nodes.lock().unwrap().contains(&id) || self.info(id).is_none() {
                    Err(DriverError::Protocol("Could not find node with given id".into()))
                } else {
                    let declaration = params.get("functionDeclaration").and_then(Value::as_str).unwrap_or_default();
                    let arg0 = params
                        .get("arguments")
                        .and_then(Value::as_array)
                        .and_then(|args| args.first())
                        .and_then(|arg| arg.get("value"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let value = self.fake_call_function_on(id, declaration, &arg0);
                    Ok(json!({ "result": { "type": "object", "value": value } }))
                }
            }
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
                } else if expression.contains("scrollHeight") {
                    let value = serde_json::to_string(&json!({ "x": 0.0, "y": 500.0, "height": 2000.0, "clientHeight": 600.0 })).unwrap();
                    Ok(json!({ "result": { "result": { "type": "string", "value": value } } }))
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
    read_only: Mutex<bool>,
    lease_denied: Mutex<Vec<String>>,
    lease_checks: Mutex<Vec<String>>,
}

impl FakeBrowser {
    fn new(driver: Arc<dyn TabDriver>, handoff_outcome: &str) -> Arc<Self> {
        Arc::new(Self {
            driver,
            state: Arc::default(),
            handoff_outcome: handoff_outcome.into(),
            handoffs: Mutex::new(Vec::new()),
            read_only: Mutex::new(false),
            lease_denied: Mutex::new(Vec::new()),
            lease_checks: Mutex::new(Vec::new()),
        })
    }

    fn set_read_only(&self, read_only: bool) {
        *self.read_only.lock().unwrap() = read_only;
    }

    fn deny_lease_for(&self, tool: &str) {
        self.lease_denied.lock().unwrap().push(tool.to_string());
    }

    fn lease_checks(&self) -> Vec<String> {
        self.lease_checks.lock().unwrap().clone()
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
        *self.read_only.lock().unwrap()
    }
    async fn check_lease(&self, tool: &str, tab: TabId) -> anyhow::Result<()> {
        self.lease_checks.lock().unwrap().push(tool.to_string());
        if self.lease_denied.lock().unwrap().iter().any(|denied| denied == tool) {
            anyhow::bail!("{tool} on tab {tab} refused: tab is leased by another worker (fencing 3), not by the caller");
        }
        Ok(())
    }
}

fn ctx(browser: Arc<FakeBrowser>) -> ToolContext {
    ToolContext { browser: browser as Arc<dyn Browser>, file_roots: Vec::new() }
}

fn ax_driver() -> Arc<FakeDriver> {
    let nodes = json!([
        // Ignored and not actionable: the generic pruning drops it (an ignored actionable node is kept).
        { "nodeId": 1, "ignored": true, "role": { "value": "generic" }, "name": { "value": "Ignored" }, "backendDOMNodeId": 99 },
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
    let driver = FakeDriver::new(nodes, boxes);
    driver.set_info(11, FakeNodeInfo { tag: "BUTTON".into(), attrs: vec![("disabled".into(), String::new())], ..FakeNodeInfo::default() });
    driver.set_info(12, FakeNodeInfo { tag: "INPUT".into(), attrs: vec![("type".into(), "text".into())], ..FakeNodeInfo::default() });
    driver.set_info(13, FakeNodeInfo { tag: "INPUT".into(), attrs: vec![("type".into(), "password".into())], ..FakeNodeInfo::default() });
    driver.set_info(14, FakeNodeInfo { tag: "A".into(), attrs: vec![("href".into(), "/docs".into())], ..FakeNodeInfo::default() });
    driver.set_info(15, FakeNodeInfo { tag: "DIV".into(), ..FakeNodeInfo::default() });
    driver.set_field_value(12, "old-value");
    driver
}

// ---------------------------------------------------------------------------
// Flag / tool surface

#[test]
fn flag_defaults_off_and_explicit_tools_are_the_new_nine() {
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
        ["spawn_raptor", "destroy_raptor", "ax_snapshot", "act", "imprint_save", "imprint_clone", "request_flare", "vault_fill", "hunt", "human_control"]
    );
    for tool in browse_relay::rowse_tools() {
        let spec = tool.spec();
        assert_eq!(spec.input_schema["type"], "object", "{} schema must be an object", spec.name);
        assert!(spec.input_schema.get("properties").is_some(), "{} schema needs properties", spec.name);
    }
}

#[test]
fn profile_defaults_rowser_on_legacy_aliases_off_and_overrides_both_ways() {
    assert_eq!(rowse::resolve_profile(None, None, None, None, Some("rowser")), rowse::BrowserProfile::Rower);
    assert_eq!(rowse::resolve_profile(None, None, None, None, Some("ephemeral-browse")), rowse::BrowserProfile::Legacy);
    assert_eq!(rowse::resolve_profile(None, None, None, None, Some("browse")), rowse::BrowserProfile::Legacy);
    assert_eq!(rowse::resolve_profile(None, None, None, None, Some("rowse_tools-test")), rowse::BrowserProfile::Legacy);

    assert_eq!(rowse::resolve_profile(Some("legacy"), None, None, None, Some("rowser")), rowse::BrowserProfile::Legacy);
    assert_eq!(rowse::resolve_profile(Some("rowser"), None, None, None, Some("ephemeral-browse")), rowse::BrowserProfile::Rower);
    assert_eq!(rowse::resolve_profile(None, Some("legacy"), None, None, Some("rowser")), rowse::BrowserProfile::Legacy);
    assert_eq!(rowse::resolve_profile(None, Some("rowser"), None, None, Some("browse")), rowse::BrowserProfile::Rower);
    assert_eq!(rowse::resolve_profile(None, None, Some("0"), None, Some("rowser")), rowse::BrowserProfile::Legacy);
    assert_eq!(rowse::resolve_profile(None, None, None, Some("1"), Some("ephemeral-browse")), rowse::BrowserProfile::Rower);
}

// ---------------------------------------------------------------------------
// ax_snapshot

#[tokio::test]
async fn ax_snapshot_compact_ax_filters_and_budgets() {
    let tools = browse_relay::rowse_tools();
    let ax = tool_named(&tools, "ax_snapshot").clone();
    let schema = ax.spec().output_schema.expect("ax_snapshot declares its output schema");
    let driver = ax_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");
    let call = |args: Value| {
        let ax = ax.clone();
        let ctx = ctx(browser.clone());
        async move { ax.call(ctx, args).await }
    };

    let output = call(json!({ "tab": 1 })).await.unwrap();
    assert!(!output.is_error);
    let text = text_of(&output);
    assert!(text.contains("- e1 button \"Save\" [disabled] @10,20 100x30"), "{text}");
    assert!(text.contains("textbox \"Email\""), "{text}");
    assert!(text.contains("link \"Docs\" [focused] @5,5 40x20"), "{text}");
    assert!(!text.contains("Ignored"), "{text}");
    assert!(!text.contains("CANARY"), "field values must never appear: {text}");
    assert!(!text.contains("truncated"), "{text}");
    // Compact returns text, never a JSON object: the MCP layer attaches structuredContent only for JSON
    // objects, so declaring an outputSchema must not turn compact into a schema error.
    assert!(serde_json::from_str::<Value>(&text).map(|value| !value.is_object()).unwrap_or(true), "compact output is text: {text}");

    let output = call(json!({ "tab": 1, "mode": "ax" })).await.unwrap();
    let text = text_of(&output);
    assert!(!text.contains("CANARY"), "{text}");
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(browse_core::schema_mismatch(&schema, &parsed), None, "{parsed}");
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

#[tokio::test]
async fn ax_snapshot_caps_max_nodes_and_bytes() {
    let tools = browse_relay::rowse_tools();
    let ax = tool_named(&tools, "ax_snapshot").clone();

    // MAX_AX_NODES: one node over the hard cap fails closed, and the error never dumps the tree.
    let over: Vec<Value> = (0..=rowse::MAX_AX_NODES)
        .map(|index| json!({ "nodeId": index + 1, "role": { "value": "generic" }, "name": { "value": format!("node {index}") }, "value": { "value": "CAP-NODES-CANARY" } }))
        .collect();
    let driver = FakeDriver::new(Value::Array(over), HashMap::new());
    let browser = FakeBrowser::new(driver, "continued");
    let err = ax.call(ctx(browser), json!({ "tab": 1 })).await.unwrap_err().to_string();
    assert!(err.contains("ResourceExhausted") && err.contains("MAX_AX_NODES"), "{err}");
    assert!(!err.contains("CAP-NODES-CANARY") && !err.contains("node 0"), "the cap error must not dump nodes or values: {err}");

    // MAX_AX_BYTES: an output projection over the hard cap fails closed before serializing.
    let huge_role = "r".repeat(rowse::MAX_AX_BYTES);
    let driver = FakeDriver::new(
        json!([
            { "nodeId": 1, "role": { "value": huge_role }, "name": { "value": "Huge" }, "value": { "value": "CAP-BYTES-CANARY" }, "backendDOMNodeId": 7 },
        ]),
        HashMap::new(),
    );
    let browser = FakeBrowser::new(driver, "continued");
    let err = ax.call(ctx(browser), json!({ "tab": 1 })).await.unwrap_err().to_string();
    assert!(err.contains("ResourceExhausted") && err.contains("MAX_AX_BYTES"), "{err}");
    assert!(!err.contains("CAP-BYTES-CANARY") && !err.contains("Huge"), "the cap error must not dump nodes or values: {err}");

    // The normal fixture stays under both caps.
    let browser = FakeBrowser::new(ax_driver(), "continued");
    let output = ax.call(ctx(browser), json!({ "tab": 1, "mode": "ax" })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["truncated"], false, "{parsed}");
}

#[tokio::test]
async fn ax_snapshot_prune_keeps_focused_and_actionable() {
    let tools = browse_relay::rowse_tools();
    let ax = tool_named(&tools, "ax_snapshot").clone();
    let nodes = json!([
        { "nodeId": 1, "ignored": true, "role": { "value": "button" }, "name": { "value": "IgnoredActionable" }, "backendDOMNodeId": 11 },
        { "nodeId": 2, "ignored": true, "role": { "value": "generic" }, "name": { "value": "IgnoredGeneric" } },
        { "nodeId": 3, "ignored": true, "role": { "value": "generic" }, "name": { "value": "IgnoredFocused" },
          "properties": [{ "name": "focused", "value": { "value": true } }] },
        { "nodeId": 4, "role": { "value": "textbox" }, "name": { "value": "Field" }, "backendDOMNodeId": 12, "value": { "value": "FIELD-VALUE-CANARY" }, "childIds": [5] },
        { "nodeId": 5, "role": { "value": "StaticText" }, "name": { "value": "FIELD-VALUE-CANARY" } },
    ]);
    let driver = FakeDriver::new(nodes, HashMap::new());
    let browser = FakeBrowser::new(driver, "continued");
    let output = ax.call(ctx(browser), json!({ "tab": 1, "mode": "ax", "includeBounds": false })).await.unwrap();
    let text = text_of(&output);
    let parsed: Value = serde_json::from_str(&text).unwrap();
    let names: Vec<&str> = parsed["nodes"].as_array().unwrap().iter().filter_map(|node| node["name"].as_str()).collect();
    assert_eq!(names, ["IgnoredActionable", "IgnoredFocused", "Field"], "{parsed}");
    assert!(!text.contains("FIELD-VALUE-CANARY"), "a field's value text is pruned: {text}");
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
    let evaluations = driver.evaluations();
    assert_eq!(evaluations.len(), 1, "capture reads storage exactly once");
    assert_eq!(evaluations[0].0.world, World::Isolated, "capture runs in the isolated world, not the page's");

    let all = rowse::capture_imprint(&*driver, &[]).await.unwrap();
    assert_eq!(all.cookies.len(), 3);
    assert_eq!(all.origins, ["https://app.example.com"], "main frame origin when no filter is given");

    // A filter that excludes the tab's own origin is refused BEFORE storage is read (no silent partial capture).
    let before = driver.evaluations().len();
    let err = rowse::capture_imprint(&*driver, &["https://other.example".into()]).await.unwrap_err().to_string();
    assert!(err.contains("scope") && err.contains("outside"), "{err}");
    assert_eq!(driver.evaluations().len(), before, "an out-of-scope capture must not read storage");

    let clone = FakeDriver::new(json!([]), HashMap::new());
    rowse::set_imprint_cookies(&*clone, &snapshot.cookies).await.unwrap();
    assert_eq!(clone.set_cookies.lock().unwrap().len(), 2);
    assert_eq!(clone.calls("Storage.setCookies").len(), 1);
    // Expired cookies are dropped at restore time: a snapshot can outlive its cookies.
    rowse::set_imprint_cookies(&*clone, &[json!({ "name": "old", "value": "x", "domain": "example.com", "expires": 1.0 })]).await.unwrap();
    assert_eq!(clone.set_cookies.lock().unwrap().len(), 2, "an expired cookie is never set");
    assert_eq!(clone.calls("Storage.setCookies").len(), 1, "nothing to set means no protocol call");

    rowse::restore_imprint_storage(&*clone, &snapshot).await.unwrap();
    let evaluations = clone.evaluations();
    assert_eq!(evaluations.len(), 1);
    assert_eq!(evaluations[0].0.world, World::Isolated, "restore runs in the isolated world too");
    let expression = &evaluations[0].1;
    assert!(expression.contains("localStorage.setItem") && expression.contains("sessionStorage.setItem"), "{expression}");
    assert!(expression.contains("CANARY_TOKEN"), "the restore expression carries the pairs (JSON-injected): {expression}");
    rowse::wait_ready(&*clone, std::time::Duration::from_secs(1)).await.unwrap();
}

#[tokio::test]
async fn imprint_restore_refuses_a_foreign_origin() {
    let driver = ax_driver();
    let mut snapshot = rowse::capture_imprint(&*driver, &[]).await.unwrap();
    snapshot.origins = vec!["https://evil.example".into()];
    let before = driver.evaluations().len();
    let err = rowse::restore_imprint_storage(&*driver, &snapshot).await.unwrap_err().to_string();
    assert!(err.contains("scope"), "{err}");
    assert_eq!(driver.evaluations().len(), before, "storage is never restored on a foreign origin");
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
        ToolSpec { name: "fill_secret".into(), description: "fake".into(), input_schema: json!({ "type": "object", "properties": {} }), output_schema: None }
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
fn vault_fill_mirrors_fill_secrets_output_schema() {
    let tools = browse_relay::rowse_tools();
    let schema = tool_named(&tools, "vault_fill").spec().output_schema.expect("vault_fill declares its output schema");
    let page = browse_page::tools();
    let fill = page.iter().find(|tool| tool.spec().name == "fill_secret").expect("fill_secret is registered");
    assert_eq!(Some(schema.clone()), fill.spec().output_schema, "vault_fill must mirror fill_secret's outputSchema");
    // A representative fill_secret result (aftermath keys included) conforms.
    let value = json!({
        "ref": "vault://app/password", "target": "e5", "filled": "[hidden: 7 characters]",
        "url": "https://app.example.com/login", "title": "Login", "navigated": false, "status": 200, "newTabs": [],
    });
    assert_eq!(browse_core::schema_mismatch(&schema, &value), None, "{value}");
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

// ---------------------------------------------------------------------------
// act by ax ref / backendNodeId

/// Two same-named buttons (31/32), a text field (33), a select (34), a far button (35), a checkbox (36), a
/// box-less button (37, info only) and a disabled button (38): targeting must come from ref/backend id alone.
fn act_driver() -> Arc<FakeDriver> {
    let nodes = json!([
        { "nodeId": 1, "role": { "value": "button" }, "name": { "value": "Same" }, "backendDOMNodeId": 31 },
        { "nodeId": 2, "role": { "value": "button" }, "name": { "value": "Same" }, "backendDOMNodeId": 32 },
        { "nodeId": 3, "role": { "value": "textbox" }, "name": { "value": "Name" }, "backendDOMNodeId": 33 },
        { "nodeId": 4, "role": { "value": "combobox" }, "name": { "value": "Color" }, "backendDOMNodeId": 34 },
        { "nodeId": 5, "role": { "value": "button" }, "name": { "value": "Far" }, "backendDOMNodeId": 35 },
        { "nodeId": 6, "role": { "value": "checkbox" }, "name": { "value": "Agree" }, "backendDOMNodeId": 36 },
        { "nodeId": 7, "role": { "value": "button" }, "name": { "value": "Off" }, "backendDOMNodeId": 38 },
    ]);
    let boxes = HashMap::from([
        (31, vec![0.0, 0.0, 100.0, 0.0, 100.0, 40.0, 0.0, 40.0]),
        (32, vec![200.0, 0.0, 300.0, 0.0, 300.0, 40.0, 200.0, 40.0]),
        (33, vec![0.0, 100.0, 200.0, 100.0, 200.0, 130.0, 0.0, 130.0]),
        (34, vec![0.0, 150.0, 200.0, 150.0, 200.0, 180.0, 0.0, 180.0]),
        (35, vec![0.0, 1800.0, 120.0, 1800.0, 120.0, 1840.0, 0.0, 1840.0]),
        (36, vec![0.0, 250.0, 20.0, 250.0, 20.0, 270.0, 0.0, 270.0]),
        (38, vec![400.0, 0.0, 500.0, 0.0, 500.0, 40.0, 400.0, 40.0]),
    ]);
    let driver = FakeDriver::new(nodes, boxes);
    driver.set_info(31, FakeNodeInfo { tag: "BUTTON".into(), ..FakeNodeInfo::default() });
    driver.set_info(32, FakeNodeInfo { tag: "BUTTON".into(), ..FakeNodeInfo::default() });
    driver.set_info(33, FakeNodeInfo { tag: "INPUT".into(), attrs: vec![("type".into(), "text".into())], ..FakeNodeInfo::default() });
    driver.set_info(
        34,
        FakeNodeInfo {
            tag: "SELECT".into(),
            options: vec![
                FakeOption { value: "r".into(), label: "Red".into(), disabled: false },
                FakeOption { value: "g".into(), label: "Green".into(), disabled: false },
                FakeOption { value: "b".into(), label: "Blue".into(), disabled: true },
            ],
            ..FakeNodeInfo::default()
        },
    );
    driver.set_info(35, FakeNodeInfo { tag: "BUTTON".into(), ..FakeNodeInfo::default() });
    driver.set_info(36, FakeNodeInfo { tag: "INPUT".into(), attrs: vec![("type".into(), "checkbox".into())], ..FakeNodeInfo::default() });
    driver.set_info(37, FakeNodeInfo { tag: "BUTTON".into(), ..FakeNodeInfo::default() });
    driver.set_info(38, FakeNodeInfo { tag: "BUTTON".into(), attrs: vec![("disabled".into(), String::new())], ..FakeNodeInfo::default() });
    driver
}

fn act_and_ax_tools() -> (Arc<dyn Tool>, Arc<dyn Tool>) {
    let tools = browse_relay::rowse_tools();
    (tool_named(&tools, "act").clone(), tool_named(&tools, "ax_snapshot").clone())
}

/// Runs ax_snapshot (`mode:"ax"`) on `tab` and returns the parsed nodes.
async fn snapshot_nodes(ax: &Arc<dyn Tool>, browser: &Arc<FakeBrowser>, tab: i64) -> Vec<Value> {
    let output = ax.call(ctx(browser.clone()), json!({ "tab": tab, "mode": "ax" })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    parsed["nodes"].as_array().cloned().unwrap_or_default()
}

fn node_ref(nodes: &[Value], backend: i64) -> String {
    nodes
        .iter()
        .find(|node| node["backend_node_id"].as_i64() == Some(backend))
        .and_then(|node| node["ref"].as_str().map(str::to_string))
        .unwrap_or_else(|| panic!("backend {backend} in {nodes:?}"))
}

fn downs(driver: &FakeDriver) -> Vec<(f64, f64, MouseButton, u32, u8)> {
    driver
        .pointer_events()
        .iter()
        .filter_map(|event| match event {
            PointerEvent::Down { x, y, button, click_count, modifiers } => Some((*x, *y, *button, *click_count, modifiers.bits())),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn act_clicks_the_exact_backend_node_by_ref_and_by_id() {
    let (act, ax) = act_and_ax_tools();
    let driver = act_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");
    let nodes = snapshot_nodes(&ax, &browser, 21).await;
    let first = node_ref(&nodes, 31);
    let second = node_ref(&nodes, 32);
    assert_ne!(first, second, "two same-named buttons get distinct refs");

    // By ref: only the second Same button (center 250,20) is clicked.
    let output = act.call(ctx(browser.clone()), json!({ "tab": 21, "action": "click", "ref": second })).await.unwrap();
    let wire = text_of(&output);
    let parsed: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(parsed["ok"], true, "{parsed}");
    assert_eq!(parsed["target"], second, "{parsed}");
    assert_eq!(parsed["ref"], second, "{parsed}");
    assert_eq!(parsed["backend_node_id"], 32, "{parsed}");
    assert_eq!(parsed["aftermath"]["urlChanged"], false, "{parsed}");
    assert_eq!(downs(&driver), vec![(250.0, 20.0, MouseButton::Left, 1, 0)], "click lands on the ref's node only: {:?}", downs(&driver));

    // By backend_node_id alone: the first Same button (center 50,20).
    driver.clear_events();
    let output = act.call(ctx(browser.clone()), json!({ "tab": 21, "action": "click", "backend_node_id": 31 })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["target"], "backendNodeId 31", "{parsed}");
    assert_eq!(downs(&driver), vec![(50.0, 20.0, MouseButton::Left, 1, 0)]);

    // dblclick with a right button and Control held: counts 1 then 2, right button, CONTROL bit set.
    driver.clear_events();
    let output = act
        .call(ctx(browser.clone()), json!({ "tab": 21, "action": "dblclick", "backendNodeId": 32, "button": "right", "modifiers": ["Control"] }))
        .await
        .unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["action"], "dblclick", "{parsed}");
    assert_eq!(
        downs(&driver),
        vec![(250.0, 20.0, MouseButton::Right, 1, Modifiers::CONTROL.bits()), (250.0, 20.0, MouseButton::Right, 2, Modifiers::CONTROL.bits())]
    );
}

#[tokio::test]
async fn act_fill_type_press_and_focus_on_a_text_field() {
    let (act, ax) = act_and_ax_tools();
    let driver = ax_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");
    let nodes = snapshot_nodes(&ax, &browser, 22).await;
    let email_ref = node_ref(&nodes, 12);
    assert_eq!(driver.field_value(12), "old-value");

    // fill replaces (initial value is gone) and never echoes the text.
    let output = act.call(ctx(browser.clone()), json!({ "tab": 22, "action": "fill", "ref": email_ref, "text": "hello@x" })).await.unwrap();
    let wire = text_of(&output);
    let parsed: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(parsed["filled"], email_ref, "{parsed}");
    assert_eq!(parsed["valueLength"], "hello@x".chars().count(), "{parsed}");
    assert!(!wire.contains("hello@x"), "typed text must not echo: {wire}");
    assert_eq!(driver.field_value(12), "hello@x");

    // type appends key by key (shifted "!" included); focus lands on the field.
    let output = act.call(ctx(browser.clone()), json!({ "tab": 22, "action": "type", "ref": email_ref, "text": "!" })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["typed"], 1, "{parsed}");
    assert_eq!(driver.field_value(12), "hello@x!");
    let output = act.call(ctx(browser.clone()), json!({ "tab": 22, "action": "press", "ref": email_ref, "key": "Backspace" })).await.unwrap();
    assert!(text_of(&output).contains("\"pressed\""), "{}", text_of(&output));
    assert_eq!(driver.field_value(12), "hello@x");
    let output = act.call(ctx(browser.clone()), json!({ "tab": 22, "action": "focus", "ref": email_ref })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["focused"], true, "{parsed}");
    assert_eq!(driver.focused(), Some(12));

    // fill with empty text clears the field.
    act.call(ctx(browser.clone()), json!({ "tab": 22, "action": "setValue", "backend_node_id": 12, "value": "" })).await.unwrap();
    assert_eq!(driver.field_value(12), "");
}

#[tokio::test]
async fn act_select_hover_scroll_and_checkbox_fill() {
    let (act, ax) = act_and_ax_tools();
    let driver = act_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");
    let _ = snapshot_nodes(&ax, &browser, 23).await;

    let output = act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "select", "backend_node_id": 34, "values": ["Green"] })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["selected"], json!(["g"]), "{parsed}");

    let err =
        act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "select", "backend_node_id": 34, "values": ["Purple"] })).await.unwrap_err().to_string();
    assert!(err.contains("No option matches") && err.contains("Red"), "{err}");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "select", "backend_node_id": 34, "value": "b" })).await.unwrap_err().to_string();
    assert!(err.contains("The option is disabled"), "{err}");

    // fill on a select picks the option, like granular fill.
    let output = act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "fill", "backend_node_id": 34, "text": "Red" })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["selected"], json!(["r"]), "{parsed}");

    // hover moves only: one Move at the button center, no Down.
    driver.clear_events();
    let output = act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "hover", "backend_node_id": 32 })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["hovered"], "backendNodeId 32", "{parsed}");
    let events = driver.pointer_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(matches!(events[0], PointerEvent::Move { x: 250.0, y: 20.0, .. }), "{events:?}");
    assert!(downs(&driver).is_empty());

    // scroll puts the far element in view through the fixed scroll declaration and reports the scroll state.
    driver.clear_events();
    let output = act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "scroll", "backend_node_id": 35 })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["scrollY"], 500.0, "{parsed}");
    assert!(
        driver
            .calls("Runtime.callFunctionOn")
            .iter()
            .any(|params| { params["functionDeclaration"].as_str().is_some_and(|decl| decl.contains("scrollIntoView")) })
    );

    // checkbox fill with checked:true clicks it once (fake page toggles) and reports the state.
    let output = act.call(ctx(browser.clone()), json!({ "tab": 23, "action": "fill", "backend_node_id": 36, "checked": true })).await.unwrap();
    let parsed: Value = serde_json::from_str(&text_of(&output)).unwrap();
    assert_eq!(parsed["checked"], true, "{parsed}");
    assert!(driver.checked_value(36));
}

#[tokio::test]
async fn act_refuses_unknown_stale_detached_and_mismatched_targets() {
    let (act, ax) = act_and_ax_tools();
    let driver = act_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");

    // No ax_snapshot has run for tab 24: ref lookup fails before any dispatch.
    let err = act.call(ctx(browser.clone()), json!({ "tab": 24, "action": "click", "ref": "e1" })).await.unwrap_err().to_string();
    assert!(err.contains("Unknown ax ref") && err.contains("ax_snapshot"), "{err}");
    assert!(driver.pointer_events().is_empty());

    let nodes = snapshot_nodes(&ax, &browser, 25).await;
    let first = node_ref(&nodes, 31);
    // A ref the last snapshot never minted.
    let err = act.call(ctx(browser.clone()), json!({ "tab": 25, "action": "click", "ref": "e9999" })).await.unwrap_err().to_string();
    assert!(err.contains("Unknown ax ref e9999"), "{err}");
    // Ref and backend id disagreeing: refused, nothing dispatched.
    let err = act.call(ctx(browser.clone()), json!({ "tab": 25, "action": "click", "ref": first, "backend_node_id": 32 })).await.unwrap_err().to_string();
    assert!(err.contains("disagree"), "{err}");
    // Bad ref shape (a CSS/name-derived target is not a ref).
    let err = act.call(ctx(browser.clone()), json!({ "tab": 25, "action": "click", "ref": "#save-btn" })).await.unwrap_err().to_string();
    assert!(err.contains("ax_snapshot ref"), "{err}");
    assert!(driver.pointer_events().is_empty());

    // Detached between snapshot and act: DOM.describeNode recheck fails, nothing dispatched.
    driver.detach(31);
    let err = act.call(ctx(browser.clone()), json!({ "tab": 25, "action": "click", "ref": first })).await.unwrap_err().to_string();
    assert!(err.contains("stale or detached"), "{err}");
    assert!(driver.pointer_events().is_empty());

    // Navigation retires the cache: the same ref is stale after the document changes, then unknown.
    let nodes = snapshot_nodes(&ax, &browser, 26).await;
    let ref26 = node_ref(&nodes, 32);
    driver.navigate_elsewhere();
    let err = act.call(ctx(browser.clone()), json!({ "tab": 26, "action": "click", "ref": ref26 })).await.unwrap_err().to_string();
    assert!(err.contains("stale") && err.contains("ax_snapshot"), "{err}");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 26, "action": "click", "ref": ref26 })).await.unwrap_err().to_string();
    assert!(err.contains("Unknown ax ref"), "{err}");
    assert!(driver.pointer_events().is_empty());
}

#[tokio::test]
async fn act_validation_and_guards_have_no_side_effects() {
    let (act, ax) = act_and_ax_tools();
    let driver = act_driver();
    let browser = FakeBrowser::new(driver.clone(), "continued");
    let _ = snapshot_nodes(&ax, &browser, 27).await;

    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "explode", "backend_node_id": 31 })).await.unwrap_err().to_string();
    assert!(err.contains("Unknown act action"), "{err}");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click" })).await.unwrap_err().to_string();
    assert!(err.contains("needs a target"), "{err}");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "selector": "#b2", "backend_node_id": 31 })).await.unwrap_err().to_string();
    assert!(err.contains("does not take a `selector`"), "{err}");
    let err = act
        .call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "expression": "document.title", "backend_node_id": 31 }))
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("`expression`"), "{err}");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "x": 10, "y": 20, "backend_node_id": 31 })).await.unwrap_err().to_string();
    assert!(err.contains("x/y"), "{err}");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "press", "backend_node_id": 33, "key": "NoSuchKey" })).await.unwrap_err().to_string();
    assert!(err.contains("Unknown key"), "{err}");
    assert!(driver.pointer_events().is_empty() && driver.key_events().is_empty(), "validation failures dispatch nothing");

    // Disabled target: refused without force, clickable with it.
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "backend_node_id": 38 })).await.unwrap_err().to_string();
    assert!(err.contains("is disabled"), "{err}");
    assert!(driver.pointer_events().is_empty());
    act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "backend_node_id": 38, "force": true })).await.unwrap();
    assert_eq!(downs(&driver), vec![(450.0, 20.0, MouseButton::Left, 1, 0)]);

    // No visible box (info exists, no box): even force cannot click it, and nothing is sent.
    driver.clear_events();
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "backend_node_id": 37, "force": true })).await.unwrap_err().to_string();
    assert!(err.contains("no visible box"), "{err}");
    assert!(driver.pointer_events().is_empty());

    // Read-only tab: check_input refuses before any CDP dispatch.
    let browser = FakeBrowser::new(driver.clone(), "continued");
    browser.set_read_only(true);
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "backend_node_id": 31 })).await.unwrap_err().to_string();
    assert!(err.contains("read-only"), "{err}");
    assert!(driver.pointer_events().is_empty());

    // Lease denied for the granular name: act checks the lease as its sub-action.
    let browser = FakeBrowser::new(driver.clone(), "continued");
    browser.deny_lease_for("click");
    let err = act.call(ctx(browser.clone()), json!({ "tab": 27, "action": "click", "backend_node_id": 31 })).await.unwrap_err().to_string();
    assert!(err.contains("leased"), "{err}");
    assert_eq!(browser.lease_checks(), vec!["click".to_string()]);
    assert!(driver.pointer_events().is_empty());
}
