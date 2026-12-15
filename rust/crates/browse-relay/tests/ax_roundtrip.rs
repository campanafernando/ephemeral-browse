//! Round-trip of every actionable AX node on real headless Chrome (P3-10): a loopback fixture of ~58
//! planned actionable elements across every interactive AX role, then per node a fresh snapshot, `act` by
//! ref+backend_node_id, a DOM check that the correct element received it, and a re-snapshot proving the
//! backend id (and checked state where AX emits it) is still consistent.
//!
//! Denominator (honest, fixed before acting): nodes of the first `ax_snapshot` (`mode:"ax"`,
//! `interactive:true`) whose role is interactive, with a `backend_node_id`, not `disabled`, with a
//! non-empty bounds box intersecting the initial viewport. Planned elements missing from that set are
//! added to the denominator as failures, tracked-but-unmatched denominator nodes fail too, and the test
//! asserts successes/denominator >= 95%. Exclusion counts and a per-role table are printed.
//!
//! With no Chrome found anywhere the test skips; when `OPENCODE_BROWSER_CHROME` is set (or the pinned
//! container Chrome is there) a launch failure panics, so a broken driver never passes quietly.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const SCENARIO_LIMIT: Duration = Duration::from_secs(600);
/// The interactive AX roles of `rowse.rs` (`AX_INTERACTIVE_ROLES`), replicated for the denominator.
const INTERACTIVE_ROLES: &[&str] = &[
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "option",
];

#[derive(Clone, Debug)]
enum PlanKind {
    Click,
    Fill(String),
    Select(String),
    PressArrowRight,
}

#[derive(Clone, Debug)]
enum Verify {
    Hits,
    DomChecked(bool),
    AriaChecked(bool),
    AriaSelected(bool),
    Value(String),
    SelectedValue(String),
    SliderStep {
        step: i64,
    },
    /// The listbox container: a click at its centre lands on exactly one option, so after the four
    /// option clicks the total hits across options is 5 with exactly one option selected.
    ListboxTotalHits,
}

#[derive(Clone, Debug)]
struct PlanItem {
    id: String,
    role: &'static str,
    name: String,
    kind: PlanKind,
    verify: Verify,
    expect_checked: Option<bool>,
}

