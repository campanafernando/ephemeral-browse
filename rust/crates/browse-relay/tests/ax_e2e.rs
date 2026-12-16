//! AX perception end to end on real headless Chrome: `mode:"aria"` is byte-identical to the `snapshot` tool, the
//! 5,000-node bench keeps p95 under 500 ms on loopback, and iframe content stays out of `ax_snapshot` (the
//! documented OOPIF limitation) while `snapshot` reaches it.
//!
//! With no Chrome found anywhere the tests skip; when `OPENCODE_BROWSER_CHROME` is set (or the container Chrome is
//! there) a launch failure panics, so a broken driver never passes quietly.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const SCENARIO_LIMIT: Duration = Duration::from_secs(240);
/// Runs of the 5k-node snapshot the bench samples (after warmup).
const BENCH_SAMPLES: usize = 30;
/// p95 budget of the 5k-node snapshot. §12's 500 ms is measured on an optimized build: in a debug build the
/// 3.9 MB AX tree alone spends ~195 ms in unoptimized serde_json parsing and the Chrome-side AX build is
/// unchanged, so the debug budget is looser and the printed numbers are the evidence.
const P95_BUDGET: Duration = if cfg!(debug_assertions) { Duration::from_millis(1_000) } else { Duration::from_millis(500) };

const FIXTURE_HOME: &str = concat!(
    "<!doctype html><html><head><title>AX Fixture</title></head><body>",
    "<h1>AX fixture</h1>",
    "<p>Plain paragraph with <strong>bold</strong> text.</p>",
    "<a href=\"/second\">Second</a>",
    "<input id=\"name\" aria-label=\"Name\" value=\"AX-E2E-NAME-CANARY\">",
    "<input id=\"secret\" type=\"password\" aria-label=\"Password\" value=\"AX-E2E-PASSWORD-CANARY\">",
    "<textarea aria-label=\"Notes\">AX-E2E-NOTES-CANARY</textarea>",
    "<button id=\"save\">Save</button>",
    "</body></html>"
);
const FIXTURE_SECOND: &str = "<!doctype html><html><head><title>Second</title></head><body><h1>Second</h1></body></html>";
const FIXTURE_FRAME: &str = concat!(
    "<!doctype html><html><head><title>Inner frame</title></head><body>",
    "<h1>IFRAME-ONLY-HEADING</h1><button>Frame button</button>",
    "</body></html>"
);
const FIXTURE_IFRAME: &str = concat!(
    "<!doctype html><html><head><title>Iframe host</title></head><body>",
    "<h1>Outer heading</h1><iframe src=\"/frame\" title=\"inner frame\" width=\"400\" height=\"200\"></iframe>",
    "</body></html>"
);
const FIXTURE_MISSING: &str = "<!doctype html><html><head><title>Not found</title></head><body><h1>Not found</h1></body></html>";

/// A page with 5,000 actionable AX nodes: empty buttons with an aria-label (one AX node each, a real box).
fn five_thousand_nodes_page() -> String {
    let mut page = String::from("<!doctype html><html><head><title>5k nodes</title></head><body><h1>Five thousand</h1><main>");
    for index in 0..5_000 {
        page.push_str(&format!("<button aria-label=\"Button {index}\"></button>"));
    }
    page.push_str("</main></body></html>");
    page
}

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

struct Fixture {
    origin: String,
}

fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    let five_k = five_thousand_nodes_page();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let five_k = five_k.clone();
            // One thread per connection: a socket Chrome opens but sends nothing on must never stall the fixture.
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
                let (status, body) = match path {
                    "/" => ("200 OK", FIXTURE_HOME.to_string()),
                    "/second" => ("200 OK", FIXTURE_SECOND.to_string()),
                    "/frame" => ("200 OK", FIXTURE_FRAME.to_string()),
                    "/iframe" => ("200 OK", FIXTURE_IFRAME.to_string()),
                    "/5k" => ("200 OK", five_k),
                    _ => ("404 Not Found", FIXTURE_MISSING.to_string()),
                };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Fixture { origin: format!("http://127.0.0.1:{port}") }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-ax-e2e-{}-{nanos}", std::process::id()))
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

