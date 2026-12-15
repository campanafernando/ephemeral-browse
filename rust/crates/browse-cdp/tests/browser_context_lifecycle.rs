//! Phase-1 criterion covered honestly on a Raptor's own browser-level CDP:
//! 100 `Target.createBrowserContext`/`Target.disposeBrowserContext` cycles
//! return `Target.getTargets` and `Target.getBrowserContexts` to baseline,
//! and two contexts really isolate cookies/localStorage.
//!
//! The integrated Raptor is process-per-Raptor: the extension/relay tab
//! session refuses browser-level `Target.*` (CDP-LIMITS.md), but the
//! dedicated headless Chrome behind `launch_raptor_typed` is a trusted
//! browser-level client. This test drives only that own process/profile,
//! never the live relay or the operator's browser. Skipped only when no
//! Chrome is available; with `OPENCODE_BROWSER_CHROME` set a launch failure
//! panics.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use browse_cdp::browser::{FlankConfig, RaptorDriver, launch_raptor_typed};
use browse_core::{BrowserDriver, TabDriver, TargetId};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
        return Some(PathBuf::from(path));
    }
    let container = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    if container.is_file() {
        return Some(container);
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

fn flank() -> FlankConfig {
    FlankConfig { executable: chrome(), ..Default::default() }
}

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd").map(|entries| entries.count()).unwrap_or(0)
}

/// PIDs whose command line contains `needle`.
fn processes_with(needle: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        if String::from_utf8_lossy(&cmdline).contains(needle) {
            pids.push(pid);
        }
    }
    pids
}

/// One-page HTTP fixture on loopback: a real origin, so cookies and localStorage stick.
async fn serve_fixture() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = "<!doctype html><html><head><title>Context fixture</title></head><body><p>contexts</p></body></html>";
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

/// Every non-default browser context id alive in this Raptor process (sorted).
async fn browser_contexts(driver: &RaptorDriver) -> Vec<String> {
    let result = driver.send_browser_command("Target.getBrowserContexts", json!({})).await.expect("Target.getBrowserContexts answers");
    let mut ids: Vec<String> = result
        .get("browserContextIds")
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    ids.sort();
    ids
}

async fn create_context(driver: &RaptorDriver, params: Value) -> String {
    let created = driver.send_browser_command("Target.createBrowserContext", params).await.expect("Target.createBrowserContext succeeds");
    let id = created.get("browserContextId").and_then(Value::as_str).unwrap_or_else(|| panic!("createBrowserContext returned no id: {created}")).to_string();
    assert!(!id.is_empty());
    id
}

async fn dispose_context(driver: &RaptorDriver, context: &str) {
    driver
        .send_browser_command("Target.disposeBrowserContext", json!({ "browserContextId": context }))
        .await
        .unwrap_or_else(|error| panic!("disposing context {context}: {error}"));
}

/// Opens a page target inside `context` (the default-context `open` cannot name one).
async fn open_in_context(driver: &RaptorDriver, url: &str, context: &str) -> TargetId {
    let created = driver
        .send_browser_command("Target.createTarget", json!({ "url": url, "browserContextId": context }))
        .await
        .expect("Target.createTarget in a browser context succeeds");
    TargetId::from(created.get("targetId").and_then(Value::as_str).unwrap_or_else(|| panic!("createTarget returned no targetId: {created}")))
}

/// `Runtime.evaluate` by value on the tab's main world; `None` while the page is mid-navigation.
async fn try_eval(tab: &dyn TabDriver, expression: &str) -> Option<Value> {
    let result = tab.protocol_send("Runtime.evaluate", json!({ "expression": expression, "returnByValue": true })).await.ok()?;
    if result.get("exceptionDetails").is_some() {
        return None;
    }
    Some(result.pointer("/result/value").cloned().unwrap_or(Value::Null))
}

async fn eval(tab: &dyn TabDriver, expression: &str) -> Value {
    try_eval(tab, expression).await.unwrap_or_else(|| panic!("evaluating {expression}"))
}

async fn wait_for_origin(tab: &dyn TabDriver, origin: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let ready = try_eval(tab, "document.readyState").await == Some(json!("complete"));
        let href = try_eval(tab, "location.href").await;
        if ready && href.as_ref().and_then(Value::as_str).is_some_and(|href| href.starts_with(origin)) {
            return;
        }
        assert!(Instant::now() < deadline, "the page at {origin} never finished loading: ready={ready} href={href:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Polls `get_targets` until two consecutive reads agree (Chrome registers its initial targets asynchronously at launch).
async fn stable_target_count(driver: &RaptorDriver) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut previous = driver.get_targets().await.expect("getTargets answers");
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let current = driver.get_targets().await.expect("getTargets answers");
        if current == previous {
            return current;
        }
        assert!(Instant::now() < deadline, "target list never stabilised");
        previous = current;
    }
}

