//! `human_control` behind the Rowser flag: the OFF/ON tool surface, Raptor-tab scoping, lease
//! transitions and a real loopback stream (auth, ping/pong, frames) against headless Chrome.
//!
//! The flag-ON surface runs in a child process of this same test binary (edition 2024 forbids
//! `set_var` after threads start). The stream scenario needs Chrome; with no Chrome it skips.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, ensure};
use browse_core::{Content, ToolCallRequest, ToolContext, ToolOutput};
use browse_relay::RelayBrowser;
use browse_relay::human_control::{DriverEvidenceSource, EvidenceError, EvidenceSample, EvidenceTargets, PageEvidenceSource};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const PROBE_ENV: &str = "BROWSE_HUMAN_CONTROL_PROBE";
const SURFACE_PROBE: &str = "surface";
const DEFAULT_NAMES: [&str; 6] = ["status", "tabs", "handoff", "demonstrate", "settings", "lease"];
const ROWSE_NAMES: [&str; 10] =
    ["spawn_raptor", "destroy_raptor", "ax_snapshot", "act", "imprint_save", "imprint_clone", "request_flare", "vault_fill", "hunt", "human_control"];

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

// ---------------------------------------------------------------------------
// Harness

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-human-control-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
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

const FIXTURE_HOME: &str = "<!doctype html><html><head><title>Human Control Fixture</title></head><body><h1>take over</h1><input id=code></body></html>";

/// Re-runs this test in a child process with the given environment (edition 2024 has no safe `set_var`).
fn run_self(test: &str, probe: &str, env: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().expect("the test binary path");
    let mut command = std::process::Command::new(exe);
    command
        .arg("--exact")
        .arg(test)
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(PROBE_ENV, probe)
        .env_remove("OPENCODE_BROWSER_ROWSER_TOOLS")
        .env_remove("ROWSER_TOOLS");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the {probe} probe failed:\n{combined}");
    combined
}

/// The `human_control` output schema as the MCP client receives it.
fn human_control_schema() -> Value {
    let tools = browse_relay::rowse_tools();
    tools
        .iter()
        .find(|tool| tool.spec().name == "human_control")
        .expect("human_control is registered")
        .spec()
        .output_schema
        .expect("human_control declares its output schema")
}

/// One schema for every action: a single lease (request/take_over/release) or the status object. Extra keys are
/// allowed, and no action is required, so a new metadata field never turns a valid result into a schema error.
#[test]
fn human_control_output_schema_covers_lease_and_status_metadata() {
    let schema = human_control_schema();
    let lease = json!({
        "challenge_id": "hc-1", "state": "paused", "raptor_id": "r-1", "tab_id": "12", "origin": "https://example.com",
        "challenge_kind": "captcha", "created_unix": 1, "expires_unix": 2, "outcome": null, "agent_paused": true,
        "ws_url": "ws://127.0.0.1:1234/", "view": "crop", "token_delivery": "out_of_band",
        "crop": { "x": 0, "y": 0, "width": 10, "height": 10 }, "viewport": { "width": 100, "height": 100 }, "device_pixel_ratio": 1.0,
    });
    assert_eq!(browse_core::schema_mismatch(&schema, &lease), None, "{lease}");
    let released = json!({
        "challenge_id": "hc-1", "state": "resumed", "raptor_id": "r-1", "tab_id": "12", "origin": "https://example.com",
        "challenge_kind": "captcha", "created_unix": 1, "expires_unix": 2, "outcome": "released", "agent_paused": false,
        "ws_url": "ws://127.0.0.1:1234/", "view": "released", "token_delivery": "out_of_band",
    });
    assert_eq!(browse_core::schema_mismatch(&schema, &released), None, "{released}");
    let status = json!({ "sessions": 0, "ws_url": "ws://127.0.0.1:1234/", "challenges": [lease, released] });
    assert_eq!(browse_core::schema_mismatch(&schema, &status), None, "{status}");
}

// ---------------------------------------------------------------------------
// Token TTL × pause TTL (virtual clock, no Chrome)
// ---------------------------------------------------------------------------

