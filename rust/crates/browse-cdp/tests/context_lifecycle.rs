//! P1-12 lifecycle criteria against the real integrated path
//! (process-per-Raptor via `launch_raptor_typed`, headless Chrome
//! owned by the test):
//!
//! 1. 100 create/dispose cycles on one browser-level driver return
//!    `Target.getTargets` to its baseline — the integrated successor
//!    of the phase-1 prototype criterion (100
//!    `Target.createBrowserContext`/dispose without `getTargets`
//!    growth), measured here on targets because the integrated
//!    driver is process-per-Raptor and exposes targets, not browser
//!    contexts.
//! 2. Killing the Raptor's Chrome process mid-work (`kill -KILL`)
//!    makes the driver fail in bounded time; shutdown reaps the
//!    child and removes the profile (no zombie, no orphan profile),
//!    and a freshly launched Raptor replaces it and works.
//!
//! Skipped only when no Chrome is available; with
//! `OPENCODE_BROWSER_CHROME` set a launch failure panics.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, launch_raptor_typed};
use browse_core::{BrowserDriver, BrowserEvent, TabDriver, TabOptions};
use serde_json::json;
use tokio::time::Instant;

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
    FlankConfig {
        executable: chrome(),
        ..Default::default()
    }
}

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .map(|entries| entries.count())
        .unwrap_or(0)
}

/// PIDs whose command line contains `needle`.
fn processes_with(needle: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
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

async fn eval_one_plus_one(tab: &dyn TabDriver) -> Option<i64> {
    let result = tab
        .protocol_send(
            "Runtime.evaluate",
            json!({ "expression": "1+1", "returnByValue": true }),
        )
        .await
        .ok()?;
    result["result"]["value"].as_i64()
}

/// Polls `get_targets` until two consecutive reads agree (Chrome
/// registers its initial targets asynchronously at launch).
async fn stable_target_count(driver: &browse_cdp::browser::RaptorDriver) -> Vec<String> {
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_dispose_100_targets_returns_to_baseline() {
    if skip() {
        return;
    }
    let driver = launch_raptor_typed(flank())
        .await
        .expect("a Raptor launches");
    let baseline = stable_target_count(&driver).await;
    let fds_before = fd_count();

    for iteration in 0..100 {
        let target = driver
            .open(None, &TabOptions::default())
            .await
            .unwrap_or_else(|error| panic!("iteration {iteration}: open failed: {error}"));
        let tab = driver
            .attach(&target)
            .await
            .unwrap_or_else(|error| panic!("iteration {iteration}: attach failed: {error}"));
        assert_eq!(
            eval_one_plus_one(tab.as_ref()).await,
            Some(2),
            "iteration {iteration}: tab must evaluate"
        );
        drop(tab);
        driver
            .close(&target)
            .await
            .unwrap_or_else(|error| panic!("iteration {iteration}: close failed: {error}"));
        // Target destruction is asynchronous inside Chrome; wait
        // until this target is really gone before the next cycle.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let live = driver.get_targets().await.expect("getTargets answers");
            if !live.iter().any(|id| id == target.as_str()) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "iteration {iteration}: target {target} never disappeared"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    let after = stable_target_count(&driver).await;
    let fds_after = fd_count();
    eprintln!(
        "100 create/dispose cycles: getTargets baseline={} after={} fds {fds_before}->{fds_after}",
        baseline.len(),
        after.len()
    );
    assert_eq!(
        after.len(),
        baseline.len(),
        "Target.getTargets grew: baseline {baseline:?} after {after:?}"
    );
    assert!(
        fds_after <= fds_before + 8,
        "fds grew across 100 cycles: {fds_before} -> {fds_after}"
    );

    driver.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn killing_raptor_chrome_mid_work_fails_driver_and_relaunch_replaces() {
    if skip() {
        return;
    }
    let driver = launch_raptor_typed(flank())
        .await
        .expect("a Raptor launches");
    let mut browser_events = driver.events();
    let target = driver
        .open(None, &TabOptions::default())
        .await
        .expect("open a tab");
    let tab = driver.attach(&target).await.expect("attach to the tab");
    assert_eq!(
        eval_one_plus_one(tab.as_ref()).await,
        Some(2),
        "tab works before the kill"
    );

    let pid = driver
        .process_id()
        .expect("typed driver exposes the chrome pid");
    let profile = driver
        .profile_dir()
        .expect("typed driver exposes its profile");
    assert!(
        Path::new(&format!("/proc/{pid}")).exists(),
        "chrome runs before the kill"
    );

    let status = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .expect("kill binary runs");
    assert!(status.success(), "kill -KILL {pid} must succeed");

    // Detection: the tab command starts failing and/or the browser
    // event stream reports the disconnect — bounded and generous.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut saw_disconnect_event = false;
    let detected = loop {
        while let Ok(event) = browser_events.try_recv() {
            if matches!(event, BrowserEvent::Disconnected) {
                saw_disconnect_event = true;
            }
        }
        if eval_one_plus_one(tab.as_ref()).await.is_none() {
            break true;
        }
        if Instant::now() >= deadline {
            break false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(
        detected,
        "driver never noticed the killed chrome within 30 s"
    );
    if !saw_disconnect_event {
        // The browser pump publishes Disconnected once the socket
        // stream ends; give it a bounded window to arrive.
        let event_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < event_deadline {
            match tokio::time::timeout(Duration::from_millis(250), browser_events.recv()).await {
                Ok(Ok(BrowserEvent::Disconnected)) => {
                    saw_disconnect_event = true;
                    break;
                }
                Ok(Ok(_)) => continue,
                _ => break,
            }
        }
    }
    eprintln!(
        "killed chrome pid={pid}: tab failure detected, disconnect_event={saw_disconnect_event}"
    );

    drop(tab);
    driver.shutdown().await;
    driver.shutdown().await;

    // No zombie: shutdown's wait() reaps the killed child.
    let deadline = Instant::now() + Duration::from_secs(10);
    while Path::new(&format!("/proc/{pid}")).exists() {
        assert!(
            Instant::now() < deadline,
            "chrome pid {pid} still present (zombie?)"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !profile.exists(),
        "orphan profile left behind: {}",
        profile.display()
    );
    let holders = processes_with(profile.to_string_lossy().as_ref());
    assert!(
        holders.is_empty(),
        "processes still hold the dead profile: {holders:?}"
    );

    // Supervisor replacement at this layer: a fresh process works.
    let replacement = launch_raptor_typed(flank())
        .await
        .expect("replacement Raptor launches");
    let target = replacement
        .open(None, &TabOptions::default())
        .await
        .expect("replacement opens a tab");
    let tab = replacement
        .attach(&target)
        .await
        .expect("replacement attaches");
    assert_eq!(
        eval_one_plus_one(tab.as_ref()).await,
        Some(2),
        "replacement tab works"
    );
    let replacement_pid = replacement.process_id().expect("replacement pid");
    drop(tab);
    replacement.shutdown().await;
    assert!(
        !Path::new(&format!("/proc/{replacement_pid}")).exists(),
        "replacement chrome {replacement_pid} still running after shutdown"
    );
}
