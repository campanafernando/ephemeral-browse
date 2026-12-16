//! Capacity bench harness (Phase 8, lane `f8-capacity-admission`): measures real Raptor
//! waves on this host and records PSS/RSS/tasks/fds/zombies/cleanup plus admission
//! behavior as JSONL (`BROWSE_TEST_CAPACITY_JSONL`, else stderr).
//!
//! No Chrome starts unless `BROWSE_CAPACITY_BENCH=1` AND a Chrome binary is available.
//! The shared cgroup allows ~6 Raptors (`pids.max=1000` / ~153 tasks per Raptor), so the
//! default waves are `1,4,6` and an 8-Raptor burst is never attempted (it burst the pid
//! cgroup before, `P6-01-CORPUS.md` §5).
//!
//! Reproduce the real measurement in an isolated window (no other Chrome lane):
//!
//! ```text
//! cd rust
//! export PATH=/root/.cargo/bin:$PATH CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup \
//!        CARGO_TARGET_DIR=/tmp/opencode/target-f8-capacity CARGO_BUILD_JOBS=2 \
//!        HOME=/tmp/opencode/home-f8-capacity TMPDIR=/tmp/opencode \
//!        OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome
//! export BROWSE_CAPACITY_BENCH=1 BROWSE_TEST_CAPACITY_LEVELS=1,4,6 \
//!        BROWSE_TEST_CAPACITY_JSONL=/tmp/opencode/f8-capacity-admission-logs/capacity.jsonl
//! cargo test -p browse-relay --test capacity_bench --locked -- --test-threads=1 --nocapture
//! ```
//!
//! The numbers are planning inputs for this host, not a product promise; `>100 Raptors`
//! is never claimed here.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use browse_core::ToolCallRequest;
use browse_relay::paths::Paths;
use browse_relay::{ServeOptions, call_tool, start};
use rowser_pack::{AdmissionController, AdmissionLimits};
use rowser_raptor::CancellationToken;
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
/// Hard cap for a bench wave on this host: 8 burst the shared pid cgroup before.
const MAX_BENCH_WAVE: usize = 6;
const DEFAULT_WAVES: &str = "1,4,6";

fn chrome_available() -> bool {
    if std::env::var_os("OPENCODE_BROWSER_CHROME").is_some() {
        return true;
    }
    if std::path::Path::new(CONTAINER_CHROME).is_file() {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| ["google-chrome", "chromium", "chromium-browser", "chrome"].iter().any(|name| dir.join(name).is_file()))
}

fn bench_enabled() -> bool {
    std::env::var("BROWSE_CAPACITY_BENCH").as_deref() == Ok("1")
}

/// Parse a wave list: each level clamped to `1..=MAX_BENCH_WAVE` (an 8 is dropped,
/// never run), deduplicated, sorted; empty falls back to `1`.
fn parse_wave_levels(raw: &str) -> Vec<usize> {
    let mut levels: Vec<usize> =
        raw.split(',').filter_map(|part| part.trim().parse::<usize>().ok()).filter(|level| (1..=MAX_BENCH_WAVE).contains(level)).collect();
    levels.sort_unstable();
    levels.dedup();
    if levels.is_empty() { vec![1] } else { levels }
}

/// Waves to run: `BROWSE_TEST_CAPACITY_LEVELS` (default `1,4,6`).
fn wave_levels() -> Vec<usize> {
    parse_wave_levels(&std::env::var("BROWSE_TEST_CAPACITY_LEVELS").unwrap_or_else(|_| DEFAULT_WAVES.to_string()))
}

// ---------------------------------------------------------------------------
// /proc metrics
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
struct TreeMetrics {
    pss_kb: u64,
    rss_kb: u64,
    tasks: u64,
    fds: u64,
    zombies: u64,
}

impl TreeMetrics {
    fn add(&mut self, other: Self) {
        self.pss_kb += other.pss_kb;
        self.rss_kb += other.rss_kb;
        self.tasks += other.tasks;
        self.fds += other.fds;
        self.zombies += other.zombies;
    }
}

fn status_value(pid: u32, key: &str) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status.lines().find_map(|line| line.strip_prefix(key)?.split_whitespace().next()?.parse().ok())
}

