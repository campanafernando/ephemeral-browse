//! Fase 1 gap, teste único integrado: um `hunt` real (relay temporário em porta 0,
//! Raptors Chrome headless próprios) cuja task vítima está com a navegação em voo
//! (`/hold` segura a resposta) e o processo Chrome dela é morto com `kill -KILL`.
//! O hunt deve reportar essa task como `driver_lost`/`Failed` para o supervisor, que
//! a repõe uma vez num Raptor novo (`replaced`, `previous_raptor_id` distinto) até
//! `Completed`; a task irmã roda e completa no mesmo hunt. Ao fim: zero processo
//! `rowse-raptor-` do teste, zero perfil órfão, relay drenado e parado.
//!
//! `concurrency: 1` de propósito: a vítima é a única Raptor viva quando o PID é
//! localizado em `/proc` (varredura filtrada pelo perfil deste processo de teste),
//! o que torna a escolha do PID determinística. A irmã prova o `collectAll`
//! continuando depois da falha da vítima no mesmo hunt (a reposição roda após o
//! hunt inicial, como no supervisor do `rowser-pack`).

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const HOLD_PAGE: &str = "<!doctype html><html><head><title>Hold Recovered</title></head><body><h1>hold</h1></body></html>";
const SIBLING_PAGE: &str = "<!doctype html><html><head><title>Sibling Page</title></head><body><h1>sibling</h1></body></html>";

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

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let output = call_tool(relay, ToolCallRequest { name: name.to_string(), arguments }, None)
        .await
        .map_err(|(status, message)| anyhow!("the relay refused {name}: {status} {message}"))?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-hunt-kill-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
}

fn profile_prefix() -> String {
    format!("rowse-raptor-{}-", std::process::id())
}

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

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let leaked: Vec<u32> = own_raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
        if leaked.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "hunt Chrome processes from this test are still alive: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn wait_for_profile_removal(profiles: &[PathBuf]) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let left: Vec<&PathBuf> = profiles.iter().filter(|profile| profile.exists()).collect();
        if left.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "hunt profiles were not removed: {left:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Polls `cond` until it holds, bounded generously: no fixed sleeps before acting.
