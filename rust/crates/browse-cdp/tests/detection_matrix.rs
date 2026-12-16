//! P6-01: detection matrix over a corpus of Raptor sessions, plus Raptor/host capacity.
//!
//! Every session is one real isolated Raptor (`launch_raptor_typed`: own headless Chromium process,
//! own temporary profile, loopback DevTools socket) navigating to one URL. Per session the harness
//! records the HTTP status of the final document, the redirect count, challenge markers visible to
//! the page (title/text, challenge scripts, captcha iframes, challenge element ids), the anti-bot
//! tells probe and a classification `ok` / `blocked` / `inconclusive`.
//!
//! The corpus is local loopback fixtures (deterministic: an ok page, a Cloudflare-shaped challenge,
//! a captcha iframe, 403, 429, a redirect and a redirect into a challenge) plus a fixed list of
//! public, no-login pages. Nothing here logs in, solves a captcha or touches the live relay/user
//! browser. Network failures are recorded as `inconclusive`, never invented as blocks.
//!
//! `raptor_footprint_is_measured_on_this_host` launches Raptors in bounded waves (default
//! `1,4,8,16`) and measures startup and PSS of each process tree, then derives how many fit under
//! a memory budget. Concurrency is capped by env (`BROWSE_TEST_CAPACITY_LEVELS`) so the shared host
//! is never overrun; every Raptor is shut down and its pids are asserted gone.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use browse_cdp::browser::{FlankConfig, launch_raptor_typed};
use browse_core::{BrowserDriver, CallOptions, Evaluated, FrameId, Realm, TabDriver, TabOptions, World};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Upper bound for one session (launch is outside): load + probe.
const SESSION_TIMEOUT: Duration = Duration::from_secs(25);
/// How long the main frame may take to reach `complete` before the session is `inconclusive`.
const LOAD_TIMEOUT: Duration = Duration::from_secs(15);
/// How many times each public URL is visited under the default configuration.
const DEFAULT_PUBLIC_REPEATS: usize = 6;
/// How many times each Flank-subset URL is visited under the Flank configuration.
const FLANK_REPEATS: usize = 2;

/// Public, no-login pages. Kept small and polite: one Raptor per visit, no interaction, no captcha
/// solving. Sites that answer with a challenge are exactly what the matrix wants to record.
const PUBLIC_CORPUS: &[&str] = &[
    "https://example.com/",
    "https://example.org/",
    "https://httpbin.org/html",
    "https://httpbin.org/status/403",
    "https://httpbin.org/status/429",
    "https://www.wikipedia.org/",
    "https://developer.mozilla.org/en-US/",
    "https://www.rust-lang.org/",
    "https://crates.io/",
    "https://github.com/",
    "https://www.cloudflare.com/",
    "https://bot.sannysoft.com/",
    "https://browserleaks.com/",
    "https://nowsecure.nl/",
    "https://www.google.com/",
    "https://duckduckgo.com/",
    "https://www.bing.com/",
    "https://stackoverflow.com/",
    "https://news.ycombinator.com/",
    "https://www.reddit.com/",
    "https://www.amazon.com/",
    "https://www.zillow.com/",
    "https://www.ticketmaster.com/",
    "https://www.datadome.co/",
    "https://www.akamai.com/",
    "https://www.imperva.com/",
    "https://www.hcaptcha.com/",
    "https://www.paypal.com/",
    "https://www.ebay.com/",
    "https://www.walmart.com/",
    "https://www.target.com/",
];

/// The subset re-measured with the Flank (timezone/locale/viewport only: the UA override would
/// introduce tells of its own, so it stays out of the comparison).
const FLANK_SUBSET: &[&str] = &[
    "https://example.com/",
    "https://nowsecure.nl/",
    "https://bot.sannysoft.com/",
    "https://www.cloudflare.com/",
    "https://www.google.com/",
    "https://github.com/",
    "https://www.amazon.com/",
    "https://www.zillow.com/",
];

/// One loopback fixture route: a real origin so screen/permission APIs answer like on a site.
struct Fixture {
    path: &'static str,
    status: u16,
    extra_headers: &'static str,
    body: &'static str,
}

const FIXTURES: &[Fixture] = &[
    Fixture {
        path: "/ok",
        status: 200,
        extra_headers: "",
        body: "<!doctype html><html><head><title>Plain fixture</title></head><body><p>nothing to detect</p></body></html>",
    },
    Fixture {
        path: "/challenge",
        status: 200,
        extra_headers: "",
        body: "<!doctype html><html><head><title>Just a moment...</title><script src=\"/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1\"></script></head><body><div id=\"challenge-form\">checking your browser</div></body></html>",
    },
    Fixture {
        path: "/iframe-challenge",
        status: 200,
        extra_headers: "",
        body: "<!doctype html><html><head><title>Human verification</title></head><body><iframe src=\"/captcha-widget\"></iframe></body></html>",
    },
    Fixture { path: "/captcha-widget", status: 200, extra_headers: "", body: "<!doctype html><title>widget</title><p>captcha widget</p>" },
    Fixture { path: "/status/403", status: 403, extra_headers: "", body: "<!doctype html><title>Forbidden</title><p>forbidden</p>" },
    Fixture { path: "/status/429", status: 429, extra_headers: "retry-after: 60\r\n", body: "<!doctype html><title>Too many requests</title><p>slow down</p>" },
    Fixture { path: "/redirect", status: 302, extra_headers: "location: /ok\r\n", body: "" },
    Fixture { path: "/redirect-challenge", status: 302, extra_headers: "location: /challenge\r\n", body: "" },
];

