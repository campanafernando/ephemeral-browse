//! P6-01 baseline: headless/automation tells a site can read from a Rowser Raptor.
//!
//! Launches real headless Chromium through `launch_raptor` (never the user's browser or the live
//! relay) and evaluates one JS probe that collects the usual anti-bot signals: `webdriver`,
//! plugins/languages/UA/platform, `window.chrome`, permission states, window vs screen metrics,
//! WebGL vendor/renderer, touch/media/audio surfaces and the `Runtime.enable` console tell.
//!
//! The test **records** the values (printed as JSON; run with `--nocapture`) and only asserts that
//! the probe ran and returned every expected group, so a Chrome upgrade never fails the baseline.
//! It is skipped only when no Chrome is configured; when `OPENCODE_BROWSER_CHROME` (or
//! `BROWSE_TEST_CHROME`) is set, a failed launch panics instead of passing quietly.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, FlankGeolocation, launch_raptor};
use browse_core::{BrowserDriver, CallOptions, Evaluated, FrameId, Realm, TabDriver, TabOptions, World};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;

/// One probe, one round-trip: every signal is guarded so a missing Web API becomes `null` instead of
/// aborting the rest of the measurement.
const PROBE: &str = r#"(async () => {
  const safe = (fn, fallback = null) => { try { return fn(); } catch (_error) { return fallback; } };
  const safeAsync = async (fn, fallback = null) => { try { return await fn(); } catch (_error) { return fallback; } };
  const permission = async (name) => safeAsync(async () => {
    const status = await navigator.permissions.query({ name });
    return status.state;
  }, 'unavailable');
  const nav = navigator;
  const plugins = safe(() => Array.from(nav.plugins).map((plugin) => plugin.name), []);
  const chromeObject = safe(() => ({
    present: typeof window.chrome !== 'undefined',
    app: typeof window.chrome?.app !== 'undefined',
    runtime: typeof window.chrome?.runtime !== 'undefined',
    csi: typeof window.chrome?.csi !== 'undefined',
    loadTimes: typeof window.chrome?.loadTimes !== 'undefined',
  }), { error: true });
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
  const media = await safeAsync(async () => {
    if (!nav.mediaDevices) { return { present: false }; }
    const devices = await nav.mediaDevices.enumerateDevices();
    const kinds = [...new Set(devices.map((device) => device.kind))].sort();
    return { present: true, count: devices.length, kinds };
  }, { error: true });
  const permissions = {
    notifications: await permission('notifications'),
    geolocation: await permission('geolocation'),
    camera: await permission('camera'),
    microphone: await permission('microphone'),
  };
  return {
    href: location.href,
    webdriver: nav.webdriver,
    user_agent: nav.userAgent,
    headless_user_agent: /HeadlessChrome/.test(nav.userAgent),
    app_version: nav.appVersion,
    platform: nav.platform,
    vendor: nav.vendor,
    product: nav.productSub,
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
    plugins: { count: plugins.length, names: plugins, mimeTypes: safe(() => nav.mimeTypes.length) },
    chrome_object: chromeObject,
    notification_permission: safe(() => Notification.permission),
    permissions,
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
      colorDepth: screen.colorDepth,
      pixelDepth: screen.pixelDepth,
      orientation: safe(() => screen.orientation ? screen.orientation.type : null),
    },
    webgl,
    touch: {
      ontouchstart: 'ontouchstart' in window,
      coarsePointer: matchMedia('(pointer: coarse)').matches,
      noHover: matchMedia('(hover: none)').matches,
    },
    media,
    audio: {
      audioContext: typeof AudioContext !== 'undefined',
      offlineAudioContext: typeof OfflineAudioContext !== 'undefined',
      speechVoices: safe(() => speechSynthesis.getVoices().length),
    },
    color_scheme_dark: matchMedia('(prefers-color-scheme: dark)').matches,
    reduced_motion: matchMedia('(prefers-reduced-motion: reduce)').matches,
    timezone: safe(() => Intl.DateTimeFormat().resolvedOptions().timeZone),
    connection: safe(() => nav.connection ? {
      effectiveType: nav.connection.effectiveType,
      rtt: nav.connection.rtt,
      downlink: nav.connection.downlink,
    } : null),
    webgpu: typeof nav.gpu !== 'undefined',
    pdf_viewer: safe(() => nav.pdfViewerEnabled),
    do_not_track: safe(() => nav.doNotTrack),
    cookie_enabled: safe(() => nav.cookieEnabled),
    online: safe(() => nav.onLine),
    runtime_tell: {
      console_debug_getter: safe(() => {
        const descriptor = Object.getOwnPropertyDescriptor(console, 'debug');
        return !!(descriptor && descriptor.get);
      }),
    },
  };
})()"#;

/// The Chromium/Chrome to drive: an explicit env var first, then the container install, then `PATH`.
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

/// A one-page HTTP fixture on loopback: a real origin (not `about:blank`) so permissions,
/// secure-context APIs and screen metrics answer like a normal site.
async fn serve_fixture() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = "<!doctype html><html><head><title>P6-01 tells</title></head><body><p>tells fixture</p></body></html>";
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

async fn open_tab(driver: &dyn BrowserDriver, url: &str) -> Arc<dyn TabDriver> {
    let target = driver.open(Some(url), &TabOptions::default()).await.expect("opening a Raptor tab");
    driver.attach(&target).await.expect("attaching to the Raptor tab")
}