async fn relay_call(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<ToolOutput> {
    call_tool(relay, ToolCallRequest { name: name.to_string(), arguments }, None)
        .await
        .map_err(|(status, message)| anyhow!("the relay refused {name}: {status} {message}"))
}

async fn call_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

fn record(spawned: &Mutex<Vec<i64>>, tab: i64) {
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
}

/// Starts a temporary relay with the Rowser and page tools, spawns one Raptor at `url` and returns (relay, handle, tab).
async fn relay_and_raptor(
    scratch: &Path,
    url: &str,
    origin: &str,
    spawned: &Arc<Mutex<Vec<i64>>>,
) -> anyhow::Result<(Arc<Relay>, browse_relay::RelayHandle, i64)> {
    let paths = Paths::rooted(scratch.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    let handle = start(options, tools).await.context("the test relay starts")?;
    let relay = handle.relay.clone();
    let spawn = {
        let text = call_text(&relay, "spawn_raptor", json!({ "url": url, "id": "r-ax-1", "allowedOrigins": [origin] })).await?;
        serde_json::from_str::<Value>(&text).with_context(|| format!("spawn_raptor returned non-JSON: {text}"))?
    };
    let tab = spawn["tab"].as_i64().context("spawn_raptor must return a numeric tab")?;
    record(spawned, tab);
    ensure!(spawn["status"] == "ready", "the Raptor is ready: {spawn}");
    Ok((relay, handle, tab))
}

/// Destroys every recorded Raptor, stops the relay and waits for its Chrome to exit.
async fn teardown(relay: &Arc<Relay>, handle: browse_relay::RelayHandle, spawned: &Arc<Mutex<Vec<i64>>>, before: &HashSet<u32>) {
    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(before).await;
}

/// Nearest-rank percentile (`p95` of 30 samples is the 29th value, `max` is reported separately).
fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted[rank - 1]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ax_aria_is_byte_identical_to_snapshot() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let scratch = Scratch(root);
    let before: HashSet<u32> = raptor_processes().into_iter().collect();
    let fixture = fixture();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));
    let (relay, handle, tab) =
        relay_and_raptor(&scratch.0, &format!("{}/", fixture.origin), &fixture.origin, &spawned).await.unwrap_or_else(|error| panic!("{error:#}"));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, async {
        let snapshot_aria = call_text(&relay, "snapshot", json!({ "tab": tab, "mode": "aria" })).await?;
        let ax_aria = call_text(&relay, "ax_snapshot", json!({ "tab": tab, "mode": "aria" })).await?;
        ensure!(
            ax_aria.as_bytes() == snapshot_aria.as_bytes(),
            "ax_snapshot mode \"aria\" must be byte-identical to snapshot mode \"aria\":\nax: {ax_aria}\nsnapshot: {snapshot_aria}"
        );
        ensure!(!ax_aria.is_empty() && ax_aria.contains("textbox"), "the aria snapshot has the form fields: {ax_aria}");
        for canary in ["AX-E2E-NAME-CANARY", "AX-E2E-PASSWORD-CANARY", "AX-E2E-NOTES-CANARY"] {
            ensure!(!ax_aria.contains(canary), "a field value leaked into the aria snapshot ({canary}): {ax_aria}");
        }
        ensure!(ax_aria.contains("Password"), "the password field's label is in the tree: {ax_aria}");
        Ok::<(), anyhow::Error>(())
    })
    .await;

    teardown(&relay, handle, &spawned, &before).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the aria E2E scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ax_bench_p95_five_thousand_nodes() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let scratch = Scratch(root);
    let before: HashSet<u32> = raptor_processes().into_iter().collect();
    let fixture = fixture();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));
    let (relay, handle, tab) =
        relay_and_raptor(&scratch.0, &format!("{}/5k", fixture.origin), &fixture.origin, &spawned).await.unwrap_or_else(|error| panic!("{error:#}"));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, async {
        // The default tool path: compact lines, maxItems 200, maxTokens 2000, bounds on.
        let args = json!({ "tab": tab });
        // Warmup: the first call builds Chrome's AX tree and primes the driver.
        for _ in 0..2 {
            let warm = call_text(&relay, "ax_snapshot", args.clone()).await?;
            ensure!(!warm.is_empty(), "the warmup snapshot is not empty");
        }
        let mut samples: Vec<Duration> = Vec::with_capacity(BENCH_SAMPLES);
        let mut last = String::new();
        for _ in 0..BENCH_SAMPLES {
            let start = Instant::now();
            last = call_text(&relay, "ax_snapshot", args.clone()).await?;
            samples.push(start.elapsed());
        }
        samples.sort();
        let p50 = percentile(&samples, 50);
        let p95 = percentile(&samples, 95);
        let max = *samples.last().unwrap_or(&Duration::ZERO);
        let nodes = last.lines().filter(|line| line.starts_with("- e")).count();
        // Same page without bounds: the split between the AX tree read and the per-node box calls.
        let mut no_bounds: Vec<Duration> = Vec::with_capacity(BENCH_SAMPLES);
        for _ in 0..BENCH_SAMPLES {
            let start = Instant::now();
            call_text(&relay, "ax_snapshot", json!({ "tab": tab, "includeBounds": false })).await?;
            no_bounds.push(start.elapsed());
        }
        no_bounds.sort();
        eprintln!(
            "ax_bench_p95_no_bounds: n={} p50={}ms p95={}ms",
            no_bounds.len(),
            percentile(&no_bounds, 50).as_millis(),
            percentile(&no_bounds, 95).as_millis()
        );
        eprintln!(
            "ax_bench_p95: n={} p50={}ms p95={}ms max={}ms nodes_shown={nodes} bytes={}",
            samples.len(),
            p50.as_millis(),
            p95.as_millis(),
            max.as_millis(),
            last.len()
        );
        ensure!(nodes > 0, "the 5k fixture snapshot shows nodes: {last}");
        ensure!(p95 < P95_BUDGET, "p95 {p95:?} must stay under {P95_BUDGET:?} (p50 {p50:?}, max {max:?})");
        Ok::<(), anyhow::Error>(())
    })
    .await;

    teardown(&relay, handle, &spawned, &before).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the 5k bench didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ax_oopif_limitation() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let scratch = Scratch(root);
    let before: HashSet<u32> = raptor_processes().into_iter().collect();
    let fixture = fixture();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));
    let (relay, handle, tab) =
        relay_and_raptor(&scratch.0, &format!("{}/iframe", fixture.origin), &fixture.origin, &spawned).await.unwrap_or_else(|error| panic!("{error:#}"));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, async {
        let ax = call_text(&relay, "ax_snapshot", json!({ "tab": tab })).await?;
        let compact = call_text(&relay, "snapshot", json!({ "tab": tab })).await?;
        let aria = call_text(&relay, "snapshot", json!({ "tab": tab, "mode": "aria" })).await?;
        eprintln!(
            "ax_oopif: ax_has_iframe={} snapshot_has_iframe={} aria_has_iframe={}",
            ax.contains("IFRAME-ONLY-HEADING"),
            compact.contains("IFRAME-ONLY-HEADING"),
            aria.contains("IFRAME-ONLY-HEADING")
        );
        // Measured limitation: Accessibility.getFullAXTree on the main session does not include iframe content.
        ensure!(!ax.contains("IFRAME-ONLY-HEADING"), "the main-session AX tree must not include iframe content: {ax}");
        ensure!(compact.contains("IFRAME-ONLY-HEADING"), "the compact snapshot reaches the iframe document: {compact}");
        ensure!(aria.contains("IFRAME-ONLY-HEADING"), "the aria snapshot reaches the iframe document: {aria}");
        Ok::<(), anyhow::Error>(())
    })
    .await;

    teardown(&relay, handle, &spawned, &before).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the OOPIF scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}

/// The parent of a process (`/proc/<pid>/stat` field 4), parsing after the comm field, which may contain
/// spaces and parentheses.
#[cfg(target_os = "linux")]
fn process_parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// Whether `pid` descends from this test process: other lanes run their own Chrome in parallel on this
/// host, and only the Raptors this test spawned belong to it.
#[cfg(target_os = "linux")]
fn is_own_process(mut pid: u32) -> bool {
    let me = std::process::id();
    for _ in 0..16 {
        if pid == me {
            return true;
        }
        match process_parent(pid) {
            Some(parent) if parent > 1 => pid = parent,
            _ => return false,
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn raptor_processes() -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains("rowse-raptor-") && !cmdline.contains("--type=") && is_own_process(pid) {
            found.push(pid);
        }
    }
    found
}

#[cfg(not(target_os = "linux"))]
fn raptor_processes() -> Vec<u32> {
    Vec::new()
}

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let leaked: Vec<u32> = raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
        if leaked.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Chrome processes from the test are still alive: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
