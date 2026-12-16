//! P2-09 soak: 100 sequential `imprint_clone` (count=1) + verify + `destroy_raptor` cycles against
//! real headless Chrome, measuring the test/relay process RSS (`/proc/self/status` VmRSS), open fds
//! (`/proc/self/fd`), live Raptor processes, profiles, relay tabs and zombie children. Baseline is
//! taken after a warmup so the first-allocation effect is out of the flatness comparison; the final
//! measurement is taken after a bounded settle wait. With no Chrome anywhere the test skips; when
//! `OPENCODE_BROWSER_CHROME` is set (or the container Chrome is there) a launch failure panics.
//!
//! The canary session values are test fixtures on loopback. They are compared in-process only:
//! verification results are reduced to booleans before anything is logged, and the non-eval tool
//! outputs (save/clone/destroy/tabs) are scanned to prove no canary leaked into them.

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
/// Set inside the re-exec child to mark that this process already runs with the glibc tunables below.
const PROBE_ENV: &str = "BROWSE_SOAK_ARENA_PROBE";
const ARENA_PROBE: &str = "arena1";
const TEST_NAME: &str = "imprint_clone_soak_100_clones_flat_rss_no_fd_leak";
const WARMUP_CLONES: usize = 10;
const WARMUP_MAX_CLONES: usize = 100;
const SOAK_CLONES: usize = 100;
const SCENARIO_LIMIT: Duration = Duration::from_secs(900);
const SETTLE_LIMIT: Duration = Duration::from_secs(30);

const CANARY_LOCAL: &str = "CANARY_LOCAL_SOAK_7f3a";
const CANARY_SESSION: &str = "CANARY_SESSION_SOAK_9b2c";
const CANARY_COOKIE: &str = "CANARY_COOKIE_SOAK_5d1e";
const CANARIES: [&str; 3] = [CANARY_LOCAL, CANARY_SESSION, CANARY_COOKIE];

const FIXTURE_HOME: &str = concat!(
    "<!doctype html><html><head><title>Soak Fixture</title></head><body>",
    "<h1>soak fixture</h1>",
    "<script>",
    "localStorage.setItem('soak_k', 'CANARY_LOCAL_SOAK_7f3a');",
    "sessionStorage.setItem('soak_s', 'CANARY_SESSION_SOAK_9b2c');",
    "</script></body></html>"
);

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

/// Calls a tool that must succeed, returns (text, parsed JSON).
async fn call_both(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<(String, Value)> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    let parsed = serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))?;
    Ok((text, parsed))
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    Ok(call_both(relay, name, arguments).await?.1)
}

async fn tab_count(relay: &Arc<Relay>) -> anyhow::Result<usize> {
    let listed = call_json(relay, "tabs", json!({})).await?;
    Ok(listed["tabs"].as_array().map(Vec::len).unwrap_or(0))
}

// ---------------------------------------------------------------------------
// Measurements (this process = test binary hosting the in-process relay)

/// VmRSS of this process in kB, from `/proc/self/status`.
fn rss_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|kb| kb.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Resident set size in pages from `/proc/self/statm` second field, as a cross-check in kB.
fn rss_statm_kb() -> u64 {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: u64 = statm.split_whitespace().nth(1).and_then(|field| field.parse().ok()).unwrap_or(0);
    pages * 4 // 4 KiB pages on this platform
}

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd").map(|entries| entries.count()).unwrap_or(0)
}

/// Zombie children of this process (`/proc/<pid>/stat` state Z with ppid == self).
fn zombie_children() -> Vec<u32> {
    let me = std::process::id();
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        // Fields after the parenthesised comm: state ppid ...
        let Some(close) = stat.rfind(')') else { continue };
        let mut fields = stat[close + 2..].split_whitespace();
        let state = fields.next().unwrap_or_default();
        let ppid: u32 = fields.next().and_then(|field| field.parse().ok()).unwrap_or(0);
        if state == "Z" && ppid == me {
            found.push(pid);
        }
    }
    found
}

fn profile_prefix() -> String {
    format!("rowse-raptor-{}-", std::process::id())
}

