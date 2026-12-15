//! Bot-challenge and block-page detection (cli/src/execute/challenge-detection.ts).
//!
//! - `non-interactive`: an interstitial the browser clears by itself; browse waits for it, up to a bound.
//! - `interactive`: a challenge only a person should answer; browse reports it and recommends handoff.
//! - `block`: the site refused the visit outright; retrying makes it worse.
//!
//! Generic phrases only count on short pages, so an article that mentions them is not a challenge.

use std::sync::Arc;
use std::time::{Duration, Instant};

use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::page::{Element, ElementOr, TabPage, v};

pub const PROBE_SELECTORS: &[&str] = &[
    "#challenge-form",
    "#challenge-running",
    "#challenge-stage",
    "#cf-challenge-running",
    ".cf-turnstile",
    "#cf-error-details",
    "#sec-if-cpt-container",
    "#sec-cpt-if",
    "#sec-text-if",
    "#ddv1-captcha-container",
    "#px-captcha",
    "#px-captcha-wrapper",
    "[id^='px-captcha']",
    "#main-iframe[src*='_Incapsula_Resource']",
    "#captcha-container awswaf-captcha",
    "awswaf-captcha",
    "#challenge-container",
    ".g-recaptcha",
    "iframe[src*='/recaptcha/'][title*='challenge']",
    ".h-captcha",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub text_length: usize,
    #[serde(default)]
    pub frame_urls: Vec<String>,
    #[serde(default)]
    pub script_srcs: Vec<String>,
    #[serde(default)]
    pub selectors: Vec<String>,
    #[serde(default)]
    pub visible_selectors: Vec<String>,
}

/// A challenge element's box in main-frame viewport CSS pixels, as `getBoundingClientRect` composes through its
/// enclosing iframes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RectCss {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detection {
    pub vendor: &'static str,
    pub kind: &'static str,
    pub signal: String,
    /// The first visible probe selector (the one a handoff would point at), when the page shows one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    /// The frame the selector matched in: the main frame id, or a child frame id reached through its owner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect_css: Option<RectCss>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub vendor: &'static str,
    pub kind: &'static str,
    pub signal: String,
    pub status: &'static str,
    pub url: String,
    #[serde(rename = "waitedMs")]
    pub waited_ms: u64,
    pub recommendation: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect_css: Option<RectCss>,
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("challenge pattern")
}

fn short(probe: &Probe) -> bool {
    probe.text_length < 1_500
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    host.split(':').next().unwrap_or("").to_ascii_lowercase()
}

fn signal(value: String) -> String {
    value.chars().take(160).collect()
}

/// The first probe selector the page shows, in probe order.
pub fn first_visible(probe: &Probe) -> Option<&'static str> {
    PROBE_SELECTORS.iter().copied().find(|selector| probe.visible_selectors.iter().any(|visible| visible == selector))
}

