//! The `protocol_send` gate: raw CDP from the agent is refused while a human holds the tab's
//! lease, and comes back after release.
//!
//! Two proofs: the relay dispatch refuses `ax_snapshot`/`act`/`eval`/`navigate` on the paused tab
//! (a canary expression never reaches Chrome), while a sibling Raptor keeps answering; and the
//! `rowser_stream::GatedTab` wrapper refuses `protocol_send` itself, on a real Chrome driver.
//! Needs Chrome (headless, own profile); skips without it.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, ensure};
use browse_core::{Browser, Content, TabDriver, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use rowser_stream::GatedTab;
use rowser_stream::state::HumanControl;
use rowser_stream::token::{StreamKey, TokenService};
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
    std::env::temp_dir().join(format!("browse-protocol-gate-{}-{nanos}", std::process::id()))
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

async fn call_err(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match relay_call(relay, name, arguments).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(output.is_error, "{name} was expected to fail, but returned: {text}");
            Ok(text)
        }
        Err(error) => Ok(error.to_string()),
    }
}

const CANARY: &str = "CANARY-gate-never-ran";
const FIXTURE: &str = "<!doctype html><html><head><title>Gate Fixture</title></head><body><h1>gate</h1><button id=b>press</button></body></html>";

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

/// Chrome-real proof: one paused Raptor is refused for every agent tool, a sibling is not, and
/// the release restores it. The canary expression would set a DOM marker if it ever executed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn protocol_send_gate_refuses_the_paused_raptor_only_and_releases() -> anyhow::Result<()> {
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
    let a = call_json(&relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": "r-gate-a", "allowedOrigins": [origin] })).await?;
    let b = call_json(&relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": "r-gate-b", "allowedOrigins": [origin] })).await?;
    let tab_a = a["tab"].as_i64().expect("A's tab");
    let tab_b = b["tab"].as_i64().expect("B's tab");

    // Before any lease the gate changes nothing: perception and eval run.
    let plain = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "1 + 1" })).await?;
    ensure!(plain == 2, "{plain}");
    let _ax = call_json(&relay, "ax_snapshot", json!({ "tab": tab_a, "mode": "ax" })).await?;

    let requested = call_json(&relay, "human_control", json!({ "action": "request", "tab": tab_a, "challenge_kind": "captcha" })).await?;
    let challenge = requested["challenge_id"].as_str().expect("challenge id").to_string();
    ensure!(requested["agent_paused"] == true, "{requested}");

    // While A is paused every agent call on A is refused before any CDP work.
    let canary = format!("document.body.dataset.gateRan = '{CANARY}'; '{CANARY}'");
    for (tool, args) in [
        ("eval", json!({ "tab": tab_a, "world": "main", "expression": canary })),
        ("ax_snapshot", json!({ "tab": tab_a, "mode": "ax" })),
        ("act", json!({ "tab": tab_a, "action": "click", "ref": "e1" })),
        ("navigate", json!({ "tab": tab_a, "url": "about:blank#paused" })),
    ] {
        let refused = call_err(&relay, tool, args).await?;
        ensure!(refused.contains("paused_for_human"), "{tool} must be refused paused_for_human: {refused}");
        ensure!(!refused.contains(CANARY), "{tool} echoes no page value: {refused}");
    }
    // The sibling is untouched by A's lease.
    let sibling = call_json(&relay, "eval", json!({ "tab": tab_b, "world": "main", "expression": "2 + 2" })).await?;
    ensure!(sibling == 4, "{sibling}");

    // The browse-core seam: the relay's guarded driver (RelayTabPolicy) refuses raw CDP on the
    // paused tab too, not only the dispatch above.
    let guarded = handle.browser().tab_driver(tab_a).await?;
    let guarded_canary = "document.body.dataset.guardedRan = 'yes'; 'ran'";
    let refused = guarded.protocol_send("Runtime.evaluate", json!({ "expression": guarded_canary, "returnByValue": true })).await;
    ensure!(
        matches!(&refused, Err(browse_core::DriverError::Refused(reason)) if reason.contains("paused_for_human")),
        "guarded raw CDP is refused paused_for_human during the lease: {refused:?}"
    );

    // Release: A answers again, and the refused canary never ran in the meantime.
    let released = call_json(&relay, "human_control", json!({ "action": "release", "challenge_id": challenge })).await?;
    ensure!(released["agent_paused"] == false, "{released}");
    let untouched: Value = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "document.body.dataset.gateRan ?? null" })).await?;
    ensure!(untouched == Value::Null, "the refused expression reached Chrome: {untouched}");
    // Same for the guarded raw path: after release it delegates to the real driver again.
    let raw_allowed = guarded.protocol_send("Runtime.evaluate", json!({ "expression": guarded_canary, "returnByValue": true })).await?;
    ensure!(raw_allowed["result"]["value"] == "ran", "{raw_allowed}");
    let guarded_ran: Value =
        call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "document.body.dataset.guardedRan ?? null" })).await?;
    ensure!(guarded_ran == "yes", "after release the guarded raw path runs: {guarded_ran}");
    let _ax = call_json(&relay, "ax_snapshot", json!({ "tab": tab_a, "mode": "ax" })).await?;
    let ran = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": canary })).await?;
    ensure!(ran == CANARY, "after release the agent runs again: {ran}");

    // The stream-level gate: `GatedTab::protocol_send` refuses raw CDP during a lease.
    let driver = handle.browser().tab_driver(tab_a).await?;
    let control = Arc::new(HumanControl::new(Arc::new(TokenService::new(Arc::new(StreamKey::generate())))));
    let lease = control.begin_challenge("r-gate-a", &tab_a.to_string(), "about:blank", "captcha")?;
    let takeover = control.take_over(&lease.challenge_id, Duration::from_secs(60))?;
    let gated = GatedTab::new(driver, control.clone(), &takeover.lease.challenge_id);
    let raw_canary = "document.body.dataset.rawRan = 'yes'; 'ran'";
    let refused = gated.protocol_send("Runtime.evaluate", json!({ "expression": raw_canary, "returnByValue": true })).await;
    ensure!(matches!(refused, Err(browse_core::DriverError::Refused(_))), "raw CDP is refused during the lease: {refused:?}");
    control.release(&takeover.lease.challenge_id)?;
    let allowed = gated.protocol_send("Runtime.evaluate", json!({ "expression": raw_canary, "returnByValue": true })).await?;
    ensure!(allowed["result"]["value"] == "ran", "{allowed}");
    let raw_ran = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "document.body.dataset.rawRan ?? null" })).await?;
    ensure!(raw_ran == "yes", "after release raw CDP runs: {raw_ran}");

    call_json(&relay, "destroy_raptor", json!({ "raptor_id": "r-gate-a" })).await?;
    call_json(&relay, "destroy_raptor", json!({ "raptor_id": "r-gate-b" })).await?;
    handle.stop();
    Ok(())
}