/// Browser processes (not helpers) from this test process: `--remote-debugging-port=0`, own profile, headless, no `--type=`.
fn own_raptor_processes() -> Vec<u32> {
    let prefix = profile_prefix();
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline);
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains(prefix.as_str()) && cmdline.contains("--headless") && !cmdline.contains("--type=")
        {
            found.push(pid);
        }
    }
    found
}

fn own_profile_dirs() -> Vec<PathBuf> {
    let prefix = profile_prefix();
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return Vec::new() };
    entries.flatten().filter(|entry| entry.file_name().to_str().is_some_and(|name| name.starts_with(&prefix))).map(|entry| entry.path()).collect()
}

#[derive(Debug, Clone)]
struct Snapshot {
    rss_kb: u64,
    rss_statm_kb: u64,
    fds: usize,
    raptors: Vec<u32>,
    profiles: Vec<PathBuf>,
    zombies: usize,
    tabs: usize,
}

async fn snapshot(relay: &Arc<Relay>) -> anyhow::Result<Snapshot> {
    Ok(Snapshot {
        rss_kb: rss_kb(),
        rss_statm_kb: rss_statm_kb(),
        fds: fd_count(),
        raptors: own_raptor_processes(),
        profiles: own_profile_dirs(),
        zombies: zombie_children().len(),
        tabs: tab_count(relay).await?,
    })
}

fn log_snapshot(tag: &str, snap: &Snapshot) {
    eprintln!(
        "SOAK {tag} rss_kb={} rss_statm_kb={} fds={} raptors={} profiles={} zombies={} tabs={}",
        snap.rss_kb,
        snap.rss_statm_kb,
        snap.fds,
        snap.raptors.len(),
        snap.profiles.len(),
        snap.zombies,
        snap.tabs
    );
}

/// Polls every 100 ms until `ready` or the settle limit; returns whether it settled.
async fn wait_settled<F: Fn() -> bool>(ready: F) -> bool {
    let deadline = Instant::now() + SETTLE_LIMIT;
    loop {
        if ready() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---------------------------------------------------------------------------
// Harness: loopback fixture setting a cookie; page script writes storage.

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-imprint-soak-{}-{nanos}", std::process::id()))
}

fn handle_connection(mut stream: std::net::TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buffer = [0u8; 2048];
    let read = stream.read(&mut buffer).unwrap_or(0);
    let request = String::from_utf8_lossy(&buffer[..read]);
    let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
    let (status, page, extra) = if path == "/" {
        ("200 OK", FIXTURE_HOME, format!("set-cookie: soak_c={CANARY_COOKIE}; Path=/\r\n"))
    } else {
        ("404 Not Found", "<!doctype html><html><head><title>Not found</title></head><body>no</body></html>", String::new())
    };
    let response =
        format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn fixture() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            // Under load a thread spawn can fail (measured: WouldBlock at load ~32, which used to
            // panic this loop, drop the listener and fail clones with ERR_CONNECTION_REFUSED).
            // Fall back to handling the connection inline instead of dying.
            let spawned = stream.try_clone().is_ok_and(|clone| std::thread::Builder::new().spawn(move || handle_connection(clone)).is_ok());
            if !spawned {
                handle_connection(stream);
            }
        }
    });
    format!("http://127.0.0.1:{port}")
}

async fn start_relay(root: &Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
}

fn record(spawned: &Mutex<Vec<i64>>, tab: i64) {
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
}

