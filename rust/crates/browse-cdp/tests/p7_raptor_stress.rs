//! Fase 7 (`p7-engine-stress`): real-Chrome Raptor wave stress (respecting the host's ~6 pid
//! budget / measured safe ceiling of 4 concurrent Raptors): launch 4 concurrent Raptors in two
//! sequential waves, verify storage isolation per Raptor, measure startup/RSS/pids, and prove
//! every process and profile is gone after shutdown (zero own orphans). No relay, no live profile.
//!
//! With no Chrome anywhere the tests skip; when `BROWSE_TEST_CHROME`/`OPENCODE_BROWSER_CHROME` is
//! set a launch failure panics. Run with `--test-threads=1` and a pinned Chrome.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use browse_cdp::browser::{FlankConfig, launch_raptor_typed};
use browse_core::{BrowserDriver, CallOptions, Evaluated, FrameId, Realm, TabDriver, TabOptions, TargetId, World};
use serde_json::{Value, json};
use tokio::time::Instant as TokioInstant;

/// 4 concurrent Raptors = P6-01's measured safe ceiling on this host (cgroup pids ~6). Never
/// exceed this in the wave: the budget is a hard host constraint, not a target to probe.
const WAVE: usize = 4;
const WAVES: usize = 2;

fn chrome() -> Option<PathBuf> {
    for key in ["BROWSE_TEST_CHROME", "OPENCODE_BROWSER_CHROME"] {
        if let Some(path) = std::env::var_os(key) {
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

fn skip() -> bool {
    if chrome().is_none() {
        eprintln!("skipping: no Chromium/Chrome found (set BROWSE_TEST_CHROME or OPENCODE_BROWSER_CHROME)");
        return true;
    }
    false
}

async fn serve_fixture() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = "<!doctype html><html><head><title>P7 Raptor Stress</title></head><body><h1>p7 stress</h1><input id=v></body></html>";
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

async fn open_tab(driver: &dyn BrowserDriver, url: &str) -> (TargetId, Arc<dyn TabDriver>) {
    let target = driver.open(Some(url), &TabOptions::default()).await.expect("open tab");
    let tab = driver.attach(&target).await.expect("attach tab");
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

async fn wait_for_load(tab: &dyn TabDriver, url: &str) -> FrameId {
    let deadline = TokioInstant::now() + Duration::from_secs(20);
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.first()
            && eval_opt(tab, &main.id, "document.readyState").await.as_ref().and_then(Value::as_str) == Some("complete")
            && eval_opt(tab, &main.id, "location.href").await.as_ref().and_then(Value::as_str) == Some(url)
        {
            return main.id.clone();
        }
        assert!(TokioInstant::now() < deadline, "fixture page at {url} never finished loading");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn status_value(status: &str, key: &str) -> Option<u64> {
    status.lines().find_map(|line| line.strip_prefix(key).and_then(|rest| rest.split_whitespace().next()).and_then(|number| number.parse().ok()))
}

/// All live descendants of `root` plus root itself, read from `/proc` (Linux).
#[cfg(target_os = "linux")]
fn process_tree(root: u32) -> Vec<u32> {
    let mut children: Vec<(u32, u32)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
            let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else { continue };
            if let Some(ppid) = status_value(&status, "PPid:") {
                children.push((pid, ppid as u32));
            }
        }
    }
    let mut tree = vec![root];
    let mut index = 0;
    while index < tree.len() {
        let parent = tree[index];
        for (pid, ppid) in &children {
            if *ppid == parent && !tree.contains(pid) {
                tree.push(*pid);
            }
        }
        index += 1;
    }
    tree
}

#[cfg(target_os = "linux")]
fn tree_memory_kb(root: u32) -> (u64, u64, usize) {
    let tree = process_tree(root);
    let mut rss = 0u64;
    let mut pss = 0u64;
    let mut live = 0usize;
    for pid in &tree {
        if let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status"))
            && let Some(kb) = status_value(&status, "VmRSS:")
        {
            rss += kb;
            live += 1;
        }
        if let Ok(rollup) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
            && let Some(kb) = status_value(&rollup, "Pss:")
        {
            pss += kb;
        }
    }
    (rss, pss, live)
}

#[cfg(target_os = "linux")]
fn process_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(target_os = "linux")]
fn own_profiles_alive(profiles: &[PathBuf]) -> Vec<String> {
    let mut hits = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return hits };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        if name.parse::<u32>().is_err() {
            continue;
        }
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline);
        for profile in profiles {
            let needle = profile.to_string_lossy();
            if cmdline.contains(needle.as_ref()) {
                hits.push(format!("pid={name} profile={}", profile.display()));
                break;
            }
        }
    }
    hits
}

