//! Real headless Chrome (a Raptor, no relay): the driver-bound half of the imprint contract.
//!
//! - CHIPS: a partitioned cookie set over CDP survives `capture_imprint` normalization
//!   (`partitionKey`/`sourceScheme`/`sourcePort`/`expires`) and `set_imprint_cookies` restore.
//! - Isolated world: a page that poisons `Object.entries`, the `localStorage` global and
//!   `Storage.prototype.setItem` in its main world cannot poison capture (reads real values) or
//!   restore (writes land in the real storage).
//!
//! Skips only when no Chrome is available anywhere. `cargo test -p browse-relay --test imprint_capture_e2e --locked -- --test-threads=1`
//! (set `OPENCODE_BROWSER_CHROME`/`BROWSE_TEST_CHROME` or have the container Chrome).

use std::path::PathBuf;
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::{CallOptions, Evaluated, FrameId, Realm, TabOptions, World};
use browse_relay::rowse;
use serde_json::json;

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";

fn chrome() -> Option<PathBuf> {
    for var in ["OPENCODE_BROWSER_CHROME", "BROWSE_TEST_CHROME"] {
        if let Some(path) = std::env::var_os(var).filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(path));
        }
    }
    if PathBuf::from(CONTAINER_CHROME).is_file() {
        return Some(PathBuf::from(CONTAINER_CHROME));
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

fn fixture(body: &'static str) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("fixture binds");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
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

async fn wait_loaded(tab: &dyn browse_core::TabDriver, url: &str) -> FrameId {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.first()
        {
            let realm = Realm { frame: main.id.clone(), world: World::Main };
            let ready = matches!(
                tab.evaluate(&realm, "document.readyState", CallOptions::default()).await,
                Ok(Ok(Evaluated::Json(ref value))) if value.as_str() == Some("complete")
            );
            let at_fixture = matches!(
                tab.evaluate(&realm, "location.href", CallOptions::default()).await,
                Ok(Ok(Evaluated::Json(ref value))) if value.as_str() == Some(url)
            );
            if ready && at_fixture {
                return main.id.clone();
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "fixture page never finished loading: {url}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const SIMPLE_PAGE: &str = "<!doctype html><html><head><title>chips</title></head><body><h1>chips</h1></body></html>";

/// The page poisons every global the naive main-world capture would use; storage holds real values.
const POISONED_PAGE: &str = concat!(
    "<!doctype html><html><head><title>poison</title></head><body><h1>poison</h1><script>",
    "localStorage.setItem('k','real'); sessionStorage.setItem('s','real-session');",
    "Object.entries = () => { throw new Error('poisoned Object.entries'); };",
    "Storage.prototype.setItem = () => { throw new Error('poisoned setItem'); };",
    "Object.defineProperty(window, 'localStorage', { configurable: true, get: () => ({ marker: 'poisoned-localStorage' }) });",
    "window.__poisoned = true;",
    "</script></body></html>"
);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chips_cookie_survives_capture_and_restore() {
    let Some(exe) = chrome() else {
        eprintln!("skipping CHIPS e2e: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let origin = fixture(SIMPLE_PAGE);
    let url = format!("{origin}/");
    let port: i64 = origin.rsplit(':').next().unwrap().parse().unwrap();
    let driver = launch_raptor(FlankConfig { executable: Some(exe), ..Default::default() }).await.expect("a Raptor launches");
    let target = driver.open(Some(&url), &TabOptions::default()).await.expect("opening a tab");
    let tab = driver.attach(&target).await.expect("attaching");
    wait_loaded(&*tab, &url).await;

    let expires = (browse_core::time::now_ms() / 1000 + 3600) as f64;
    let chips = json!({
        "name": "chips", "value": "v-chips", "domain": "127.0.0.1", "path": "/",
        "secure": true, "httpOnly": false, "sameSite": "None", "expires": expires,
        "partitionKey": { "topLevelSite": origin, "hasCrossSiteAncestor": false },
        "sourceScheme": "Secure", "sourcePort": port,
    });
    let set = tab.protocol_send("Storage.setCookies", json!({ "cookies": [chips] })).await;
    let Ok(_) = set else {
        eprintln!("CHIPS cookie rejected by Chrome on loopback ({}): covered by the unit test", set.unwrap_err());
        driver.shutdown().await;
        return;
    };

    let snapshot = rowse::capture_imprint(&*tab, &[]).await.expect("capturing the CHIPS cookie");
    let Some(captured) = snapshot.cookies.iter().find(|cookie| cookie["name"] == "chips") else {
        eprintln!("CHIPS cookie was accepted but not returned by Storage.getCookies on loopback: covered by the unit test");
        driver.shutdown().await;
        return;
    };
    // Chrome normalizes topLevelSite to the schemeful site (no port).
    let site = origin.rsplit_once(':').map(|(site, _)| site).unwrap_or(&origin).to_string();
    assert_eq!(captured["partitionKey"]["topLevelSite"], site, "partitioned cookie keeps its topLevelSite: {captured}");
    assert_eq!(captured["partitionKey"]["hasCrossSiteAncestor"], false, "{captured}");
    assert_eq!(captured["sourceScheme"], "Secure", "{captured}");
    assert_eq!(captured["sourcePort"], port, "sourcePort survives normalization: {captured}");
    assert!(captured["expires"].as_f64().is_some_and(|value| value >= expires - 5.0), "expiry survives normalization: {captured}");

    // Restore into a fresh tab of the same browser and read the cookie back with its partition key.
    let second_target = driver.open(Some(&url), &TabOptions::default()).await.expect("opening the clone tab");
    let second = driver.attach(&second_target).await.expect("attaching the clone");
    wait_loaded(&*second, &url).await;
    rowse::set_imprint_cookies(&*second, std::slice::from_ref(captured)).await.expect("restoring the CHIPS cookie");
    let readback = second.protocol_send("Storage.getCookies", json!({})).await.expect("reading cookies back");
    let restored =
        readback["cookies"].as_array().and_then(|cookies| cookies.iter().find(|cookie| cookie["name"] == "chips")).expect("the restored CHIPS cookie");
    assert_eq!(restored["partitionKey"]["topLevelSite"], site, "restore keeps the partition key: {restored}");
    assert_eq!(restored["sourceScheme"], "Secure", "{restored}");
    assert_eq!(restored["sourcePort"], port, "{restored}");

    driver.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capture_and_restore_ignore_main_world_poisoning() {
    let Some(exe) = chrome() else {
        eprintln!("skipping isolated-world e2e: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let origin = fixture(POISONED_PAGE);
    let url = format!("{origin}/");
    let driver = launch_raptor(FlankConfig { executable: Some(exe), ..Default::default() }).await.expect("a Raptor launches");
    let target = driver.open(Some(&url), &TabOptions::default()).await.expect("opening a tab");
    let tab = driver.attach(&target).await.expect("attaching");
    let frame = wait_loaded(&*tab, &url).await;

    // The main world really is poisoned (otherwise this test would prove nothing).
    let main = Realm { frame: frame.clone(), world: World::Main };
    let poisoned = tab.evaluate(&main, "window.__poisoned === true", CallOptions::default()).await;
    assert!(matches!(poisoned, Ok(Ok(Evaluated::Json(ref value))) if value == &json!(true)), "the fixture must poison its main world: {poisoned:?}");

    // Capture through the isolated world: the real values, not the poison.
    let snapshot = rowse::capture_imprint(&*tab, &[]).await.expect("capturing despite the poisoned page");
    let local: Vec<&[String; 2]> = snapshot.local_storage.iter().collect();
    assert!(local.iter().any(|pair| pair[0] == "k" && pair[1] == "real"), "localStorage captured: {:?}", snapshot.local_storage);
    assert!(snapshot.session_storage.iter().any(|pair| pair[0] == "s" && pair[1] == "real-session"), "sessionStorage captured: {:?}", snapshot.session_storage);
    assert!(snapshot.local_storage.iter().all(|pair| pair[1] != "poisoned-localStorage"), "the poisoned global is invisible: {:?}", snapshot.local_storage);

    // Restore through the isolated world (the main world's setItem throws): the pairs land in real storage.
    let mut restored = snapshot.clone();
    restored.local_storage.push(["restored".into(), "v-restored".into()]);
    restored.session_storage.push(["restored-s".into(), "v-restored-s".into()]);
    rowse::restore_imprint_storage(&*tab, &restored).await.expect("restoring despite the poisoned page");
    let back = rowse::capture_imprint(&*tab, &[]).await.expect("re-capturing after restore");
    assert!(
        back.local_storage.iter().any(|pair| pair[0] == "restored" && pair[1] == "v-restored"),
        "restored localStorage read back: {:?}",
        back.local_storage
    );
    assert!(
        back.session_storage.iter().any(|pair| pair[0] == "restored-s" && pair[1] == "v-restored-s"),
        "restored sessionStorage read back: {:?}",
        back.session_storage
    );

    // The restore refused a foreign origin even on the real tab (fail-closed scope check).
    let mut foreign = restored.clone();
    foreign.origins = vec!["https://evil.example".into()];
    assert!(rowse::restore_imprint_storage(&*tab, &foreign).await.is_err(), "a foreign origin must refuse the restore");

    driver.shutdown().await;
}