async fn wait_until<F: FnMut() -> bool>(mut cond: F, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if cond() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

struct Fixture {
    origin: String,
    hold_hits: Arc<AtomicUsize>,
    fast_hits: Arc<AtomicUsize>,
    release: Arc<AtomicBool>,
}

/// Local HTTP fixture: `/hold` holds only its FIRST request (until `release`),
/// later requests answer at once — the supervisor's replacement load must be the
/// fast second hit. `/fast` answers the sibling page immediately.
fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    let hold_hits = Arc::new(AtomicUsize::new(0));
    let fast_hits = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(AtomicBool::new(false));
    let (hold_hits_t, fast_hits_t, release_t) = (hold_hits.clone(), fast_hits.clone(), release.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let (hold_hits, fast_hits, release) = (hold_hits_t.clone(), fast_hits_t.clone(), release_t.clone());
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let raw_path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/").to_string();
                let path_only = raw_path.split('?').next().unwrap_or("/").to_string();
                let (status, page) = match path_only.as_str() {
                    "/hold" => {
                        let hit = hold_hits.fetch_add(1, Ordering::SeqCst) + 1;
                        if hit == 1 {
                            // Hold the first navigation in flight until the test
                            // has killed the Chrome (bounded, never forever).
                            let deadline = Instant::now() + Duration::from_secs(60);
                            while !release.load(Ordering::SeqCst) && Instant::now() < deadline {
                                std::thread::sleep(Duration::from_millis(25));
                            }
                        }
                        ("200 OK", HOLD_PAGE)
                    }
                    "/fast" => {
                        fast_hits.fetch_add(1, Ordering::SeqCst);
                        ("200 OK", SIBLING_PAGE)
                    }
                    _ => ("404 Not Found", "<!doctype html><html><head><title>Not found</title></head><body>no</body></html>"),
                };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Fixture { origin: format!("http://127.0.0.1:{port}"), hold_hits, fast_hits, release }
}

async fn scenario(relay: &Arc<Relay>, fixture: &Fixture, before: &HashSet<u32>, killed_pid: &Arc<Mutex<Option<u32>>>) -> anyhow::Result<Value> {
    let origin = fixture.origin.clone();
    let hunt_relay = relay.clone();
    let hunt_task = tokio::spawn(async move {
        call_json(
            &hunt_relay,
            "hunt",
            json!({
                "tasks": [
                    { "id": "victim", "url": format!("{origin}/hold") },
                    { "id": "sibling", "url": format!("{origin}/fast") },
                ],
                "concurrency": 1, "mode": "collectAll", "timeoutSeconds": 120,
            }),
        )
        .await
    });

    // The victim's navigation is in flight (/hold's first hit is being held) and,
    // under concurrency 1, it is the only new Raptor Chrome of this test process.
    let hold_hits = fixture.hold_hits.clone();
    wait_until(move || hold_hits.load(Ordering::SeqCst) >= 1, "the victim navigation to reach /hold").await;
    let before_scan = before.clone();
    wait_until(move || own_raptor_processes().iter().filter(|pid| !before_scan.contains(pid)).count() == 1, "exactly one new hunt Raptor Chrome").await;
    let new_pids: Vec<u32> = own_raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
    ensure!(new_pids.len() == 1, "expected exactly the victim Chrome, got {new_pids:?}");
    let victim_pid = new_pids[0];
    ensure!(Path::new(&format!("/proc/{victim_pid}")).exists(), "victim Chrome {victim_pid} must be running");
    ensure!(fixture.fast_hits.load(Ordering::SeqCst) == 0, "the sibling must not have started before the kill");
    *killed_pid.lock().expect("killed pid mutex") = Some(victim_pid);

    let status = std::process::Command::new("kill").args(["-KILL", &victim_pid.to_string()]).status().context("kill -KILL runs")?;
    ensure!(status.success(), "kill -KILL {victim_pid} must succeed");
    eprintln!("killed victim Chrome pid={victim_pid} mid-hunt");
    fixture.release.store(true, Ordering::SeqCst);

    let hunt = tokio::time::timeout(Duration::from_secs(120), hunt_task)
        .await
        .map_err(|_| anyhow!("the hunt did not finish within 120 s after the kill"))?
        .map_err(|join_error| anyhow!("the hunt task panicked: {join_error}"))??;

    // Final state: Completed via ONE supervisor replacement of the victim.
    ensure!(hunt["status"] == "completed", "hunt completes after replacement: {hunt}");
    ensure!(hunt["supervise"] == true, "{hunt}");
    ensure!(hunt["replacements"] == 1 && hunt["replacementAttempts"] == 1, "{hunt}");
    let hunt_id = hunt["hunt_id"].as_str().context("hunt_id")?.to_string();
    let results = hunt["results"].as_array().context("results")?;
    ensure!(results.len() == 2, "{hunt}");
    let victim = &results[0];
    ensure!(victim["id"] == "victim" && victim["ok"] == true && victim["outcome"] == "ok", "{victim}");
    ensure!(victim["replaced"] == true, "the victim result must carry the replacement marker: {victim}");
    ensure!(victim["previous_error"] == "driver_lost", "the supervisor only saw this victim as driver_lost: {victim}");
    let previous_raptor = format!("{hunt_id}-victim");
    let replacement_raptor = format!("{hunt_id}-replace-1-victim");
    ensure!(victim["previous_raptor_id"] == previous_raptor, "{victim}");
    ensure!(victim["raptor_id"] == replacement_raptor, "the replacement runs on a NEW Raptor: {victim}");
    ensure!(victim["raptor_id"] != victim["previous_raptor_id"], "{victim}");
    ensure!(victim["error"].is_null(), "{victim}");
    ensure!(victim["title"] == "Hold Recovered" && victim["url"] == format!("{}/hold", fixture.origin), "{victim}");
    ensure!(victim["tab"].as_i64().is_some(), "the replacement task had its own tab: {victim}");

    let sibling = &results[1];
    ensure!(sibling["id"] == "sibling" && sibling["ok"] == true && sibling["outcome"] == "ok", "{sibling}");
    ensure!(sibling["raptor_id"] == format!("{hunt_id}-sibling"), "{sibling}");
    ensure!(sibling.get("replaced").is_none(), "the sibling is never replaced: {sibling}");
    ensure!(sibling["title"] == "Sibling Page" && sibling["url"] == format!("{}/fast", fixture.origin), "{sibling}");
    ensure!(sibling["tab"].as_i64().is_some() && sibling["tab"] != victim["tab"], "{sibling}");

    ensure!(fixture.hold_hits.load(Ordering::SeqCst) >= 2, "the replacement really reloaded /hold: hits={}", fixture.hold_hits.load(Ordering::SeqCst));
    ensure!(fixture.fast_hits.load(Ordering::SeqCst) >= 1, "the sibling loaded /fast");

    let tabs = call_json(relay, "tabs", json!({})).await?;
    ensure!(tabs["tabs"].as_array().is_some_and(Vec::is_empty), "every hunt Raptor tab must be gone: {tabs}");
    ensure!(relay.st().drivers.is_empty(), "every hunt Raptor driver must be gone");
    Ok(hunt)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_kill_chrome_mid_task_supervisor_replaces_victim_and_sibling_continues() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before_processes: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let before_profiles: HashSet<PathBuf> = own_profile_dirs().into_iter().collect();
    let fixture = fixture();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let killed_pid: Arc<Mutex<Option<u32>>> = Arc::new(Mutex::new(None));
    let outcome = tokio::time::timeout(Duration::from_secs(180), scenario(&relay, &fixture, &before_processes, &killed_pid)).await;
    handle.stop();
    handle.wait().await;
    // The killed victim pid is reaped (no zombie) and no hunt Chrome/profile survives.
    let killed = *killed_pid.lock().expect("killed pid mutex");
    if let Some(pid) = killed {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Path::new(&format!("/proc/{pid}")).exists() {
            assert!(Instant::now() < deadline, "killed Chrome pid {pid} still present (zombie?)");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    wait_for_raptor_exit(&before_processes).await;
    let new_profiles: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|profile| !before_profiles.contains(profile)).collect();
    wait_for_profile_removal(&new_profiles).await;
    match outcome {
        Ok(Ok(_hunt)) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the kill+supervisor hunt scenario didn't finish within 180 s"),
    }
}