/// Classify a probed page, or None when it doesn't look like a challenge or block page.
pub fn classify(probe: &Probe) -> Option<Detection> {
    let selector = first_visible(probe).map(str::to_string);
    let title = probe.title.trim().to_lowercase();
    let text = probe.text.to_lowercase();
    let host = host_of(&probe.url);
    let has = |selector: &str| probe.selectors.iter().any(|s| s == selector);
    let visible = |selector: &str| probe.visible_selectors.iter().any(|s| s == selector);
    let frame = |pattern: &str| {
        let regex = re(pattern);
        probe.frame_urls.iter().find(|url| regex.is_match(url)).cloned()
    };
    let script = |pattern: &str| {
        let regex = re(pattern);
        probe.script_srcs.iter().find(|src| regex.is_match(src)).cloned()
    };
    let d = |vendor, kind, signal: String| Some(Detection { vendor, kind, signal, selector: selector.clone(), frame: None, rect_css: None });

    // Cloudflare
    if re("sorry, you have been blocked").is_match(&text) && (has("#cf-error-details") || text.contains("cloudflare")) {
        return d("cloudflare", "block", "text: Sorry, you have been blocked".into());
    }
    let interstitial = re(r"^just a moment\b|^attention required! \| cloudflare|^checking your browser|^un instant|^einen moment").is_match(&title)
        || has("#challenge-form")
        || has("#challenge-running")
        || has("#cf-challenge-running")
        || has("#challenge-stage");
    let turnstile = frame(r"^https://challenges\.cloudflare\.com/.*(turnstile|challenge-platform)");
    if interstitial || (turnstile.is_some() && short(probe)) {
        let widget = visible(".cf-turnstile") || re("verify you are human by completing|click to verify|confirm you are human").is_match(&text);
        let found = if interstitial { signal(format!("title: {}", probe.title.trim())) } else { signal(format!("iframe {}", turnstile.unwrap_or_default())) };
        return d("cloudflare", if widget { "interactive" } else { "non-interactive" }, found);
    }

    // PerimeterX / HUMAN
    if has("#px-captcha") || has("#px-captcha-wrapper") || has("[id^='px-captcha']") || re("press (?:&|and) hold").is_match(&text) {
        return d("perimeterx", "interactive", if has("#px-captcha") { "element #px-captcha".into() } else { "text: Press & Hold".into() });
    }

    // DataDome
    let datadome = frame(r"captcha-delivery\.com");
    if datadome.is_some() || has("#ddv1-captcha-container") {
        let non_interactive = datadome.as_deref().map(|url| url.contains("/interstitial/")).unwrap_or(false);
        let found = match &datadome {
            Some(url) => signal(format!("iframe {url}")),
            None => "element #ddv1-captcha-container".into(),
        };
        return d("datadome", if non_interactive { "non-interactive" } else { "interactive" }, found);
    }

    // Akamai Bot Manager
    if has("#sec-if-cpt-container") || has("#sec-cpt-if") || has("#sec-text-if") {
        let interactive = visible("#sec-cpt-if") && re("verify|press|slide|captcha").is_match(&text);
        return d("akamai", if interactive { "interactive" } else { "non-interactive" }, "element #sec-if-cpt-container".into());
    }
    if title == "access denied" && text.contains("you don't have permission to access") && re(r"reference #?\d").is_match(&text) {
        return d("akamai", "block", "title: Access Denied (Akamai reference)".into());
    }

    // Imperva / Incapsula
    let incapsula = frame("_Incapsula_Resource").or_else(|| script("_Incapsula_Resource"));
    if incapsula.is_some() || has("#main-iframe[src*='_Incapsula_Resource']") {
        let captcha = re("captcha|verify you are human|i am human").is_match(&text) || frame("hcaptcha|recaptcha").is_some();
        if re("request unsuccessful|incapsula incident id").is_match(&text) && !captcha {
            return d("imperva", "block", "text: Request unsuccessful (Incapsula)".into());
        }
        return d(
            "imperva",
            if captcha { "interactive" } else { "non-interactive" },
            signal(format!("resource {}", incapsula.unwrap_or_else(|| "_Incapsula_Resource".into()))),
        );
    }
    if text.contains("incapsula incident id") && short(probe) {
        return d("imperva", "block", "text: Incapsula incident ID".into());
    }

    // AWS WAF
    if has("awswaf-captcha") || has("#captcha-container awswaf-captcha") {
        return d("aws-waf", "interactive", "element awswaf-captcha".into());
    }
    if let Some(src) = script(r"\.awswaf\.com/")
        && short(probe)
        && (has("#challenge-container") || probe.text_length < 300)
    {
        return d("aws-waf", "non-interactive", signal(format!("script {src}")));
    }

    // Captcha walls: a page that is mostly a reCAPTCHA or hCaptcha widget.
    if short(probe) {
        let recaptcha = frame(r"^https://www\.(?:google|recaptcha)\.(?:com|net)/recaptcha/(?:api2|enterprise)/anchor");
        let hcaptcha = frame(r"^https://(?:newassets\.|assets\.)?hcaptcha\.com/captcha/");
        let wall = re("verify you are (?:a )?human|are you a robot|not a robot|unusual traffic|security check|complete the captcha|captcha").is_match(&text)
            || re("captcha|security check|verify").is_match(&title);
        if let (Some(url), true) = (&hcaptcha, wall) {
            return d("hcaptcha", "interactive", signal(format!("iframe {url}")));
        }
        if let (Some(url), true) = (&recaptcha, wall) {
            return d("recaptcha", "interactive", signal(format!("iframe {url}")));
        }
        if host.starts_with("www.google.") && probe.url.contains("/sorry/") {
            return d("recaptcha", "interactive", "url: google.com/sorry".into());
        }
    }

    // Generic block and verification pages, short pages only.
    if short(probe) {
        if re("^(?:access denied|403 forbidden|forbidden|blocked|request blocked|you have been blocked)$").is_match(&title)
            || re(r"^(?:access to this page has been denied|access denied)\b").is_match(text.trim())
        {
            let shown = if probe.title.trim().is_empty() { text.trim().chars().take(60).collect::<String>() } else { probe.title.trim().to_string() };
            return d("generic", "block", signal(format!("title: {shown}")));
        }
        let both = format!("{title}\n{text}");
        if re(r"verify (?:that )?you are (?:a )?human|confirm you are (?:a )?human|are you a robot\?|pardon our interruption|please verify you are a human|\bbot (?:check|detection)\b").is_match(&both) {
            let found = re(r"verify[^.\n]*human|confirm[^.\n]*human|are you a robot|pardon our interruption|\bbot (?:check|detection)\b")
                .find(&both)
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| "verification".into());
            return d("generic", "interactive", signal(format!("text: {found}")));
        }
    }
    None
}