/// Process state from `/proc/<pid>/stat` (the comm field may contain spaces).
fn process_state(pid: u32) -> Option<char> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after_comm = &stat[stat.rfind(')')? + 1..];
    after_comm.split_whitespace().next()?.chars().next()
}

fn pss_rss_kb(pid: u32) -> (u64, u64) {
    let Ok(text) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) else { return (0, 0) };
    let mut pss = 0;
    let mut rss = 0;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Pss:") {
            pss = rest.split_whitespace().next().and_then(|value| value.parse().ok()).unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("Rss:") {
            rss = rest.split_whitespace().next().and_then(|value| value.parse().ok()).unwrap_or(0);
        }
    }
    (pss, rss)
}

/// The process tree under `root` (root included), following `/proc/<pid>/task/<tid>/children`.
fn process_tree(root: u32) -> Vec<u32> {
    let mut seen: Vec<u32> = Vec::new();
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        if seen.contains(&pid) {
            continue;
        }
        seen.push(pid);
        let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else { continue };
        for task in tasks.flatten() {
            let children = format!("/proc/{pid}/task/{}/children", task.file_name().to_string_lossy());
            if let Ok(children) = std::fs::read_to_string(children) {
                stack.extend(children.split_whitespace().filter_map(|child| child.parse::<u32>().ok()));
            }
        }
    }
    seen
}

fn tree_metrics(root: u32) -> TreeMetrics {
    let mut metrics = TreeMetrics::default();
    for pid in process_tree(root) {
        let (pss, rss) = pss_rss_kb(pid);
        metrics.pss_kb += pss;
        metrics.rss_kb += rss;
        metrics.tasks += status_value(pid, "Threads:").unwrap_or(0);
        metrics.fds += std::fs::read_dir(format!("/proc/{pid}/fd")).map(|entries| entries.count() as u64).unwrap_or(0);
        if process_state(pid) == Some('Z') {
            metrics.zombies += 1;
        }
    }
    metrics
}

/// Root Chromium processes of this test process (headless browser process with
/// `--remote-debugging-port=0` and this process's `rowse-raptor-<pid>-` profile).
fn raptor_roots(prefix: &str) -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline);
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains(prefix) && cmdline.contains("--headless") && !cmdline.contains("--type=") {
            found.push(pid);
        }
    }
    found
}

fn profile_prefix() -> String {
    format!("rowse-raptor-{}-", std::process::id())
}

fn leftover_profiles(prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return Vec::new() };
    entries.flatten().filter(|entry| entry.file_name().to_str().is_some_and(|name| name.starts_with(prefix))).map(|entry| entry.path()).collect()
}

fn percentile(values: &mut [u64], fraction: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let index = ((values.len() as f64 * fraction).ceil() as usize).saturating_sub(1).min(values.len() - 1);
    values[index]
}

fn host_facts() -> Value {
    let cgroup = |name: &str| std::fs::read_to_string(format!("/sys/fs/cgroup/{name}")).ok().map(|text| text.trim().to_string());
    let mem_available_kb = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| text.lines().find_map(|line| line.strip_prefix("MemAvailable:")?.split_whitespace().next()?.parse::<u64>().ok()));
    json!({
        "cpus": std::thread::available_parallelism().map(|count| count.get()).unwrap_or(0),
        "mem_available_kb": mem_available_kb,
        "pids_max": cgroup("pids.max"),
        "pids_current": cgroup("pids.current"),
    })
}

fn jsonl(record: &Value) {
    let line = record.to_string();
    match std::env::var("BROWSE_TEST_CAPACITY_JSONL") {
        Ok(path) if !path.trim().is_empty() => {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path.trim()) {
                let _ = writeln!(file, "{line}");
            }
        }
        _ => eprintln!("CAPACITY {line}"),
    }
}

// ---------------------------------------------------------------------------
// Sampling
// ---------------------------------------------------------------------------

struct Sample {
    at_ms: u128,
    roots: usize,
    metrics: TreeMetrics,
    per_raptor_pss_kb: Vec<u64>,
    /// `pids.current` of the shared cgroup at sample time (the real ceiling here).
    pids_current: u64,
}

struct Sampler {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<Vec<Sample>>>,
}