/// The capability lives 60 s by default while the pause lives 600 s: an expired capability is
/// dead, a renewal in the paused lease mints a fresh single-use one (superseding the old), the
/// pause deadline does not move, and the audit records the renewal without ever the token.
#[test]
fn token_ttl_renewal_keeps_the_pause_and_supersedes_the_capability() {
    use rowser_stream::StreamError;
    use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState};
    use rowser_stream::token::{StreamKey, TokenExpect, TokenKind, TokenService};

    let control = HumanControl::with_config(
        Arc::new(TokenService::new(Arc::new(StreamKey::generate()))),
        HumanControlConfig { pause_timeout: Duration::from_secs(600), resume_ttl: Duration::from_secs(120) },
    );
    let started = control.begin_challenge_at("r-ttl", "10", "https://ttl.example", "captcha", 1_000).expect("the challenge starts");
    let first = control.take_over_at(&started.challenge_id, Duration::from_secs(60), 1_000).expect("the first capability");
    let first_token = first.token.token().to_string();
    let expect = TokenExpect::new("r-ttl", "10", "https://ttl.example", &started.challenge_id);

    // The capability expired at 1060: it authenticates nothing (and spends nothing).
    assert_eq!(control.tokens().verify(&first_token, TokenKind::Auth, &expect, 1_060).unwrap_err(), StreamError::Expired);
    // A renewal while paused mints a new one; the old one stays dead.
    let renewed = control.renew_auth_at(&started.challenge_id, Duration::from_secs(60), 1_100).expect("renewed in the paused lease");
    assert_eq!(control.tokens().verify(&first_token, TokenKind::Auth, &expect, 1_100).unwrap_err(), StreamError::Expired);
    control.tokens().verify(renewed.token(), TokenKind::Auth, &expect, 1_100).expect("the renewed capability authenticates");
    assert!(control.tokens().verify(renewed.token(), TokenKind::Auth, &expect, 1_100).is_err(), "single use");
    // The fresh capability is still valid: no second renewal.
    assert!(control.renew_auth_at(&started.challenge_id, Duration::from_secs(60), 1_100).is_err());
    // The pause deadline is the engine's, untouched by the token renewal.
    let view = control.state_at(&started.challenge_id, 1_100).expect("the lease");
    assert_eq!(view.expires_unix, 1_600, "pause deadline unchanged");
    assert_eq!(view.state, LeaseState::Paused);
    // Metadata-only audit: the renewal is a closed-field record, never the capability.
    let audit = control.audit();
    assert_eq!(audit.iter().filter(|record| record.event == "auth_renewed").count(), 1, "{audit:?}");
    let joined = format!("{audit:?}");
    assert!(!joined.contains(&first_token) && !joined.contains("rstr1."), "{joined}");
}

// ---------------------------------------------------------------------------
// Flag surface
// ---------------------------------------------------------------------------

#[tokio::test]
async fn human_control_joins_only_with_the_rowse_flag() {
    if std::env::var(PROBE_ENV).ok().as_deref() == Some(SURFACE_PROBE) {
        // Child: flag on. The relay surface is the six defaults plus the ten Rowser relay tools.
        let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
        assert_eq!(names.len(), DEFAULT_NAMES.len() + ROWSE_NAMES.len(), "{names:?}");
        for name in DEFAULT_NAMES.iter().chain(ROWSE_NAMES.iter()) {
            assert!(names.iter().any(|listed| listed == name), "{name} missing with the flag on: {names:?}");
        }
        assert!(names.iter().any(|name| name == "human_control"), "human_control rides the flag: {names:?}");
        return;
    }

    // Parent: no flag in this process. The default surface stays exactly the six relay tools.
    assert!(!browse_relay::rowse_enabled(), "the test env must not set OPENCODE_BROWSER_ROWSER_TOOLS/ROWSER_TOOLS");
    let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(names, DEFAULT_NAMES, "the default surface is untouched");
    let rowse: Vec<String> = browse_relay::rowse_tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(rowse, ROWSE_NAMES, "explicit registration: ten Rowser relay tools");

    run_self("human_control_joins_only_with_the_rowse_flag", SURFACE_PROBE, &[("OPENCODE_BROWSER_ROWSER_TOOLS", "1")]);
}

