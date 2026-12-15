//! Set-of-Mark (SoM) tests: the `som: true` option of `screenshot` against a throwaway headless Chromium, plus the
//! no-Chrome checks (option, not a tool). The B10 case fills a canary into a real password field and toggles it to
//! plain text: `som: true` must refuse before any capture or AX read, and after re-masking must never carry the
//! canary in the map. Skipped when no Chromium is found; set BROWSE_TEST_CHROME to choose one.

mod support;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use async_trait::async_trait;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use browse_core::testing::SingleTabBrowser;
use browse_core::{Browser, Content, HandoffResult, TabDriver, TabId, TabInfo, TabOptions, Tool, ToolContext, ToolOutput};
use serde_json::{Value, json};

const CANARY: &str = "SOM-Canary-4d2e";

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

fn has_image(output: &ToolOutput) -> bool {
    output.content.iter().any(|content| matches!(content, Content::Image { .. }))
}

#[test]
fn som_is_an_option_not_a_new_tool() {
    let tools = browse_capture::tools();
    assert_eq!(tools.len(), 11, "the tool count stays intact");
    assert!(tools.iter().all(|tool| tool.spec().name != "som"), "som must not become a tool");
    let screenshot = tools.iter().find(|tool| tool.spec().name == "screenshot").expect("the screenshot tool");
    let som = &screenshot.spec().input_schema["properties"]["som"];
    assert_eq!(som["type"], json!("boolean"), "{som}");
    assert!(som["description"].as_str().unwrap().contains("viewport PNG"), "{som}");
}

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

