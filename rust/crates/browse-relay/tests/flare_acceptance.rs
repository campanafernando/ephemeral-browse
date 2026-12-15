//! §12-4 acceptance suite (Fase 4, Flare/HITL): the four named criteria of `ROADMAP.md` §12-4 in
//! one formal file.
//!
//! - [`hunt_of_three_a_flare_b_c_complete_a_resumes`]: three real Raptor tabs on one relay; A is
//!   paused through the unified `FlareActor` lease (`human_control request`), B and C keep doing
//!   real work, A is refused while paused and completes after the human release. Chrome real.
//! - [`token_replay_expired_wrong_origin_rejected`]: `rowser-stream::token` plus a real loopback
//!   `StreamServer`: replay, expiry and swapped origin/tab/raptor/challenge are refused (generic
//!   error + close), a valid capability is accepted exactly once, and no token/jti/code reaches
//!   an error, audit line or `Debug`.
//! - [`tunnel_destroyed_on_resolve_timeout_drop`]: `rowser-flare` tunnel RAII on resolve, timeout
//!   (short real deadline), resolver drop and owner drop; the registry reaper; `PauseJournal`
//!   removal and metadata-only audit.
//! - [`audit_complete_without_secret_or_code`]: every flare + human-control event appears in the
//!   closed-field audit; no token, jti, code or typed text in audit/log/journal/status/Debug.
//!
//! Only the first test uses Chrome, and only this process's own headless Raptors in a temporary
//! profile; with no Chrome it skips. The other three never need a browser.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use async_trait::async_trait;
use browse_core::{Content, KeyEvent, PointerEvent, ToolCallRequest, ToolOutput};
use browse_relay::human_control::{FlareActor, flare_audit, take_pending_token};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use futures_util::{SinkExt, StreamExt};
use rowser_flare::{EventLog, FlareIssuer, FlareKey, FlareOutcome, PauseJournal, RaptorConfig, RaptorHandle, TunnelRegistry};
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::inject::TouchPoint;
use rowser_stream::server::{FrameHub, RegisteredSession, StreamServer};
use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState};
use rowser_stream::token::{StreamKey, TokenExpect, TokenKind, TokenService};
use rowser_stream::{InputInjector, Result as StreamResult, StreamError};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

// ---------------------------------------------------------------------------
// Shared harness

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("flare-acceptance-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the scratch directory");
    dir
}

/// Asserts that no canary (capability, `jti`, typed code) appears in `haystack`.
///
/// Deliberately prints neither the canary nor the haystack on failure: the failure message itself
/// must never become the leak.
fn assert_clean(haystack: &str, canaries: &[&str], what: &str) {
    for canary in canaries {
        assert!(!haystack.contains(canary), "{what} leaks secret material");
    }
}

fn control() -> Arc<HumanControl> {
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::generate())));
    Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout: Duration::from_secs(600), resume_ttl: Duration::from_secs(120) }))
}

/// Flips one MAC character: the token still parses (so the failure is audited), but the
/// signature no longer verifies. The first MAC character is used on purpose: the last base64url
/// character carries padding bits, so flipping it might leave the decoded MAC unchanged.
fn tamper_mac(token: &str) -> String {
    let mut parts: Vec<String> = token.split('.').map(str::to_string).collect();
    let mac = parts.last_mut().expect("a mac part");
    let mut chars: Vec<char> = mac.chars().collect();
    let first = chars.first_mut().expect("a non-empty mac");
    *first = if *first == 'A' { 'B' } else { 'A' };
    *mac = chars.into_iter().collect();
    parts.join(".")
}

// ---------------------------------------------------------------------------
// 1. Hunt of three: A in Flare, B/C complete, A resumes and completes

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const FIXTURE_HOME: &str = "<!doctype html><html><head><title>Flare Acceptance Fixture</title></head><body><h1>hunt of three</h1></body></html>";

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
        .map_err(|(status, message)| anyhow!("the relay refused {name}: {status} {message}"))
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

/// Calls a tool that must fail and returns what the caller saw.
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

async fn start_relay(root: &Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
}

/// A one-page HTTP fixture on loopback, served by a plain thread (no test-only HTTP dependency).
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

// Process inspection scoped to this test process, so a parallel lane's Chrome is never touched.

