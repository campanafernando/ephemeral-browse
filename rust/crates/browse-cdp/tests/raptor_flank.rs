//! Flank emulation per Raptor, on real headless Chromium: timezone, locale, viewport, user agent and geolocation
//! applied to one Raptor's sessions only, with sibling tabs keeping their own Raptor's Flank and two Raptors never
//! sharing one. Also covers the typed launch failure (`isolated_context_not_available`) that must never be traded
//! for a tab in the user's profile.
//!
//! With no Chrome anywhere the live tests skip; when `OPENCODE_BROWSER_CHROME` or an explicit executable is set a
//! launch failure panics, so a broken Flank never passes quietly.

use std::path::PathBuf;
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, FlankGeolocation, ISOLATED_CONTEXT_NOT_AVAILABLE, launch_raptor};
use browse_core::{BrowserDriver, CallOptions, Evaluated, FrameId, Realm, TabDriver, TabOptions, World};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;

/// The container/test Chromium, or `OPENCODE_BROWSER_CHROME`, or a common install.
fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
        return Some(PathBuf::from(path));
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

fn skip() -> bool {
    if chrome().is_none() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return true;
    }
    false
}

fn flank(executable: PathBuf) -> FlankConfig {
    FlankConfig { executable: Some(executable), ..Default::default() }
}

/// A one-page HTTP server on loopback; answers every request with the same document.
async fn serve_fixture(title: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = format!("<!doctype html><html><head><title>{title}</title></head><body><p>flank fixture</p></body></html>");
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

async fn open_tab(driver: &dyn BrowserDriver, url: &str) -> (browse_core::TargetId, std::sync::Arc<dyn TabDriver>) {
    let target = driver.open(Some(url), &TabOptions::default()).await.expect("opening a Raptor tab");
    let tab = driver.attach(&target).await.expect("attaching to the Raptor tab");
    (target, tab)
}

async fn eval_opt(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Main };
    let options = CallOptions { await_promise: true, ..CallOptions::default() };
    match tab.evaluate(&realm, expression, options).await {
        Ok(Ok(Evaluated::Json(value))) => Some(value),
        _ => None,
    }
}

async fn eval(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Value {
    eval_opt(tab, frame, expression).await.unwrap_or_else(|| panic!("evaluating {expression}"))
}

/// Waits until the main frame is the given document and finished loading, and returns its frame id.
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

/// The coordinates `navigator.geolocation.getCurrentPosition` reports (or its error), with a generous timeout.
fn geolocation_expression() -> &'static str {
    "new Promise((resolve) => {
        const done = (value) => resolve(value);
        try {
            navigator.geolocation.getCurrentPosition(
                (position) => done({ latitude: position.coords.latitude, longitude: position.coords.longitude, accuracy: position.coords.accuracy }),
                (error) => done({ error: error.code, message: error.message }),
                { timeout: 15000, maximumAge: 0, enableHighAccuracy: false }
            );
        } catch (error) {
            done({ error: -1, message: String(error) });
        }
    })"
}

/// `navigator.geolocation` answers with the Flank coordinates, not an error.
async fn assert_geolocation(tab: &dyn TabDriver, frame: &FrameId, expected: FlankGeolocation) {
    let reported = eval(tab, frame, geolocation_expression()).await;
    assert!(reported.get("error").is_none(), "navigator.geolocation failed: {reported}");
    let latitude = reported["latitude"].as_f64().unwrap_or_else(|| panic!("latitude in {reported}"));
    let longitude = reported["longitude"].as_f64().unwrap_or_else(|| panic!("longitude in {reported}"));
    let accuracy = reported["accuracy"].as_f64().unwrap_or_else(|| panic!("accuracy in {reported}"));
    assert!((latitude - expected.latitude).abs() < 1e-4, "latitude {latitude} != {}", expected.latitude);
    assert!((longitude - expected.longitude).abs() < 1e-4, "longitude {longitude} != {}", expected.longitude);
    assert!((accuracy - expected.accuracy).abs() < 1e-3, "accuracy {accuracy} != {}", expected.accuracy);
}

const TOKYO: FlankGeolocation = FlankGeolocation { latitude: 35.676_191, longitude: 139.650_311, accuracy: 25.0 };
const SAO_PAULO: FlankGeolocation = FlankGeolocation { latitude: -23.550_52, longitude: -46.633_308, accuracy: 80.0 };