/// Waits boundedly for `Target.getTargets` to shrink back to the baseline size (target destruction is asynchronous).
async fn wait_for_target_baseline(driver: &RaptorDriver, baseline: &[String], what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let live = driver.get_targets().await.expect("getTargets answers");
        if live.len() == baseline.len() {
            return;
        }
        assert!(Instant::now() < deadline, "{what}: Target.getTargets grew: baseline {} {baseline:?}, live {} {live:?}", baseline.len(), live.len());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Shutdown already ran: the browser pid is reaped, the profile is removed and no helper still holds it.
async fn assert_torn_down(pid: u32, profile: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Path::new(&format!("/proc/{pid}")).exists() {
        assert!(Instant::now() < deadline, "chrome pid {pid} still present (zombie?)");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!profile.exists(), "orphan profile left behind: {}", profile.display());
    let needle = profile.to_string_lossy().to_string();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let holders = processes_with(&needle);
        if holders.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "processes still hold the dead profile: {holders:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_dispose_100_browser_contexts_returns_to_baseline() {
    if skip() {
        return;
    }
    let driver = launch_raptor_typed(flank()).await.expect("a Raptor launches");
    let pid = driver.process_id().expect("the Raptor exposes its Chrome pid");
    let profile = driver.profile_dir().expect("the Raptor exposes its profile");

    let baseline_targets = stable_target_count(&driver).await;
    let baseline_contexts = browser_contexts(&driver).await;
    let fds_before = fd_count();
    let started = Instant::now();
    for iteration in 0..100 {
        // Exercise `disposeOnDetach` once: Chrome accepts it and explicit dispose still works.
        let params = if iteration == 0 { json!({ "disposeOnDetach": true }) } else { json!({}) };
        let context = create_context(&driver, params).await;
        if iteration % 10 == 0 {
            assert!(browser_contexts(&driver).await.contains(&context), "iteration {iteration}: created context {context} is listed");
        }
        dispose_context(&driver, &context).await;
        if iteration % 10 == 9 {
            assert_eq!(browser_contexts(&driver).await, baseline_contexts, "iteration {iteration}: contexts back to baseline");
            wait_for_target_baseline(&driver, &baseline_targets, &format!("iteration {iteration}")).await;
        }
    }
    let elapsed = started.elapsed();
    let after_contexts = browser_contexts(&driver).await;
    let after_targets = stable_target_count(&driver).await;
    let fds_after = fd_count();
    eprintln!(
        "100 browser-context create/dispose: {elapsed:?}; getBrowserContexts {}->{}; getTargets {}->{}; fds {fds_before}->{fds_after}",
        baseline_contexts.len(),
        after_contexts.len(),
        baseline_targets.len(),
        after_targets.len()
    );
    assert_eq!(after_contexts, baseline_contexts, "Target.getBrowserContexts grew");
    assert_eq!(after_targets.len(), baseline_targets.len(), "Target.getTargets grew: baseline {baseline_targets:?} after {after_targets:?}");
    assert!(fds_after <= fds_before + 8, "fds grew across 100 browser contexts: {fds_before} -> {fds_after}");

    driver.shutdown().await;
    assert_torn_down(pid, &profile).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_browser_contexts_isolate_cookies_and_storage() {
    if skip() {
        return;
    }
    let origin = serve_fixture().await;
    let driver = launch_raptor_typed(flank()).await.expect("a Raptor launches");
    let pid = driver.process_id().expect("the Raptor exposes its Chrome pid");
    let profile = driver.profile_dir().expect("the Raptor exposes its profile");
    let baseline_targets = stable_target_count(&driver).await;
    let baseline_contexts = browser_contexts(&driver).await;

    let context_a = create_context(&driver, json!({ "disposeOnDetach": true })).await;
    let context_b = create_context(&driver, json!({})).await;
    let live = browser_contexts(&driver).await;
    assert!(live.contains(&context_a) && live.contains(&context_b), "both contexts are listed: {live:?}");

    let target_a = open_in_context(&driver, &origin, &context_a).await;
    let tab_a = driver.attach(&target_a).await.expect("attach in context A");
    wait_for_origin(tab_a.as_ref(), &origin).await;
    let target_b = open_in_context(&driver, &origin, &context_b).await;
    let tab_b = driver.attach(&target_b).await.expect("attach in context B");
    wait_for_origin(tab_b.as_ref(), &origin).await;

    assert_eq!(eval(tab_a.as_ref(), "document.cookie = 'ctx=a; path=/'; localStorage.setItem('ctx', 'a'); 'ok'").await, json!("ok"));
    assert_eq!(eval(tab_a.as_ref(), "document.cookie").await, json!("ctx=a"));
    assert_eq!(eval(tab_a.as_ref(), "localStorage.getItem('ctx')").await, json!("a"));
    assert_eq!(eval(tab_b.as_ref(), "document.cookie").await, json!(""), "B must not see A's cookie");
    assert_eq!(eval(tab_b.as_ref(), "localStorage.getItem('ctx')").await, Value::Null, "B must not see A's localStorage");

    assert_eq!(eval(tab_b.as_ref(), "document.cookie = 'ctx=b; path=/'; localStorage.setItem('ctx', 'b'); 'ok'").await, json!("ok"));
    assert_eq!(eval(tab_a.as_ref(), "document.cookie").await, json!("ctx=a"), "A keeps its own cookie");
    assert_eq!(eval(tab_a.as_ref(), "localStorage.getItem('ctx')").await, json!("a"), "A keeps its own localStorage");
    eprintln!("two browser contexts: cookies/localStorage isolated (A=ctx=a, B=ctx=b)");

    drop(tab_a);
    drop(tab_b);
    driver.close(&target_a).await.expect("close A's target");
    driver.close(&target_b).await.expect("close B's target");
    dispose_context(&driver, &context_a).await;
    dispose_context(&driver, &context_b).await;
    assert_eq!(browser_contexts(&driver).await, baseline_contexts, "contexts back to baseline");
    let after_targets = stable_target_count(&driver).await;
    assert_eq!(after_targets.len(), baseline_targets.len(), "Target.getTargets back to baseline: {baseline_targets:?} -> {after_targets:?}");

    driver.shutdown().await;
    assert_torn_down(pid, &profile).await;
}