/// Best effort: a navigation destroys the old execution context mid-poll, so a driver error or a
/// JS error just means "not ready yet" and the caller retries.
async fn eval_opt(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Main };
    match tab.evaluate(&realm, expression, CallOptions::default()).await {
        Ok(Ok(Evaluated::Json(value))) => Some(value),
        _ => None,
    }
}

/// Waits until the main frame is the fixture document and finished loading, and returns its frame id.
async fn wait_for_load(tab: &dyn TabDriver, url: &str) -> FrameId {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.first()
            && eval_opt(tab, &main.id, "document.readyState").await.as_ref().and_then(Value::as_str) == Some("complete")
            && eval_opt(tab, &main.id, "location.href").await.as_ref().and_then(Value::as_str) == Some(url)
        {
            return main.id.clone();
        }
        assert!(Instant::now() < deadline, "the Raptor page at {url} never finished loading");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Navigates one Raptor to the fixture, runs the probe and prints the labelled JSON record.
async fn measure(driver: &dyn BrowserDriver, url: &str, label: &str) -> Value {
    let tab = open_tab(driver, url).await;
    tab.navigate(url, None).await.expect("navigate the Raptor tab");
    let main = wait_for_load(tab.as_ref(), url).await;
    let realm = Realm { frame: main, world: World::Main };
    let evaluated = tab
        .evaluate(&realm, PROBE, CallOptions { await_promise: true, ..Default::default() })
        .await
        .expect("the tells probe runs")
        .expect("the tells probe does not throw");
    let Evaluated::Json(tells) = evaluated else { panic!("the tells probe must return JSON, got {evaluated:?}") };
    let record = json!({ "label": label, "browser": driver.info().browser, "tells": tells });
    println!("P6-01 tells [{label}]: {}", serde_json::to_string_pretty(&record).expect("the record serializes"));
    record
}

/// Structural only: every group was measured with a value of the expected shape (a Chrome upgrade
/// may change any value, but must not silently drop a field or return a non-value).
fn assert_measured(record: &Value) {
    let label = record["label"].as_str().unwrap_or("?");
    let tells = record["tells"].as_object().unwrap_or_else(|| panic!("{label}: no tells object: {record}"));
    for key in [
        "webdriver",
        "user_agent",
        "headless_user_agent",
        "platform",
        "language",
        "languages",
        "hardware",
        "ua_data",
        "plugins",
        "chrome_object",
        "notification_permission",
        "permissions",
        "window",
        "screen",
        "webgl",
        "touch",
        "media",
        "audio",
        "timezone",
        "runtime_tell",
    ] {
        assert!(tells.contains_key(key), "{label}: probe did not measure {key}: {record}");
    }
    assert!(tells["webdriver"].is_boolean(), "{label}: navigator.webdriver is not a bool: {record}");
    assert!(tells["user_agent"].is_string(), "{label}: user agent is not a string: {record}");
    assert!(tells["languages"].is_array(), "{label}: languages is not an array: {record}");
    assert!(tells["plugins"]["count"].is_number(), "{label}: plugins.length is not a number: {record}");
    assert!(tells["hardware"]["hardwareConcurrency"].is_number(), "{label}: hardwareConcurrency is not a number: {record}");
    assert!(tells["window"]["innerWidth"].is_number(), "{label}: innerWidth is not a number: {record}");
    assert!(tells["screen"]["width"].is_number(), "{label}: screen.width is not a number: {record}");
    assert!(tells["permissions"]["notifications"].is_string(), "{label}: notifications permission is not a string: {record}");
    assert!(tells["webgl"].is_object(), "{label}: WebGL surface is not an object: {record}");
    assert!(tells["chrome_object"].is_object(), "{label}: window.chrome surface is not an object: {record}");
    assert!(tells["media"].is_object(), "{label}: media devices surface is not an object: {record}");
    assert!(tells["runtime_tell"]["console_debug_getter"].is_boolean(), "{label}: console tell is not a bool: {record}");
}

#[tokio::test]
async fn headless_tells_are_measured_on_a_raptor() {
    let Some(executable) = chrome() else {
        eprintln!("skipping headless_tells: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let url = serve_fixture().await;

    let driver = launch_raptor(flank(executable.clone())).await.expect("a default Raptor launches");
    let default_record = measure(driver.as_ref(), &url, "default").await;
    driver.shutdown().await;
    assert_measured(&default_record);

    // The same probe under a Flank: what the operator-controlled identity knobs (UA, locale, TZ,
    // viewport, geolocation grant) can change, and what they cannot.
    let config = FlankConfig {
        timezone: Some("America/Sao_Paulo".into()),
        locale: Some("pt-BR".into()),
        user_agent: Some("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) RowserFlank/1.0 Chrome/159.0.0.0 Safari/537.36".into()),
        viewport: Some((1366, 768)),
        geolocation: Some(FlankGeolocation { latitude: -23.55, longitude: -46.63, accuracy: 50.0 }),
        ..flank(executable)
    };
    let driver = launch_raptor(config).await.expect("a Flank Raptor launches");
    let flank_record = measure(driver.as_ref(), &url, "flank").await;
    driver.shutdown().await;
    assert_measured(&flank_record);

    // The Flank is applied (already proven by `raptor.rs`): keep the two knobs that must not regress.
    assert_eq!(flank_record["tells"]["language"], json!("pt-BR"), "the Flank locale reaches navigator.language");
    assert_eq!(flank_record["tells"]["timezone"], json!("America/Sao_Paulo"), "the Flank timezone is applied");
}