/// Builds the fixture page and the plan from the same loops, so ids/names/roles cannot drift apart.
/// Handlers never hide, remove or navigate: they only record hits and flip checked/selected state, so
/// every planned element stays actionable for its whole turn (a round-trip harness, not a UX flow).
fn build_fixture() -> (String, Vec<PlanItem>) {
    let mut html = String::from(
        "<!doctype html><html><head><title>AX Roundtrip</title><style>\
         html{font-size:12px}body{margin:4px;font-family:sans-serif}\
         input,select,textarea{height:20px;font-size:12px;box-sizing:border-box}textarea{height:20px;resize:none}\
         button,a{font-size:12px}.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:2px 8px;align-items:center}\
         [role=\"menuitem\"],[role=\"menuitemcheckbox\"],[role=\"menuitemradio\"],[role=\"option\"]{border:1px solid #999;padding:1px 4px;min-height:16px}\
         ul{margin:0;padding:0;list-style:none}h1{font-size:14px;margin:2px 0}\
         </style></head><body><h1>AX roundtrip fixture</h1><output id=\"out\">-</output><div class=\"grid\">",
    );
    let mut plan: Vec<PlanItem> = Vec::new();
    let push = |html: &mut String, plan: &mut Vec<PlanItem>, fragment: String, item: PlanItem| {
        html.push_str(&fragment);
        plan.push(item);
    };

    for index in 1..=10 {
        let id = format!("btn-{index:02}");
        let name = format!("Btn {index:02}");
        let item = PlanItem { id: id.clone(), role: "button", name: name.clone(), kind: PlanKind::Click, verify: Verify::Hits, expect_checked: None };
        push(&mut html, &mut plan, format!("<button id=\"{id}\" data-hit>{name}</button>"), item);
    }
    for index in 1..=2 {
        let id = format!("btn-same-{index}");
        let item = PlanItem { id: id.clone(), role: "button", name: "Same".into(), kind: PlanKind::Click, verify: Verify::Hits, expect_checked: None };
        push(&mut html, &mut plan, format!("<button id=\"{id}\" data-hit>Same</button>"), item);
    }
    for index in 1..=6 {
        let id = format!("link-{index:02}");
        let name = format!("Link {index:02}");
        let item = PlanItem { id: id.clone(), role: "link", name: name.clone(), kind: PlanKind::Click, verify: Verify::Hits, expect_checked: None };
        push(&mut html, &mut plan, format!("<a id=\"{id}\" href=\"#{id}\" data-hit>{name}</a>"), item);
    }
    for index in 1..=3 {
        let id = format!("text-{index:02}");
        let name = format!("Text {index:02}");
        let sent = format!("RT-TEXT-{index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "textbox",
            name: name.clone(),
            kind: PlanKind::Fill(sent.clone()),
            verify: Verify::Value(sent),
            expect_checked: None,
        };
        push(&mut html, &mut plan, format!("<input id=\"{id}\" aria-label=\"{name}\">"), item);
    }
    for index in 1..=2 {
        let id = format!("notes-{index:02}");
        let name = format!("Notes {index:02}");
        let sent = format!("RT-NOTES-{index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "textbox",
            name: name.clone(),
            kind: PlanKind::Fill(sent.clone()),
            verify: Verify::Value(sent),
            expect_checked: None,
        };
        push(&mut html, &mut plan, format!("<textarea id=\"{id}\" aria-label=\"{name}\" rows=\"1\"></textarea>"), item);
    }
    for index in 1..=2 {
        let id = format!("search-{index:02}");
        let name = format!("Search {index:02}");
        let sent = format!("RT-SEARCH-{index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "searchbox",
            name: name.clone(),
            kind: PlanKind::Fill(sent.clone()),
            verify: Verify::Value(sent),
            expect_checked: None,
        };
        push(&mut html, &mut plan, format!("<input id=\"{id}\" type=\"search\" aria-label=\"{name}\">"), item);
    }
    for (index, sent) in [(1, "42"), (2, "73")] {
        let id = format!("spin-{index:02}");
        let name = format!("Spin {index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "spinbutton",
            name: name.clone(),
            kind: PlanKind::Fill(sent.into()),
            verify: Verify::Value(sent.into()),
            expect_checked: None,
        };
        push(&mut html, &mut plan, format!("<input id=\"{id}\" type=\"number\" aria-label=\"{name}\" min=\"0\" max=\"100\">"), item);
    }
    for (index, initial, step) in [(1, 50, 1), (2, 10, 5)] {
        let id = format!("slider-{index:02}");
        let name = format!("Slider {index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "slider",
            name: name.clone(),
            kind: PlanKind::PressArrowRight,
            verify: Verify::SliderStep { step },
            expect_checked: None,
        };
        push(
            &mut html,
            &mut plan,
            format!("<input id=\"{id}\" type=\"range\" aria-label=\"{name}\" min=\"0\" max=\"100\" step=\"{step}\" value=\"{initial}\">"),
            item,
        );
    }
    for index in 1..=4 {
        let id = format!("check-{index:02}");
        let name = format!("Check {index:02}");
        let checked = index == 3;
        let item = PlanItem {
            id: id.clone(),
            role: "checkbox",
            name: name.clone(),
            kind: PlanKind::Click,
            verify: Verify::DomChecked(!checked),
            expect_checked: Some(!checked),
        };
        let attr = if checked { " checked" } else { "" };
        push(&mut html, &mut plan, format!("<input id=\"{id}\" type=\"checkbox\" aria-label=\"{name}\" data-hit{attr}>"), item);
    }
    for (index, group) in [(1, "rg-a"), (2, "rg-a"), (3, "rg-b"), (4, "rg-b")] {
        let id = format!("radio-{index:02}");
        let name = format!("Radio {index:02}");
        let item =
            PlanItem { id: id.clone(), role: "radio", name: name.clone(), kind: PlanKind::Click, verify: Verify::DomChecked(true), expect_checked: Some(true) };
        push(&mut html, &mut plan, format!("<input id=\"{id}\" type=\"radio\" name=\"{group}\" aria-label=\"{name}\" data-hit>"), item);
    }
    for index in 1..=3 {
        let id = format!("combo-{index:02}");
        let name = format!("Combo {index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "combobox",
            name: name.clone(),
            kind: PlanKind::Select("v2".into()),
            verify: Verify::SelectedValue("v2".into()),
            expect_checked: None,
        };
        push(
            &mut html,
            &mut plan,
            format!(
                "<select id=\"{id}\" aria-label=\"{name}\" data-hit><option value=\"v1\">One</option><option value=\"v2\">Two</option><option value=\"v3\">Three</option></select>"
            ),
            item,
        );
    }
    for index in 1..=3 {
        let id = format!("switch-{index:02}");
        let name = format!("Switch {index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "switch",
            name: name.clone(),
            kind: PlanKind::Click,
            verify: Verify::AriaChecked(true),
            expect_checked: Some(true),
        };
        push(
            &mut html,
            &mut plan,
            format!("<button id=\"{id}\" type=\"button\" role=\"switch\" aria-checked=\"false\" class=\"rt-switch\">{name}</button>"),
            item,
        );
    }

    html.push_str("</div><div role=\"tablist\" aria-label=\"Tabs\" class=\"grid\">");
    for index in 1..=3 {
        let id = format!("tab-{index:02}");
        let name = format!("Tab {index:02}");
        let item =
            PlanItem { id: id.clone(), role: "tab", name: name.clone(), kind: PlanKind::Click, verify: Verify::AriaSelected(true), expect_checked: None };
        let selected = index == 1;
        push(&mut html, &mut plan, format!("<button id=\"{id}\" role=\"tab\" aria-selected=\"{selected}\" data-hit>{name}</button>"), item);
    }
    html.push_str("</div><div role=\"menu\" aria-label=\"Menu\">");
    for index in 1..=3 {
        let id = format!("menu-{index:02}");
        let name = format!("Menu {index:02}");
        let item = PlanItem { id: id.clone(), role: "menuitem", name: name.clone(), kind: PlanKind::Click, verify: Verify::Hits, expect_checked: None };
        push(&mut html, &mut plan, format!("<div id=\"{id}\" role=\"menuitem\" tabindex=\"0\" data-hit>{name}</div>"), item);
    }
    for index in 1..=2 {
        let id = format!("menucheck-{index:02}");
        let name = format!("Menu check {index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "menuitemcheckbox",
            name: name.clone(),
            kind: PlanKind::Click,
            verify: Verify::AriaChecked(true),
            expect_checked: Some(true),
        };
        push(&mut html, &mut plan, format!("<div id=\"{id}\" role=\"menuitemcheckbox\" tabindex=\"0\" aria-checked=\"false\" data-hit>{name}</div>"), item);
    }
    for index in 1..=2 {
        let id = format!("menuradio-{index:02}");
        let name = format!("Menu radio {index:02}");
        let item = PlanItem {
            id: id.clone(),
            role: "menuitemradio",
            name: name.clone(),
            kind: PlanKind::Click,
            verify: Verify::AriaChecked(true),
            expect_checked: Some(true),
        };
        push(
            &mut html,
            &mut plan,
            format!("<div id=\"{id}\" role=\"menuitemradio\" tabindex=\"0\" aria-checked=\"false\" data-group=\"mr\" data-hit>{name}</div>"),
            item,
        );
    }
    html.push_str("<ul id=\"custom-list\" role=\"listbox\" aria-label=\"Custom list\">");
    for index in 1..=4 {
        let id = format!("opt-{index:02}");
        let name = format!("Opt {index:02}");
        let item =
            PlanItem { id: id.clone(), role: "option", name: name.clone(), kind: PlanKind::Click, verify: Verify::AriaSelected(true), expect_checked: None };
        push(&mut html, &mut plan, format!("<li id=\"{id}\" role=\"option\" tabindex=\"0\" aria-selected=\"false\" data-hit>{name}</li>"), item);
    }
    // The container itself is an interactive role with a backend id, so it is planned and counted too:
    // clicked last, its centre point lands on whichever option sits there.
    let listbox_item = PlanItem {
        id: "custom-list".into(),
        role: "listbox",
        name: "Custom list".into(),
        kind: PlanKind::Click,
        verify: Verify::ListboxTotalHits,
        expect_checked: None,
    };
    push(&mut html, &mut plan, String::new(), listbox_item);
    html.push_str(
        "</ul><script>\
         var out = document.getElementById('out');\
         function hit(el) { el.dataset.hits = String(Number(el.dataset.hits || 0) + 1); out.textContent = el.id; }\
         document.querySelectorAll('[data-hit]').forEach(function(el) {\
           el.addEventListener('click', function(ev) { hit(el); if (el.tagName === 'A') ev.preventDefault(); });\
           el.addEventListener('change', function() { if (el.tagName === 'SELECT') hit(el); });\
         });\
         document.querySelectorAll('.rt-switch').forEach(function(el) {\
           el.addEventListener('click', function() { el.setAttribute('aria-checked', el.getAttribute('aria-checked') === 'true' ? 'false' : 'true'); hit(el); });\
         });\
         document.querySelectorAll('[role=\"tab\"]').forEach(function(el) {\
           el.addEventListener('click', function() { document.querySelectorAll('[role=\"tab\"]').forEach(function(t) { t.setAttribute('aria-selected', 'false'); }); el.setAttribute('aria-selected', 'true'); });\
         });\
         document.querySelectorAll('[role=\"menuitemcheckbox\"]').forEach(function(el) {\
           el.addEventListener('click', function() { el.setAttribute('aria-checked', el.getAttribute('aria-checked') === 'true' ? 'false' : 'true'); });\
         });\
         document.querySelectorAll('[role=\"menuitemradio\"]').forEach(function(el) {\
           el.addEventListener('click', function() { document.querySelectorAll('[role=\"menuitemradio\"]').forEach(function(t) { t.setAttribute('aria-checked', 'false'); }); el.setAttribute('aria-checked', 'true'); });\
         });\
         document.querySelectorAll('[role=\"option\"]').forEach(function(el) {\
           el.addEventListener('click', function() { document.querySelectorAll('[role=\"option\"]').forEach(function(t) { t.setAttribute('aria-selected', 'false'); }); el.setAttribute('aria-selected', 'true'); });\
         });\
         </script></body></html>",
    );
    (html, plan)
}

