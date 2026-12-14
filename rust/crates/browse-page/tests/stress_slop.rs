//! Anti-slop stress: warm up, then run >=300 cycles of page tools (snapshot/click/eval), browse-script
//! execute/query and browse-capture (network stop + HAR export, console start/read/stop) against a real
//! headless Chromium, sampling RSS and CPU (utime+stime from /proc) of the test process and of the whole
//! Chrome process tree every window. Fails on linear RSS growth or >50% CPU-per-cycle degradation between
//! the first and last measured windows. Skipped when no Chromium is found (set BROWSE_TEST_CHROME).
//!
//! Env overrides for a quick smoke run: BROWSE_STRESS_WARMUP, BROWSE_STRESS_CYCLES, BROWSE_STRESS_WINDOW.

mod support;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::json;
use support::Harness;

const USER_HZ: f64 = 100.0; // Linux CLK_TCK on x86_64; jiffies in /proc/<pid>/stat are in these units.

#[derive(Clone, Debug)]
struct Sample {
    cycle: u64,
    test_rss_kb: u64,
    test_cpu_s: f64,
    /// Sum of PSS over the Chrome tree (shared pages counted proportionally, unlike a VmRSS sum).
    chrome_rss_kb: u64,
    chrome_cpu_s: f64,
    chrome_procs: usize,
    elapsed_s: f64,
}

/// (VmRSS kB, utime+stime jiffies) for one pid, or None if it vanished.
fn proc_sample(pid: u32) -> Option<(u64, u64)> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let rss_kb: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.trim().strip_suffix(" kB"))
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(0);
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // stat fields after the parenthesised comm: token 0 is field 3 (state), so utime (14) is token 11, stime (15) token 12.
    let after = stat.rsplit_once(')')?.1;
    let tokens: Vec<&str> = after.split_whitespace().collect();
    let jiffies: u64 = tokens.get(11).and_then(|t| t.parse().ok()).unwrap_or(0) + tokens.get(12).and_then(|t| t.parse().ok()).unwrap_or(0);
    Some((rss_kb, jiffies))
}

/// All descendant pids of `root` (the test harness binary), i.e. the Chrome tree it spawned.
fn descendants(root: u32) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<u32>() else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        let Some(after) = stat.rsplit_once(')').map(|(_, rest)| rest) else { continue };
        let mut tokens = after.split_whitespace();
        let _state = tokens.next();
        let Some(ppid) = tokens.next().and_then(|t| t.parse::<u32>().ok()) else { continue };
        children.entry(ppid).or_default().push(pid);
    }
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children.get(&pid) {
            for kid in kids {
                out.push(*kid);
                stack.push(*kid);
            }
        }
    }
    out
}

fn sample(cycle: u64, started: Instant) -> Sample {
    let self_pid = std::process::id();
    let (test_rss_kb, test_jiffies) = proc_sample(self_pid).unwrap_or((0, 0));
    let tree = descendants(self_pid);
    let (mut chrome_rss_kb, mut chrome_jiffies) = (0u64, 0u64);
    for pid in &tree {
        if let Some((rss, jiffies)) = proc_sample(*pid) {
            // PSS from smaps_rollup when readable (it is, for our own children); VmRSS as fallback.
            let pss = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
                .ok()
                .and_then(|smaps| {
                    smaps
                        .lines()
                        .find_map(|line| line.strip_prefix("Pss:"))
                        .and_then(|rest| rest.trim().strip_suffix(" kB"))
                        .and_then(|n| n.trim().parse().ok())
                })
                .unwrap_or(rss);
            chrome_rss_kb += pss;
            chrome_jiffies += jiffies;
        }
    }
    Sample {
        cycle,
        test_rss_kb,
        test_cpu_s: test_jiffies as f64 / USER_HZ,
        chrome_rss_kb,
        chrome_cpu_s: chrome_jiffies as f64 / USER_HZ,
        chrome_procs: tree.len(),
        elapsed_s: started.elapsed().as_secs_f64(),
    }
}