/// Deterministic expectation for each fixture: the classifier must agree with the page itself.
const FIXTURE_EXPECTATIONS: &[(&str, &str)] = &[
    ("/ok", "ok"),
    ("/challenge", "blocked"),
    ("/iframe-challenge", "blocked"),
    ("/status/403", "blocked"),
    ("/status/429", "blocked"),
    ("/redirect", "ok"),
    ("/redirect-challenge", "blocked"),
];

/// Title substrings of challenge/interstitial pages (lowercase).
const TITLE_MARKERS: &[&str] = &[
    "just a moment",
    "attention required",
    "access denied",
    "captcha",
    "are you a robot",
    "human verification",
    "verify you are human",
    "security check",
    "ddos protection",
    "403 forbidden",
    "too many requests",
    "blocked",
];

/// Visible-text substrings that only appear on a gate/interstitial (lowercase).
const TEXT_MARKERS: &[&str] = &[
    "verify you are human",
    "verifying you are human",
    "checking your browser",
    "just a moment",
    "attention required",
    "unusual traffic",
    "pardon our interruption",
    "please complete the captcha",
    "enable javascript and cookies to continue",
    "request blocked",
    "access denied",
];

/// Resource/id markers of a challenge gate: script or iframe URL / element id contains one.
const RESOURCE_MARKERS: &[&str] = &[
    "cdn-cgi/challenge-platform",
    "captcha-delivery.com",
    "px-captcha",
    "cf-challenge",
    "challenge-form",
    "cf-turnstile",
    "challenges.cloudflare.com",
    "hcaptcha.com/captcha",
    "/_incapsula_resource",
    "sec-cpt",
    "awswaf.com",
    "ddos-guard",
    "sucuri_cloudproxy",
];

/// Iframe hosts that only exist to gate a page behind a captcha.
const CAPTCHA_IFRAME_MARKERS: &[&str] = &["captcha-delivery.com", "px-captcha", "hcaptcha.com/captcha", "challenges.cloudflare.com"];

/// One probe, one round trip: page/navigation facts plus the anti-bot tells, every access guarded.
const PROBE: &str = r#"(async () => {
  const safe = (fn, fallback = null) => { try { return fn(); } catch (_error) { return fallback; } };
  const nav = navigator;
  const entry = safe(() => performance.getEntriesByType('navigation')[0] || null);
  const webgl = safe(() => {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl');
    if (!gl) { return { available: false }; }
    const debug = gl.getExtension('WEBGL_debug_renderer_info');
    return {
      available: true,
      vendor: gl.getParameter(gl.VENDOR),
      renderer: gl.getParameter(gl.RENDERER),
      unmaskedVendor: debug ? gl.getParameter(debug.UNMASKED_VENDOR_WEBGL) : null,
      unmaskedRenderer: debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : null,
    };
  }, { error: true });
  return {
    href: location.href,
    title: safe(() => document.title.slice(0, 200), ''),
    ready_state: safe(() => document.readyState),
    status: entry && typeof entry.responseStatus === 'number' ? entry.responseStatus : null,
    redirects: entry ? entry.redirectCount : null,
    text: safe(() => (document.body ? document.body.innerText : '').slice(0, 4000).toLowerCase(), ''),
    scripts: safe(() => Array.from(document.scripts).map((script) => script.src).filter(Boolean).slice(0, 60), []),
    iframes: safe(() => Array.from(document.querySelectorAll('iframe')).map((frame) => frame.src || '').slice(0, 20), []),
    ids: safe(() => Array.from(document.querySelectorAll('[id]')).map((element) => element.id).slice(0, 200), []),
    tells: {
      webdriver: nav.webdriver,
      user_agent: nav.userAgent,
      headless_user_agent: /HeadlessChrome/.test(nav.userAgent),
      platform: nav.platform,
      language: nav.language,
      languages: safe(() => Array.from(nav.languages), []),
      hardware: {
        hardwareConcurrency: nav.hardwareConcurrency,
        deviceMemory: nav.deviceMemory ?? null,
        maxTouchPoints: nav.maxTouchPoints,
      },
      ua_data: safe(() => nav.userAgentData ? {
        brands: nav.userAgentData.brands,
        mobile: nav.userAgentData.mobile,
        platform: nav.userAgentData.platform,
      } : null),
      plugins: { count: safe(() => nav.plugins.length, -1) },
      chrome_object: safe(() => ({
        present: typeof window.chrome !== 'undefined',
        runtime: typeof window.chrome?.runtime !== 'undefined',
      }), { error: true }),
      notification_permission: safe(() => Notification.permission),
      window: {
        innerWidth, innerHeight, outerWidth, outerHeight,
        screenX, screenY, devicePixelRatio,
        hasFocus: document.hasFocus(),
        visibility: document.visibilityState,
      },
      screen: {
        width: screen.width,
        height: screen.height,
        availWidth: screen.availWidth,
        availHeight: screen.availHeight,
      },
      webgl,
      timezone: safe(() => Intl.DateTimeFormat().resolvedOptions().timeZone),
      runtime_tell: {
        console_debug_getter: safe(() => {
          const descriptor = Object.getOwnPropertyDescriptor(console, 'debug');
          return !!(descriptor && descriptor.get);
        }),
      },
    },
  };
})()"#;

