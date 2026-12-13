//! B9/B10 blind-secret guards against a real headless Chromium (lane `blind-guards`).
//!
//! A fake resolver fills a canary into a real password field. Toggling the field to `type=text` (a site's
//! show-password control) must then refuse snapshot, screenshot, recording start, HAR export and eval before
//! any capture, with the generic re-mask error and no canary in any sink; re-masking restores captures.
//! While the secret is registered, main-world eval refuses (its result could transform the value past the
//! exact-form redactor) while isolated eval still runs and is scrubbed.
//!
//! Skips only when no Chromium is configured; with `BROWSE_TEST_CHROME` set a failed launch fails the test.

mod support;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use async_trait::async_trait;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use browse_core::testing::SingleTabBrowser;
use browse_core::{Browser, HandoffResult, TabDriver, TabId, TabInfo, TabOptions, TabState, Tool, ToolContext, ToolOutput};
use serde_json::{Value, json};

const CANARY: &str = "BLIND-GUARD-Canary-7f3a";

fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    (!authority.is_empty()).then(|| format!("{scheme}://{authority}").to_lowercase())
}

struct FakeResolver {
    origin: String,
}

#[async_trait]
impl SecretResolver for FakeResolver {
    async fn resolve(&self, _reference: &SecretRef) -> Result<ResolvedSecret> {
        ResolvedSecret::new(SecretValue::new(CANARY)?, vec![self.origin.clone()])
    }
}

/// Mirrors the relay's pair binding for the one loopback page origin (as in openbao_it): the frame origin must
/// be the tab's allowed origin and, once resolved, one of the bound origins.
struct BlindBrowser {
    inner: SingleTabBrowser,
    resolver: Arc<dyn SecretResolver>,
    allowed_origin: String,
}

#[async_trait]
impl Browser for BlindBrowser {
    async fn open_tab(&self, url: Option<&str>, options: &TabOptions) -> Result<TabInfo> {
        self.inner.open_tab(url, options).await
    }
    async fn tabs(&self) -> Result<Vec<TabInfo>> {
        self.inner.tabs().await
    }
    async fn close_tab(&self, tab: TabId) -> Result<()> {
        self.inner.close_tab(tab).await
    }
    async fn tab_driver(&self, tab: TabId) -> Result<Arc<dyn TabDriver>> {
        self.inner.tab_driver(tab).await
    }
    async fn state(&self, tab: TabId) -> Result<Arc<TabState>> {
        self.inner.state(tab).await
    }
    async fn handoff(&self, tab: TabId, message: &str) -> Result<HandoffResult> {
        self.inner.handoff(tab, message).await
    }
    async fn human_input(&self, tab: TabId) -> bool {
        self.inner.human_input(tab).await
    }
    async fn connected_locally(&self, tab: TabId) -> bool {
        self.inner.connected_locally(tab).await
    }
    async fn lab_enabled(&self, tab: TabId, lab: &str) -> bool {
        self.inner.lab_enabled(tab, lab).await
    }
    async fn read_only(&self, tab: TabId) -> bool {
        self.inner.read_only(tab).await
    }
    fn set_busy(&self, tab: TabId, key: &str, busy: bool) {
        self.inner.set_busy(tab, key, busy);
    }
    fn secret_resolver(&self) -> Option<Arc<dyn SecretResolver>> {
        Some(self.resolver.clone())
    }
    async fn check_secret_target(&self, _tab: TabId, frame_url: &str, origins: &[String]) -> Result<()> {
        let frame_origin = origin_of(frame_url).ok_or_else(|| anyhow::anyhow!("{frame_url} has no origin to check"))?;
        if frame_origin != self.allowed_origin {
            bail!("{frame_url} is not the tab's allowed origin");
        }
        if !origins.is_empty() && !origins.iter().any(|bound| origin_of(bound).as_deref() == Some(frame_origin.as_str())) {
            bail!("{frame_url} is not an origin this secret is bound to");
        }
        Ok(())
    }
}

struct Harness {
    _chrome: support::Chrome,
    cdp: Arc<support::WsCdp>,
    ctx: ToolContext,
    tools: Vec<Arc<dyn Tool>>,
    _root: PathBuf,
}

impl Harness {
    async fn start() -> Option<Harness> {
        let (chrome, cdp) = support::launch().await?;
        let port = support::serve().await;
        let origin = format!("http://127.0.0.1:{port}");
        let root = std::env::temp_dir().join(format!("blind-guards-files-{}", support::rand_suffix()));
        std::fs::create_dir_all(&root).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let root = std::fs::canonicalize(root).unwrap();
        let driver: Arc<dyn TabDriver> = browse_cdp::CdpTabDriver::new(cdp.clone());
        let inner = SingleTabBrowser::new(driver).with_human(false).with_busy(Arc::new(Mutex::new(HashMap::new())));
        let browser = BlindBrowser { inner, resolver: Arc::new(FakeResolver { origin: origin.clone() }), allowed_origin: origin.clone() };
        let ctx = ToolContext { browser: Arc::new(browser), file_roots: vec![root.clone()] };
        let mut tools = browse_page::tools();
        tools.extend(browse_capture::tools());
        let h = Harness { _chrome: chrome, cdp, ctx, tools, _root: root };
        // The support server's page has no password field; add one, then load it.
        let url = format!("{origin}/");
        h.ok("navigate", json!({ "url": url })).await;
        h.ok("eval", json!({ "expression": "document.body.insertAdjacentHTML('beforeend', '<label>Password <input id=\"pw\" type=\"password\" name=\"pw\"></label>')" })).await;
        Some(h)
    }

