//! The nested-execute gate: the check `execute`'s host runs before every inner tool call
//! (`browse-script/src/host.rs:386`, `ctx.browser.check_lease`) refuses a tab under a human
//! lease, keeps sibling Raptors and the human-control bookkeeping tools usable, and restores
//! the tab when the lease is released.
//!
//! Running the whole `execute` tool here would need `browse-script` as a dev-dependency of
//! `browse-relay` (only the `browse` binary links it, `browse/src/relay.rs:512`); this test
//! drives the exact seam that host calls, against the real relay and headless Chrome.
//! Needs Chrome (headless, own profile); skips without it.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, ensure};
use browse_core::{Browser, Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";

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

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-nested-gate-{}-{nanos}", std::process::id()))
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
        .map_err(|(status, message)| anyhow::anyhow!("the relay refused {name}: {status} {message}"))
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

/// A one-page HTTP fixture on loopback, served by a plain thread.
fn fixture(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
                let (status, page) = if path == "/" { ("200 OK", body) } else { ("404 Not Found", "<title>no</title>") };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    format!("http://127.0.0.1:{port}")
}

const FIXTURE: &str = "<!doctype html><html><head><title>Nested Gate Fixture</title></head><body><h1>nested</h1><button id=b>press</button></body></html>";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nested_execute_inner_calls_are_refused_on_the_paused_raptor_only() -> anyhow::Result<()> {
    if !chrome_available() {
        eprintln!("skipping: no Chrome for a real Raptor");
        return Ok(());
    }
    let root = scratch_dir();
    let _scratch = Scratch(root.clone());
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    let handle = start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();

    let origin = fixture(FIXTURE);
    let a = call_json(&relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": "r-nested-a", "allowedOrigins": [origin] })).await?;
    let b = call_json(&relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": "r-nested-b", "allowedOrigins": [origin] })).await?;
    let tab_a = a["tab"].as_i64().expect("A's tab");
    let tab_b = b["tab"].as_i64().expect("B's tab");
    let browser = handle.browser();

    // Before any lease the inner seam allows the call (the sibling proof needs no lease).
    browser.check_lease("eval", tab_a).await?;

    let requested = call_json(&relay, "human_control", json!({ "action": "request", "tab": tab_a, "challenge_kind": "captcha" })).await?;
    let challenge = requested["challenge_id"].as_str().expect("challenge id").to_string();
    ensure!(requested["agent_paused"] == true, "{requested}");

    // Every page tool a script could run on A is refused at the inner seam, before the tool.
    for tool in ["eval", "ax_snapshot", "act", "click", "fill", "navigate", "snapshot"] {
        let refused = browser.check_lease(tool, tab_a).await;
        let message = refused.as_ref().err().map(|error| format!("{error:#}")).unwrap_or_default();
        ensure!(message.contains("paused_for_human"), "{tool} must be refused paused_for_human: {refused:?}");
    }
    // The sibling Raptor is not paused by A's lease.
    browser.check_lease("eval", tab_b).await.context("B keeps working while A is paused")?;
    // The human-control bookkeeping surface stays reachable (the dispatch allowlist's twin).
    for tool in ["human_control", "tabs", "status", "lease", "destroy_raptor"] {
        browser.check_lease(tool, tab_a).await.with_context(|| format!("{tool} stays allowed on the paused tab"))?;
    }

    let released = call_json(&relay, "human_control", json!({ "action": "release", "challenge_id": challenge })).await?;
    ensure!(released["agent_paused"] == false, "{released}");
    browser.check_lease("eval", tab_a).await.context("after release the inner seam allows A again")?;

    call_json(&relay, "destroy_raptor", json!({ "raptor_id": "r-nested-a" })).await?;
    call_json(&relay, "destroy_raptor", json!({ "raptor_id": "r-nested-b" })).await?;
    handle.stop();
    Ok(())
}