impl Sampler {
    fn start(prefix: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let started = Instant::now();
        let handle = std::thread::spawn(move || {
            let mut samples = Vec::new();
            while !flag.load(Ordering::SeqCst) {
                let roots = raptor_roots(&prefix);
                if !roots.is_empty() {
                    let mut metrics = TreeMetrics::default();
                    let mut per_raptor_pss_kb = Vec::with_capacity(roots.len());
                    for root in roots {
                        let raptor = tree_metrics(root);
                        per_raptor_pss_kb.push(raptor.pss_kb);
                        metrics.add(raptor);
                    }
                    let pids_current =
                        std::fs::read_to_string("/sys/fs/cgroup/pids.current").ok().and_then(|text| text.trim().parse::<u64>().ok()).unwrap_or(0);
                    samples.push(Sample { at_ms: started.elapsed().as_millis(), roots: per_raptor_pss_kb.len(), metrics, per_raptor_pss_kb, pids_current });
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            samples
        });
        Self { stop, handle: Some(handle) }
    }

    fn finish(mut self) -> Vec<Sample> {
        self.stop.store(true, Ordering::SeqCst);
        self.handle.take().and_then(|handle| handle.join().ok()).unwrap_or_default()
    }
}

#[derive(Debug, Default)]
struct WaveSummary {
    peak_raptors: usize,
    pss_peak_kb: u64,
    rss_peak_kb: u64,
    tasks_peak: u64,
    fds_peak: u64,
    zombies_max: u64,
    pids_peak: u64,
    ramp_to_peak_ms: Option<u128>,
    per_raptor_pss_p50_kb: u64,
    per_raptor_pss_p95_kb: u64,
}

fn summarize(samples: &[Sample], wave: usize) -> WaveSummary {
    let mut summary = WaveSummary::default();
    let mut per_raptor: Vec<u64> = Vec::new();
    for sample in samples {
        summary.peak_raptors = summary.peak_raptors.max(sample.roots);
        summary.pss_peak_kb = summary.pss_peak_kb.max(sample.metrics.pss_kb);
        summary.rss_peak_kb = summary.rss_peak_kb.max(sample.metrics.rss_kb);
        summary.tasks_peak = summary.tasks_peak.max(sample.metrics.tasks);
        summary.fds_peak = summary.fds_peak.max(sample.metrics.fds);
        summary.zombies_max = summary.zombies_max.max(sample.metrics.zombies);
        summary.pids_peak = summary.pids_peak.max(sample.pids_current);
        per_raptor.extend_from_slice(&sample.per_raptor_pss_kb);
        if summary.ramp_to_peak_ms.is_none() && sample.roots >= wave {
            summary.ramp_to_peak_ms = Some(sample.at_ms);
        }
    }
    summary.per_raptor_pss_p50_kb = percentile(&mut per_raptor.clone(), 0.50);
    summary.per_raptor_pss_p95_kb = percentile(&mut per_raptor, 0.95);
    summary
}

/// Zombie processes among the direct children of `parent` (a leftover Raptor root
/// would be one; Chrome's own grandchildren are reaped with their parents).
fn zombies_of(parent: u32) -> usize {
    let Ok(entries) = std::fs::read_dir("/proc") else { return 0 };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()))
        .filter(|pid| process_state(*pid) == Some('Z') && status_value(*pid, "PPid:").is_some_and(|ppid| ppid == u64::from(parent)))
        .count()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn capacity_wave_levels_parse_clamp_and_never_burst_eight() {
    assert_eq!(parse_wave_levels(DEFAULT_WAVES), vec![1, 4, 6], "default waves are 1,4,6");
    assert_eq!(parse_wave_levels("6, 1, 4"), vec![1, 4, 6], "order and spaces are normalized");
    assert_eq!(parse_wave_levels("8,4,4,0,x"), vec![4], "an 8 is dropped, duplicates removed, junk ignored");
    assert_eq!(parse_wave_levels("7,9"), vec![1], "nothing runnable falls back to a single Raptor");
    assert_eq!(MAX_BENCH_WAVE, 6, "the shared pid cgroup allows ~6 Raptors; 8 burst it before");
}

#[test]
fn capacity_process_metrics_read_this_process() {
    let metrics = tree_metrics(std::process::id());
    assert!(metrics.pss_kb > 0, "smaps_rollup PSS is readable: {metrics:?}");
    assert!(metrics.rss_kb > 0, "{metrics:?}");
    assert!(metrics.tasks >= 1, "{metrics:?}");
    assert!(metrics.fds > 0, "{metrics:?}");
    assert_eq!(metrics.zombies, 0, "the test process has no zombie children: {metrics:?}");
    let samples = vec![
        Sample { at_ms: 10, roots: 1, metrics, per_raptor_pss_kb: vec![metrics.pss_kb], pids_current: 100 },
        Sample { at_ms: 20, roots: 1, metrics, per_raptor_pss_kb: vec![metrics.pss_kb], pids_current: 120 },
    ];
    let summary = summarize(&samples, 1);
    assert_eq!(summary.peak_raptors, 1);
    assert_eq!(summary.pids_peak, 120);
    assert_eq!(summary.ramp_to_peak_ms, Some(10));
    assert_eq!(summary.per_raptor_pss_p50_kb, metrics.pss_kb);
    assert!(host_facts()["cpus"].as_u64().unwrap_or(0) > 0, "host facts are readable");
}

/// Admission behavior measured without Chrome: one slot, one queue position.
#[tokio::test]
async fn capacity_admission_queue_and_refusal_are_measured() {
    let admission = AdmissionController::new(AdmissionLimits { max_in_flight: 1, max_waiters: 1 }).expect("valid admission limits");
    let held = admission.try_admit(1).expect("the single slot");
    let queued_admission = admission.clone();
    let queued_started = Instant::now();
    let queued = tokio::spawn(async move {
        let permit = queued_admission.admit(1, &CancellationToken::new()).await.expect("queued caller admitted after release");
        (permit.slots(), queued_started.elapsed())
    });
    while admission.snapshot().waiters == 0 {
        tokio::task::yield_now().await;
    }
    let refused_started = Instant::now();
    let refused = admission.admit(1, &CancellationToken::new()).await.expect_err("the slot is held and the queue is full");
    let refused_after = refused_started.elapsed();
    drop(held);
    let (slots, queued_after) = queued.await.expect("queued joins");
    assert_eq!(slots, 1);
    let snapshot = admission.snapshot();
    assert_eq!(snapshot.in_flight, 0, "the queued permit is dropped after the measurement");
    assert_eq!(snapshot.waiters, 0);
    assert_eq!(snapshot.peak, 1, "the gate never exceeded one slot");
    jsonl(&json!({
        "kind": "admission",
        "chrome": false,
        "max_in_flight": 1,
        "max_waiters": 1,
        "refused": refused.to_string(),
        "refused_after_us": u64::try_from(refused_after.as_micros()).unwrap_or(u64::MAX),
        "queued_wait_ms": u64::try_from(queued_after.as_millis()).unwrap_or(u64::MAX),
        "peak_slots": snapshot.peak,
    }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn capacity_real_raptor_waves() {
    if !bench_enabled() {
        eprintln!("skipping: set BROWSE_CAPACITY_BENCH=1 to start real Chrome (never by default)");
        return;
    }
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let waves = wave_levels();
    let prefix = profile_prefix();
    let before_roots: HashSet<u32> = raptor_roots(&prefix).into_iter().collect();
    assert!(before_roots.is_empty(), "the bench needs an idle host with no own Raptor: {before_roots:?}");
    let fixture = fixture();
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let host = host_facts();
    let admission_limits = browse_relay::rowse::hunt_admission_limits();
    let admission = json!({
        "max_in_flight": admission_limits.max_in_flight,
        "max_waiters": admission_limits.max_waiters,
        "hunt_max_raptors": browse_relay::rowse::hunt_max_raptors(),
    });
    for wave in waves {
        let before: HashSet<u32> = raptor_roots(&prefix).into_iter().collect();
        assert!(before.is_empty(), "wave {wave} starts only after the previous wave drained: {before:?}");
        let tasks: Vec<Value> = (0..wave).map(|index| json!({ "id": format!("w{index}"), "url": format!("{}/", fixture.origin) })).collect();
        let sampler = Sampler::start(prefix.clone());
        let hunt_started = Instant::now();
        let outcome =
            call_tool(&relay, ToolCallRequest { name: "hunt".into(), arguments: json!({ "tasks": tasks, "concurrency": wave, "timeoutSeconds": 120 }) }, None)
                .await;
        let hunt_elapsed = hunt_started.elapsed();
        let samples = sampler.finish();
        let summary = summarize(&samples, wave);
        // Cleanup: every Raptor process and profile of this wave must be gone.
        let cleanup_started = Instant::now();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !raptor_roots(&prefix).is_empty() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let leftover_processes = raptor_roots(&prefix).len();
        let leftover_profiles = leftover_profiles(&prefix).len();
        let (status, results, refusal) = match outcome {
            Ok(output) => {
                let text = output
                    .content
                    .iter()
                    .filter_map(|content| match content {
                        browse_core::Content::Text { text } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                match serde_json::from_str::<Value>(&text) {
                    Ok(value) => (value["status"].as_str().unwrap_or("unknown").to_string(), value["results"].clone(), None),
                    Err(_) => ("unparsed".to_string(), Value::Null, Some(text)),
                }
            }
            Err((status, message)) => ("refused".to_string(), Value::Null, Some(format!("{status}: {message}"))),
        };
        let mut task_durations: Vec<u64> =
            results.as_array().map(|items| items.iter().filter_map(|item| item["durationMs"].as_u64()).collect()).unwrap_or_default();
        let task_p50 = percentile(&mut task_durations.clone(), 0.50);
        let task_p95 = percentile(&mut task_durations, 0.95);
        let tasks_ok = results.as_array().map(|items| items.iter().filter(|item| item["ok"] == true).count()).unwrap_or(0);
        jsonl(&json!({
            "kind": "wave",
            "chrome": true,
            "wave": wave,
            "status": status,
            "refusal": refusal,
            "tasks_ok": tasks_ok,
            "hunt_duration_ms": u64::try_from(hunt_elapsed.as_millis()).unwrap_or(u64::MAX),
            "task_duration_p50_ms": task_p50,
            "task_duration_p95_ms": task_p95,
            "peak_raptors": summary.peak_raptors,
            "ramp_to_peak_ms": summary.ramp_to_peak_ms,
            "pss_peak_kb": summary.pss_peak_kb,
            "rss_peak_kb": summary.rss_peak_kb,
            "raptor_pss_p50_kb": summary.per_raptor_pss_p50_kb,
            "raptor_pss_p95_kb": summary.per_raptor_pss_p95_kb,
            "tasks_peak": summary.tasks_peak,
            "fds_peak": summary.fds_peak,
            "zombies_max": summary.zombies_max,
            "pids_peak": summary.pids_peak,
            "samples": samples.len(),
            "cleanup_ms": u64::try_from(cleanup_started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "leftover_processes": leftover_processes,
            "leftover_profiles": leftover_profiles,
            "zombies_after": zombies_of(std::process::id()),
            "admission": admission,
            "host": host,
        }));
        // A wave that exceeds the host may fail tasks and show transient zombies during
        // the burst (wave 6 hits the shared pid cgroup); that is a measured result, so it
        // is recorded, not hidden. What must always hold is cleanup: no orphan process,
        // profile or zombie left behind.
        assert_eq!(leftover_processes, 0, "wave {wave} left Raptor processes");
        assert_eq!(leftover_profiles, 0, "wave {wave} left Raptor profiles");
        assert_eq!(zombies_of(std::process::id()), 0, "wave {wave} left zombie children");
    }
    handle.stop();
    handle.wait().await;
    let _ = std::fs::remove_dir_all(&root);
    let after: Vec<u32> = raptor_roots(&prefix).into_iter().filter(|pid| !before_roots.contains(pid)).collect();
    assert!(after.is_empty(), "the bench left Raptor processes: {after:?}");
}

// ---------------------------------------------------------------------------
// Relay harness (same shape as the hunt tool's real-Chrome tests)
// ---------------------------------------------------------------------------

fn scratch_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-capacity-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &std::path::Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
}

struct Fixture {
    origin: String,
}

const FIXTURE_PAGE: &str = "<!doctype html><html><head><title>Capacity Fixture</title></head><body><h1>capacity</h1></body></html>";

fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut buffer = [0u8; 1024];
                let _ = stream.read(&mut buffer);
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{FIXTURE_PAGE}",
                    FIXTURE_PAGE.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Fixture { origin: format!("http://127.0.0.1:{port}") }
}