/// The Chromium/Chrome to drive: env first, then the container install, then `PATH`.
fn chrome() -> Option<PathBuf> {
    for var in ["OPENCODE_BROWSER_CHROME", "BROWSE_TEST_CHROME"] {
        if let Some(path) = std::env::var_os(var) {
            return Some(PathBuf::from(path));
        }
    }
    let container = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    if container.is_file() {
        return Some(container);
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        for name in ["google-chrome", "chromium", "chromium-browser", "chrome"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn flank(executable: PathBuf) -> FlankConfig {
    FlankConfig { executable: Some(executable), ..Default::default() }
}

/// Opt-in controlled-egress arm for P6-01 (attribution): every session runs through a clean proxy
/// (`BROWSE_TEST_P6_PROXY`) with the fresh-profile arm marked explicitly
/// (`BROWSE_TEST_P6_PROFILE_FRESH=1`). The values are never recorded: a record only says whether a
/// proxy was configured. Each Raptor already gets its own temporary profile per session, so the
/// fresh flag marks the arm instead of changing profile behaviour. Loopback fixtures stay direct
/// (Chrome's implicit loopback bypass), so the proxy applies to the public corpus only.
#[derive(Clone, Debug, Default, PartialEq)]
struct P6Egress {
    proxy: Option<String>,
    profile_fresh: bool,
}

impl P6Egress {
    fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the two opt-in variables through `lookup` so the parsing is testable without mutating
    /// the process environment (`set_var` is unsafe in edition 2024).
    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let proxy = lookup("BROWSE_TEST_P6_PROXY").map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        let profile_fresh = lookup("BROWSE_TEST_P6_PROFILE_FRESH").is_some_and(|value| value == "1");
        Self { proxy, profile_fresh }
    }

    fn apply(&self, mut flank: FlankConfig) -> FlankConfig {
        if let Some(proxy) = &self.proxy {
            flank.proxy = Some(proxy.clone());
        }
        flank
    }

    /// Per-session metadata: the proxy is only ever "configured"/"direct", never its value or any
    /// credential.
    fn metadata(&self) -> Value {
        json!({
            "proxy": if self.proxy.is_some() { "configured" } else { "direct" },
            "profile_fresh": self.profile_fresh,
        })
    }
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

/// Serves every fixture route on one loopback listener and returns its base URL.
async fn serve_fixtures() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let read = socket.read(&mut request).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&request[..read]).to_string();
                let raw_path = text.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/").to_string();
                let path = raw_path.split('?').next().unwrap_or("/").to_string();
                let fixture = FIXTURES.iter().find(|fixture| fixture.path == path);
                let (status, extra_headers, body) = match fixture {
                    Some(fixture) => (fixture.status, fixture.extra_headers, fixture.body),
                    None => (404, "", "<!doctype html><title>Not found</title><p>not found</p>"),
                };
                let reason = match status {
                    200 => "OK",
                    302 => "Found",
                    403 => "Forbidden",
                    404 => "Not Found",
                    429 => "Too Many Requests",
                    _ => "OK",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\ncontent-type: text/html; charset=utf-8\r\n{extra_headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}

async fn open_tab(driver: &dyn BrowserDriver, url: &str) -> Arc<dyn TabDriver> {
    let target = driver.open(Some(url), &TabOptions::default()).await.expect("opening a Raptor tab");
    driver.attach(&target).await.expect("attaching to the Raptor tab")
}

/// Best effort: a navigation destroys the old execution context mid-poll, so an error just means
/// "not ready yet" and the caller retries.
async fn eval_json(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Main };
    match tab.evaluate(&realm, expression, CallOptions::default()).await {
        Ok(Ok(Evaluated::Json(value))) => Some(value),
        _ => None,
    }
}

/// Waits until the main frame is `complete` on a committed document whose URL is stable, and
/// returns the main frame id.
async fn wait_ready(tab: &dyn TabDriver) -> Option<FrameId> {
    let deadline = Instant::now() + LOAD_TIMEOUT;
    let mut last_href: Option<String> = None;
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.iter().find(|frame| frame.parent.is_none())
        {
            let href = eval_json(tab, &main.id, "location.href").await.and_then(|value| value.as_str().map(str::to_string));
            let ready = eval_json(tab, &main.id, "document.readyState").await.and_then(|value| value.as_str().map(str::to_string));
            if let Some(href) = href
                && href != "about:blank"
                && ready.as_deref() == Some("complete")
            {
                if last_href.as_deref() == Some(href.as_str()) {
                    return Some(main.id.clone());
                }
                last_href = Some(href);
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// One navigation + probe in one Raptor tab.
async fn observe(driver: &dyn BrowserDriver, url: &str) -> Result<Value, String> {
    let tab = open_tab(driver, url).await;
    tab.navigate(url, None).await.map_err(|error| format!("navigate: {error}"))?;
    let Some(main) = wait_ready(tab.as_ref()).await else { return Err("load_timeout".into()) };
    let realm = Realm { frame: main, world: World::Main };
    let evaluated =
        tab.evaluate(&realm, PROBE, CallOptions { await_promise: true, ..Default::default() }).await.map_err(|error| format!("evaluate: {error}"))?;
    match evaluated {
        Ok(Evaluated::Json(value)) => Ok(value),
        Ok(other) => Err(format!("probe returned a non-JSON value: {other:?}")),
        Err(error) => Err(format!("probe threw: {}", error.message)),
    }
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

/// `ok` / `blocked` / `inconclusive` from what the page itself exposes, plus the markers that fired.
fn classify(probe: &Value) -> (&'static str, Vec<String>, Vec<String>) {
    let status = probe["status"].as_i64();
    let title = probe["title"].as_str().unwrap_or_default().to_lowercase();
    let text = probe["text"].as_str().unwrap_or_default().to_lowercase();
    let scripts = strings(&probe["scripts"]);
    let iframes = strings(&probe["iframes"]);
    let ids = strings(&probe["ids"]);
    let mut markers = Vec::new();
    for pattern in TITLE_MARKERS {
        if title.contains(pattern) {
            markers.push(format!("title:{pattern}"));
        }
    }
    for pattern in TEXT_MARKERS {
        if text.contains(pattern) {
            markers.push(format!("text:{pattern}"));
        }
    }
    for pattern in RESOURCE_MARKERS {
        if scripts.iter().chain(iframes.iter()).any(|value| value.contains(pattern)) || ids.iter().any(|id| id.contains(pattern)) {
            markers.push(format!("resource:{pattern}"));
        }
    }
    let captcha_iframes: Vec<String> = iframes.iter().filter(|src| CAPTCHA_IFRAME_MARKERS.iter().any(|marker| src.contains(marker))).cloned().collect();
    let blocked = matches!(status, Some(403 | 429 | 503)) || !markers.is_empty();
    let classification = if blocked {
        "blocked"
    } else if matches!(status, Some(200..=399)) {
        "ok"
    } else {
        "inconclusive"
    };
    (classification, markers, captcha_iframes)
}

/// Runs one full session: fresh Raptor, one tab, one URL, probe, shutdown.
async fn run_session(executable: &std::path::Path, config: &str, url: &str, label: String, egress: &P6Egress) -> Value {
    let raptor_start = Instant::now();
    let launch = if config == "flank" {
        FlankConfig { timezone: Some("America/Sao_Paulo".into()), locale: Some("pt-BR".into()), viewport: Some((1366, 768)), ..flank(executable.to_path_buf()) }
    } else {
        flank(executable.to_path_buf())
    };
    let driver = launch_raptor_typed(egress.apply(launch)).await.expect("a Raptor launches with the pinned Chrome");
    let raptor_ms = raptor_start.elapsed().as_millis();
    let pid = driver.process_id();
    let started = Instant::now();
    let outcome = tokio::time::timeout(SESSION_TIMEOUT, observe(driver.as_ref(), url)).await;
    let elapsed_ms = started.elapsed().as_millis();
    driver.shutdown().await;

    let mut record = json!({
        "label": label,
        "source": if url.starts_with("http://127.0.0.1") { "fixture" } else { "public" },
        "config": config,
        "url": url,
        "raptor_pid": pid,
        "raptor_ms": raptor_ms,
        "load_ms": elapsed_ms,
        "egress": egress.metadata(),
    });
    match outcome {
        Err(_) => {
            record["classification"] = json!("inconclusive");
            record["error"] = json!("session_timeout");
        }
        Ok(Err(error)) => {
            record["classification"] = json!("inconclusive");
            record["error"] = json!(error);
        }
        Ok(Ok(probe)) => {
            let (classification, markers, captcha_iframes) = classify(&probe);
            record["classification"] = json!(classification);
            record["status"] = probe["status"].clone();
            record["redirects"] = probe["redirects"].clone();
            record["final_url"] = probe["href"].clone();
            record["title"] = probe["title"].clone();
            record["markers"] = json!(markers);
            record["captcha_iframes"] = json!(captcha_iframes);
            record["tells"] = probe["tells"].clone();
        }
    }
    record
}

/// Tell predicates used to correlate a signal with a block (a predicate is only counted when the
/// probe actually measured it).
fn tell_predicates(tells: &Value) -> Vec<&'static str> {
    let mut hits = Vec::new();
    if tells["webdriver"].as_bool() == Some(true) {
        hits.push("webdriver_true");
    }
    if tells["headless_user_agent"].as_bool() == Some(true) {
        hits.push("headless_user_agent");
    }
    if tells["screen"]["width"].as_i64() == Some(800) && tells["screen"]["height"].as_i64() == Some(600) {
        hits.push("screen_800x600");
    }
    if tells["webgl"]["available"].as_bool() == Some(false) {
        hits.push("webgl_unavailable");
    }
    if tells["plugins"]["count"].as_i64() == Some(0) {
        hits.push("plugins_zero");
    }
    if tells["languages"].as_array().map(Vec::len) == Some(1) {
        hits.push("single_language");
    }
    if tells["timezone"].as_str() == Some("UTC") {
        hits.push("timezone_utc");
    }
    if tells["ua_data"]["brands"].as_array().map(Vec::len) == Some(0) {
        hits.push("ua_data_brands_empty");
    }
    if tells["runtime_tell"]["console_debug_getter"].as_bool() == Some(true) {
        hits.push("console_debug_getter");
    }
    hits
}

fn bump(map: &mut BTreeMap<String, u64>, key: &str) {
    *map.entry(key.to_string()).or_insert(0) += 1;
}

/// Aggregates the corpus: totals per source/config, statuses, per-site verdicts, tell correlation.
fn summarize(records: &[Value]) -> Value {
    let mut classification: BTreeMap<String, u64> = BTreeMap::new();
    let mut statuses: BTreeMap<String, u64> = BTreeMap::new();
    let mut errors: BTreeMap<String, u64> = BTreeMap::new();
    let mut sites: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
    let mut tell_stats: BTreeMap<&'static str, (u64, u64, u64)> = BTreeMap::new();
    let mut public = 0u64;
    let mut public_default = 0u64;
    let mut public_flank = 0u64;
    let mut fixtures = 0u64;
    for record in records {
        let source = record["source"].as_str().unwrap_or("?");
        let verdict = record["classification"].as_str().unwrap_or("?");
        let config = record["config"].as_str().unwrap_or("?");
        bump(&mut classification, &format!("{source}:{verdict}"));
        if source == "fixture" {
            fixtures += 1;
        } else {
            public += 1;
            if config == "flank" {
                public_flank += 1;
            } else {
                public_default += 1;
            }
            let status = match record["status"].as_i64() {
                Some(status) => status.to_string(),
                None => "none".to_string(),
            };
            bump(&mut statuses, &status);
            if let Some(error) = record["error"].as_str() {
                bump(&mut errors, error);
            }
            let site = sites.entry(record["url"].as_str().unwrap_or("?").to_string()).or_default();
            bump(site, verdict);
            if let Some(tells) = record["tells"].as_object() {
                for predicate in tell_predicates(&Value::Object(tells.clone())) {
                    let entry = tell_stats.entry(predicate).or_insert((0, 0, 0));
                    entry.0 += 1;
                    if verdict == "blocked" {
                        entry.1 += 1;
                    } else if verdict == "ok" {
                        entry.2 += 1;
                    }
                }
            }
        }
    }
    let public_blocked = classification.get("public:blocked").copied().unwrap_or(0);
    let public_ok = classification.get("public:ok").copied().unwrap_or(0);
    let blocked_pct =
        if public_blocked + public_ok == 0 { 0.0 } else { ((public_blocked as f64 / (public_blocked + public_ok) as f64) * 1000.0).round() / 10.0 };
    let sites: Vec<Value> = sites
        .iter()
        .map(|(url, verdicts)| json!({ "url": url, "ok": verdicts.get("ok").copied().unwrap_or(0), "blocked": verdicts.get("blocked").copied().unwrap_or(0), "inconclusive": verdicts.get("inconclusive").copied().unwrap_or(0) }))
        .collect();
    let tell_correlation: BTreeMap<&str, Value> =
        tell_stats.iter().map(|(predicate, (sessions, blocked, ok))| (*predicate, json!({ "sessions": sessions, "blocked": blocked, "ok": ok }))).collect();
    json!({
        "sessions": {
            "fixtures": fixtures,
            "public": public,
            "public_default": public_default,
            "public_flank": public_flank,
            "total": records.len(),
        },
        "classification": classification,
        "blocked_pct_public": blocked_pct,
        "statuses_public": statuses,
        "errors_public": errors,
        "sites": sites,
        "tell_correlation_public": tell_correlation,
    })
}

fn write_jsonl(path: &std::path::Path, records: &[Value]) {
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("the JSONL evidence file opens");
    for record in records {
        writeln!(file, "{record}").expect("a corpus record is written");
    }
}

#[tokio::test]
async fn detection_matrix_over_a_raptor_corpus() {
    let Some(executable) = chrome() else {
        eprintln!("skipping detection_matrix: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let fixture_base = serve_fixtures().await;
    let repeats = env_usize("BROWSE_TEST_CORPUS_REPEATS", DEFAULT_PUBLIC_REPEATS);
    let offline = std::env::var("BROWSE_TEST_CORPUS_OFFLINE").is_ok_and(|value| value == "1");
    let jsonl = std::env::var_os("BROWSE_TEST_CORPUS_JSONL").map(PathBuf::from);
    let egress = P6Egress::from_env();
    if egress.proxy.is_some() || egress.profile_fresh {
        eprintln!("P6 egress arm: {}", egress.metadata());
    }
    let mut records = Vec::new();

    // Fixtures: deterministic ground truth for the classifier (default and Flank).
    for (path, expected) in FIXTURE_EXPECTATIONS {
        for (repeat, config) in ["default", "flank"].into_iter().enumerate() {
            let url = format!("{fixture_base}{path}");
            let record = run_session(&executable, config, &url, format!("fixture{path}#{repeat}"), &egress).await;
            assert_eq!(record["classification"], json!(expected), "fixture {path} under {config} must classify as {expected}: {record}");
            records.push(record);
        }
    }

    // Public corpus: real sites, default repeat count + a small Flank subset.
    if !offline {
        for url in PUBLIC_CORPUS {
            for repeat in 0..repeats {
                records.push(run_session(&executable, "default", url, format!("public:{url}#{repeat}"), &egress).await);
            }
        }
        for url in FLANK_SUBSET {
            for repeat in 0..FLANK_REPEATS {
                records.push(run_session(&executable, "flank", url, format!("public-flank:{url}#{repeat}"), &egress).await);
            }
        }
    } else {
        eprintln!("BROWSE_TEST_CORPUS_OFFLINE=1: public corpus skipped, fixtures only");
    }

    if let Some(path) = &jsonl {
        write_jsonl(path, &records);
    }

    // Every record is one measured session; a tell-less record must be an honest inconclusive one.
    for record in &records {
        assert!(record["classification"].is_string(), "a session has no classification: {record}");
        assert!(record["raptor_ms"].as_u64().is_some(), "a session did not launch a Raptor: {record}");
        if record["tells"].is_null() {
            assert_eq!(record["classification"], json!("inconclusive"), "a session without tells must be inconclusive: {record}");
        }
    }

    let summary = summarize(&records);
    println!("P6-01 corpus summary: {}", serde_json::to_string_pretty(&summary).unwrap_or_default());
    assert_eq!(summary["sessions"]["total"].as_u64(), Some(records.len() as u64), "the summary accounts for every session");
}

/// Every pid in `root`'s process tree (the Raptor browser plus its zygote/renderer/gpu/utility
/// children), read from `/proc/<pid>/stat`.
fn process_tree_pids(root: u32) -> Vec<u32> {
    let mut parents: Vec<(u32, u32)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
            let Some((_, rest)) = stat.rsplit_once(')') else { continue };
            let mut fields = rest.split_whitespace();
            let _state = fields.next();
            let Some(ppid) = fields.next().and_then(|value| value.parse::<u32>().ok()) else { continue };
            parents.push((pid, ppid));
        }
    }
    let mut tree = vec![root];
    loop {
        let mut grew = false;
        for (pid, ppid) in &parents {
            if tree.contains(ppid) && !tree.contains(pid) {
                tree.push(*pid);
                grew = true;
            }
        }
        if !grew {
            return tree;
        }
    }
}

/// Proportional set size of one process in KiB: shared pages split across their sharers, so a sum
/// over a process tree does not double count.
fn pss_kb(pid: u32) -> Option<u64> {
    let rollup = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    rollup.lines().find_map(|line| {
        let rest = line.strip_prefix("Pss:")?;
        rest.split_whitespace().next().and_then(|value| value.parse::<u64>().ok())
    })
}

fn tree_pss_kb(root: u32) -> u64 {
    process_tree_pids(root).into_iter().filter_map(pss_kb).sum()
}

/// MemAvailable of the host right now, in MiB.
fn host_available_mb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|info| {
            info.lines().find_map(|line| {
                let rest = line.strip_prefix("MemAvailable:")?;
                rest.split_whitespace().next().and_then(|value| value.parse::<u64>().ok())
            })
        })
        .map(|kb| kb / 1024)
        .unwrap_or(0)
}

/// Nearest-rank percentile (p in 0..=100) of a sample; 0 for an empty sample.
fn percentile(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn capacity_levels() -> Vec<usize> {
    let raw = std::env::var("BROWSE_TEST_CAPACITY_LEVELS").unwrap_or_else(|_| "1,2,4".into());
    let levels: Vec<usize> = raw.split(',').filter_map(|part| part.trim().parse::<usize>().ok()).filter(|level| *level > 0).collect();
    if levels.is_empty() { vec![1] } else { levels }
}

/// The pids cgroup of the container: (current tasks, max tasks). Shared with every other process
/// in the deployment, so it is an environment cap, not a per-test budget.
fn cgroup_pids() -> Option<(u64, u64)> {
    let current = std::fs::read_to_string("/sys/fs/cgroup/pids.current").ok()?.trim().parse().ok()?;
    let max = std::fs::read_to_string("/sys/fs/cgroup/pids.max").ok()?.trim().parse().ok()?;
    Some((current, max))
}

#[tokio::test]
async fn raptor_footprint_is_measured_on_this_host() {
    let Some(executable) = chrome() else {
        eprintln!("skipping raptor footprint: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let budget_mb = env_usize("BROWSE_TEST_CAPACITY_BUDGET_MB", 8192) as u64;
    let available_mb = host_available_mb();
    let mut startup_ms: Vec<f64> = Vec::new();
    let mut rss_kb: Vec<f64> = Vec::new();
    let mut waves = Vec::new();
    let mut tasks_per_raptor = 0u64;
    for level in capacity_levels() {
        let mut drivers = Vec::new();
        let mut pids = Vec::new();
        let mut stopped: Option<String> = None;
        for _ in 0..level {
            // Never push the shared pids cgroup into fork exhaustion: one Raptor is ~150 tasks.
            if tasks_per_raptor > 0
                && let Some((current, max)) = cgroup_pids()
                && current + tasks_per_raptor + 150 > max
            {
                stopped = Some(format!("pids_cgroup: {current} current + {tasks_per_raptor} per Raptor + 150 headroom > {max} max"));
                break;
            }
            let before_pids = cgroup_pids().map(|(current, _)| current);
            let started = Instant::now();
            let mut retried = false;
            let driver = loop {
                match launch_raptor_typed(flank(executable.clone())).await {
                    Ok(driver) => break driver,
                    // A wave above 1 can hit a transient fork/handshake failure from the shared
                    // container; retry once, then report the cap instead of pretending it passed.
                    Err(error) if !retried && !drivers.is_empty() => {
                        retried = true;
                        eprintln!("Raptor launch retry in wave {level}: {error}");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                    Err(error) => panic!("a Raptor launches with the pinned Chrome: {error}"),
                }
            };
            startup_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            pids.push(driver.process_id().expect("a live Raptor owns its browser pid"));
            drivers.push(driver);
            if let (Some(before), Some((after, _))) = (before_pids, cgroup_pids()) {
                tasks_per_raptor = tasks_per_raptor.max(after.saturating_sub(before));
            }
        }
        assert!(!drivers.is_empty(), "wave {level} launched no Raptor");
        // Let renderers/zygote settle before sampling the trees.
        tokio::time::sleep(Duration::from_millis(750)).await;
        let samples: Vec<u64> = pids.iter().map(|pid| tree_pss_kb(*pid)).collect();
        for (pid, sample) in pids.iter().zip(&samples) {
            assert!(*sample > 0, "Raptor pid {pid} has no readable PSS while alive");
        }
        rss_kb.extend(samples.iter().map(|sample| *sample as f64));
        let wave_p50 = percentile(&samples.iter().map(|sample| *sample as f64).collect::<Vec<_>>(), 50.0);
        let wave_p95 = percentile(&samples.iter().map(|sample| *sample as f64).collect::<Vec<_>>(), 95.0);
        let total_mb = samples.iter().sum::<u64>() / 1024;
        for driver in &drivers {
            driver.shutdown().await;
        }
        // Cleanup is part of the measurement: every Raptor we launched must be gone.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let alive: Vec<u32> = pids.iter().copied().filter(|pid| std::path::Path::new(&format!("/proc/{pid}")).exists()).collect();
            if alive.is_empty() {
                break;
            }
            assert!(Instant::now() < deadline, "Raptor pids still alive after shutdown: {alive:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        waves.push(json!({
            "level": level,
            "launched": pids.len(),
            "stopped": stopped,
            "rss_p50_kb": wave_p50.round() as u64,
            "rss_p95_kb": wave_p95.round() as u64,
            "total_mb": total_mb,
        }));
    }
    let p50 = percentile(&rss_kb, 50.0);
    let p95 = percentile(&rss_kb, 95.0);
    let startup_p50 = percentile(&startup_ms, 50.0);
    let startup_p95 = percentile(&startup_ms, 95.0);
    let capacity_budget = if p95 > 0.0 { (budget_mb * 1024) as f64 / p95 } else { 0.0 };
    let capacity_host = if p95 > 0.0 { (available_mb as f64 * 0.25) / (p95 / 1024.0) } else { 0.0 };
    let pids_capacity = cgroup_pids().filter(|_| tasks_per_raptor > 0).map(|(_, max)| max / tasks_per_raptor).unwrap_or(0);
    let summary = json!({
        "host": { "available_mb": available_mb, "budget_mb": budget_mb, "levels": capacity_levels() },
        "tasks_per_raptor": tasks_per_raptor,
        "pids_cgroup": cgroup_pids(),
        "raptors_measured": rss_kb.len(),
        "startup_ms": { "p50": startup_p50.round() as u64, "p95": startup_p95.round() as u64 },
        "rss_kb": { "p50": p50.round() as u64, "p95": p95.round() as u64 },
        "capacity_under_budget": capacity_budget.floor() as u64,
        "capacity_at_25pct_available": capacity_host.floor() as u64,
        "capacity_by_pids_cgroup": pids_capacity,
        "waves": waves,
    });
    println!("P6-01 raptor footprint: {}", serde_json::to_string_pretty(&summary).unwrap_or_default());
    assert!(summary["rss_kb"]["p95"].as_u64().unwrap_or(0) > 0, "no Raptor RSS was measured");
    assert!(summary["startup_ms"]["p95"].as_u64().unwrap_or(0) > 0, "no Raptor startup was measured");
}

/// Non-Chrome: the P6 egress arm is opt-in, defaults to the unchanged direct path, and its metadata
/// never carries the proxy value.
#[test]
fn p6_egress_arm_is_opt_in_and_never_records_the_proxy() {
    let direct = P6Egress::from_lookup(|_| None);
    assert_eq!(direct, P6Egress::default());
    assert_eq!(direct.apply(flank(PathBuf::from("/chrome"))).proxy, None);
    assert_eq!(direct.metadata(), json!({ "proxy": "direct", "profile_fresh": false }));

    let proxy = "http://127.0.0.1:3128";
    let controlled = P6Egress::from_lookup(|name| match name {
        "BROWSE_TEST_P6_PROXY" => Some(proxy.to_string()),
        "BROWSE_TEST_P6_PROFILE_FRESH" => Some("1".to_string()),
        _ => None,
    });
    assert_eq!(controlled.apply(flank(PathBuf::from("/chrome"))).proxy.as_deref(), Some(proxy));
    assert_eq!(controlled.metadata(), json!({ "proxy": "configured", "profile_fresh": true }));
    let recorded = controlled.metadata().to_string();
    assert!(!recorded.contains(proxy), "the egress metadata must never record the proxy value: {recorded}");

    // Only an explicit "1" claims the fresh-profile arm; any other value stays off.
    let other = P6Egress::from_lookup(|name| (name == "BROWSE_TEST_P6_PROFILE_FRESH").then(|| "0".to_string()));
    assert!(!other.profile_fresh);
    assert_eq!(other.metadata(), json!({ "proxy": "direct", "profile_fresh": false }));
}

/// One loopback HTTP proxy for the egress fixture: answers every request itself with a fixed page
/// and records the absolute targets it saw (never credentials or headers).
async fn serve_recording_proxy() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("proxy fixture binds");
    let addr = listener.local_addr().expect("proxy fixture address");
    let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let recorded = recorded.clone();
            tokio::spawn(async move {
                let mut request = [0u8; 8192];
                let read = socket.read(&mut request).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&request[..read]).to_string();
                let target = text.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or_default().to_string();
                if let Ok(mut log) = recorded.lock() {
                    log.push(target);
                }
                let body = "<!doctype html><title>p6 egress proxy fixture</title><p>answered by the proxy</p>";
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (format!("http://{addr}"), seen)
}

/// Chrome: proves the opt-in egress path reaches the proxy. The target host (`.invalid`) never
/// resolves locally, so the page can only load if the request went through the configured proxy.
/// The default gate run only skips (no Chrome, no ignored test): it executes when
/// `BROWSE_TEST_P6_EGRESS_FIXTURE=1` is set in an isolated Chrome window:
/// `BROWSE_TEST_P6_EGRESS_FIXTURE=1 cargo test -p browse-cdp --test detection_matrix p6_egress_proxy_fixture -- --test-threads=1`.
#[tokio::test]
async fn p6_egress_proxy_fixture_reaches_the_proxy() {
    if std::env::var("BROWSE_TEST_P6_EGRESS_FIXTURE").as_deref() != Ok("1") {
        eprintln!("skipping p6 egress proxy fixture: set BROWSE_TEST_P6_EGRESS_FIXTURE=1 in an isolated Chrome window to run it");
        return;
    }
    let Some(executable) = chrome() else {
        eprintln!("skipping p6 egress proxy fixture: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let (proxy_url, seen) = serve_recording_proxy().await;
    // The same `P6Egress` the environment feeds; the process env is not mutated (`set_var` is
    // unsafe in edition 2024).
    let egress = P6Egress::from_lookup(|name| (name == "BROWSE_TEST_P6_PROXY").then(|| proxy_url.clone()));
    let driver = launch_raptor_typed(egress.apply(flank(executable))).await.expect("a Raptor launches with the pinned Chrome");
    let outcome = tokio::time::timeout(SESSION_TIMEOUT, observe(driver.as_ref(), "http://p6-egress.invalid/")).await;
    driver.shutdown().await;
    let targets = seen.lock().map(|log| log.clone()).unwrap_or_default();
    assert!(!targets.is_empty(), "the configured P6 proxy saw no request: {outcome:?}");
    assert!(targets.iter().any(|target| target.contains("p6-egress.invalid")), "the Raptor request did not reach the proxy: {targets:?}");
    let probe = outcome.expect("the session finishes").expect("the proxied page loads");
    assert_eq!(probe["title"], json!("p6 egress proxy fixture"));
}