fn profile_prefix() -> String {
    format!("rowse-raptor-{}-", std::process::id())
}

/// Browser processes (not helpers) whose `--user-data-dir` belongs to this test process.
fn own_raptor_processes() -> Vec<u32> {
    let prefix = profile_prefix();
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline);
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains(prefix.as_str()) && cmdline.contains("--headless") && !cmdline.contains("--type=")
        {
            found.push(pid);
        }
    }
    found
}

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let leaked: Vec<u32> = own_raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
        if leaked.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Raptor Chrome processes from this test are still alive: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_of_three_a_flare_b_c_complete_a_resumes() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch("hunt");
    let _scratch = Scratch(root.clone());
    let before: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let origin = fixture(FIXTURE_HOME);
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let spawned: Mutex<Vec<i64>> = Mutex::new(Vec::new());

    let outcome = tokio::time::timeout(Duration::from_secs(150), async {
        let mut tabs = Vec::new();
        for id in ["r-hunt-a", "r-hunt-b", "r-hunt-c"] {
            let spawned_raptor = call_json(&relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": id, "allowedOrigins": [origin] })).await?;
            let tab = spawned_raptor["tab"].as_i64().context("spawn_raptor returns the tab")?;
            tabs.push(tab);
            spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
        }
        let (tab_a, tab_b, tab_c) = (tabs[0], tabs[1], tabs[2]);

        // A enters Flare: the unified actor pauses only A's lease.
        let requested = call_json(&relay, "human_control", json!({ "action": "request", "tab": tab_a, "challenge_kind": "captcha" })).await?;
        ensure!(requested["state"] == "paused", "{requested}");
        ensure!(requested["agent_paused"] == true, "{requested}");
        ensure!(requested["token_delivery"] == "out_of_band", "{requested}");
        ensure!(!requested.to_string().contains("rstr1."), "the capability is never in the tool result: {requested}");
        let challenge = requested["challenge_id"].as_str().context("challenge id")?.to_string();

        // Out-of-band delivery: exactly once, through the test hook (never the tool result).
        let capability = take_pending_token(&relay, &challenge).context("a pending capability")?;
        ensure!(capability.starts_with("rstr1."), "the capability is a stream token");
        ensure!(take_pending_token(&relay, &challenge).is_none(), "single delivery");

        // The agent is refused on A while the human holds it: the expression never reaches Chrome.
        let refused = call_err(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "window.__paused_canary = 'ran'" })).await?;
        ensure!(refused.contains("paused_for_human"), "A is paused: {refused}");

        // B and C are siblings in the same hunt and complete real work while A waits.
        let b_done = call_json(&relay, "eval", json!({ "tab": tab_b, "world": "main", "expression": "Math.min(9, 4) * 10" })).await?;
        ensure!(b_done == 40, "B completes: {b_done}");
        let c_done = call_json(&relay, "eval", json!({ "tab": tab_c, "world": "main", "expression": "document.querySelectorAll('h1').length" })).await?;
        ensure!(c_done == 1, "C completes: {c_done}");

        // B is never paused: no lease exists for it.
        let b_status = call_err(&relay, "human_control", json!({ "action": "status", "tab": tab_b })).await?;
        ensure!(b_status.contains("no active human control session"), "B was never paused: {b_status}");

        // A's status is metadata plus audit, still no capability.
        let status = call_json(&relay, "human_control", json!({ "action": "status", "tab": tab_a })).await?;
        ensure!(status["challenges"][0]["agent_paused"] == true, "{status}");
        ensure!(!status.to_string().contains("rstr1."), "no capability in status: {status}");

        // The human releases A: the agent gets the tab back.
        let released = call_json(&relay, "human_control", json!({ "action": "release", "challenge_id": challenge })).await?;
        ensure!(released["state"] == "resumed" && released["agent_paused"] == false, "{released}");

        // A resumes and completes: the refused expression never ran, and the next one does.
        let canary = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "typeof window.__paused_canary" })).await?;
        ensure!(canary == "undefined", "the paused expression never reached Chrome: {canary}");
        let a_done = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": "6 * 7" })).await?;
        ensure!(a_done == 42, "A completes after the release: {a_done}");

        // The Flare audit is metadata-only and carries the whole A lifecycle.
        let audit = flare_audit(&relay).join("\n");
        for needle in ["\"event\":\"opened\"", "\"event\":\"paused\"", "\"event\":\"resumed\""] {
            ensure!(audit.contains(needle), "the audit is missing {needle}:\n{audit}");
        }
        ensure!(!audit.contains("rstr1.") && !audit.contains(&capability), "no capability in the audit:\n{audit}");
        Ok::<(), anyhow::Error>(())
    })
    .await;

    // Whatever happened: destroy this test's Raptors, stop the relay, leave no Chrome behind.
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
        Err(_) => panic!("the hunt_of_three scenario did not finish within 150 s"),
    }
}