/// Clone one Raptor from the imprint, verify restored cookie+local+session storage (booleans only),
/// destroy it. Returns (clone_ms, verify_ms, destroy_ms). Tool texts (no eval values) go to `scan`.
async fn clone_verify_destroy(relay: &Arc<Relay>, imprint_id: &str, origin: &str, scan: &mut Vec<String>) -> anyhow::Result<(u128, u128, u128)> {
    let t0 = Instant::now();
    let (text, cloned) = call_both(relay, "imprint_clone", json!({ "imprint_id": imprint_id, "count": 1, "url": format!("{origin}/") })).await?;
    scan.push(text);
    let clone_ms = t0.elapsed().as_millis();
    let tabs = cloned["tabs"].as_array().context("imprint_clone returns tabs")?;
    ensure!(tabs.len() == 1, "count=1 must yield exactly one tab: {cloned}");
    let tab = tabs[0].as_i64().context("clone tab id")?;

    let t1 = Instant::now();
    let local_ok = call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "localStorage.getItem('soak_k')" })).await? == CANARY_LOCAL;
    let session_ok =
        call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "sessionStorage.getItem('soak_s')" })).await? == CANARY_SESSION;
    let cookie_value = call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "document.cookie" })).await?;
    let cookie_ok = cookie_value.as_str().is_some_and(|cookie| cookie.contains(&format!("soak_c={CANARY_COOKIE}")));
    ensure!(local_ok, "clone restored localStorage");
    ensure!(session_ok, "clone restored sessionStorage");
    ensure!(cookie_ok, "clone restored cookie");
    let verify_ms = t1.elapsed().as_millis();

    let t2 = Instant::now();
    let (text, destroyed) = call_both(relay, "destroy_raptor", json!({ "tab": tab })).await?;
    scan.push(text);
    ensure!(destroyed["destroyed"] == true, "destroy_raptor confirms: {destroyed}");
    let destroy_ms = t2.elapsed().as_millis();
    Ok((clone_ms, verify_ms, destroy_ms))
}

#[derive(Debug)]
struct Measurements {
    baseline: Snapshot,
    final_snap: Snapshot,
    after_source_destroy_tabs: usize,
    warmup_ms: u128,
    warmup_clones: usize,
    total_ms: u128,
    clone_ms_total: u128,
    clone_ms_max: u128,
    verify_ms_total: u128,
    verify_ms_max: u128,
    destroy_ms_total: u128,
    destroy_ms_max: u128,
    rss_samples_kb: Vec<(usize, u64)>,
    scan_clean: bool,
    baseline_settled: bool,
    final_settled: bool,
}

