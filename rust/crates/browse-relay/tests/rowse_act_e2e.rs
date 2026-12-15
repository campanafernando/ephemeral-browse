//! `act` end to end on real headless Chrome: a temporary relay with the Rowser tools registered explicitly and
//! a loopback fixture whose two buttons share one label, so only the ax_snapshot ref / backend id can tell
//! them apart. Proves click by ref and by backend id, fill/type/press/focus on a text field, select by label,
//! hover, scroll-into-view + click far below the fold, the selector/unknown-ref refusals, a detached node
//! failing cleanly, and a navigation retiring the ref cache.
//!
//! With no Chrome found anywhere the test skips; when `OPENCODE_BROWSER_CHROME` is set (or the container Chrome
//! is there) a launch failure panics, so a broken driver never passes quietly.

use std::collections::HashSet;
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
const SCENARIO_LIMIT: Duration = Duration::from_secs(240);

const FIXTURE_HOME: &str = concat!(
    "<!doctype html><html><head><title>Act Fixture</title></head><body>",
    "<button id=\"b1\">Same</button><button id=\"b2\">Same</button><output id=\"out\">-</output>",
    "<input id=\"name\" aria-label=\"Name\">",
    "<select id=\"color\" aria-label=\"Color\"><option value=\"r\">Red</option><option value=\"g\">Green</option><option value=\"b\" disabled>Blue</option></select>",
    "<div style=\"height:1800px\"></div><button id=\"far\">Far</button>",
    "<script>",
    "b1.onclick = () => { out.textContent = 'clicked-b1'; };",
    "b2.onclick = () => { out.textContent = 'clicked-b2'; };",
    "far.onclick = () => { out.textContent = 'clicked-far'; };",
    "b2.onmouseover = () => { out.textContent = 'hover-b2'; };",
    "color.onchange = () => { out.textContent = 'color-' + color.value; };",
    "</script></body></html>"
);
const FIXTURE_SECOND: &str =
    "<!doctype html><html><head><title>Second</title></head><body><h1>Second</h1></body></html>";
const FIXTURE_MISSING: &str = "<!doctype html><html><head><title>Not found</title></head><body><h1>Not found</h1></body></html>";

fn chrome_available() -> bool {
    if std::env::var_os("OPENCODE_BROWSER_CHROME").is_some() {
        return true;
    }
    if Path::new(CONTAINER_CHROME).is_file() {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| {
        ["google-chrome", "chromium", "chromium-browser", "chrome"]
            .iter()
            .any(|name| dir.join(name).is_file())
    })
}

struct Fixture {
    origin: String,
}

fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");
                let (status, body) = match path {
                    "/" => ("200 OK", FIXTURE_HOME),
                    "/second" => ("200 OK", FIXTURE_SECOND),
                    _ => ("404 Not Found", FIXTURE_MISSING),
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Fixture {
        origin: format!("http://127.0.0.1:{port}"),
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "browse-rowse-act-e2e-{}-{nanos}",
        std::process::id()
    ))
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

async fn relay_call(
    relay: &Arc<Relay>,
    name: &str,
    arguments: Value,
) -> anyhow::Result<ToolOutput> {
    call_tool(
        relay,
        ToolCallRequest {
            name: name.to_string(),
            arguments,
        },
        None,
    )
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
    if let Ok(value) = serde_json::from_str::<Value>(&text) {
        return Ok(value);
    }
    // Page tools (eval/navigate) may answer with pretty JSON; anything else is a scenario bug.
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

async fn call_err(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match relay_call(relay, name, arguments).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(
                output.is_error,
                "{name} was expected to fail, but it returned: {text}"
            );
            Ok(text)
        }
        Err(error) => Ok(error.to_string()),
    }
}