// ---------------------------------------------------------------------------
// 2. Token replay / expired / swapped origin (and tab/raptor/challenge) rejected

/// A human injector that records what the human typed instead of driving a page.
#[derive(Default)]
struct RecordingInjector {
    texts: Mutex<Vec<String>>,
}

#[async_trait]
impl InputInjector for RecordingInjector {
    async fn pointer(&self, _event: PointerEvent) -> StreamResult<()> {
        Ok(())
    }
    async fn key(&self, _event: KeyEvent) -> StreamResult<()> {
        Ok(())
    }
    async fn insert_text(&self, text: &str) -> StreamResult<()> {
        self.texts.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(text.to_string());
        Ok(())
    }
    async fn ime_composition(&self, _text: &str, _selection_start: i64, _selection_end: i64) -> StreamResult<()> {
        Ok(())
    }
    async fn touch(&self, _phase: &str, _points: &[TouchPoint]) -> StreamResult<()> {
        Ok(())
    }
    async fn focus(&self) -> StreamResult<()> {
        Ok(())
    }
}

/// Sends one text message as the first WS frame; returns `(text received, the server closed)`.
async fn ws_exchange(addr: SocketAddr, message: Value) -> (String, bool) {
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/")).await.expect("the loopback stream connects");
    socket.send(Message::Text(message.to_string().into())).await.expect("the first frame");
    let mut text = String::new();
    let mut closed = false;
    loop {
        let next = tokio::time::timeout(Duration::from_secs(5), socket.next()).await.expect("the stream answers in time");
        match next {
            Some(Ok(Message::Text(reply))) => {
                text = reply.to_string();
                if text.contains("auth_ok") {
                    break;
                }
            }
            Some(Ok(Message::Close(_))) | None | Some(Err(_)) => {
                closed = true;
                break;
            }
            Some(Ok(_)) => {}
        }
    }
    (text, closed)
}