    async fn call(&self, name: &str, mut args: Value) -> ToolOutput {
        let tool = self.tools.iter().find(|tool| tool.spec().name == name).unwrap_or_else(|| panic!("no tool {name}"));
        if let Some(map) = args.as_object_mut()
            && !map.contains_key("tab") {
                map.insert("tab".into(), json!(1));
            }
        tool.call(self.ctx.clone(), args).await.unwrap()
    }

    async fn ok(&self, name: &str, args: Value) -> String {
        let output = self.call(name, args.clone()).await;
        let text = all_text(&output);
        assert!(!output.is_error, "{name} {args} failed: {text}");
        text
    }

    /// Fills the canary into #pw (asserting the real field received it over raw CDP) and starts a network
    /// capture, so the HAR export has material whatever the toggles do next.
    async fn fill_and_capture_network(&self) {
        let output = self.call("fill_secret", json!({ "secret_ref": "vault://team/app/password", "selector": "#pw" })).await;
        let text = all_text(&output);
        assert!(!output.is_error, "fill_secret failed: {text}");
        assert!(text.contains(&format!("[hidden: {} characters]", CANARY.chars().count())), "{text}");
        assert!(!text.contains(CANARY), "the canary reached fill output: {text}");
        let raw = support::evaluate(&self.cdp, "document.getElementById('pw').value").await;
        assert_eq!(raw, json!(CANARY), "the real field received the canary");
        assert!(!self.call("network", json!({ "action": "start" })).await.is_error);
        support::evaluate(&self.cdp, "fetch('/api').then(r => r.text())").await;
    }

    async fn set_password_type(&self, ty: &str) {
        support::evaluate(&self.cdp, &format!("document.getElementById('pw').type = '{ty}'")).await;
    }
}

fn all_text(output: &ToolOutput) -> String {
    let mut text = output
        .content
        .iter()
        .filter_map(|content| match content {
            browse_core::Content::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(structured) = &output.structured_content {
        text.push_str(&serde_json::to_string(structured).unwrap());
    }
    text
}

fn expect_refusal(output: &ToolOutput, needle: &str) {
    let text = all_text(output);
    assert!(output.is_error, "expected refusal ({needle}): {text}");
    assert!(text.contains(needle), "refusal must say {needle:?}: {text}");
    assert!(!text.contains(CANARY), "the canary reached a refused capture: {text}");
    assert!(
        output.content.iter().all(|content| !matches!(content, browse_core::Content::Image { .. })),
        "a refused capture returned an image: {:?}",
        output.content.iter().map(|content| match content {
            browse_core::Content::Text { .. } => "text",
            browse_core::Content::Image { .. } => "image",
        }).collect::<Vec<_>>()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn revealed_password_refuses_snapshot_screenshot_recording_har_and_eval_in_chrome() {
    let Some(h) = Harness::start().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    h.fill_and_capture_network().await;

    // Show-password toggle on: the filled field is now rendered in plain text.
    h.set_password_type("text").await;

    expect_refusal(&h.call("snapshot", json!({})).await, "re-mask the password field before capturing");
    expect_refusal(&h.call("screenshot", json!({})).await, "re-mask the password field before capturing");
    expect_refusal(&h.call("recording", json!({ "action": "start", "path": "clip.mkv" })).await, "re-mask the password field before capturing");
    let recording_status = h.ok("recording", json!({ "action": "status" })).await;
    assert!(recording_status.contains("\"recording\":false"), "no recording may have started: {recording_status}");
    expect_refusal(&h.call("network_har", json!({ "action": "export" })).await, "re-mask the password field before capturing");
    expect_refusal(
        &h.call("eval", json!({ "expression": "(el) => el.value", "selector": "#pw" })).await,
        "re-mask the password field before capturing",
    );

    // Re-mask: every capture works again.
    h.set_password_type("password").await;
    let snapshot = h.ok("snapshot", json!({})).await;
    assert!(!snapshot.contains(CANARY), "the canary reached the re-masked snapshot: {snapshot}");
    let shot = h.call("screenshot", json!({})).await;
    assert!(!shot.is_error, "re-masked screenshot failed: {}", all_text(&shot));
    assert!(shot.content.iter().any(|content| matches!(content, browse_core::Content::Image { .. })), "no image returned");
    h.ok("recording", json!({ "action": "start", "path": "clip.mkv" })).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let stopped = h.ok("recording", json!({ "action": "stop" })).await;
    assert!(stopped.contains("clip.mkv"), "{stopped}");
    h.ok("network", json!({ "action": "stop" })).await;
    let har = h.ok("network_har", json!({ "action": "export" })).await;
    assert!(!har.contains(CANARY), "the canary reached the HAR result: {har}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn main_world_eval_transform_refused_after_fill_in_chrome() {
    let Some(h) = Harness::start().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    h.fill_and_capture_network().await;

    // B9: the field stays masked (type=password), but main-world eval that transforms the filled value
    // (btoa) refuses before running; the canary and its base64 form appear nowhere.
    let transformed = h.call("eval", json!({ "expression": "(el) => btoa(el.value)", "selector": "#pw", "world": "main" })).await;
    expect_refusal(&transformed, "world \"main\" is refused");

    // Isolated world stays allowed, and a direct read-back comes back scrubbed.
    let isolated = h.ok("eval", json!({ "expression": "(el) => el.value", "selector": "#pw" })).await;
    assert!(isolated.contains("[redacted]"), "isolated read-back must be scrubbed: {isolated}");
    assert!(!isolated.contains(CANARY), "{isolated}");
}