/// Mirrors the relay's pair binding for the one loopback page origin: the frame origin must be the tab's allowed
/// origin and one of the origins the resolved secret is bound to.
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
    async fn state(&self, tab: TabId) -> Result<Arc<browse_core::TabState>> {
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

/// Live harness over one throwaway Chromium tab; `tools` is the page + capture tool set the relay exposes.
struct Harness {
    _chrome: support::Chrome,
    cdp: Arc<support::WsCdp>,
    ctx: ToolContext,
    tools: Vec<Arc<dyn Tool>>,
    _root: std::path::PathBuf,
}

impl Harness {
    async fn start_with_blind_browser() -> Option<Harness> {
        let (chrome, cdp) = support::launch().await?;
        let port = support::serve().await;
        let origin = format!("http://127.0.0.1:{port}");
        let root = std::env::temp_dir().join(format!("som-files-{}", support::rand_suffix()));
        std::fs::create_dir_all(&root).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).ok()?;
        }
        let root = std::fs::canonicalize(root).ok()?;
        let driver: Arc<dyn TabDriver> = browse_cdp::CdpTabDriver::new(cdp.clone());
        let inner = SingleTabBrowser::new(driver).with_human(false).with_busy(Arc::new(Mutex::new(HashMap::new())));
        let browser = BlindBrowser { inner, resolver: Arc::new(FakeResolver { origin: origin.clone() }), allowed_origin: origin.clone() };
        let ctx = ToolContext { browser: Arc::new(browser), file_roots: vec![root.clone()] };
        let mut tools = browse_page::tools();
        tools.extend(browse_capture::tools());
        let harness = Harness { _chrome: chrome, cdp, ctx, tools, _root: root };
        harness.ok("navigate", json!({ "url": format!("{origin}/") })).await;
        harness
            .ok("eval", json!({ "expression": "document.body.insertAdjacentHTML('beforeend', '<label>Password <input id=\"pw\" type=\"password\" name=\"pw\"></label>')" }))
            .await;
        Some(harness)
    }

    async fn call(&self, name: &str, mut args: Value) -> ToolOutput {
        let tool = self.tools.iter().find(|tool| tool.spec().name == name).unwrap_or_else(|| panic!("no tool {name}"));
        if let Some(map) = args.as_object_mut()
            && !map.contains_key("tab")
        {
            map.insert("tab".into(), json!(1));
        }
        tool.call(self.ctx.clone(), args).await.unwrap()
    }

    async fn ok(&self, name: &str, args: Value) -> ToolOutput {
        let output = self.call(name, args.clone()).await;
        assert!(!output.is_error, "{name} {args} failed: {}", text_of(&output));
        output
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn som_marks_interactive_elements_on_a_viewport_png_in_chrome() {
    let Some((_chrome, cdp)) = support::launch().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    let port = support::serve().await;
    let (ctx, _root, _busy) = support::context(&cdp);
    support::goto(&cdp, &format!("http://127.0.0.1:{port}/")).await;
    support::evaluate(&cdp, "document.getElementById('spin').style.animationPlayState = 'paused'").await;

    let plain = support::call(&ctx, "screenshot", json!({})).await;
    let marked = support::call(&ctx, "screenshot", json!({ "som": true })).await;
    let summary = support::text(&marked);
    let som = summary["som"].as_array().unwrap_or_else(|| panic!("no som map: {summary}"));
    assert!(!som.is_empty(), "the test page has interactive elements");
    for (index, node) in som.iter().enumerate() {
        assert_eq!(node["n"], json!(index as u32 + 1), "numbers are 1..N in order: {node}");
        assert!(node["backend_node_id"].as_i64().is_some_and(|id| id > 0), "{node}");
        assert!(node["role"].as_str().is_some_and(|role| !role.is_empty()), "{node}");
        assert!(node.get("value").is_none(), "the map never carries a field value: {node}");
        let bounds = &node["bounds"];
        for key in ["x", "y", "width", "height"] {
            assert!(bounds[key].as_f64().is_some(), "{node}");
        }
        assert!(bounds["x"].as_f64().unwrap() >= 0.0 && bounds["y"].as_f64().unwrap() >= 0.0, "bounds are viewport-relative: {node}");
        assert!(bounds["width"].as_f64().unwrap() > 0.0 && bounds["height"].as_f64().unwrap() > 0.0, "{node}");
    }
    let go = som.iter().find(|node| node["role"] == "button" && node["name"] == "Go").unwrap_or_else(|| panic!("Go not marked: {som:?}"));
    // Numbering and map are stable across calls.
    let again = support::text(&support::call(&ctx, "screenshot", json!({ "som": true })).await);
    assert_eq!(again["som"], summary["som"]);

    // The overlay is really on the PNG: the tag above Go is purple in the marked image, absent from the plain one.
    let plain_pixels = browse_capture::pixeldiff::decode_png(&support::image(&plain)).unwrap();
    let marked_pixels = browse_capture::pixeldiff::decode_png(&support::image(&marked)).unwrap();
    assert_eq!((plain_pixels.width, plain_pixels.height), (marked_pixels.width, marked_pixels.height));
    let tag_colors = [[0x7c, 0x3a, 0xed], [0xa7, 0x8b, 0xfa]];
    // Image pixels per CSS pixel (the CSS-scale screenshot normalizes the device pixel ratio away).
    let viewport_width = support::evaluate(&cdp, "innerWidth").await.as_f64().unwrap();
    let scale = marked_pixels.width as f64 / viewport_width;
    let x0 = (go["bounds"]["x"].as_f64().unwrap().max(0.0) * scale) as u32;
    let y0 = ((go["bounds"]["y"].as_f64().unwrap() - 18.0).max(0.0) * scale) as u32;
    let has_tag = |image: &browse_capture::pixeldiff::Rgba| {
        (y0..(y0 + (18.0 * scale) as u32).min(image.height)).any(|y| {
            (x0..(x0 + (24.0 * scale) as u32).min(image.width)).any(|x| {
                let offset = ((y * image.width + x) * 4) as usize;
                tag_colors.contains(&[image.data[offset], image.data[offset + 1], image.data[offset + 2]])
            })
        })
    };
    assert!(has_tag(&marked_pixels), "no tag drawn at {x0},{y0}");
    assert!(!has_tag(&plain_pixels), "the plain screenshot already had tag pixels at {x0},{y0}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn som_false_or_absent_keeps_todays_output_in_chrome() {
    let Some((_chrome, cdp)) = support::launch().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    let port = support::serve().await;
    let (ctx, _root, _busy) = support::context(&cdp);
    support::goto(&cdp, &format!("http://127.0.0.1:{port}/")).await;
    support::evaluate(&cdp, "document.getElementById('spin').style.animationPlayState = 'paused'").await;

    let absent = support::call(&ctx, "screenshot", json!({})).await;
    let off = support::call(&ctx, "screenshot", json!({ "som": false })).await;
    assert_eq!(support::text(&absent), support::text(&off));
    assert!(support::text(&off).get("som").is_none(), "som: false adds nothing to the summary");
    assert_eq!(support::image(&absent), support::image(&off), "som: false returns the same image");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn som_restrictions_are_user_errors_in_chrome() {
    let Some((_chrome, cdp)) = support::launch().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    let port = support::serve().await;
    let (ctx, _root, _busy) = support::context(&cdp);
    support::goto(&cdp, &format!("http://127.0.0.1:{port}/")).await;
    let screenshot = support::tool("screenshot");
    for (args, needle) in [
        (json!({ "som": true, "format": "jpeg" }), "som works on viewport PNG screenshots only"),
        (json!({ "som": true, "format": "webp" }), "som works on viewport PNG screenshots only"),
        (json!({ "som": true, "fullPage": true }), "som works on viewport PNG screenshots only"),
        (json!({ "som": true, "clip": { "x": 0, "y": 0, "width": 10, "height": 10 } }), "som works on viewport PNG screenshots only"),
        (json!({ "som": true, "selector": "#box" }), "som works on viewport PNG screenshots only"),
        (json!({ "som": true, "labels": true }), "use either labels or som, not both"),
    ] {
        let output = screenshot.call(ctx.clone(), support::in_tab(args.clone())).await.unwrap();
        let text = text_of(&output);
        assert!(output.is_error, "{args} must be refused: {text}");
        assert!(text.contains(needle), "{args}: {text}");
        assert!(!has_image(&output), "{args} returned an image: {text}");
        assert!(!text.contains("\"som\""), "{args}: no map on a refused call: {text}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn som_bounds_follow_the_scroll_offset_in_chrome() {
    let Some((_chrome, cdp)) = support::launch().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    let port = support::serve().await;
    let (ctx, _root, _busy) = support::context(&cdp);
    support::goto(&cdp, &format!("http://127.0.0.1:{port}/")).await;
    // Make the page scrollable (the fixture is shorter than the viewport) and scroll it.
    support::evaluate(&cdp, "document.body.insertAdjacentHTML('beforeend', '<div style=\"height:3000px\"></div>')").await;
    support::evaluate(&cdp, "window.scrollTo(0, 40)").await;
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(support::evaluate(&cdp, "window.scrollY").await.as_f64(), Some(40.0), "the page must really be scrolled");

    let summary = support::text(&support::call(&ctx, "screenshot", json!({ "som": true })).await);
    let som = summary["som"].as_array().unwrap().clone();
    let go = som.iter().find(|node| node["role"] == "button" && node["name"] == "Go").unwrap_or_else(|| panic!("Go not marked: {som:?}"));
    let rect: Vec<f64> = serde_json::from_value(
        support::evaluate(&cdp, "(() => { const r = document.getElementById('go').getBoundingClientRect(); return [r.x, r.y, r.width, r.height] })()").await,
    )
    .unwrap();
    for (key, expected) in ["x", "y", "width", "height"].into_iter().zip(rect) {
        let got = go["bounds"][key].as_f64().unwrap();
        assert!((got - expected).abs() <= 1.5, "bounds {key}: som {got} vs getBoundingClientRect {expected} ({go})");
    }

    // Scrolled past it: the button leaves the map instead of keeping document coordinates.
    support::evaluate(&cdp, "window.scrollTo(0, document.body.scrollHeight)").await;
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    let top = support::evaluate(&cdp, "document.getElementById('go').getBoundingClientRect().top").await.as_f64().unwrap();
    assert!(top < 0.0, "the Go button must be above the viewport after scrolling, top={top}");
    let summary = support::text(&support::call(&ctx, "screenshot", json!({ "som": true })).await);
    let som = summary["som"].as_array().unwrap();
    assert!(!som.iter().any(|node| node["role"] == "button" && node["name"] == "Go"), "an off-screen element must not be marked: {som:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn som_refuses_a_revealed_password_before_capture_in_chrome() {
    let Some(h) = Harness::start_with_blind_browser().await else {
        assert!(std::env::var_os("BROWSE_TEST_CHROME").is_none(), "BROWSE_TEST_CHROME is set but Chromium did not launch");
        eprintln!("skipping: no Chromium found");
        return;
    };
    let filled = h.ok("fill_secret", json!({ "secret_ref": "vault://team/app/password", "selector": "#pw" })).await;
    let filled_text = text_of(&filled);
    assert!(filled_text.contains(&format!("[hidden: {} characters]", CANARY.chars().count())), "{filled_text}");
    assert!(!filled_text.contains(CANARY), "the canary reached the fill output");
    // The real field received it (raw CDP read; never printed).
    assert_eq!(support::evaluate(&h.cdp, "document.getElementById('pw').value").await, json!(CANARY));

    // Show-password toggle on: the filled field is rendered in plain text, so som: true must refuse before any
    // capture or AX read, with no image and no map.
    support::evaluate(&h.cdp, "document.getElementById('pw').type = 'text'").await;
    let refused = h.call("screenshot", json!({ "som": true })).await;
    let refused_text = text_of(&refused);
    assert!(refused.is_error, "som: true must refuse a revealed password: {refused_text}");
    assert!(refused_text.contains("re-mask the password field before capturing"), "{refused_text}");
    assert!(!refused_text.contains(CANARY), "the canary reached a refused capture");
    assert!(!has_image(&refused), "a refused capture returned an image");
    assert!(!refused_text.contains("\"som\""), "a refused capture returned a map: {refused_text}");

    // Re-masked: som works again, and the password field is only ever named, never valued.
    support::evaluate(&h.cdp, "document.getElementById('pw').type = 'password'").await;
    let marked = h.ok("screenshot", json!({ "som": true })).await;
    let marked_text = text_of(&marked);
    assert!(!marked_text.contains(CANARY), "the canary reached the som map: {marked_text}");
    let summary: Value = serde_json::from_str(&marked_text).unwrap();
    let som = summary["som"].as_array().unwrap();
    let password = som.iter().find(|node| node["name"] == "Password").unwrap_or_else(|| panic!("the password field must be marked by its label: {som:?}"));
    assert!(!password["name"].as_str().unwrap().contains(CANARY));
}