/// Authenticates, then types `typed` as the human would, and returns the `auth_ok` reply.
async fn ws_auth_and_type(addr: SocketAddr, token: &str, typed: &str) -> String {
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/")).await.expect("the loopback stream connects");
    socket.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": token }).to_string().into())).await.expect("the auth frame");
    let mut text = String::new();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(5), socket.next()).await.expect("the stream answers in time");
        match next {
            Some(Ok(Message::Text(reply))) => {
                text.push_str(&reply);
                if reply.contains("auth_ok") {
                    socket.send(Message::Text(json!({ "protocol": 1, "type": "text", "text": typed }).to_string().into())).await.expect("typed text");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    break;
                }
            }
            _ => break,
        }
    }
    text
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn token_replay_expired_wrong_origin_rejected() {
    // ---- crate level: bind, single use, expiry ----
    let service = TokenService::new(Arc::new(StreamKey::from_bytes([7u8; 32])));
    let expect = TokenExpect::new("r-a", "10", "https://a.example", "challenge-1");
    let issued = service.issue(TokenKind::Auth, &expect, Duration::from_secs(60), 1_000).expect("mint");
    let token = issued.token().to_string();
    let jti = issued.bind().jti.clone();
    let canaries = [token.as_str(), jti.as_str()];

    let debug = format!("{issued:?}");
    // `jti` is metadata in the bind; the capability itself must never be printed.
    assert_clean(&debug, &[token.as_str()], "IssuedToken Debug");

    // A valid token is accepted exactly once; the second use is a replay.
    service.verify(&token, TokenKind::Auth, &expect, 1_000).expect("first use");
    let replay = service.verify(&token, TokenKind::Auth, &expect, 1_000).expect_err("replay refused");
    assert_eq!(replay, StreamError::AuthFailed);
    assert_clean(&format!("{replay} {replay:?}"), &canaries, "the replay error");

    // Expired: ttl 10 s minted at 100, the verifier at the expiry instant refuses it.
    let short = service.issue(TokenKind::Auth, &expect, Duration::from_secs(10), 100).expect("mint");
    assert_eq!(service.verify(short.token(), TokenKind::Auth, &expect, 110).expect_err("expired"), StreamError::Expired);

    // Swapped origin/tab/raptor/challenge: refused, and a wrong scope never spends the token.
    let fresh = service.issue(TokenKind::Auth, &expect, Duration::from_secs(60), 2_000).expect("mint");
    let wrongs = [
        TokenExpect::new("r-a", "10", "https://evil.example", "challenge-1"),
        TokenExpect::new("r-a", "11", "https://a.example", "challenge-1"),
        TokenExpect::new("r-b", "10", "https://a.example", "challenge-1"),
        TokenExpect::new("r-a", "10", "https://a.example", "challenge-2"),
    ];
    for wrong in &wrongs {
        assert_eq!(service.verify(fresh.token(), TokenKind::Auth, wrong, 2_000).expect_err("wrong scope"), StreamError::AuthFailed);
    }
    service.verify(fresh.token(), TokenKind::Auth, &expect, 2_000).expect("still valid after wrong-scope attempts");

    // ---- loopback WS: the real StreamServer auth path refuses and closes ----
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([9u8; 32]))));
    let control =
        Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout: Duration::from_secs(600), resume_ttl: Duration::from_secs(120) }));
    let server = StreamServer::new(control.clone());
    let injector = Arc::new(RecordingInjector::default());
    let register = |challenge: &str| {
        server.register(challenge, RegisteredSession::new(injector.clone(), FrameHub::manual(), ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0)));
    };
    let addr = server.bind().await.expect("the loopback listener binds");

    // (a) Replay on the wire: the first use (legacy path, no connection) spends the jti; the WS
    //     presentation of the same capability is then refused as a replay and closes.
    let replay_lease = control.begin_challenge("r-ws-replay", "20", "https://ws.example", "captcha").expect("challenge");
    let replay_takeover = control.take_over(&replay_lease.challenge_id, Duration::from_secs(60)).expect("takeover");
    let replay_token = replay_takeover.token.token().to_string();
    register(&replay_lease.challenge_id);
    control.authenticate_at(&replay_token, TokenKind::Auth, rowser_stream::token::unix_now()).expect("accepted once");
    let (text, closed) = ws_exchange(addr, json!({ "protocol": 1, "type": "auth", "token": replay_token })).await;
    assert!(text.contains("auth_failed"), "the replay is refused: {text}");
    assert!(closed, "the refused stream is closed");
    assert_clean(&text, &[replay_token.as_str()], "the replay reply");

    // (b) Swapped origin/tab/raptor/challenge claims: refused before the token is spent, then the
    //     same capability is accepted once (valid).
    let swap_lease = control.begin_challenge("r-ws-swap", "21", "https://ws.example", "captcha").expect("challenge");
    let swap_takeover = control.take_over(&swap_lease.challenge_id, Duration::from_secs(60)).expect("takeover");
    let swap_token = swap_takeover.token.token().to_string();
    let swap_jti = swap_takeover.token.bind().jti.clone();
    register(&swap_lease.challenge_id);
    for (field, value) in [("origin", "https://evil.example"), ("tab_id", "22"), ("raptor_id", "r-other"), ("challenge_id", "challenge-other")] {
        let mut message = json!({ "protocol": 1, "type": "auth", "token": swap_token });
        message[field] = json!(value);
        let (text, closed) = ws_exchange(addr, message).await;
        assert!(text.contains("auth_failed"), "swapped {field} is refused: {text}");
        assert!(closed, "the refused stream is closed ({field})");
    }
    let typed_code = "CANARY-CODE-424242";
    let accepted = ws_auth_and_type(addr, &swap_token, typed_code).await;
    assert!(accepted.contains("auth_ok"), "the valid capability is accepted");
    // The reply carries the rotating resume ticket by design, never the presented capability.
    assert!(!accepted.contains(&swap_token), "the auth reply never echoes the presented capability");
    assert_eq!(
        injector.texts.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_slice(),
        [typed_code],
        "the typed code reaches the page injector, not the audit"
    );

    // (c) Expired on the wire: ttl 1 s, then a short real sleep.
    let expired_lease = control.begin_challenge("r-ws-expired", "23", "https://ws.example", "captcha").expect("challenge");
    let expired_takeover = control.take_over(&expired_lease.challenge_id, Duration::from_secs(1)).expect("takeover");
    let expired_token = expired_takeover.token.token().to_string();
    register(&expired_lease.challenge_id);
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    let (text, closed) = ws_exchange(addr, json!({ "protocol": 1, "type": "auth", "token": expired_token })).await;
    assert!(text.contains("expired"), "the expired capability is refused: {text}");
    assert!(closed, "the expired stream is closed");
    assert_clean(&text, &[expired_token.as_str()], "the expiry reply");

    // ---- no token/jti/code in any error, audit line or Debug output ----
    let audit = control.audit();
    let audit_text: String = audit.iter().map(|record| format!("{record:?}")).collect::<Vec<_>>().join("\n");
    assert!(audit.iter().any(|record| record.event == "auth_failed"), "failed auth attempts are audited: {audit_text}");
    let mut collected = audit_text;
    collected.push_str(&format!("{:?}", control));
    collected.push_str(&format!("{replay_takeover:?} {swap_takeover:?} {expired_takeover:?}"));
    let all_canaries = [replay_token.as_str(), swap_token.as_str(), swap_jti.as_str(), expired_token.as_str(), typed_code];
    assert_clean(&collected, &all_canaries, "the human-control audit/Debug collection");

    server.shutdown().await;
}