#[tokio::test]
async fn emulate_raptor_applies_timezone_locale_viewport_user_agent_and_geolocation() {
    if skip() {
        return;
    }
    let url = serve_fixture("Emulate Raptor").await;
    let mut config = flank(chrome().unwrap());
    config.timezone = Some("Asia/Tokyo".into());
    config.locale = Some("ja-JP".into());
    config.user_agent = Some("RowserRaptor/2.0 (emulate_raptor)".into());
    config.viewport = Some((1111, 777));
    config.geolocation = Some(TOKYO);
    let driver = launch_raptor(config).await.expect("an emulated Raptor launches");
    let (_, tab) = open_tab(driver.as_ref(), &url).await;
    let main = wait_for_load(tab.as_ref(), &url).await;

    assert_eq!(eval(tab.as_ref(), &main, "Intl.DateTimeFormat().resolvedOptions().timeZone").await, json!("Asia/Tokyo"));
    assert_eq!(eval(tab.as_ref(), &main, "navigator.language").await, json!("ja-JP"));
    assert_eq!(eval(tab.as_ref(), &main, "Intl.NumberFormat().resolvedOptions().locale").await, json!("ja-JP"));
    assert_eq!(eval(tab.as_ref(), &main, "navigator.userAgent").await, json!("RowserRaptor/2.0 (emulate_raptor)"));
    assert_eq!(eval(tab.as_ref(), &main, "innerWidth").await, json!(1111));
    assert_eq!(eval(tab.as_ref(), &main, "innerHeight").await, json!(777));
    assert_eq!(
        eval(tab.as_ref(), &main, "navigator.permissions.query({name: 'geolocation'}).then((p) => p.state)").await,
        json!("granted"),
        "the Raptor's own process grants geolocation for the emulated identity"
    );
    assert_geolocation(tab.as_ref(), &main, TOKYO).await;

    driver.shutdown().await;
}