// ---------------------------------------------------------------------------
// Real Raptor: scope, lease transitions, stream auth/frames, release

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn raptor_takeover_authenticates_streams_and_releases() -> anyhow::Result<()> {
    if !chrome_available() {
        eprintln!("skipping: no Chrome for a real Raptor");
        return Ok(());
    }
    let root = scratch_dir();
    let _scratch = Scratch(root.clone());
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let origin = fixture(FIXTURE_HOME);

    let spawned = call_json(&relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": "r-hc-1" })).await?;
    let tab = spawned["tab"].as_i64().expect("spawn_raptor returns the tab");

    // Scope: a tab the relay does not own is refused before any lease exists.
    let refused = call_err(&relay, "human_control", json!({ "action": "request", "tab": 999_999 })).await?;
    assert!(refused.contains("999999") && refused.to_lowercase().contains("tab"), "unexpected scope error: {refused}");

    // Request: lease paused, metadata only, the token is not in the tool output.
    let requested = call_json(
        &relay,
        "human_control",
        json!({ "action": "request", "tab": tab, "challenge_kind": "captcha", "region": { "x": 0, "y": 0, "width": 320, "height": 200 } }),
    )
    .await?;
    assert_eq!(requested["state"], "paused", "{requested}");
    assert_eq!(requested["raptor_id"], "r-hc-1");
    assert_eq!(requested["tab_id"], tab.to_string());
    assert_eq!(requested["origin"], origin);
    assert_eq!(requested["agent_paused"], true);
    assert_eq!(requested["view"], "crop");
    assert_eq!(requested["token_delivery"], "out_of_band");
    let challenge = requested["challenge_id"].as_str().expect("challenge id").to_string();
    let ws_url = requested["ws_url"].as_str().expect("ws url").to_string();
    assert!(ws_url.starts_with("ws://127.0.0.1:"), "loopback only: {ws_url}");
    assert!(!requested.to_string().contains("rstr1."), "the capability must never be in tool output: {requested}");
    let schema = human_control_schema();
    assert_eq!(browse_core::schema_mismatch(&schema, &requested), None, "{requested}");

    // Caller-supplied raptor/origin never override the tab.
    let mismatch = call_err(&relay, "human_control", json!({ "action": "take_over", "tab": tab, "raptor_id": "other" })).await?;
    assert!(mismatch.contains("does not match"), "{mismatch}");
    let mismatch = call_err(&relay, "human_control", json!({ "action": "take_over", "tab": tab, "origin": "https://evil.example" })).await?;
    assert!(mismatch.contains("does not match"), "{mismatch}");

    // Status: metadata + audit, still no token.
    let status = call_json(&relay, "human_control", json!({ "action": "status", "tab": tab })).await?;
    assert_eq!(status["challenges"][0]["agent_paused"], true, "{status}");
    assert!(status["challenges"][0]["audit"].as_array().is_some_and(|audit| !audit.is_empty()), "{status}");
    assert!(!status.to_string().contains("rstr1."), "no token in status: {status}");
    assert_eq!(browse_core::schema_mismatch(&schema, &status), None, "{status}");

    // P1 `apply` with the Rowser flag off (and no resolver configured here): a closed handoff,
    // never a fill. The factor tool is not even registered in this relay.
    let apply = call_json(
        &relay,
        "human_control",
        json!({
            "action": "apply", "challenge_id": challenge, "secret_ref": "vault://team/app/totp_seed",
            "target_selector": "#code", "challenge_selector": "#code",
        }),
    )
    .await?;
    assert_eq!(apply["action"], "apply", "{apply}");
    assert_eq!(apply["selection"], "handoff", "{apply}");
    assert_eq!(apply["advanced"], false, "{apply}");
    assert!(!apply.to_string().contains("vault://"), "the ref is never echoed: {apply}");
    assert_eq!(browse_core::schema_mismatch(&schema, &apply), None, "{apply}");

    // Out-of-band delivery: the test hook takes it exactly once.
    let token = browse_relay::human_control::take_pending_token(&relay, &challenge).expect("a pending capability");
    assert!(token.starts_with("rstr1."));
    assert!(browse_relay::human_control::take_pending_token(&relay, &challenge).is_none(), "single delivery");

    // The loopback WS accepts the capability, answers auth_ok, pong and real frames.
    let (mut socket, _) = tokio_tungstenite::connect_async(&ws_url).await.context("connecting the stream")?;
    socket.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": token }).to_string().into())).await.context("sending auth")?;
    let mut auth_ok = false;
    let mut frame = false;
    let mut pong = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !(auth_ok && frame && pong) {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        ensure!(!remaining.is_zero(), "stream did not deliver auth_ok/frame/pong in time");
        let message = tokio::time::timeout(remaining, socket.next()).await.context("waiting for the stream")?.context("the stream closed early")??;
        match message {
            Message::Text(text) if text.contains("\"auth_ok\"") => {
                auth_ok = true;
                socket.send(Message::Text(json!({ "protocol": 1, "type": "ping" }).to_string().into())).await?;
            }
            Message::Text(text) if text.contains("\"pong\"") => pong = true,
            Message::Binary(bytes) => {
                assert!(bytes.windows(2).any(|pair| pair == [0xFF, 0xD8]), "a frame carries JPEG bytes");
                frame = true;
            }
            _ => {}
        }
    }

    // Release: back to the agent, credentials revoked, stream unregistered.
    let released = call_json(&relay, "human_control", json!({ "action": "release", "challenge_id": challenge })).await?;
    assert_eq!(released["state"], "resumed", "{released}");
    assert_eq!(released["agent_paused"], false, "{released}");
    assert_eq!(browse_core::schema_mismatch(&schema, &released), None, "{released}");
    drop(socket);
    let gone = call_err(&relay, "human_control", json!({ "action": "status", "tab": tab })).await?;
    assert!(gone.contains("no active human control session"), "{gone}");

    // P1 closed page evidence against the real driver: only booleans, no page text. The fixture
    // has #code and neither the marker nor the error element; navigating away within the same
    // origin flips the URL and drops the challenge element.
    let ctx = ToolContext { browser: Arc::new(RelayBrowser(relay.clone())), file_roots: Vec::new() };
    let driver = ctx.browser.tab_driver(tab).await.context("the Raptor tab driver")?;
    let evidence = DriverEvidenceSource::new(driver.clone(), origin.clone());
    let targets = EvidenceTargets {
        challenge_selector: Some("#code".into()),
        authenticated_marker: Some("#account-menu".into()),
        error_selector: Some("#code-error".into()),
    };
    assert!(evidence.before(&targets).await.expect("the challenge is present"), "fixture #code is visible");
    let sample = evidence.after(&targets).await.expect("the page is sampled");
    assert!(sample.challenge_present, "{sample:?}");
    assert!(!sample.marker_present && !sample.error_present && !sample.left_challenge_url, "{sample:?}");
    driver.navigate(&format!("{origin}/away"), None).await.expect("the driver navigates");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut last: Result<EvidenceSample, EvidenceError> = Err(EvidenceError::PageUnavailable);
    while tokio::time::Instant::now() < deadline {
        last = evidence.after(&targets).await;
        if matches!(last, Ok(sample) if sample.left_challenge_url) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let left = last.expect("the page is sampled after navigation");
    assert!(left.left_challenge_url, "the URL left the challenge: {left:?}");
    assert!(!left.challenge_present, "the challenge element is gone: {left:?}");
    assert!(!format!("{evidence:?}").contains("http"), "the evidence source never prints a URL: {evidence:?}");

    call_json(&relay, "destroy_raptor", json!({ "raptor_id": "r-hc-1" })).await?;
    handle.stop();
    Ok(())
}