/// Two sequential waves of 4 concurrent real Raptors: storage isolation per process (cookie +
/// localStorage), startup latency, tree RSS/pids, cleanup with zero own orphan process/profile.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn p7_raptor_wave_of_four_respects_budget_isolation_and_zero_orphans() {
    if skip() {
        return;
    }
    let executable = chrome().expect("chrome path");
    let url = serve_fixture().await;
    let mut startup_samples: Vec<Duration> = Vec::new();
    let mut rss_samples: Vec<u64> = Vec::new();
    let mut pss_samples: Vec<u64> = Vec::new();
    let mut pid_samples: Vec<usize> = Vec::new();
    let mut total_wave_rss_max = 0u64;
    let mut total_wave_pss_max = 0u64;
    for wave in 0..WAVES {
        let started = Instant::now();
        let flank = FlankConfig { executable: Some(executable.clone()), viewport: Some((800, 600)), ..Default::default() };
        let mut joins = tokio::task::JoinSet::new();
        for index in 0..WAVE {
            let flank = flank.clone();
            let url = url.clone();
            joins.spawn(async move {
                let launch_started = Instant::now();
                let driver = launch_raptor_typed(flank).await.expect("Raptor launches");
                let startup = launch_started.elapsed();
                let pid = driver.process_id().expect("Raptor browser pid while owned");
                let profile = driver.profile_dir().expect("Raptor profile while owned");
                let (_, tab) = open_tab(&*driver, &url).await;
                let frame = wait_for_load(tab.as_ref(), &url).await;
                // Unique per-Raptor storage canary: written only in this process.
                let key = format!("p7_wave{wave}_raptor{index}");
                let value = format!("canary-{key}");
                let script = format!("(() => {{ document.cookie = '{key}=1; path=/'; localStorage.setItem('{key}', '{value}'); return '{value}'; }})()");
                assert_eq!(eval(tab.as_ref(), &frame, &script).await, json!(value));
                assert_eq!(eval(tab.as_ref(), &frame, &format!("localStorage.getItem('{key}')")).await, json!(value));
                assert!(eval(tab.as_ref(), &frame, "document.cookie").await.as_str().unwrap_or_default().contains(&key));
                let (rss_kb, pss_kb, tree_pids) = tree_memory_kb(pid);
                (index, driver, pid, profile, startup, rss_kb, pss_kb, tree_pids, tab, frame)
            });
        }
        let mut wave_tasks = Vec::new();
        while let Some(joined) = joins.join_next().await {
            wave_tasks.push(joined.expect("Raptor task joins"));
        }
        assert_eq!(wave_tasks.len(), WAVE);
        assert!(wave_tasks.len() <= 4, "safe ceiling of 4 concurrent Raptors (host pid budget ~6)");
        total_wave_rss_max = total_wave_rss_max.max(wave_tasks.iter().map(|task| task.5).sum::<u64>());
        total_wave_pss_max = total_wave_pss_max.max(wave_tasks.iter().map(|task| task.6).sum::<u64>());
        for (index, _driver, _pid, _profile, startup, rss_kb, pss_kb, tree_pids, _tab, _frame) in &wave_tasks {
            println!(
                "P7_RAPTOR_WAVE wave={wave} index={index} startup_ms={:.1} tree_rss_sum_kb={rss_kb} tree_pss_sum_kb={pss_kb} tree_pids={tree_pids}",
                startup.as_secs_f64() * 1000.0
            );
            startup_samples.push(*startup);
            rss_samples.push(*rss_kb);
            pss_samples.push(*pss_kb);
            pid_samples.push(*tree_pids);
        }
        // Isolation: each Raptor sees only its own canary, none of the siblings'.
        for (index, _driver, _pid, _profile, _startup, _rss, _pss, _pids, tab, frame) in &wave_tasks {
            let cookie = eval(tab.as_ref(), frame, "document.cookie").await.as_str().unwrap_or_default().to_string();
            for other in 0..WAVE {
                if other == *index {
                    assert!(cookie.contains(&format!("p7_wave{wave}_raptor{other}")), "own cookie missing: {cookie}");
                } else {
                    assert!(!cookie.contains(&format!("p7_wave{wave}_raptor{other}")), "cross-Raptor cookie leak: {cookie}");
                    assert_eq!(eval(tab.as_ref(), frame, &format!("localStorage.getItem('p7_wave{wave}_raptor{other}')")).await, Value::Null);
                }
            }
        }
        // Shutdown all and prove process/profile cleanup, zero own orphans.
        let mut profiles = Vec::new();
        for (_, driver, pid, profile, ..) in &wave_tasks {
            println!("P7_RAPTOR_SHUTDOWN wave={wave} pid={pid}");
            driver.shutdown().await;
            profiles.push(profile.clone());
        }
        // Give Chromium helpers a moment to exit after the browser process is reaped.
        let deadline = TokioInstant::now() + Duration::from_secs(10);
        loop {
            let leaked = own_profiles_alive(&profiles);
            let profiles_exist: Vec<String> = profiles.iter().filter(|profile| profile.exists()).map(|profile| profile.display().to_string()).collect();
            if leaked.is_empty() && profiles_exist.is_empty() {
                break;
            }
            assert!(TokioInstant::now() < deadline, "own Raptor residue: processes={leaked:?} profiles={profiles_exist:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        for (_, _, pid, profile, ..) in &wave_tasks {
            assert!(!process_alive(*pid), "browser pid {pid} still alive after shutdown");
            assert!(!profile.exists(), "profile {} still exists after shutdown", profile.display());
        }
        println!("P7_RAPTOR_WAVE wave={wave} elapsed_ms={} tasks={WAVE}", started.elapsed().as_millis());
    }
    startup_samples.sort();
    rss_samples.sort();
    pss_samples.sort();
    let p50_startup = startup_samples[startup_samples.len() / 2];
    let p95_startup = startup_samples[((startup_samples.len() as f64 * 0.95).ceil() as usize).saturating_sub(1).min(startup_samples.len() - 1)];
    let p50_rss = rss_samples[rss_samples.len() / 2];
    let max_rss = *rss_samples.last().unwrap_or(&0);
    let p50_pss = pss_samples[pss_samples.len() / 2];
    let max_pss = *pss_samples.last().unwrap_or(&0);
    println!(
        "P7_RAPTOR_SUMMARY waves={WAVES} wave_size={WAVE} n={} startup_p50_ms={:.1} startup_p95_ms={:.1} tree_rss_p50_kb={p50_rss} max_tree_rss_kb={max_rss} tree_pss_p50_kb={p50_pss} max_tree_pss_kb={max_pss} wave_rss_max_kb={total_wave_rss_max} wave_pss_max_kb={total_wave_pss_max} tree_pids_min={} tree_pids_max={}",
        startup_samples.len(),
        p50_startup.as_secs_f64() * 1000.0,
        p95_startup.as_secs_f64() * 1000.0,
        pid_samples.iter().min().copied().unwrap_or(0),
        pid_samples.iter().max().copied().unwrap_or(0),
    );
    assert!(max_pss < 1024 * 1024, "a single Raptor tree PSS exceeded 1 GiB: {max_pss} kB");
}