/// Least-squares slope (kB per cycle) over the samples.
fn slope_per_cycle(points: &[(f64, f64)]) -> f64 {
    let n = points.len() as f64;
    if n < 2.0 {
        return 0.0;
    }
    let mean_x = points.iter().map(|(x, _)| x).sum::<f64>() / n;
    let mean_y = points.iter().map(|(_, y)| y).sum::<f64>() / n;
    let num: f64 = points.iter().map(|(x, y)| (x - mean_x) * (y - mean_y)).sum();
    let den: f64 = points.iter().map(|(x, _)| (x - mean_x) * (x - mean_x)).sum();
    if den == 0.0 { 0.0 } else { num / den }
}

/// One line per Chrome-tree pid: pid, PSS kB, `--type=` (or "main"). Diagnostic only.
fn describe_tree() -> String {
    let mut pids = descendants(std::process::id());
    pids.sort_unstable();
    pids.iter()
        .map(|pid| {
            let pss = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
                .ok()
                .and_then(|smaps| {
                    smaps
                        .lines()
                        .find_map(|line| line.strip_prefix("Pss:"))
                        .and_then(|rest| rest.trim().strip_suffix(" kB"))
                        .and_then(|n| n.trim().parse().ok())
                })
                .unwrap_or(0);
            let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            let text = String::from_utf8_lossy(&cmdline).replace('\0', " ");
            let kind = text
                .split_whitespace()
                .find_map(|arg| arg.strip_prefix("--type="))
                .unwrap_or("main")
                .to_string();
            format!("{pid}:{kind}:{pss}KB")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

const PAGE: &str = r#"<!doctype html><html><head><title>Stress</title></head><body>
<main>
<h1>Stress page</h1>
<button id="btn" onclick="window.__clicks = (window.__clicks || 0) + 1; document.getElementById('out').textContent = 'clicks ' + window.__clicks">Hit</button>
<p id="out">clicks 0</p>
<ul><li class="item">One</li><li class="item">Two</li><li class="item">Three</li></ul>
<input id="field" placeholder="type here">
</main>
</body></html>"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stress_slop_no_linear_growth() {
    if !cfg!(target_os = "linux") {
        eprintln!("stress_slop: /proc sampling is Linux-only; skipping");
        return;
    }
    let warmup = env_u64("BROWSE_STRESS_WARMUP", 50);
    let cycles = env_u64("BROWSE_STRESS_CYCLES", 300);
    let window = env_u64("BROWSE_STRESS_WINDOW", 50).max(1);
    assert!(cycles >= 300 || std::env::var_os("BROWSE_STRESS_CYCLES").is_some(), "measured cycles must be >=300 (got {cycles})");

    let mut h = match Harness::start(false).await {
        Some(h) => h,
        None => {
            eprintln!("no Chromium found; skipping");
            return;
        }
    };
    // Full tool stack, as the relay assembles it: page + capture, then execute over both.
    let mut all: Vec<std::sync::Arc<dyn browse_core::Tool>> = browse_page::tools();
    all.extend(browse_capture::tools());
    all.extend(browse_script::tools(&all));
    h.tools = all;

    let url = h.server.page("/stress", PAGE);
    h.server.page("/stress-api", "{\"ok\":true}");
    h.json("navigate", json!({ "url": url })).await;

    let started = Instant::now();
    let mut clicks: u64 = 0;

    // One cycle: page snapshot/click/eval, one execute (query + evaluate + console.log in QuickJS).
    // Every 10th cycle additionally exercises capture: network start/fetch/stop + HAR export, console start/read/stop.
    async fn run_cycle(h: &Harness, clicks: &mut u64, cycle: u64) {
        let snapshot = h.ok("snapshot", json!({})).await;
        assert!(snapshot.contains("button \"Hit\""), "cycle {cycle}: snapshot lost the button:\n{snapshot}");
        h.ok("click", json!({ "selector": "#btn" })).await;
        *clicks += 1;
        let out = h.ok("eval", json!({ "expression": "document.getElementById('out').textContent" })).await;
        assert_eq!(out, format!("\"clicks {clicks}\""), "cycle {cycle}");

        let executed = h
            .ok(
                "execute",
                json!({
                    "code": "const n = await page.locator('.item').count(); const t = await page.evaluate(() => document.getElementById('out').textContent); console.log('stress-query', n); return { n, t }",
                    "tab": 1,
                    "timeoutMs": 30000,
                }),
            )
            .await;
        assert!(executed.contains("clicks"), "cycle {cycle}: execute result:\n{executed}");

        if cycle.is_multiple_of(10) {
            h.json("network", json!({ "action": "start" })).await;
            h.ok("eval", json!({ "expression": format!("fetch('/stress?c={cycle}').then((r) => r.status)") })).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            let stopped = h.json("network", json!({ "action": "stop" })).await;
            assert!(stopped["entryCount"].as_u64().unwrap_or(0) >= 1, "cycle {cycle}: network stop captured nothing: {stopped}");
            let har = h.json("network_har", json!({ "action": "export", "path": "stress.har" })).await;
            assert!(har["entries"].as_u64().unwrap_or(0) >= 1, "cycle {cycle}: HAR export: {har}");
            let har_path = har["path"].as_str().expect("HAR path");
            let har_text = std::fs::read_to_string(har_path).unwrap_or_default();
            assert!(har_text.contains("/stress"), "cycle {cycle}: HAR file missing the fetch: {har_text}");

            h.json("console", json!({ "action": "start" })).await;
            h.ok("eval", json!({ "expression": "console.log('stress-cycle')", "world": "main" })).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            let read = h.json("console", json!({ "action": "read" })).await;
            let entries = read["entries"].as_array().cloned().unwrap_or_default();
            assert!(entries.iter().any(|e| e["text"] == "stress-cycle"), "cycle {cycle}: console read: {read}");
            h.json("console", json!({ "action": "stop" })).await;
        }
    }

    for cycle in 1..=warmup {
        run_cycle(&h, &mut clicks, cycle).await;
    }
    h.tab.clear_logs();
    let baseline = sample(0, started);
    eprintln!("stress tree baseline: {}", describe_tree());
    eprintln!(
        "stress baseline (post-warmup): cycle=0 test_rss={}KB test_cpu={:.2}s chrome_pss_sum={}KB chrome_cpu={:.2}s chrome_procs={} elapsed={:.1}s",
        baseline.test_rss_kb, baseline.test_cpu_s, baseline.chrome_rss_kb, baseline.chrome_cpu_s, baseline.chrome_procs, baseline.elapsed_s
    );

    let mut samples = vec![baseline.clone()];
    for cycle in 1..=cycles {
        run_cycle(&h, &mut clicks, cycle).await;
        if cycle % window == 0 {
            h.tab.clear_logs();
            samples.push(sample(cycle, started));
        }
    }
    if samples.last().map(|s| s.cycle) != Some(cycles) {
        samples.push(sample(cycles, started));
    }

    eprintln!("stress tree final: {}", describe_tree());

    // Kill the Chrome tree we spawned (descendants of this test pid) before judging; Harness Drop also kills the main child.
    let tree = descendants(std::process::id());
    if !tree.is_empty() {
        let args: Vec<String> = tree.iter().map(u32::to_string).collect();
        let _ = std::process::Command::new("/bin/kill").args(["-9"]).args(&args).status();
    }

    // Per-window CPU/wall per cycle, then the contract assertions. Print everything first so a failure carries the table.
    let mut windows: Vec<(f64, f64, f64, f64)> = Vec::new(); // (test cpu/cycle, chrome cpu/cycle, wall/cycle, cycle span)
    for pair in samples.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let span = (b.cycle - a.cycle) as f64;
        windows.push((
            (b.test_cpu_s - a.test_cpu_s) / span,
            (b.chrome_cpu_s - a.chrome_cpu_s) / span,
            (b.elapsed_s - a.elapsed_s) / span,
            span,
        ));
    }
    eprintln!("stress table: cycle | test_rss_kb | test_cpu_s | chrome_pss_kb | chrome_cpu_s | chrome_procs | elapsed_s | test_rss_delta_kb | chrome_pss_delta_kb");
    for s in &samples {
        eprintln!(
            "cycle={} test_rss_kb={} test_cpu_s={:.2} chrome_pss_kb={} chrome_cpu_s={:.2} chrome_procs={} elapsed_s={:.1} test_rss_delta_kb={} chrome_pss_delta_kb={}",
            s.cycle,
            s.test_rss_kb,
            s.test_cpu_s,
            s.chrome_rss_kb,
            s.chrome_cpu_s,
            s.chrome_procs,
            s.elapsed_s,
            s.test_rss_kb as i64 - baseline.test_rss_kb as i64,
            s.chrome_rss_kb as i64 - baseline.chrome_rss_kb as i64,
        );
    }
    for (i, (tc, cc, wc, _)) in windows.iter().enumerate() {
        eprintln!("window={} test_cpu_per_cycle_s={tc:.4} chrome_cpu_per_cycle_s={cc:.4} wall_per_cycle_s={wc:.4}", i + 1);
    }

    let growth = |pick: fn(&Sample) -> u64| -> (i64, f64) {
        let total = samples.last().unwrap().cycle;
        let delta = pick(samples.last().unwrap()) as i64 - pick(&baseline) as i64;
        let points: Vec<(f64, f64)> = samples.iter().map(|s| (s.cycle as f64, pick(s) as f64)).collect();
        let _ = total;
        (delta, slope_per_cycle(&points) * 100.0) // kB per 100 cycles
    };
    let (test_delta_kb, test_slope_kb_100) = growth(|s| s.test_rss_kb);
    let (chrome_delta_kb, chrome_slope_kb_100) = growth(|s| s.chrome_rss_kb);
    eprintln!(
        "stress growth: test delta={test_delta_kb}KB slope={test_slope_kb_100:.1}KB/100cyc | chrome delta={chrome_delta_kb}KB slope={chrome_slope_kb_100:.1}KB/100cyc"
    );

    // Contract ceilings: test process >15MB total or >2MB/100 cycles of linear growth fails. Chrome memory is the PSS sum over the tree (shared pages counted proportionally),
    // so its ceiling is looser than the test process's, but it must still not grow linearly.
    assert!(test_delta_kb <= 15 * 1024, "test RSS grew {test_delta_kb}KB over {cycles} cycles (>15MB ceiling)");
    assert!(test_slope_kb_100 <= 2.0 * 1024.0, "test RSS slope {test_slope_kb_100:.1}KB/100 cycles (>2MB/100 ceiling): linear growth");
    assert!(chrome_delta_kb <= 40 * 1024, "Chrome tree RSS grew {chrome_delta_kb}KB over {cycles} cycles (>40MB ceiling; summed RSS over {} procs)", samples.last().unwrap().chrome_procs);
    assert!(chrome_slope_kb_100 <= 8.0 * 1024.0, "Chrome RSS slope {chrome_slope_kb_100:.1}KB/100 cycles (>8MB/100 ceiling): linear growth");

    // CPU per cycle must not degrade >50% from the first measured window to the last (small absolute epsilon for jitter).
    let (first, last) = (windows.first().unwrap(), windows.last().unwrap());
    eprintln!("cpu/cycle first window test={:.4}s chrome={:.4}s | last window test={:.4}s chrome={:.4}s", first.0, first.1, last.0, last.1);
    assert!(last.0 <= first.0 * 1.5 + 0.005, "test CPU/cycle degraded {:.4}s -> {:.4}s (>50%)", first.0, last.0);
    assert!(last.1 <= first.1 * 1.5 + 0.005, "Chrome CPU/cycle degraded {:.4}s -> {:.4}s (>50%)", first.1, last.1);
}