async fn eval_text(relay: &Arc<Relay>, tab: i64, expression: &str) -> anyhow::Result<String> {
    let value = call_json(
        relay,
        "eval",
        json!({ "tab": tab, "world": "main", "expression": expression }),
    )
    .await?;
    // The eval tool wraps a scalar in {value}; navigate-style answers are already the value.
    let inner = value.get("value").cloned().unwrap_or(value);
    Ok(match inner {
        Value::String(text) => text,
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

fn node_by(nodes: &[Value], role: &str, name: &str, skip: usize) -> anyhow::Result<Value> {
    nodes
        .iter()
        .filter(|node| node["role"] == role && node["name"] == name)
        .nth(skip)
        .cloned()
        .ok_or_else(|| anyhow!("an ax node {role} {name:?} (#{skip}) in {nodes:?}"))
}

fn record(spawned: &Mutex<Vec<i64>>, tab: i64) {
    spawned
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(tab);
}

async fn scenario(
    relay: &Arc<Relay>,
    origin: &str,
    spawned: &Mutex<Vec<i64>>,
) -> anyhow::Result<()> {
    let names: Vec<String> = relay
        .tools
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .map(|tool| tool.spec().name)
        .collect();
    ensure!(
        names.iter().any(|name| name == "act"),
        "the relay must register act: {names:?}"
    );

    let spawn = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/"),
            "id": "r-act-1",
            "allowedOrigins": [origin],
            "flank": { "viewport": { "width": 900, "height": 600 } },
        }),
    )
    .await?;
    let tab = spawn["tab"]
        .as_i64()
        .context("spawn_raptor must return a numeric tab")?;
    record(spawned, tab);

    // Snapshot: two Same buttons, the Name field, the Color select, the far button.
    let ax = call_json(
        relay,
        "ax_snapshot",
        json!({ "tab": tab, "mode": "ax", "interactive": true }),
    )
    .await?;
    let nodes = ax["nodes"].as_array().context("ax nodes")?.clone();
    let first_same = node_by(&nodes, "button", "Same", 0)?;
    let second_same = node_by(&nodes, "button", "Same", 1)?;
    ensure!(
        first_same["backend_node_id"].as_i64() != second_same["backend_node_id"].as_i64()
            && first_same["ref"] != second_same["ref"],
        "the two Same buttons are distinct nodes: {first_same} {second_same}"
    );
    let name_field = node_by(&nodes, "textbox", "Name", 0)?;
    let color_field = node_by(&nodes, "combobox", "Color", 0)?;
    let far_button = node_by(&nodes, "button", "Far", 0)?;

    // Click by ref hits the SECOND Same button (only its backend node can say so).
    let clicked = call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "click", "ref": second_same["ref"] }),
    )
    .await?;
    ensure!(
        clicked["ok"] == true && clicked["target"] == second_same["ref"],
        "{clicked}"
    );
    ensure!(
        clicked["backend_node_id"] == second_same["backend_node_id"],
        "{clicked}"
    );
    let out = eval_text(relay, tab, "out.textContent").await?;
    ensure!(
        out == "clicked-b2",
        "act by ref clicked the second Same button: {out}"
    );

    // Click by backend_node_id alone hits the first.
    let clicked = call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "click", "backend_node_id": first_same["backend_node_id"] }),
    )
    .await?;
    ensure!(
        clicked["backend_node_id"] == first_same["backend_node_id"],
        "{clicked}"
    );
    let out = eval_text(relay, tab, "out.textContent").await?;
    ensure!(
        out == "clicked-b1",
        "act by backend_node_id clicked the first Same button: {out}"
    );

    // Hover moves the pointer over the second button (its mouseover handler fires).
    let hovered = call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "hover", "ref": second_same["ref"] }),
    )
    .await?;
    ensure!(hovered["hovered"] == second_same["ref"], "{hovered}");
    let out = eval_text(relay, tab, "out.textContent").await?;
    ensure!(
        out == "hover-b2",
        "act hover reached the second Same button: {out}"
    );

    // fill replaces the field's value and never echoes it; type appends; press edits; focus lands.
    let filled = call_text(
        relay,
        "act",
        json!({ "tab": tab, "action": "fill", "ref": name_field["ref"], "text": "act-hello" }),
    )
    .await?;
    ensure!(
        !filled.contains("act-hello"),
        "act fill must never echo typed text: {filled}"
    );
    ensure!(
        eval_text(relay, tab, "document.getElementById('name').value").await? == "act-hello",
        "act fill set the field"
    );
    call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "type", "ref": name_field["ref"], "text": "!" }),
    )
    .await?;
    ensure!(
        eval_text(relay, tab, "document.getElementById('name').value").await? == "act-hello!",
        "act type appended"
    );
    call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "press", "ref": name_field["ref"], "key": "Backspace" }),
    )
    .await?;
    ensure!(
        eval_text(relay, tab, "document.getElementById('name').value").await? == "act-hello",
        "act press edited the field"
    );
    eval_text(
        relay,
        tab,
        "document.getElementById('name').blur(); 'blurred'",
    )
    .await?;
    call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "focus", "ref": name_field["ref"] }),
    )
    .await?;
    ensure!(
        eval_text(
            relay,
            tab,
            "document.activeElement && document.activeElement.id"
        )
        .await?
            == "name",
        "act focus landed on the field"
    );

    // select by label; a missing option and a disabled option fail like the granular tool.
    let selected = call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "select", "ref": color_field["ref"], "values": ["Green"] }),
    )
    .await?;
    ensure!(selected["selected"] == json!(["g"]), "{selected}");
    ensure!(
        eval_text(relay, tab, "color.value").await? == "g",
        "act select set the select"
    );
    let missing = call_err(
        relay,
        "act",
        json!({ "tab": tab, "action": "select", "ref": color_field["ref"], "values": ["Purple"] }),
    )
    .await?;
    ensure!(
        missing.contains("No option matches") && missing.contains("Red"),
        "{missing}"
    );
    let disabled = call_err(
        relay,
        "act",
        json!({ "tab": tab, "action": "select", "ref": color_field["ref"], "value": "b" }),
    )
    .await?;
    ensure!(disabled.contains("The option is disabled"), "{disabled}");

    // scroll brings the far button into view; a click after it lands.
    ensure!(
        eval_text(relay, tab, "String(window.scrollY)").await? == "0",
        "the page starts unscrolled"
    );
    let scrolled = call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "scroll", "ref": far_button["ref"] }),
    )
    .await?;
    ensure!(
        scrolled["scrollY"].as_f64().is_some_and(|y| y > 0.0),
        "{scrolled}"
    );
    ensure!(
        eval_text(relay, tab, "String(Math.round(window.scrollY))")
            .await?
            .parse::<i64>()
            .unwrap_or(0)
            > 0,
        "act scroll moved the page"
    );
    // The select onchange from before is still the last output; clicking Far overwrites it.
    call_json(
        relay,
        "act",
        json!({ "tab": tab, "action": "click", "ref": far_button["ref"] }),
    )
    .await?;
    ensure!(
        eval_text(relay, tab, "out.textContent").await? == "clicked-far",
        "act clicked the far button after scrolling"
    );

    // Refusals: a selector is never accepted, an unknown ref fails, and neither sends input.
    let refused = call_err(relay, "act", json!({ "tab": tab, "action": "click", "selector": "#b2", "backend_node_id": second_same["backend_node_id"] })).await?;
    ensure!(refused.contains("selector"), "{refused}");
    ensure!(
        eval_text(relay, tab, "out.textContent").await? == "clicked-far",
        "the refused selector act sent nothing"
    );
    let unknown = call_err(
        relay,
        "act",
        json!({ "tab": tab, "action": "click", "ref": "e9999" }),
    )
    .await?;
    ensure!(unknown.contains("Unknown ax ref"), "{unknown}");

    // Detached node: removing #b1 retires its backend id for act (clear error, no crash, page untouched).
    eval_text(
        relay,
        tab,
        "document.getElementById('b1').remove(); 'removed'",
    )
    .await?;
    let detached = call_err(
        relay,
        "act",
        json!({ "tab": tab, "action": "click", "backend_node_id": first_same["backend_node_id"] }),
    )
    .await?;
    ensure!(
        detached.contains("stale")
            || detached.contains("detached")
            || detached.contains("no visible box"),
        "a detached backend id fails clearly: {detached}"
    );
    ensure!(
        eval_text(relay, tab, "out.textContent").await? == "clicked-far",
        "the detached act sent nothing"
    );

    // Navigation retires every ref from the old document.
    call_json(
        relay,
        "navigate",
        json!({ "tab": tab, "url": format!("{origin}/second") }),
    )
    .await?;
    let stale = call_err(
        relay,
        "act",
        json!({ "tab": tab, "action": "click", "ref": second_same["ref"] }),
    )
    .await?;
    ensure!(
        stale.contains("stale") || stale.contains("Unknown ax ref"),
        "refs die with their document: {stale}"
    );
    let fresh = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax" })).await?;
    ensure!(
        fresh["nodes"]
            .as_array()
            .is_some_and(|nodes| nodes.iter().any(|node| node["role"] == "heading")),
        "a fresh snapshot works after navigation: {fresh}"
    );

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
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if cmdline.contains("--remote-debugging-port=0")
            && cmdline.contains("rowse-raptor-")
            && !cmdline.contains("--type=")
        {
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
        let leaked: Vec<u32> = raptor_processes()
            .into_iter()
            .filter(|pid| !before.contains(pid))
            .collect();
        if leaked.is_empty() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "Chrome processes from the test are still alive: {leaked:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn act_by_ref_and_backend_node_id_on_real_headless_chrome() {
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
    let options = ServeOptions {
        port: Some(0),
        paths,
        version: "0.0.0-test".into(),
        firefox: None,
        ..ServeOptions::default()
    };
    let handle = start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario(&relay, &origin, &spawned)).await;

    let recorded: Vec<i64> = spawned
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    for tab in recorded {
        let _ = call_tool(
            &relay,
            ToolCallRequest {
                name: "destroy_raptor".into(),
                arguments: json!({ "tab": tab }),
            },
            None,
        )
        .await;
    }
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before).await;

    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!(
            "the act E2E scenario didn't finish within {} s",
            SCENARIO_LIMIT.as_secs()
        ),
    }
}