/// How long browse waits for a non-interactive challenge to clear (OPENCODE_BROWSER_CHALLENGE_WAIT_MS, 0 to 60000).
pub fn wait_ms() -> u64 {
    std::env::var("OPENCODE_BROWSER_CHALLENGE_WAIT_MS").ok().and_then(|v| v.parse::<u64>().ok()).filter(|v| *v <= 60_000).unwrap_or(15_000)
}

async fn probe(page: &Arc<TabPage>) -> Option<Option<Probe>> {
    let url = page.main_url();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Some(None);
    }
    let main = page.main_frame();
    let result = tokio::time::timeout(Duration::from_secs(2), page.call_value(&main, "probe", vec![v(PROBE_SELECTORS)], false)).await;
    let value: Value = match result {
        Ok(Ok(value)) => value,
        _ => return None,
    };
    let mut probe: Probe = serde_json::from_value(value).ok()?;
    probe.frame_urls = page.frames().into_iter().map(|f| f.url).take(50).collect();
    Some(Some(probe))
}

/// Resolves the first element matching `selector`: the main frame first, then each attached child frame (the
/// frame-owner chain maps its box back to the page).
pub(crate) async fn locate(page: &Arc<TabPage>, selector: &str) -> Option<Element> {
    let main = page.main_frame();
    if let Ok(ElementOr::Element(element)) = page.call_element_result(&main, "first", vec![v(selector)], false).await {
        return Some(element);
    }
    for frame in page.frames() {
        if frame.id == main {
            continue;
        }
        if let Ok(ElementOr::Element(element)) = page.call_element_result(&frame.id, "first", vec![v(selector)], false).await {
            return Some(element);
        }
    }
    None
}

/// The element's frame and main-frame viewport CSS box, when it still has one.
pub(crate) async fn target(page: &Arc<TabPage>, selector: &str) -> Option<(String, RectCss)> {
    let element = locate(page, selector).await?;
    let (x, y, width, height) = page.element_rect_in_page(&element).await.ok()?;
    Some((element.frame.clone(), RectCss { x, y, width, height }))
}

