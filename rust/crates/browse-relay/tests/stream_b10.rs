//! B10 in the stream: a filled password shown in plain text stops frames.
//!
//! Real headless Chrome Raptor (own process/profile via `browse_cdp`), the real `browse_page` B10
//! guard wired as the production stream `FrameGate` (`browse_relay::human_control::browse_page_frame_gate`):
//! the guard refuses while the field is revealed and the frame hub publishes nothing; re-masking
//! resumes frames. The canary never reaches an output or the hub. Skips without Chrome.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::ensure;
use async_trait::async_trait;
use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use browse_core::{Browser, Content, HandoffResult, TabDriver, TabId, TabInfo, TabOptions, TabState, Tool, ToolContext, ToolOutput};
use rowser_stream::FrameHub;
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const CANARY: &str = "CANARY-b10-stream-4f2a";
const FIXTURE: &str =
    "<!doctype html><html><head><title>B10 Fixture</title></head><body><h1>password</h1><label>Password <input id=pw type=password></label></body></html>";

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

/// Fills the canary into the real password field, bound to the fixture origin.
struct FakeResolver {
    origin: String,
}

#[async_trait]
impl SecretResolver for FakeResolver {
    async fn resolve(&self, _reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
        ResolvedSecret::new(SecretValue::new(CANARY)?, vec![self.origin.clone()])
    }
}

/// One-tab `Browser` over a real Chrome tab: the test harness's own resolver and origin check
/// (loopback http is the fixture here; the relay's production check stays https-only).
struct OneTab {
    driver: Arc<dyn TabDriver>,
    state: Arc<TabState>,
    resolver: Arc<dyn SecretResolver>,
    origin: String,
}

#[async_trait]
impl Browser for OneTab {
    async fn open_tab(&self, _url: Option<&str>, _options: &TabOptions) -> anyhow::Result<TabInfo> {
        anyhow::bail!("not in this test")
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
    async fn handoff(&self, _tab: TabId, _message: &str) -> anyhow::Result<HandoffResult> {
        anyhow::bail!("not in this test")
    }
    async fn read_only(&self, _tab: TabId) -> bool {
        false
    }
    fn secret_resolver(&self) -> Option<Arc<dyn SecretResolver>> {
        Some(self.resolver.clone())
    }
    async fn check_secret_target(&self, _tab: TabId, frame_url: &str, _origins: &[String]) -> anyhow::Result<()> {
        ensure!(frame_url.starts_with(&self.origin), "{frame_url} is not the fixture origin {}", self.origin);
        Ok(())
    }
}

/// A one-page HTTP fixture on loopback, served by a plain thread.
fn fixture(body: &'static str) -> String {
    use std::io::{Read, Write};
    use std::net::TcpListener;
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

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-stream-b10-{}-{nanos}", std::process::id()))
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

/// Calls one registered browse tool (the page tools) with the harness context.
async fn call_tool_tool(tools: &[Arc<dyn Tool>], ctx: &ToolContext, name: &str, args: Value) -> anyhow::Result<String> {
    let tool = tools.iter().find(|tool| tool.spec().name == name).unwrap_or_else(|| panic!("no {name} tool"));
    let output = tool.call(ctx.clone(), args).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

/// Waits for one new frame published by the hub, or returns None when `window` passes.
async fn wait_frame(rx: &mut tokio::sync::watch::Receiver<Option<Arc<rowser_stream::FrameData>>>, window: Duration) -> Option<Arc<rowser_stream::FrameData>> {
    let deadline = tokio::time::Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match tokio::time::timeout(remaining, rx.changed()).await {
            Ok(Ok(())) => {
                if let Some(frame) = rx.borrow_and_update().clone() {
                    return Some(frame);
                }
            }
            Ok(Err(_)) => return None,
            Err(_) => return None,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stream_b10_publishes_no_frame_while_a_filled_password_is_revealed() -> anyhow::Result<()> {
    if !chrome_available() {
        eprintln!("skipping: no Chrome for a real Raptor");
        return Ok(());
    }
    let origin = fixture(FIXTURE);
    let executable = std::env::var_os("OPENCODE_BROWSER_CHROME").map(PathBuf::from);
    let browser = launch_raptor(FlankConfig { executable, ..Default::default() }).await.map_err(|error| anyhow::anyhow!("{error}"))?;
    let target = browser.open(Some(&format!("{origin}/")), &TabOptions::default()).await?;
    let driver = browser.attach(&target).await?;

    let ctx = ToolContext {
        browser: Arc::new(OneTab {
            driver: driver.clone(),
            state: Arc::new(TabState::default()),
            resolver: Arc::new(FakeResolver { origin: origin.clone() }),
            origin,
        }),
        file_roots: vec![scratch_dir()],
    };
    let tools = browse_page::tools();
    // The page finishes loading before the fill resolves the field.
    for _ in 0..100 {
        let ready = call_tool_tool(&tools, &ctx, "eval", json!({ "tab": 1, "expression": "document.readyState" })).await?;
        if ready.contains("complete") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let filled = call_tool_tool(&tools, &ctx, "fill_secret", json!({ "tab": 1, "secret_ref": "vault://test/app/password", "selector": "#pw" })).await?;
    ensure!(filled.contains("[hidden:"), "fill_secret reports a hidden length: {filled}");
    ensure!(!filled.contains(CANARY), "the canary never reaches the fill output: {filled}");

    // The production gate: the rowser-stream frame gate implemented with the real B10 guard.
    let gate = browse_relay::human_control::browse_page_frame_gate(&ctx, 1);
    let hub = FrameHub::spawn_for_tab_gated(driver.clone(), 20, 70, Some(gate));
    let mut rx = hub.subscribe();
    ensure!(wait_frame(&mut rx, Duration::from_secs(20)).await.is_some(), "the masked stream publishes frames");

    // Reveal through the raw test driver (the human side can act while the agent is gated).
    driver.protocol_send("Runtime.evaluate", json!({ "expression": "document.getElementById('pw').type = 'text'" })).await?;
    // Drain in-flight frames, then measure: the hub publishes nothing while revealed.
    while wait_frame(&mut rx, Duration::from_millis(400)).await.is_some() {}
    ensure!(wait_frame(&mut rx, Duration::from_millis(1500)).await.is_none(), "a revealed filled password publishes no frame");
    // Register-time guard: the same call the takeover makes refuses before a stream exists.
    let refusal = browse_page::refuse_if_password_revealed(&ctx, 1).await;
    ensure!(refusal.is_err(), "the register-time B10 guard refuses");
    ensure!(!format!("{refusal:?}").contains(CANARY), "the refusal never carries the value");

    // Re-masked: frames flow again.
    driver.protocol_send("Runtime.evaluate", json!({ "expression": "document.getElementById('pw').type = 'password'" })).await?;
    ensure!(wait_frame(&mut rx, Duration::from_secs(10)).await.is_some(), "re-masking resumes the frames");

    hub.stop();
    let _ = browser.quit().await;
    Ok(())
}