fn chrome_available() -> bool {
    if std::env::var_os("OPENCODE_BROWSER_CHROME").is_some() {
        return true;
    }
    if Path::new(CONTAINER_CHROME).is_file() {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| ["google-chrome", "chromium", "chromium-browser", "chrome"].iter().any(|name| dir.join(name).is_file()))
}

struct Fixture {
    origin: String,
}

fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    let (page, _plan) = build_fixture();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let page = page.clone();
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
                let body = if path == "/" { page.as_str() } else { "<!doctype html><html><body><h1>Not found</h1></body></html>" };
                let status = if path == "/" { "200 OK" } else { "404 Not Found" };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Fixture { origin: format!("http://127.0.0.1:{port}") }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-ax-roundtrip-{}-{nanos}", std::process::id()))
}

fn text_of(output: &ToolOutput) -> String {
    output
        .content
        .iter()
        .filter_map(|content| match content {
            Content::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn relay_call(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<ToolOutput> {
    call_tool(relay, ToolCallRequest { name: name.to_string(), arguments }, None)
        .await
        .map_err(|(status, message)| anyhow!("the relay refused {name}: {status} {message}"))
}

async fn call_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let text = call_text(relay, name, arguments).await?;
    serde_json::from_str::<Value>(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

async fn call_err(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match relay_call(relay, name, arguments).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(output.is_error, "{name} was expected to fail, but it returned: {text}");
            Ok(text)
        }
        Err(error) => Ok(error.to_string()),
    }
}

fn record(spawned: &Mutex<Vec<i64>>, tab: i64) {
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
}

async fn eval_text(relay: &Arc<Relay>, tab: i64, expression: &str) -> anyhow::Result<String> {
    let value = call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": expression })).await?;
    let inner = value.get("value").cloned().unwrap_or(value);
    Ok(match inner {
        Value::String(text) => text,
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

async fn snapshot_nodes(relay: &Arc<Relay>, tab: i64) -> anyhow::Result<Vec<Value>> {
    let ax = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax", "interactive": true, "maxItems": 1000, "maxTokens": 20000 })).await?;
    ensure!(ax["truncated"] != true, "the interactive snapshot truncated: {ax}");
    Ok(ax["nodes"].as_array().context("ax nodes")?.clone())
}

/// Whether a node is in the round-trip denominator: interactive role, backend id, not disabled, and a
/// non-empty bounds box intersecting the viewport (`vw` x `vh`, measured before the first snapshot).
fn in_denominator(node: &Value, vw: f64, vh: f64) -> bool {
    let role = node["role"].as_str().unwrap_or_default();
    if !INTERACTIVE_ROLES.contains(&role) || node["backend_node_id"].as_i64().is_none() {
        return false;
    }
    if node["state"].as_array().is_some_and(|state| state.iter().any(|flag| flag == "disabled")) {
        return false;
    }
    let bounds = &node["bounds"];
    let (x, y, w, h) = (
        bounds["x"].as_f64().unwrap_or(-1.0),
        bounds["y"].as_f64().unwrap_or(-1.0),
        bounds["width"].as_f64().unwrap_or(0.0),
        bounds["height"].as_f64().unwrap_or(0.0),
    );
    w > 0.0 && h > 0.0 && x < vw && y < vh && x + w > 0.0 && y + h > 0.0
}

/// The `nth` node with this role+name (document order), the only way to tell the two "Same" buttons apart.
fn node_by_key<'a>(nodes: &'a [Value], role: &str, name: &str, nth: usize) -> Option<&'a Value> {
    nodes.iter().filter(|node| node["role"] == role && node["name"] == name).nth(nth)
}

/// Occurrence index of each plan item among same role+name items, in plan (document) order.
fn occurrences(plan: &[PlanItem]) -> Vec<(String, usize)> {
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    plan.iter()
        .map(|item| {
            let key = (item.role.to_string(), item.name.clone());
            let nth = seen.get(&key).copied().unwrap_or(0);
            seen.insert(key, nth + 1);
            (item.id.clone(), nth)
        })
        .collect()
}

fn el_expr(item: &PlanItem, probe: &str) -> String {
    format!("(function(){{var e=document.getElementById({:?});return {probe};}})()", item.id)
}

async fn verify_dom(relay: &Arc<Relay>, tab: i64, item: &PlanItem, slider_before: Option<i64>) -> anyhow::Result<String> {
    let got = match &item.verify {
        Verify::Hits => eval_text(relay, tab, &el_expr(item, "String(e.dataset.hits||0)")).await?,
        Verify::DomChecked(expected) => {
            let raw = eval_text(relay, tab, &el_expr(item, "String(e.checked)+':'+String(e.dataset.hits||0)")).await?;
            filter_checked(item, *expected, &raw)
        }
        Verify::AriaChecked(expected) => {
            let raw = eval_text(relay, tab, &el_expr(item, "String(e.getAttribute('aria-checked'))+':'+String(e.dataset.hits||0)")).await?;
            filter_checked(item, *expected, &raw)
        }
        Verify::AriaSelected(expected) => {
            let raw = eval_text(relay, tab, &el_expr(item, "String(e.getAttribute('aria-selected'))+':'+String(e.dataset.hits||0)")).await?;
            filter_checked(item, *expected, &raw)
        }
        Verify::Value(expected) => {
            let raw = eval_text(relay, tab, &el_expr(item, "String(e.value)")).await?;
            if raw == *expected { raw } else { format!("value={raw:?} expected={expected:?}") }
        }
        Verify::SelectedValue(expected) => {
            let raw = eval_text(relay, tab, &el_expr(item, "String(e.value)+':'+String(e.dataset.hits||0)")).await?;
            if raw == format!("{expected}:1") { raw } else { format!("selected={raw:?} expected={expected:?}:1") }
        }
        Verify::SliderStep { step } => {
            let raw = eval_text(relay, tab, &el_expr(item, "String(e.value)")).await?;
            let want = slider_before.unwrap_or(0) + step;
            if raw.parse::<i64>().ok() == Some(want) { raw } else { format!("value={raw:?} expected={want}") }
        }
        Verify::ListboxTotalHits => {
            eval_text(
                relay,
                tab,
                "(function(){var o=document.querySelectorAll('[role=\"option\"]');var h=0,s=0;o.forEach(function(x){h+=Number(x.dataset.hits||0);if(x.getAttribute('aria-selected')==='true')s++;});return h+':'+s;})()",
            )
            .await?
        }
    };
    let ok = match &item.verify {
        Verify::Hits => got == "1",
        Verify::DomChecked(_) | Verify::AriaChecked(_) | Verify::AriaSelected(_) => got.ends_with(":1") && !got.starts_with("MISMATCH"),
        Verify::Value(_) => !got.starts_with("value="),
        Verify::SelectedValue(_) => !got.starts_with("selected="),
        Verify::SliderStep { .. } => !got.starts_with("value="),
        Verify::ListboxTotalHits => got == "5:1",
    };
    ensure!(ok, "DOM check for {} gave {got}", item.id);
    Ok(got)
}

fn filter_checked(item: &PlanItem, expected: bool, raw: &str) -> String {
    let want = format!("{}:1", if expected { "true" } else { "false" });
    if raw == want { raw.to_string() } else { format!("MISMATCH got={raw} want={want} id={}", item.id) }
}

#[derive(Default)]
struct RoleStats {
    total: usize,
    ok: usize,
}

async fn scenario(relay: &Arc<Relay>, origin: &str, spawned: &Mutex<Vec<i64>>) -> anyhow::Result<()> {
    let (_page, plan) = build_fixture();
    let occ: HashMap<String, usize> = occurrences(&plan).into_iter().collect();
    ensure!((40..=60).contains(&plan.len()), "the fixture plans 40-60 actionable nodes, got {}", plan.len());

    let spawn = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/"),
            "id": "r-roundtrip-1",
            "allowedOrigins": [origin],
            "flank": { "viewport": { "width": 1280, "height": 1000 } },
        }),
    )
    .await?;
    let tab = spawn["tab"].as_i64().context("spawn_raptor must return a numeric tab")?;
    record(spawned, tab);

    let vw: f64 = eval_text(relay, tab, "String(window.innerWidth)").await?.parse().unwrap_or(1280.0);
    let vh: f64 = eval_text(relay, tab, "String(window.innerHeight)").await?.parse().unwrap_or(1000.0);
    eprintln!("ax_roundtrip: viewport={vw}x{vh} planned={}", plan.len());

    // First snapshot fixes the denominator before anything is acted on.
    let first = snapshot_nodes(relay, tab).await?;
    let mut excluded_no_backend = 0usize;
    let mut excluded_disabled = 0usize;
    let mut excluded_no_box = 0usize;
    let mut excluded_outside = 0usize;
    let mut denominator_nodes: Vec<Value> = Vec::new();
    for node in &first {
        let role = node["role"].as_str().unwrap_or_default();
        if !INTERACTIVE_ROLES.contains(&role) {
            continue;
        }
        if node["backend_node_id"].as_i64().is_none() {
            excluded_no_backend += 1;
            eprintln!("ax_roundtrip excluded(no_backend) role={} name={:?}", node["role"], node["name"]);
            continue;
        }
        if node["state"].as_array().is_some_and(|state| state.iter().any(|flag| flag == "disabled")) {
            excluded_disabled += 1;
            eprintln!("ax_roundtrip excluded(disabled) role={} name={:?}", node["role"], node["name"]);
            continue;
        }
        let (w, h) = (node["bounds"]["width"].as_f64().unwrap_or(0.0), node["bounds"]["height"].as_f64().unwrap_or(0.0));
        if w <= 0.0 || h <= 0.0 {
            excluded_no_box += 1;
            eprintln!("ax_roundtrip excluded(no_box) role={} name={:?} backend={}", node["role"], node["name"], node["backend_node_id"]);
            continue;
        }
        if !in_denominator(node, vw, vh) {
            excluded_outside += 1;
            eprintln!("ax_roundtrip excluded(outside_viewport) role={} name={:?} bounds={:?}", node["role"], node["name"], node["bounds"]);
            continue;
        }
        denominator_nodes.push(node.clone());
    }
    eprintln!(
        "ax_roundtrip denominator: discovered={} planned={} excluded_no_backend={excluded_no_backend} excluded_disabled={excluded_disabled} excluded_no_box={excluded_no_box} excluded_outside_viewport={excluded_outside}",
        denominator_nodes.len(),
        plan.len()
    );
    for node in &denominator_nodes {
        eprintln!(
            "  denom role={} name={:?} backend={} ref={} state={:?} bounds={:?}",
            node["role"], node["name"], node["backend_node_id"], node["ref"], node["state"], node["bounds"]
        );
    }

    let mut failures: Vec<String> = Vec::new();
    let mut stats: BTreeMap<String, RoleStats> = BTreeMap::new();
    let mut matched_ids: HashSet<String> = HashSet::new();
    let mut successes = 0usize;

    for (index, item) in plan.iter().enumerate() {
        let nth = occ.get(&item.id).copied().unwrap_or(0);
        let stat = stats.entry(item.role.to_string()).or_default();
        stat.total += 1;

        // Fresh snapshot for this item's act (refs are per-snapshot).
        let pre = snapshot_nodes(relay, tab).await?;
        let Some(node) = node_by_key(&pre, item.role, &item.name, nth).filter(|found| in_denominator(found, vw, vh)) else {
            failures.push(format!("{} ({}/{}) planned node absent from denominator snapshot", item.id, item.role, item.name));
            eprintln!("ax_roundtrip FAIL {} absent-from-denominator", item.id);
            continue;
        };
        matched_ids.insert(item.id.clone());
        let (reference, backend) = (node["ref"].as_str().unwrap_or_default().to_string(), node["backend_node_id"].as_i64().unwrap_or_default());
        ensure!(!reference.is_empty() && backend > 0, "node identity for {}: {node}", item.id);
        let next = plan.get(index + 1);
        let next_before = next.and_then(|next_item| {
            let next_nth = occ.get(&next_item.id).copied().unwrap_or(0);
            node_by_key(&pre, next_item.role, &next_item.name, next_nth).and_then(|found| found["backend_node_id"].as_i64())
        });

        let attempt: anyhow::Result<String> = async {
            // Sibling field guard for fills: a neighbouring fill target must not change.
            let sibling_guard = match &item.kind {
                PlanKind::Fill(_) => {
                    let sibling = plan.iter().skip(index + 1).find(|candidate| matches!(candidate.kind, PlanKind::Fill(_)));
                    match sibling {
                        Some(sibling) => Some((sibling.id.clone(), eval_text(relay, tab, &el_expr(sibling, "String(e.value)")).await?)),
                        None => None,
                    }
                }
                _ => None,
            };
            let slider_before = match &item.kind {
                PlanKind::PressArrowRight => Some(eval_text(relay, tab, &el_expr(item, "String(e.value)")).await?.parse::<i64>().unwrap_or(0)),
                _ => None,
            };
            let args = match &item.kind {
                PlanKind::Click => json!({ "tab": tab, "action": "click", "ref": reference, "backend_node_id": backend }),
                PlanKind::Fill(text) => json!({ "tab": tab, "action": "fill", "ref": reference, "backend_node_id": backend, "text": text }),
                PlanKind::Select(value) => json!({ "tab": tab, "action": "select", "ref": reference, "backend_node_id": backend, "values": [value] }),
                PlanKind::PressArrowRight => json!({ "tab": tab, "action": "press", "ref": reference, "backend_node_id": backend, "key": "ArrowRight" }),
            };
            let result = call_json(relay, "act", args).await?;
            ensure!(result["ok"] == true && result["backend_node_id"] == backend, "act result for {}: {result}", item.id);
            if let PlanKind::Fill(text) = &item.kind {
                ensure!(!result.to_string().contains(text.as_str()), "act fill echoed its text for {}: {result}", item.id);
            }
            let dom = verify_dom(relay, tab, item, slider_before).await?;
            if let Some((sibling_id, before)) = sibling_guard {
                let sibling_item = plan.iter().find(|candidate| candidate.id == sibling_id).expect("the sibling stays in the plan");
                let after = eval_text(relay, tab, &el_expr(sibling_item, "String(e.value)")).await?;
                ensure!(after == before, "fill on {} changed sibling {} ({before:?} -> {after:?})", item.id, sibling_id);
            }
            Ok(dom)
        }
        .await;

        match attempt {
            Err(error) => {
                failures.push(format!("{} ({}/{}) act/DOM failed: {error}", item.id, item.role, item.name));
                eprintln!("ax_roundtrip FAIL {} act/dom: {error:#}", item.id);
                continue;
            }
            Ok(dom) => eprintln!("ax_roundtrip ok {} dom={dom}", item.id),
        }

        // Re-snapshot: same backend id and role/name, expected checked state where AX emits it, unique
        // backends, and the next planned sibling's backend unmoved.
        let post = snapshot_nodes(relay, tab).await?;
        let mut backends: HashSet<i64> = HashSet::new();
        let mut duplicate = None;
        for found in &post {
            if let Some(id) = found["backend_node_id"].as_i64()
                && !backends.insert(id)
            {
                duplicate = Some(id);
            }
        }
        let back = post.iter().find(|found| found["backend_node_id"].as_i64() == Some(backend));
        let next_after = next.and_then(|next_item| {
            let next_nth = occ.get(&next_item.id).copied().unwrap_or(0);
            node_by_key(&post, next_item.role, &next_item.name, next_nth).and_then(|found| found["backend_node_id"].as_i64())
        });
        let checked_ok = match item.expect_checked {
            Some(want) => back.is_some_and(|found| found["state"].as_array().is_some_and(|state| state.iter().any(|flag| flag == "checked") == want)),
            None => true,
        };
        if duplicate.is_none()
            && back.is_some_and(|found| found["role"] == item.role && found["name"] == item.name)
            && checked_ok
            && (next.is_none() || next_before == next_after || next_before.is_none())
        {
            successes += 1;
            stats.get_mut(item.role).expect("the role stat exists").ok += 1;
        } else {
            failures.push(format!(
                "{} ({}/{}) re-snapshot inconsistent: backend_present={} checked_ok={} duplicate={duplicate:?} sibling_before={next_before:?} sibling_after={next_after:?}",
                item.id,
                item.role,
                item.name,
                back.is_some(),
                checked_ok
            ));
            eprintln!("ax_roundtrip FAIL {} re-snapshot back={} checked_ok={checked_ok} dup={duplicate:?}", item.id, back.is_some());
        }
    }

    // Denominator nodes with no plan item are failures too (never silently dropped).
    let planned_keys: HashSet<(String, String)> = plan.iter().map(|item| (item.role.to_string(), item.name.clone())).collect();
    let mut unmatched = 0usize;
    for node in &denominator_nodes {
        let key = (node["role"].as_str().unwrap_or_default().to_string(), node["name"].as_str().unwrap_or_default().to_string());
        if !planned_keys.contains(&key) {
            unmatched += 1;
            failures.push(format!("unmatched denominator node {key:?} backend={}", node["backend_node_id"]));
        }
    }
    let missing_planned = plan.iter().filter(|item| !matched_ids.contains(&item.id)).count();
    // Items that matched but failed act/re-snapshot are already failures; missing planned items add to
    // the denominator only when the discovered set is smaller than the plan (no double counting).
    let denominator = denominator_nodes.len().max(plan.len()) + unmatched;
    let _ = missing_planned;

    eprintln!("ax_roundtrip table (role total ok):");
    for (role, stat) in &stats {
        eprintln!("  {role} {}/{}", stat.ok, stat.total);
    }
    eprintln!("ax_roundtrip failures ({}) unmatched_denominator={unmatched} denominator={denominator} successes={successes}", failures.len());
    for failure in &failures {
        eprintln!("  FAIL {failure}");
    }
    ensure!(denominator >= 40, "the round-trip denominator must cover at least 40 nodes, got {denominator}");
    let rate = successes as f64 / denominator as f64;
    eprintln!("ax_roundtrip rate: {successes}/{denominator} = {:.2}%", rate * 100.0);
    ensure!(rate >= 0.95, "round-trip {successes}/{denominator} ({:.2}%) is below 95%", rate * 100.0);

    let detached_probe = call_err(relay, "act", json!({ "tab": tab, "action": "click", "ref": "e9999" })).await?;
    ensure!(detached_probe.contains("Unknown ax ref"), "an unknown ref fails clearly: {detached_probe}");

    let destroyed = call_json(relay, "destroy_raptor", json!({ "tab": tab })).await?;
    ensure!(destroyed["destroyed"] == true, "{destroyed}");
    Ok(())
}

#[cfg(target_os = "linux")]
fn raptor_processes() -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return found;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains("rowse-raptor-") && !cmdline.contains("--type=") {
            found.push(pid);
        }
    }
    found
}

#[cfg(not(target_os = "linux"))]
fn raptor_processes() -> Vec<u32> {
    Vec::new()
}

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let leaked: Vec<u32> = raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
        if leaked.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Chrome processes from the test are still alive: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ax_roundtrip() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let scratch = Scratch(root.clone());
    let before: HashSet<u32> = raptor_processes().into_iter().collect();
    let fixture = fixture();
    let origin = fixture.origin.clone();

    let paths = Paths::rooted(scratch.0.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    let handle = start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario(&relay, &origin, &spawned)).await;

    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before).await;

    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the round-trip scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}