/// Attach the challenge target (selector already set by `classify`) to a detection, best effort: a page that
/// re-rendered it away still keeps the detection, it just has no frame/rect. Bounded like the probe so a slow
/// frame never delays the verdict.
async fn with_target(page: &Arc<TabPage>, mut detection: Detection) -> Detection {
    if let Some(selector) = detection.selector.clone()
        && let Ok(Some((frame, rect))) = tokio::time::timeout(Duration::from_secs(2), target(page, &selector)).await
    {
        detection.frame = Some(frame);
        detection.rect_css = Some(rect);
    }
    detection
}

/// Classify the page; wait out a non-interactive challenge for up to `wait`. None when there's no challenge.
pub async fn detect(page: &Arc<TabPage>, wait: Duration) -> Option<Outcome> {
    if page.dialog().is_some() {
        return None;
    }
    let first = probe(page).await??;
    let mut current = with_target(page, classify(&first)?).await;
    let detected = current.clone();
    let started = Instant::now();
    let mut url = first.url.clone();
    while current.kind == "non-interactive" && started.elapsed() < wait {
        tokio::time::sleep(Duration::from_millis(1_000).min(wait.saturating_sub(started.elapsed()))).await;
        match probe(page).await {
            // Mid-navigation (the challenge often clears by navigating): still waiting.
            None => continue,
            Some(None) => return Some(outcome(current, "cleared", url, started.elapsed(), "continue")),
            Some(Some(next)) => {
                url = next.url.clone();
                match classify(&next) {
                    None => return Some(outcome(current, "cleared", url, started.elapsed(), "continue")),
                    Some(next) => current = with_target(page, next).await,
                }
            }
        }
    }
    let waited = if current == detected && detected.kind != "non-interactive" { Duration::ZERO } else { started.elapsed() };
    let recommendation = if current.kind == "block" { "stop" } else { "handoff" };
    Some(outcome(current, "blocked", url, waited, recommendation))
}

fn outcome(detection: Detection, status: &'static str, url: String, waited: Duration, recommendation: &'static str) -> Outcome {
    Outcome {
        vendor: detection.vendor,
        kind: detection.kind,
        signal: detection.signal,
        status,
        // Only the origin reaches tool output: a path/query/fragment (or userinfo) may carry a token (T-LEAK-14).
        url: origin_of(&url),
        waited_ms: waited.as_millis() as u64,
        recommendation,
        selector: detection.selector,
        frame: detection.frame,
        rect_css: detection.rect_css,
    }
}

/// `scheme://host[:port]` — no userinfo, path, query or fragment, so nothing a URL might carry as a token leaks.
/// Shared core normalizer (ORIGIN-DUP), this caller's flags pinned by `origin_of_matches_pinned_table`;
/// unparseable inputs keep the historical strip-`?#` fallback.
pub(crate) fn origin_of(url: &str) -> String {
    browse_core::origin::origin_of(url, browse_core::origin::OriginOptions::default()).unwrap_or_else(|| url.split(['?', '#']).next().unwrap_or("").to_string())
}

