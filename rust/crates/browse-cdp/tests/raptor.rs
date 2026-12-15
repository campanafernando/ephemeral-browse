//! Live Raptor tests: every test launches real headless Chromium processes.
//!
//! With no Chrome anywhere the tests skip; when `OPENCODE_BROWSER_CHROME` or an explicit executable is set a launch
//! failure panics, so a broken driver never passes quietly.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::{
    BrowserDriver, BrowserEvent, CallOptions, CloseReason, Evaluated, FrameId, PageEvent, Realm, TabDriver, TabOptions,
    TargetId, World,
};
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

fn flank(executable: PathBuf) -> FlankConfig {
    FlankConfig { executable: Some(executable), ..Default::default() }
}

fn skip() -> bool {
    if chrome().is_none() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return true;
    }
    false
}

/// A one-page HTTP server on loopback; answers every request with the same document.
async fn serve_fixture(title: &'static str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = format!("<!doctype html><html><head><title>{title}</title></head><body>{body}</body></html>");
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

/// A proxy that answers every request itself and records the request lines, proving the traffic went through it.
async fn fake_proxy() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("proxy binds");
    let addr = listener.local_addr().expect("proxy address");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorder = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let recorder = recorder.clone();
            tokio::spawn(async move {
                let mut buffer = vec![0u8; 8192];
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                if let Some(line) = request.lines().next() {
                    recorder.lock().unwrap().push(line.to_string());
                }
                let page = "<!doctype html><html><head><title>Proxied Raptor</title></head><body><p>through the proxy</p></body></html>";
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (format!("http://{addr}"), seen)
}

async fn open_tab(driver: &dyn BrowserDriver, url: &str) -> (TargetId, Arc<dyn TabDriver>) {
    let target = driver.open(Some(url), &TabOptions::default()).await.expect("opening a Raptor tab");
    let tab = driver.attach(&target).await.expect("attaching to the Raptor tab");
    (target, tab)
}

async fn eval_opt(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Main };
    match tab.evaluate(&realm, expression, CallOptions::default()).await {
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

/// PIDs whose command line contains `needle`.
fn processes_with(needle: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return pids };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        if String::from_utf8_lossy(&cmdline).contains(needle) {
            pids.push(pid);
        }
    }
    pids
}

fn cmdline(pid: u32) -> String {
    let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The browser processes among the DevTools ones: Chromium's helpers all carry `--type=`.
fn browser_processes() -> Vec<u32> {
    processes_with("--remote-debugging-port=0").into_iter().filter(|pid| !cmdline(*pid).contains("--type=")).collect()
}

/// The `--user-data-dir` a browser process was launched with.
fn profile_dir(pid: u32) -> Option<PathBuf> {
    cmdline(pid).split('\0').find_map(|arg| arg.strip_prefix("--user-data-dir=").map(PathBuf::from))
}

#[tokio::test]
async fn raptor_tab_navigates_and_serves_the_ax_tree() {
    if skip() {
        return;
    }
    let url = serve_fixture("Raptor Fixture", "<h1 id=\"h\">hello raptor</h1>").await;
    let driver = launch_raptor(flank(chrome().unwrap())).await.expect("a Raptor launches");
    let (_, tab) = open_tab(driver.as_ref(), &url).await;
    tab.navigate(&url, None).await.expect("navigate the Raptor tab");
    let main = wait_for_load(tab.as_ref(), &url).await;

    assert_eq!(eval(tab.as_ref(), &main, "document.title").await, json!("Raptor Fixture"));
    assert_eq!(eval(tab.as_ref(), &main, "document.getElementById('h').textContent").await, json!("hello raptor"));

    let ax = tab.protocol_send("Accessibility.getFullAXTree", json!({})).await.expect("the AX tree");
    let nodes = ax["nodes"].as_array().expect("AX nodes");
    assert!(!nodes.is_empty(), "the AX tree has nodes");
    assert!(nodes.iter().any(|node| node["role"]["value"] == "RootWebArea"), "the root web area is in the AX tree");
    assert!(ax.to_string().contains("hello raptor"), "the heading text is in the AX tree: {ax}");
    driver.shutdown().await;
}

#[tokio::test]
async fn two_raptors_do_not_share_cookies_or_storage() {
    if skip() {
        return;
    }
    let executable = chrome().unwrap();
    let url = serve_fixture("Isolation Fixture", "<p id=\"p\">isolation</p>").await;
    let a = launch_raptor(flank(executable.clone())).await.expect("Raptor A launches");
    let b = launch_raptor(flank(executable)).await.expect("Raptor B launches");
    let (_, tab_a) = open_tab(a.as_ref(), &url).await;
    let (_, tab_b) = open_tab(b.as_ref(), &url).await;
    let main_a = wait_for_load(tab_a.as_ref(), &url).await;
    let main_b = wait_for_load(tab_b.as_ref(), &url).await;

    tab_a
        .protocol_send(
            "Runtime.evaluate",
            json!({
                "expression": "document.cookie = 'raptor_a=1; path=/'; localStorage.setItem('raptor', 'a'); 'ok'",
                "returnByValue": true,
            }),
        )
        .await
        .expect("writing A's cookie and localStorage");
    assert_eq!(eval(tab_a.as_ref(), &main_a, "localStorage.getItem('raptor')").await, json!("a"));
    assert!(
        eval(tab_a.as_ref(), &main_a, "document.cookie").await.as_str().unwrap_or_default().contains("raptor_a=1"),
        "A sees its own cookie"
    );
    let cookies_a = tab_a.protocol_send("Network.getAllCookies", json!({})).await.expect("A's cookies");
    assert!(cookies_a["cookies"].to_string().contains("raptor_a"), "A has the cookie: {cookies_a}");

    assert_eq!(eval(tab_b.as_ref(), &main_b, "localStorage.getItem('raptor')").await, Value::Null);
    assert_eq!(eval(tab_b.as_ref(), &main_b, "document.cookie").await, json!(""));
    let cookies_b = tab_b.protocol_send("Network.getAllCookies", json!({})).await.expect("B's cookies");
    assert!(!cookies_b["cookies"].to_string().contains("raptor_a"), "B has no cookie from A: {cookies_b}");

    tab_b
        .protocol_send(
            "Storage.setCookies",
            json!({ "cookies": [{ "name": "raptor_b", "value": "2", "domain": "127.0.0.1", "path": "/" }] }),
        )
        .await
        .expect("setting a cookie in B");
    let cookies_b = tab_b.protocol_send("Network.getAllCookies", json!({})).await.expect("B's cookies");
    assert!(cookies_b["cookies"].to_string().contains("raptor_b"), "B has its own cookie: {cookies_b}");
    let cookies_a = tab_a.protocol_send("Network.getAllCookies", json!({})).await.expect("A's cookies");
    assert!(!cookies_a["cookies"].to_string().contains("raptor_b"), "A has no cookie from B: {cookies_a}");

    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn flank_applies_timezone_locale_user_agent_and_viewport() {
    if skip() {
        return;
    }
    let url = serve_fixture("Flank Fixture", "<p>flank</p>").await;
    let mut config = flank(chrome().unwrap());
    config.timezone = Some("Asia/Tokyo".into());
    config.locale = Some("pt-BR".into());
    config.user_agent = Some("RowserRaptor/1.0".into());
    config.viewport = Some((1024, 768));
    let driver = launch_raptor(config).await.expect("a Flank Raptor launches");
    let (_, tab) = open_tab(driver.as_ref(), &url).await;
    let main = wait_for_load(tab.as_ref(), &url).await;

    assert_eq!(
        eval(tab.as_ref(), &main, "Intl.DateTimeFormat().resolvedOptions().timeZone").await,
        json!("Asia/Tokyo")
    );
    assert_eq!(eval(tab.as_ref(), &main, "navigator.language").await, json!("pt-BR"));
    assert_eq!(eval(tab.as_ref(), &main, "Intl.NumberFormat().resolvedOptions().locale").await, json!("pt-BR"));
    assert_eq!(eval(tab.as_ref(), &main, "navigator.userAgent").await, json!("RowserRaptor/1.0"));
    assert_eq!(eval(tab.as_ref(), &main, "innerWidth").await, json!(1024));
    assert_eq!(eval(tab.as_ref(), &main, "innerHeight").await, json!(768));
    driver.shutdown().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn quit_kills_the_browser_and_removes_its_profile() {
    if skip() {
        return;
    }
    let before: std::collections::HashSet<u32> = browser_processes().into_iter().collect();
    let driver = launch_raptor(flank(chrome().unwrap())).await.expect("a Raptor launches");
    let (_, tab) = open_tab(driver.as_ref(), "about:blank").await;
    let launched: Vec<u32> = browser_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
    assert_eq!(launched.len(), 1, "one Chromium process per Raptor: {launched:?}");
    let pid = launched[0];
    let profile = profile_dir(pid).expect("the Raptor names its user-data-dir");
    assert!(profile.is_dir(), "the profile exists while the Raptor runs");
    assert!(Path::new(&format!("/proc/{pid}")).exists(), "the browser process runs");

    drop(tab);
    driver.quit().await.expect("quit");
    driver.quit().await.expect("quit is idempotent");
    driver.shutdown().await;

    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "the browser process is gone");
    assert!(!profile.exists(), "the user-data-dir is removed");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let holders = processes_with(profile.to_string_lossy().as_ref());
        if holders.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "processes still hold the profile: {holders:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn closing_the_target_ends_the_tab_driver() {
    if skip() {
        return;
    }
    let driver = launch_raptor(flank(chrome().unwrap())).await.expect("a Raptor launches");
    let mut browser_events = driver.events();
    let (target, tab) = open_tab(driver.as_ref(), "about:blank").await;
    let opened = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match browser_events.recv().await {
                Ok(BrowserEvent::TabOpened { target: id, .. }) if id == target => return,
                Ok(_) => continue,
                Err(_) => panic!("the browser event stream ended without TabOpened"),
            }
        }
    })
    .await;
    assert!(opened.is_ok(), "TabOpened names the new target");

    let mut events = tab.events();
    driver.close(&target).await.expect("close the target");
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match events.recv().await {
                Ok(PageEvent::Closed(reason)) => return reason,
                Ok(_) => continue,
                Err(_) => panic!("the tab event stream ended without a Closed event"),
            }
        }
    })
    .await
    .expect("the tab driver reports its target closed");
    assert!(matches!(closed, CloseReason::Detached(_)), "closed from the target: {closed:?}");
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match browser_events.recv().await {
                Ok(BrowserEvent::TabClosed { target: id }) if id == target => return true,
                Ok(_) => continue,
                Err(_) => return false,
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(closed, "TabClosed names the closed target");
    driver.shutdown().await;
}

#[tokio::test]
async fn flank_proxy_carries_the_traffic() {
    if skip() {
        return;
    }
    let (proxy, seen) = fake_proxy().await;
    let mut config = flank(chrome().unwrap());
    config.proxy = Some(proxy);
    let driver = launch_raptor(config).await.expect("a proxied Raptor launches");
    let url = "http://rowser-proxy.test/";
    let (_, tab) = open_tab(driver.as_ref(), url).await;
    let main = wait_for_load(tab.as_ref(), url).await;

    assert_eq!(eval(tab.as_ref(), &main, "document.title").await, json!("Proxied Raptor"));
    let requests = seen.lock().unwrap().clone();
    assert!(
        requests.iter().any(|line| line.contains("rowser-proxy.test")),
        "the navigation went through the proxy: {requests:?}"
    );
    driver.shutdown().await;
}