#[tokio::test]
async fn two_raptors_keep_distinct_flanks_and_sibling_tabs_stay_in_their_raptor() {
    if skip() {
        return;
    }
    let url = serve_fixture("Distinct Flanks").await;
    let mut a_config = flank(chrome().unwrap());
    a_config.timezone = Some("Asia/Tokyo".into());
    a_config.locale = Some("ja-JP".into());
    a_config.viewport = Some((1000, 700));
    a_config.geolocation = Some(TOKYO);
    let mut b_config = flank(chrome().unwrap());
    b_config.timezone = Some("America/Sao_Paulo".into());
    b_config.locale = Some("pt-BR".into());
    b_config.viewport = Some((800, 600));
    b_config.geolocation = Some(SAO_PAULO);
    let a = launch_raptor(a_config).await.expect("Raptor A launches");
    let b = launch_raptor(b_config).await.expect("Raptor B launches");

    let (_, tab_a) = open_tab(a.as_ref(), &url).await;
    let (_, tab_b) = open_tab(b.as_ref(), &url).await;
    // A second tab in A: siblings inherit their own Raptor's Flank, never another Raptor's.
    let (_, tab_a2) = open_tab(a.as_ref(), &url).await;
    let main_a = wait_for_load(tab_a.as_ref(), &url).await;
    let main_b = wait_for_load(tab_b.as_ref(), &url).await;
    let main_a2 = wait_for_load(tab_a2.as_ref(), &url).await;

    for (tab, frame) in [(tab_a.as_ref(), &main_a), (tab_a2.as_ref(), &main_a2)] {
        assert_eq!(eval(tab, frame, "Intl.DateTimeFormat().resolvedOptions().timeZone").await, json!("Asia/Tokyo"));
        assert_eq!(eval(tab, frame, "navigator.language").await, json!("ja-JP"));
        assert_eq!(eval(tab, frame, "innerWidth").await, json!(1000));
        assert_geolocation(tab, frame, TOKYO).await;
    }
    assert_eq!(eval(tab_b.as_ref(), &main_b, "Intl.DateTimeFormat().resolvedOptions().timeZone").await, json!("America/Sao_Paulo"));
    assert_eq!(eval(tab_b.as_ref(), &main_b, "navigator.language").await, json!("pt-BR"));
    assert_eq!(eval(tab_b.as_ref(), &main_b, "innerWidth").await, json!(800));
    assert_geolocation(tab_b.as_ref(), &main_b, SAO_PAULO).await;

    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn raptor_without_a_flank_keeps_defaults_unaffected_by_another_raptors_flank() {
    if skip() {
        return;
    }
    let url = serve_fixture("Default Flank").await;
    let mut emulated = flank(chrome().unwrap());
    emulated.timezone = Some("Asia/Tokyo".into());
    emulated.locale = Some("ja-JP".into());
    emulated.user_agent = Some("RowserRaptor/9.0 (only one raptor)".into());
    emulated.viewport = Some((777, 555));
    emulated.geolocation = Some(TOKYO);
    let a = launch_raptor(emulated).await.expect("the emulated Raptor launches");
    let c = launch_raptor(flank(chrome().unwrap())).await.expect("the default Raptor launches");
    let (_, tab_a) = open_tab(a.as_ref(), &url).await;
    let (_, tab_c) = open_tab(c.as_ref(), &url).await;
    let main_a = wait_for_load(tab_a.as_ref(), &url).await;
    let main_c = wait_for_load(tab_c.as_ref(), &url).await;

    // A keeps its Flank; C (no Flank) has no override, no grant and no coordinates from A.
    assert_eq!(eval(tab_a.as_ref(), &main_a, "Intl.DateTimeFormat().resolvedOptions().timeZone").await, json!("Asia/Tokyo"));
    assert_eq!(eval(tab_a.as_ref(), &main_a, "navigator.userAgent").await, json!("RowserRaptor/9.0 (only one raptor)"));
    assert_geolocation(tab_a.as_ref(), &main_a, TOKYO).await;

    let default_ua = eval(tab_c.as_ref(), &main_c, "navigator.userAgent").await;
    assert_ne!(default_ua, json!("RowserRaptor/9.0 (only one raptor)"), "C does not inherit A's user agent: {default_ua}");
    assert_ne!(eval(tab_c.as_ref(), &main_c, "innerWidth").await, json!(777), "C does not inherit A's viewport");
    assert_eq!(
        eval(tab_c.as_ref(), &main_c, "navigator.permissions.query({name: 'geolocation'}).then((p) => p.state)").await,
        json!("prompt"),
        "C got no geolocation grant from A's Flank"
    );

    a.shutdown().await;
    c.shutdown().await;
}

#[tokio::test]
async fn launch_without_a_usable_chromium_reports_isolated_context_not_available() {
    let missing = std::env::temp_dir().join(format!("rowse-no-chrome-{}", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    let error = launch_raptor(flank(missing.clone())).await.err().expect("a missing executable must fail the launch");
    assert_eq!(error.code(), ISOLATED_CONTEXT_NOT_AVAILABLE);
    assert!(error.to_string().starts_with(ISOLATED_CONTEXT_NOT_AVAILABLE), "{error}");
    assert!(error.to_string().contains("not a file") || error.to_string().contains("no Chromium"), "{error}");

    // A path that exists but cannot be executed fails in `spawn`, with the same typed code and no profile left.
    let plain = std::env::temp_dir().join(format!("rowse-not-executable-{}", std::process::id()));
    std::fs::write(&plain, b"not a browser\n").expect("writing the placeholder file");
    let before = own_profiles();
    let error = launch_raptor(flank(plain.clone())).await.err().expect("a non-executable must fail the launch");
    let _ = std::fs::remove_file(&plain);
    assert_eq!(error.code(), ISOLATED_CONTEXT_NOT_AVAILABLE);
    assert!(error.to_string().starts_with(ISOLATED_CONTEXT_NOT_AVAILABLE), "{error}");
    assert!(error.to_string().contains("spawning"), "{error}");
    assert_eq!(own_profiles(), before, "a failed spawn must not leave its Raptor profile behind");
}

/// Temporary Raptor profile directories this test process created (`rowse-raptor-<pid>-...`).
fn own_profiles() -> std::collections::BTreeSet<PathBuf> {
    let prefix = format!("rowse-raptor-{}-", std::process::id());
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return Default::default() };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(|name| name.starts_with(&prefix)))
        .map(|entry| entry.path())
        .collect()
}