pub fn warning(outcome: &Outcome) -> Option<String> {
    if outcome.status == "cleared" {
        return None;
    }
    let origin = origin_of(&outcome.url);
    if outcome.recommendation == "handoff" {
        let still = if outcome.waited_ms > 0 { format!(", still there after {} s", (outcome.waited_ms as f64 / 1000.0).round()) } else { String::new() };
        return Some(format!(
            "Blocked by a {} {} challenge on {origin} ({}{still}). Try solving it first; if it doesn't clear, don't retry-loop or reload — call handoff(\"Solve the security check on {origin}, then click Continue\") so the user does it, or stop.",
            outcome.vendor, outcome.kind, outcome.signal
        ));
    }
    Some(format!(
        "Blocked: {origin} refused the visit ({}, {}). Don't retry or reload in a loop, which makes the block worse for the user's IP and account: stop, or tell the user.",
        outcome.vendor, outcome.signal
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    use browse_core::{Arg as DriverArg, CallOptions, DocumentId, DriverError, Evaluated, FrameId, RemoteRef, TabDriver, World};
    use serde_json::json;

    fn probe(title: &str, text: &str) -> Probe {
        Probe { url: "https://shop.example/".into(), title: title.into(), text: text.into(), text_length: text.len(), ..Default::default() }
    }

    #[test]
    fn origin_of_matches_pinned_table() {
        // Equivalence pin (ORIGIN-DUP): this caller's semantics (userinfo dropped, infallible) must survive
        // the shared core helper unchanged. Browser URLs are canonical (lowercase); case is not pinned here.
        let cases: &[(&str, &str)] = &[
            ("https://ex.com/a?tok=1", "https://ex.com"),
            ("https://user:pw@ex.com/a", "https://ex.com"),
            ("https://ex.com:8443/a", "https://ex.com:8443"),
            ("about:blank", "about:blank"),
            ("example.com/a?x=1", "example.com/a"),
            ("", ""),
        ];
        for (url, expected) in cases {
            assert_eq!(origin_of(url), *expected, "{url:?}");
        }
    }

    #[test]
    fn cloudflare_interstitial_and_block() {
        let found = classify(&probe("Just a moment...", "Checking your browser")).unwrap();
        assert_eq!((found.vendor, found.kind), ("cloudflare", "non-interactive"));
        let mut blocked = probe("Attention", "Sorry, you have been blocked. Cloudflare Ray ID");
        blocked.selectors.push("#cf-error-details".into());
        assert_eq!(classify(&blocked).unwrap().kind, "block");
    }

    #[test]
    fn long_articles_are_not_challenges() {
        let text = format!("verify you are human {}", "lorem ipsum ".repeat(200));
        assert!(classify(&probe("News", &text)).is_none());
        assert_eq!(classify(&probe("Check", "Please verify you are a human")).unwrap().vendor, "generic");
        assert!(classify(&probe("Robot check", "Robot checks are our new product")).is_none());
        assert_eq!(classify(&probe("Hold on", "Running a bot check")).unwrap().vendor, "generic");
    }

    #[test]
    fn perimeterx_and_google_sorry() {
        assert_eq!(classify(&probe("x", "Press & Hold to confirm")).unwrap().vendor, "perimeterx");
        let mut sorry = probe("Sorry", "unusual traffic");
        sorry.url = "https://www.google.com/sorry/index".into();
        assert_eq!(classify(&sorry).unwrap().signal, "url: google.com/sorry");
    }

    #[test]
    fn warning_text() {
        let outcome = Outcome {
            vendor: "cloudflare",
            kind: "interactive",
            signal: "title: Just a moment...".into(),
            status: "blocked",
            url: "https://a.example/x?y".into(),
            waited_ms: 0,
            recommendation: "handoff",
            selector: None,
            frame: None,
            rect_css: None,
        };
        assert!(warning(&outcome).unwrap().contains("on https://a.example ("));
    }

    #[test]
    fn outcome_url_exposes_only_the_origin() {
        let detection =
            Detection { vendor: "cloudflare", kind: "interactive", signal: "title: Just a moment...".into(), selector: None, frame: None, rect_css: None };
        let blocked = outcome(detection.clone(), "blocked", "https://shop.example/login?token=CANARY#frag".into(), Duration::ZERO, "handoff");
        assert_eq!(blocked.url, "https://shop.example");
        let serialized = serde_json::to_string(&blocked).unwrap();
        assert!(!serialized.contains("CANARY"), "{serialized}");
        assert!(!serialized.contains("token"), "{serialized}");
        let text = warning(&blocked).unwrap();
        assert!(!text.contains("CANARY"), "{text}");
        assert!(text.contains("https://shop.example ("));

        // Userinfo and a port: the origin keeps the port, drops the credentials.
        let blocked = outcome(detection, "blocked", "https://user:CANARY@shop.example:8443/x?token=CANARY".into(), Duration::ZERO, "handoff");
        assert_eq!(blocked.url, "https://shop.example:8443");
        assert!(!serde_json::to_string(&blocked).unwrap().contains("CANARY"));
        assert!(!warning(&blocked).unwrap().contains("CANARY"));
    }

    #[test]
    fn first_visible_selector_follows_probe_order() {
        let mut page = probe("Just a moment...", "Checking your browser");
        page.visible_selectors = vec![".cf-turnstile".into(), "#challenge-form".into()];
        let found = classify(&page).unwrap();
        assert_eq!(found.selector.as_deref(), Some("#challenge-form"));
        assert_eq!(found.frame, None);
        assert_eq!(found.rect_css, None);

        // No visible selector: the detection stands, it just has no target.
        let plain = classify(&probe("Just a moment...", "Checking your browser")).unwrap();
        assert_eq!(plain.selector, None);
        assert_eq!((plain.vendor, plain.kind), ("cloudflare", "non-interactive"));
    }

    #[test]
    fn rect_and_target_serialize_under_the_documented_names() {
        let detection = Detection {
            vendor: "cloudflare",
            kind: "interactive",
            signal: "element .cf-turnstile".into(),
            selector: Some(".cf-turnstile".into()),
            frame: Some("main".into()),
            rect_css: Some(RectCss { x: 1.5, y: 2.0, width: 30.0, height: 40.0 }),
        };
        let value = serde_json::to_value(outcome(detection, "blocked", "https://a.example/".into(), Duration::ZERO, "handoff")).unwrap();
        assert_eq!(value["selector"], ".cf-turnstile");
        assert_eq!(value["frame"], "main");
        assert_eq!(value["rect_css"], json!({ "x": 1.5, "y": 2.0, "width": 30.0, "height": 40.0 }));
        assert_eq!(value["waitedMs"], 0);
    }

    /// A tab whose helpers answer `first`/`rect`/`scrollIntoView`/`frameOffset` from canned data.
    struct FakeTab {
        events: tokio::sync::broadcast::Sender<browse_core::PageEvent>,
        frames: Vec<browse_core::Frame>,
        elements: std::collections::HashMap<String, std::collections::HashMap<String, Element>>,
        rects: std::collections::HashMap<String, Value>,
        offsets: std::collections::HashMap<String, (f64, f64)>,
    }

    fn frame(id: &str, parent: Option<&str>, document: u64) -> browse_core::Frame {
        browse_core::Frame {
            id: FrameId::from(id),
            parent: parent.map(FrameId::from),
            url: format!("https://{id}.example/"),
            name: String::new(),
            document: DocumentId(document),
        }
    }

    fn element(frame: &str, document: u64, token: &str) -> Element {
        Element { frame: frame.into(), handle: RemoteRef::new(FrameId::from(frame), World::Isolated, DocumentId(document), token) }
    }

    fn called_method(declaration: &str) -> &str {
        declaration.split("this.").nth(1).and_then(|rest| rest.split('(').next()).unwrap_or_default()
    }

    fn called_token(args: &[DriverArg]) -> String {
        args.iter()
            .find_map(|arg| match arg {
                DriverArg::Ref(reference) => Some(reference.token().to_string()),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[async_trait::async_trait]
    impl browse_core::CaptureDriver for FakeTab {
        async fn console(&self) -> browse_core::DriverResult<browse_core::Subscription<browse_core::ConsoleEvent>> {
            Err(DriverError::Unsupported("console"))
        }
        async fn network(&self, _: browse_core::NetworkOptions) -> browse_core::DriverResult<browse_core::Subscription<browse_core::NetworkEvent>> {
            Err(DriverError::Unsupported("network"))
        }
        async fn body(&self, _: &browse_core::RequestId, _: browse_core::BodyKind) -> browse_core::DriverResult<Option<Vec<u8>>> {
            Ok(None)
        }
    }

    #[async_trait::async_trait]
    impl TabDriver for FakeTab {
        fn events(&self) -> tokio::sync::broadcast::Receiver<browse_core::PageEvent> {
            self.events.subscribe()
        }
        async fn frames(&self) -> browse_core::DriverResult<Vec<browse_core::Frame>> {
            Ok(self.frames.clone())
        }
        async fn navigate(&self, _: &str, _: Option<&str>) -> browse_core::DriverResult<Option<browse_core::NavigationId>> {
            Err(DriverError::Unsupported("navigate"))
        }
        async fn reload(&self, _: bool) -> browse_core::DriverResult<()> {
            Err(DriverError::Unsupported("reload"))
        }
        async fn traverse_history(&self, _: i32) -> browse_core::DriverResult<bool> {
            Ok(false)
        }
        async fn evaluate(&self, realm: &browse_core::Realm, _: &str, _: CallOptions) -> browse_core::Eval {
            let document = self.frames.iter().find(|f| f.id == realm.frame).map(|f| f.document).unwrap_or(DocumentId(1));
            Ok(Ok(Evaluated::Object(RemoteRef::new(realm.frame.clone(), World::Isolated, document, format!("helpers:{}", realm.frame.as_str())))))
        }
        async fn call(&self, on: &browse_core::Receiver, declaration: &str, args: &[DriverArg], _: CallOptions) -> browse_core::Eval {
            let frame = match on {
                browse_core::Receiver::Ref(reference) => reference.frame.as_str().to_string(),
                browse_core::Receiver::Global(realm) => realm.frame.as_str().to_string(),
            };
            match called_method(declaration) {
                "first" => {
                    let selector = args
                        .first()
                        .and_then(|arg| match arg {
                            DriverArg::Json(Value::String(raw)) => serde_json::from_str::<Value>(raw).ok(),
                            _ => None,
                        })
                        .and_then(|spec| spec[0]["v"].as_str().map(str::to_string))
                        .unwrap_or_default();
                    match self.elements.get(&frame).and_then(|elements| elements.get(&selector)) {
                        Some(found) => Ok(Ok(Evaluated::Node(found.handle.clone()))),
                        None => Ok(Ok(Evaluated::Json(Value::String("none".into())))),
                    }
                }
                "rect" => {
                    let token = called_token(args);
                    Ok(Ok(Evaluated::Json(self.rects.get(&token).cloned().unwrap_or(Value::Null))))
                }
                "scrollIntoView" => Ok(Ok(Evaluated::Json(Value::Bool(true)))),
                "frameOffset" => {
                    let token = called_token(args);
                    let owner = token.strip_prefix("owner:").unwrap_or(&token);
                    let (x, y) = self.offsets.get(owner).copied().unwrap_or((0.0, 0.0));
                    Ok(Ok(Evaluated::Json(json!({ "x": x, "y": y }))))
                }
                _ => Ok(Ok(Evaluated::Json(Value::Null))),
            }
        }
        async fn release(&self, _: Vec<RemoteRef>) {}
        async fn adopt(&self, _: &RemoteRef, _: World) -> browse_core::DriverResult<RemoteRef> {
            Err(DriverError::Unsupported("adopt"))
        }
        async fn frame_element(&self, child: &FrameId) -> browse_core::DriverResult<RemoteRef> {
            let id = child.as_str();
            let owner = self.frames.iter().find(|f| f.id.as_str() == id).and_then(|f| f.parent.clone()).unwrap_or_else(|| FrameId::from("main"));
            let document = self.frames.iter().find(|f| f.id == owner).map(|f| f.document).unwrap_or(DocumentId(1));
            Ok(RemoteRef::new(owner, World::Isolated, document, format!("owner:{id}")))
        }
        async fn content_frame(&self, _: &RemoteRef) -> browse_core::DriverResult<Option<FrameId>> {
            Ok(None)
        }
        async fn set_files(&self, _: &RemoteRef, _: &[std::path::PathBuf]) -> browse_core::DriverResult<()> {
            Err(DriverError::Unsupported("set_files"))
        }
        async fn pointer(&self, _: browse_core::PointerEvent) -> browse_core::DriverResult<()> {
            Ok(())
        }
        async fn key(&self, _: browse_core::KeyEvent) -> browse_core::DriverResult<()> {
            Ok(())
        }
        async fn insert_text(&self, _: &str) -> browse_core::DriverResult<()> {
            Ok(())
        }
        async fn drag(
            &self,
            _: (f64, f64),
            _: (f64, f64),
            _: &[browse_core::PointerStep],
            _: browse_core::Modifiers,
        ) -> browse_core::DriverResult<browse_core::DragOutcome> {
            Ok(browse_core::DragOutcome::NotDraggable)
        }
        async fn answer_dialog(&self, _: bool, _: Option<&str>) -> browse_core::DriverResult<()> {
            Err(DriverError::NoDialog)
        }
        async fn viewport(&self) -> browse_core::DriverResult<browse_core::Viewport> {
            Err(DriverError::Unsupported("viewport"))
        }
        async fn screenshot(&self, _: browse_core::Screenshot) -> browse_core::DriverResult<browse_core::Image> {
            Err(DriverError::Unsupported("screenshot"))
        }
        fn capture(&self) -> &dyn browse_core::CaptureDriver {
            self
        }
    }

    fn fake(frames: Vec<browse_core::Frame>) -> FakeTab {
        FakeTab {
            events: tokio::sync::broadcast::channel(8).0,
            frames,
            elements: std::collections::HashMap::new(),
            rects: std::collections::HashMap::new(),
            offsets: std::collections::HashMap::new(),
        }
    }

    #[tokio::test]
    async fn a_challenge_rect_is_the_bounding_client_rect_in_page_pixels() {
        let mut tab = fake(vec![frame("main", None, 1)]);
        tab.elements.entry("main".into()).or_default().insert("#challenge-form".into(), element("main", 1, "el-main"));
        tab.rects.insert("el-main".into(), json!({ "x": 12.5, "y": 8.0, "width": 200.0, "height": 60.0 }));
        let page = TabPage::attach(1, Arc::new(tab)).await.unwrap();

        let (found, rect) = target(&page, "#challenge-form").await.unwrap();
        assert_eq!(found, "main");
        assert_eq!(rect, RectCss { x: 12.5, y: 8.0, width: 200.0, height: 60.0 });
    }

    #[tokio::test]
    async fn a_selector_only_the_iframe_has_falls_back_to_the_frame_owner_chain() {
        let mut tab = fake(vec![frame("main", None, 1), frame("child", Some("main"), 2)]);
        tab.elements.entry("child".into()).or_default().insert(".cf-turnstile".into(), element("child", 2, "el-child"));
        tab.rects.insert("el-child".into(), json!({ "x": 10.0, "y": 20.0, "width": 100.0, "height": 50.0 }));
        tab.offsets.insert("child".into(), (30.0, 40.0));
        let page = TabPage::attach(1, Arc::new(tab)).await.unwrap();

        let (found, rect) = target(&page, ".cf-turnstile").await.unwrap();
        assert_eq!(found, "child");
        assert_eq!(rect, RectCss { x: 40.0, y: 60.0, width: 100.0, height: 50.0 });
    }

    #[tokio::test]
    async fn a_vanished_selector_keeps_the_detection_and_drops_the_target() {
        let page = TabPage::attach(1, Arc::new(fake(vec![frame("main", None, 1)]))).await.unwrap();
        let mut probed = probe("Just a moment...", "Checking your browser");
        probed.visible_selectors = vec![".cf-turnstile".into()];
        let filled = with_target(&page, classify(&probed).unwrap()).await;
        assert_eq!((filled.vendor, filled.kind), ("cloudflare", "interactive"));
        assert_eq!(filled.selector.as_deref(), Some(".cf-turnstile"));
        assert_eq!(filled.frame, None);
        assert_eq!(filled.rect_css, None);
    }
}