async fn scenario(relay: &Arc<Relay>, origin: &str, spawned: &Mutex<Vec<i64>>) -> anyhow::Result<Measurements> {
    let mut scan: Vec<String> = Vec::new();
    let started = Instant::now();

    // Source Raptor + session state (cookie from fixture header, storage from page script).
    let spawn = call_json(relay, "spawn_raptor", json!({ "url": format!("{origin}/"), "id": "r-soak-src", "allowedOrigins": [origin] })).await?;
    let source_tab = spawn["tab"].as_i64().context("spawn_raptor returns a numeric tab")?;
    record(spawned, source_tab);

    let (text, imprint) = call_both(relay, "imprint_save", json!({ "tab": source_tab, "origins": [origin] })).await?;
    scan.push(text);
    let imprint_id = imprint["imprint_id"].as_str().context("imprint_save returns an imprint_id")?.to_string();
    ensure!(imprint["encrypted"] == true, "imprint is encrypted: {imprint}");

    // Warmup until RSS reaches steady state. Measured growth is decelerating allocator/working-set
    // settling, not a linear leak (run 1, 3-clone warmup: +2136/+784/+376/+304 kB per 25 clones,
    // total +3036 kB = +10.5% over 100; run 2 stopped warmup at 10 clones on a loose 1%/5 criterion
    // and still grew +2040 kB). Criterion: slope <=0.2% per 5 clones (<=4% extrapolated over the
    // 100-clone soak, inside the ±5% band) for two consecutive 5-clone steps, minimum
    // WARMUP_CLONES, capped at WARMUP_MAX_CLONES. The count used is reported in the summary.
    let warmup_start = Instant::now();
    let mut warmup_clones = 0usize;
    let mut prev_warmup_rss: Option<u64> = None;
    let mut settled_steps = 0usize;
    loop {
        for _ in 0..5 {
            clone_verify_destroy(relay, &imprint_id, origin, &mut scan).await?;
            warmup_clones += 1;
        }
        let now_rss = rss_kb();
        eprintln!("SOAK warmup clones={warmup_clones} rss_kb={now_rss}");
        let step_settled = prev_warmup_rss.is_some_and(|prev| (now_rss as i64 - prev as i64).abs() * 500 <= prev as i64);
        settled_steps = if step_settled { settled_steps + 1 } else { 0 };
        prev_warmup_rss = Some(now_rss);
        if (warmup_clones >= WARMUP_CLONES && settled_steps >= 2) || warmup_clones >= WARMUP_MAX_CLONES {
            break;
        }
    }
    let warmup_ms = warmup_start.elapsed().as_millis();
    eprintln!("SOAK warmup_done clones={warmup_clones} ms={warmup_ms}");

    let baseline_settled = wait_settled(|| own_raptor_processes().len() == 1 && own_profile_dirs().len() == 1).await;
    let baseline = snapshot(relay).await?;
    log_snapshot("baseline", &baseline);
    ensure!(baseline.raptors.len() == 1, "only the source Raptor lives at baseline: {:?}", baseline.raptors);
    ensure!(baseline.tabs == 1, "only the source tab at baseline: {}", baseline.tabs);
    ensure!(baseline.zombies == 0, "no zombie children at baseline");

    // Soak: 100 sequential clones, each verified then destroyed immediately.
    let mut clone_ms_total = 0u128;
    let mut clone_ms_max = 0u128;
    let mut verify_ms_total = 0u128;
    let mut verify_ms_max = 0u128;
    let mut destroy_ms_total = 0u128;
    let mut destroy_ms_max = 0u128;
    let mut rss_samples_kb: Vec<(usize, u64)> = Vec::new();
    for i in 1..=SOAK_CLONES {
        let (c, v, d) = clone_verify_destroy(relay, &imprint_id, origin, &mut scan).await?;
        clone_ms_total += c;
        clone_ms_max = clone_ms_max.max(c);
        verify_ms_total += v;
        verify_ms_max = verify_ms_max.max(v);
        destroy_ms_total += d;
        destroy_ms_max = destroy_ms_max.max(d);
        if i % 25 == 0 {
            rss_samples_kb.push((i, rss_kb()));
        }
    }
    let total_ms = started.elapsed().as_millis();

    let final_settled = wait_settled(|| own_raptor_processes().len() == 1 && own_profile_dirs().len() == 1).await;
    let final_snap = snapshot(relay).await?;
    log_snapshot("final", &final_snap);

    // Canary scan over every non-eval tool text collected above.
    let scan_clean = scan.iter().all(|text| CANARIES.iter().all(|canary| !text.contains(canary)));

    // Source destroyed last: tabs back to zero.
    let destroyed = call_json(relay, "destroy_raptor", json!({ "raptor_id": "r-soak-src" })).await?;
    ensure!(destroyed["destroyed"] == true, "{destroyed}");
    let after_source_destroy_tabs = tab_count(relay).await?;

    Ok(Measurements {
        baseline,
        final_snap,
        after_source_destroy_tabs,
        warmup_ms,
        warmup_clones,
        total_ms,
        clone_ms_total,
        clone_ms_max,
        verify_ms_total,
        verify_ms_max,
        destroy_ms_total,
        destroy_ms_max,
        rss_samples_kb,
        scan_clean,
        baseline_settled,
        final_settled,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn imprint_clone_soak_100_clones_flat_rss_no_fd_leak() {
    if std::env::var(PROBE_ENV).ok().as_deref() == Some(ARENA_PROBE) {
        // Child process: already started with the glibc tunables below; run the real scenario.
        run_soak_scenario().await;
        return;
    }
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    // Held-vs-retained separation without any FFI (roadmap §11: no new unsound code outside
    // `rowser-ffi`): glibc keeps freed blocks in per-thread arenas, inflating RSS by
    // +1732..+3036 kB over 100 clones with nothing held (measured runs 1-3). Arena/trim knobs
    // only take effect at process start, so re-exec this test binary in a child with
    // `GLIBC_TUNABLES=glibc.malloc.arena_max=1:glibc.malloc.trim_threshold=65536` (plus the
    // legacy `MALLOC_TRIM_THRESHOLD_` spelling): one arena, freed top-of-heap returned to the
    // OS above 64 KiB. A real leak (unreachable allocations) still grows under both. On a
    // non-glibc libc these tunables are ignored and the ±5% band may legitimately fail.
    let output = std::process::Command::new(std::env::current_exe().expect("the test binary path"))
        .arg("--exact")
        .arg(TEST_NAME)
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(PROBE_ENV, ARENA_PROBE)
        .env("GLIBC_TUNABLES", "glibc.malloc.arena_max=1:glibc.malloc.trim_threshold=65536")
        .env("MALLOC_TRIM_THRESHOLD_", "65536")
        .output()
        .expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    eprintln!("{combined}");
    assert!(output.status.success(), "the arena-tuned soak probe failed:\n{combined}");
    assert!(combined.contains("1 passed"), "the arena-tuned soak probe ran:\n{combined}");
}

async fn run_soak_scenario() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before_processes: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let before_profiles: HashSet<PathBuf> = own_profile_dirs().into_iter().collect();
    let origin = fixture();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario(&relay, &origin, &spawned)).await;

    // Whatever happened, this test's Raptors are destroyed and the relay stopped before process checks.
    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;

    let processes_settled = wait_settled(|| own_raptor_processes().iter().all(|pid| before_processes.contains(pid))).await;
    let profiles_settled = wait_settled(|| own_profile_dirs().iter().all(|profile| before_profiles.contains(profile))).await;
    let new_processes: Vec<u32> = own_raptor_processes().into_iter().filter(|pid| !before_processes.contains(pid)).collect();
    let new_profiles: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|profile| !before_profiles.contains(profile)).collect();
    let zombies = zombie_children();
    eprintln!(
        "SOAK cleanup processes_settled={processes_settled} profiles_settled={profiles_settled} new_processes={new_processes:?} new_profiles={} zombies={}",
        new_profiles.len(),
        zombies.len()
    );

    let measurements = match outcome {
        Ok(Ok(measurements)) => measurements,
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the soak scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    };

    let b = &measurements.baseline;
    let f = &measurements.final_snap;
    let rss_delta_kb = f.rss_kb as i64 - b.rss_kb as i64;
    let rss_band_kb = (b.rss_kb / 20) as i64; // ±5% of baseline
    let signed_delta = if rss_delta_kb >= 0 { format!("+{rss_delta_kb}") } else { format!("{rss_delta_kb}") };
    eprintln!(
        "SOAK summary baseline_rss_kb={} final_rss_kb={} delta_kb={signed_delta} band_kb={rss_band_kb} baseline_fds={} final_fds={} baseline_statm_kb={} final_statm_kb={} warmup_ms={} warmup_clones={} total_ms={} clone_avg_ms={} clone_max_ms={} verify_avg_ms={} verify_max_ms={} destroy_avg_ms={} destroy_max_ms={} rss_samples={:?} baseline_settled={} final_settled={} scan_clean={}",
        b.rss_kb,
        f.rss_kb,
        b.fds,
        f.fds,
        b.rss_statm_kb,
        f.rss_statm_kb,
        measurements.warmup_ms,
        measurements.warmup_clones,
        measurements.total_ms,
        measurements.clone_ms_total / SOAK_CLONES as u128,
        measurements.clone_ms_max,
        measurements.verify_ms_total / SOAK_CLONES as u128,
        measurements.verify_ms_max,
        measurements.destroy_ms_total / SOAK_CLONES as u128,
        measurements.destroy_ms_max,
        measurements.rss_samples_kb,
        measurements.baseline_settled,
        measurements.final_settled,
        measurements.scan_clean,
    );

    assert!(processes_settled, "Raptor processes from this test are still alive: {new_processes:?}");
    assert!(profiles_settled, "Raptor profiles from this test still exist: {new_profiles:?}");
    assert!(new_processes.is_empty(), "orphan Raptor processes: {new_processes:?}");
    assert!(new_profiles.is_empty(), "orphan Raptor profiles: {new_profiles:?}");
    assert!(zombies.is_empty(), "zombie children of this process: {zombies:?}");
    assert_eq!(measurements.after_source_destroy_tabs, 0, "tabs back to zero after source destroy");
    assert!(measurements.scan_clean, "a canary session value leaked into a non-eval tool output");
    assert!(
        rss_delta_kb.abs() <= rss_band_kb,
        "RSS not flat within ±5%: baseline {} kB, final {} kB, delta {rss_delta_kb:+} kB, band ±{rss_band_kb} kB",
        b.rss_kb,
        f.rss_kb
    );
    assert!(f.fds <= b.fds + 1, "fd leak: baseline {} fds, final {} fds (allowed ≤ baseline+1)", b.fds, f.fds);
    assert_eq!(f.raptors.len(), 1, "only source Raptor process at final measurement: {:?}", f.raptors);
    assert_eq!(f.tabs, 1, "only source tab at final measurement");
    assert_eq!(f.zombies, 0, "no zombie children at final measurement");
}