// ---------------------------------------------------------------------------
// 3. Tunnel destroyed on resolve, timeout, drop and reap

// No `start_paused`: `browse-relay`'s tokio dev-dependency has no `test-util`, so the pause and
// reaper deadlines here are short real durations (the virtual-clock form lives in
// `rowser-flare/tests/tunnel.rs`; this test encapsulates the same paths at the acceptance level).
#[tokio::test]
async fn tunnel_destroyed_on_resolve_timeout_drop() {
    let issuer = Arc::new(FlareIssuer::new(Arc::new(FlareKey::generate()), Duration::from_secs(300)).expect("valid ttl"));
    let registry = Arc::new(TunnelRegistry::new());
    let log = EventLog::new();
    let config = |id: &str| {
        RaptorConfig::new(id, format!("tab-{id}"), issuer.clone())
            .with_pause_timeout(Duration::from_millis(50))
            .with_tunnel_registry(registry.clone())
            .with_log(log.clone())
    };
    let a = RaptorHandle::spawn(config("r-a"));

    // Resolve.
    let monitor = a.monitor();
    let (request, wait) = a.request_flare("https://a.example").await.expect("flare");
    assert_eq!(monitor.state(), rowser_flare::RaptorState::PausedForHuman, "A alone is paused");
    let token = request.token().to_string();
    let jti = request.bind().jti.clone();
    assert_eq!(registry.live(), 1);
    assert!(!request.tunnel.is_closed());
    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    assert!(request.tunnel.is_closed());
    assert_eq!(registry.live(), 0);

    // Timeout (the short real pause deadline).
    let (request, wait) = a.request_flare("https://b.example").await.expect("flare");
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(wait.outcome().await, FlareOutcome::Timeout);
    assert!(request.tunnel.is_closed());
    assert!(request.tunnel.is_expired());
    assert_eq!(registry.live(), 0);

    // Resolver drop (the human side vanished).
    let (request, wait) = a.request_flare("https://c.example").await.expect("flare");
    drop(request.resolver);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(request.tunnel.is_closed());

    // Whole request drop: resolver and handle view.
    let (request, wait) = a.request_flare("https://d.example").await.expect("flare");
    let view = request.tunnel.clone();
    drop(request);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(view.is_closed());

    // Owner drop: the Raptor handle shuts the actor down.
    let (request, wait) = a.request_flare("https://e.example").await.expect("flare");
    let monitor = a.monitor();
    drop(a);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(request.tunnel.is_closed());
    for _ in 0..10_000 {
        if monitor.is_exited() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(monitor.is_exited());

    // Supervisor registry reaper.
    let tunnel = TunnelRegistry::register(&registry, "https://f.example", Duration::from_millis(10));
    let handle = tunnel.handle();
    tokio::time::sleep(Duration::from_millis(20)).await;
    let reaped = registry.reap_expired(tokio::time::Instant::now());
    assert_eq!(reaped.len(), 1);
    assert!(reaped[0].is_closed());
    assert!(handle.is_closed());
    assert_eq!(registry.live(), 0);
    drop(tunnel);

    // Journal: resolve removes, timeout removes, the deadline reaper removes and audits.
    let dir = scratch("tunnel");
    let _scratch = Scratch(dir.clone());
    let control = control();
    let journal = Arc::new(PauseJournal::open(dir.join("journal.json")));
    let actor = FlareActor::new(control.clone(), log.clone(), journal.clone());
    let mut resumed = actor.begin_at("r-j", "20", "https://j.example", "flare", Duration::from_secs(60), 1_000).expect("journal begin");
    let journal_token = resumed.take_token().expect("capability").token().to_string();
    assert_eq!(journal.len(), 1);
    actor.resume(&resumed.challenge_id).expect("resume");
    assert!(journal.is_empty(), "resolve removes the journal entry");
    let timed = actor.begin_at("r-k", "21", "https://k.example", "flare", Duration::from_secs(60), 2_000).expect("journal begin");
    actor.timeout(&timed.challenge_id).expect("timeout");
    assert!(journal.is_empty(), "timeout removes the journal entry");
    let _late = actor.begin_at("r-l", "22", "https://l.example", "flare", Duration::from_secs(60), 3_000).expect("journal begin");
    assert_eq!(actor.reap_due(3_600), 1, "the deadline reaper removes and audits it");
    assert!(journal.is_empty());

    // Audit: the resolutions and the close are there, the tokens and jtis are not.
    let lines = log.lines();
    let joined = lines.join("\n");
    for needle in ["\"event\":\"resumed\"", "\"event\":\"timed_out\"", "\"event\":\"closed\""] {
        assert!(joined.contains(needle), "the audit is missing {needle}:\n{joined}");
    }
    assert_clean(&joined, &[token.as_str(), jti.as_str(), journal_token.as_str()], "the flare audit");
    assert!(!format!("{registry:?}").contains("flr1."), "registry Debug is metadata-only");
}

// ---------------------------------------------------------------------------
// 4. Complete audit without secret or code

#[test]
fn audit_complete_without_secret_or_code() {
    let dir = scratch("audit");
    let _scratch = Scratch(dir.clone());
    let control = control();
    let log = EventLog::new();
    let journal = Arc::new(PauseJournal::open(dir.join("journal.json")));
    let actor = FlareActor::new(control.clone(), log.clone(), journal.clone());
    let mut tokens: Vec<String> = Vec::new();
    let mut jtis: Vec<String> = Vec::new();
    let take = |begin: &mut browse_relay::human_control::FlareBegin, tokens: &mut Vec<String>, jtis: &mut Vec<String>| {
        let issued = begin.take_token().expect("capability");
        tokens.push(issued.token().to_string());
        jtis.push(issued.bind().jti.clone());
    };

    // open / pause / resume
    let mut a = actor.begin_at("r-a", "10", "https://a.example", "flare", Duration::from_secs(60), 1_000).expect("A begins");
    assert_eq!(a.lease.state, LeaseState::Paused);
    take(&mut a, &mut tokens, &mut jtis);
    actor.resume(&a.challenge_id).expect("A resumes");

    // cancel
    let mut b = actor.begin_at("r-b", "11", "https://b.example", "flare", Duration::from_secs(60), 1_100).expect("B begins");
    take(&mut b, &mut tokens, &mut jtis);
    actor.cancel(&b.challenge_id, "cancelled").expect("B cancels");

    // timeout
    let mut c = actor.begin_at("r-c", "12", "https://c.example", "flare", Duration::from_secs(60), 1_200).expect("C begins");
    take(&mut c, &mut tokens, &mut jtis);
    actor.timeout(&c.challenge_id).expect("C times out");

    // release (the `human_control` tool path), then the actor records the outcome
    let mut d = actor.begin_at("r-d", "13", "https://d.example", "flare", Duration::from_secs(60), 1_300).expect("D begins");
    take(&mut d, &mut tokens, &mut jtis);
    control.release(&d.challenge_id).expect("D is released");
    actor.record_outcome(&d.challenge_id, FlareOutcome::Resumed);

    // revoke
    let mut e = actor.begin_at("r-e", "14", "https://e.example", "flare", Duration::from_secs(60), 1_400).expect("E begins");
    take(&mut e, &mut tokens, &mut jtis);
    control.revoke(&e.challenge_id).expect("E is revoked");
    actor.record_outcome(&e.challenge_id, FlareOutcome::Cancelled);

    // auth_failed: a capability whose MAC was tampered with (it still parses, so the failure is audited)
    let mut f = actor.begin_at("r-f", "15", "https://f.example", "flare", Duration::from_secs(60), 1_500).expect("F begins");
    take(&mut f, &mut tokens, &mut jtis);
    let tampered = tamper_mac(tokens.last().expect("the last capability"));
    let error = control.authenticate_at(&tampered, TokenKind::Auth, 1_501).expect_err("the tampered capability is refused");
    assert_eq!(error.code(), "auth_failed");
    actor.cancel(&f.challenge_id, "cancelled").expect("F cancels");

    // expire (the pause deadline)
    let g = control.begin_challenge_at("r-g", "16", "https://g.example", "flare", 2_000).expect("G begins");
    assert_eq!(control.expire_due_at(2_000 + 600), 1, "G expires exactly once");
    actor.record_outcome(&g.challenge_id, FlareOutcome::Timeout);

    // Every finished pause removed its journal entry.
    assert!(journal.is_empty(), "finished pauses leave no journal entry: {:?}", journal.entries());

    // ---- the integrated flare audit is complete and closed-field ----
    let lines = log.lines();
    let joined = lines.join("\n");
    for needle in ["\"event\":\"opened\"", "\"event\":\"paused\"", "\"event\":\"resumed\"", "\"event\":\"cancelled\"", "\"event\":\"timed_out\""] {
        assert!(joined.contains(needle), "the flare audit is missing {needle}:\n{joined}");
    }
    let closed = ["at_unix_ms", "event", "hunt_id", "origin", "outcome", "raptor_id", "ttl_seconds"];
    for line in &lines {
        let value: Value = serde_json::from_str(line).expect("an audit line is JSON");
        let object = value.as_object().expect("an audit line is an object");
        for key in object.keys() {
            assert!(closed.contains(&key.as_str()), "an audit line has the closed field set, not {key}: {line}");
        }
        assert_eq!(object.len(), closed.len(), "every closed field is present: {line}");
    }

    // ---- the HumanControl audit follows the same contract ----
    let audit = control.audit();
    let events: Vec<&str> = audit.iter().map(|record| record.event.as_str()).collect();
    for expected in ["start", "take_over", "release", "revoke", "auth_failed", "expire"] {
        assert!(events.contains(&expected), "the human_control audit is missing {expected}: {events:?}");
    }
    let record_fields = ["at_unix", "challenge_id", "event", "origin", "outcome", "raptor_id", "tab_id"];
    for record in &audit {
        let value = serde_json::to_value(record).expect("an audit record serializes");
        let object = value.as_object().expect("an audit record is an object");
        for key in object.keys() {
            assert!(record_fields.contains(&key.as_str()), "an audit record has the closed field set, not {key}: {value}");
        }
        assert_eq!(object.len(), record_fields.len(), "every closed field is present: {value}");
    }

    // ---- no token, jti, code or typed text in any collected output ----
    let mut collected = joined.clone();
    collected.push_str(&format!("{:?} {:?} {:?}", log, control, journal));
    for record in &audit {
        collected.push_str(&format!("{record:?}"));
    }
    for challenge in [&a.challenge_id, &b.challenge_id, &c.challenge_id, &d.challenge_id, &e.challenge_id, &f.challenge_id, &g.challenge_id] {
        if let Ok(view) = control.state(challenge) {
            collected.push_str(&format!("{view:?}"));
        }
    }
    collected.push_str(&format!("{error} {error:?}"));
    let canaries: Vec<&str> = tokens.iter().chain(jtis.iter()).map(String::as_str).collect();
    assert_clean(&collected, &canaries, "the audit collection");
    assert!(!collected.contains("rstr1."), "no capability prefix anywhere in the audit collection");
}
