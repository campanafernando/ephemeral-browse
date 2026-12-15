//! `spawn_raptor`/`destroy_raptor` through the relay: the flag surface (default off), the typed
//! `isolated_context_not_available` failure, real per-Raptor isolation and cleanup with no orphan process or profile.
//!
//! Launch-failure probes and the flag-ON surface run in a child process of this same test binary, because both need
//! environment (`OPENCODE_BROWSER_CHROME`, `OPENCODE_BROWSER_ROWSER_TOOLS`) that edition 2024 only lets a process set
//! on itself at spawn time. Real Raptor scenarios use the test's own headless Chromium; with no Chrome they skip.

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
/// Set in a child process to pick which probe this run is (see `run_self`).
const PROBE_ENV: &str = "BROWSE_SPAWN_RAPTOR_PROBE";
const SURFACE_PROBE: &str = "surface";
const MISSING_CHROME_PROBE: &str = "missing-chrome";
const NOT_EXECUTABLE_PROBE: &str = "not-executable";
const ROWSE_NAMES: [&str; 9] = [
    "spawn_raptor",
    "destroy_raptor",
    "ax_snapshot",
    "act",
    "imprint_save",
    "imprint_clone",
    "request_flare",
    "vault_fill",
    "human_control",
];
const DEFAULT_NAMES: [&str; 6] = ["status", "tabs", "handoff", "demonstrate", "settings", "lease"];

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

async fn call_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let text = call_text(relay, name, arguments).await?;
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

/// Calls a tool that must fail and returns what the caller saw.
async fn call_err(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match relay_call(relay, name, arguments).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(output.is_error, "{name} was expected to fail, but it returned: {text}");
            Ok(text)
        }
        Err(error) => Ok(error.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Process/profile inspection, scoped to this test process so parallel lanes never interfere.

/// Profile directory name prefix of Raptors launched by this process (`rowse-raptor-<pid>-...`).
fn profile_prefix() -> String {
    format!("rowse-raptor-{}-", std::process::id())
}

/// Browser processes (not helpers) whose `--user-data-dir` belongs to this test process.
fn own_raptor_processes() -> Vec<u32> {
    let prefix = profile_prefix();
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline);
        if cmdline.contains("--remote-debugging-port=0")
            && cmdline.contains(prefix.as_str())
            && cmdline.contains("--headless")
            && !cmdline.contains("--type=")
        {
            found.push(pid);
        }
    }
    found
}

fn own_profile_dirs() -> Vec<PathBuf> {
    let prefix = profile_prefix();
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return Vec::new() };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(|name| name.starts_with(&prefix)))
        .map(|entry| entry.path())
        .collect()
}

/// The `--user-data-dir` a browser process was launched with.
fn profile_of(pid: u32) -> Option<PathBuf> {
    let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let cmdline = String::from_utf8_lossy(&bytes);
    cmdline.split('\0').find_map(|arg| arg.strip_prefix("--user-data-dir=").map(PathBuf::from))
}

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let leaked: Vec<u32> = own_raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
        if leaked.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Raptor Chrome processes from this test are still alive: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn wait_for_profile_removal(profiles: &[PathBuf]) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let left: Vec<&PathBuf> = profiles.iter().filter(|profile| profile.exists()).collect();
        if left.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Raptor profiles were not removed: {left:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---------------------------------------------------------------------------
// Harness

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-spawn-raptor-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
}

/// A one-page HTTP fixture on loopback, served by a plain thread (no test-only HTTP dependency).
fn fixture(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
                let (status, page) = if path == "/" {
                    ("200 OK", body)
                } else {
                    ("404 Not Found", "<!doctype html><html><head><title>Not found</title></head><body>no</body></html>")
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    format!("http://127.0.0.1:{port}")
}

const FIXTURE_HOME: &str = "<!doctype html><html><head><title>Raptor Spawn Fixture</title></head><body><h1>spawn fixture</h1></body></html>";

/// Re-runs one test of this binary in a child process with the given environment, so probes can set the Rowser
/// flag/Chrome path without touching this process. Returns the child's stdout + stderr.
fn run_self(test: &str, probe: &str, env: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().expect("the test binary path");
    let mut command = std::process::Command::new(exe);
    command
        .arg("--exact")
        .arg(test)
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(PROBE_ENV, probe)
        .env_remove("OPENCODE_BROWSER_ROWSER_TOOLS")
        .env_remove("ROWSER_TOOLS");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the {probe} probe failed:\n{combined}");
    combined
}

// ---------------------------------------------------------------------------
// Flag surface (no Chrome, no relay)

#[tokio::test]
async fn spawn_raptor_surface_keeps_the_default_off_and_adds_nine_rowse_tools_when_on() {
    if std::env::var(PROBE_ENV).ok().as_deref() == Some(SURFACE_PROBE) {
        // Child process: the flag is on. `browse_relay::tools()` appends its seven Rowser tools; the page adds
        // `vault_totp` through `browse_page::rowse_tools()`, for nine Rowser tools on top of the default surface.
        let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
        assert_eq!(names.len(), DEFAULT_NAMES.len() + ROWSE_NAMES.len(), "{names:?}");
        for name in DEFAULT_NAMES.iter().chain(ROWSE_NAMES.iter()) {
            assert!(names.iter().any(|listed| listed == name), "{name} missing with the flag on: {names:?}");
        }
        let page: Vec<String> = browse_page::rowse_tools().iter().map(|tool| tool.spec().name).collect();
        assert_eq!(page, ["vault_totp"], "the page Rowser tool rides the same flag");
        return;
    }

    // This process runs without the flag: the relay surface is exactly the six tools, no Rowser tool.
    assert!(!browse_relay::rowse_enabled(), "the test env must not set OPENCODE_BROWSER_ROWSER_TOOLS/ROWSER_TOOLS");
    let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(names, DEFAULT_NAMES, "the default surface is untouched");
    let page: Vec<String> = browse_page::tools().iter().map(|tool| tool.spec().name).collect();
    assert!(!page.iter().any(|name| name == "vault_totp"), "vault_totp is only registered through the flag: {page:?}");

    // The explicit registration (embedders/tests) is the same nine relay tools with the flag off.
    let rowse: Vec<String> = browse_relay::rowse_tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(rowse, ROWSE_NAMES);

    // spawn_raptor's schema: the Flank carries geolocation next to the existing identity fields, and the output
    // names the Raptor id and its tab.
    let spawn = browse_relay::rowse_tools().into_iter().find(|tool| tool.spec().name == "spawn_raptor").expect("spawn_raptor registered");
    let spec = spawn.spec();
    let flank = &spec.input_schema["properties"]["flank"];
    assert_eq!(flank["type"], "object", "{flank}");
    let properties = flank["properties"].as_object().expect("flank properties");
    for key in ["proxy", "proxyBypassList", "timezone", "locale", "viewport", "userAgent", "geolocation"] {
        assert!(properties.contains_key(key), "flank.{key} is missing: {properties:?}");
    }
    let geo = &properties["geolocation"];
    assert_eq!(geo["properties"]["latitude"]["minimum"].as_f64(), Some(-90.0));
    assert_eq!(geo["properties"]["latitude"]["maximum"].as_f64(), Some(90.0));
    assert_eq!(geo["properties"]["longitude"]["minimum"].as_f64(), Some(-180.0));
    assert_eq!(geo["properties"]["longitude"]["maximum"].as_f64(), Some(180.0));
    assert_eq!(geo["properties"]["accuracy"]["minimum"].as_f64(), Some(0.0));
    let required: Vec<&str> = geo["required"].as_array().expect("geolocation required").iter().filter_map(Value::as_str).collect();
    assert_eq!(required, ["latitude", "longitude"]);
    let output = spec.output_schema.expect("spawn_raptor declares its output");
    let output_required: Vec<&str> = output["required"].as_array().expect("output required").iter().filter_map(Value::as_str).collect();
    for key in ["raptor_id", "tab", "url", "status"] {
        assert!(output_required.contains(&key), "spawn_raptor output must require {key}: {output_required:?}");
    }
    assert_eq!(output["properties"]["tab"]["type"], "integer", "{output}");

    // A child process proves the real env-triggered surface without `std::env::set_var`.
    run_self(
        "spawn_raptor_surface_keeps_the_default_off_and_adds_nine_rowse_tools_when_on",
        SURFACE_PROBE,
        &[("OPENCODE_BROWSER_ROWSER_TOOLS", "1")],
    );
}

// ---------------------------------------------------------------------------
// Typed isolated-context failure (no Chrome needed: the launch path is refused before any browser exists)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spawn_raptor_without_an_isolated_browser_errors_isolated_context_not_available() {
    let probe = std::env::var(PROBE_ENV).ok();
    if let Some(probe) = probe.as_deref().filter(|probe| matches!(*probe, MISSING_CHROME_PROBE | NOT_EXECUTABLE_PROBE)) {
        let root = scratch_dir();
        std::fs::create_dir_all(&root).expect("the scratch directory is created");
        let _scratch = Scratch(root.clone());
        let handle = start_relay(&root).await;
        let relay = handle.relay.clone();
        let before = own_raptor_processes();
        let error = call_err(
            &relay,
            "spawn_raptor",
            json!({
                "id": "r-not-isolated",
                "flank": { "proxy": "http://user:sup3rsecret@proxy.example:8080", "timezone": "UTC" },
            }),
        )
        .await
        .expect("spawn must fail");
        assert!(error.contains("isolated_context_not_available"), "the failure must carry its typed code ({probe}): {error}");
        assert!(error.contains("never falls back"), "the failure must say it never falls back to the user profile: {error}");
        assert!(!error.contains("sup3rsecret") && !error.contains("user@"), "the error must not leak proxy credentials: {error}");
        // Nothing was opened and no driver was registered: no tab in the user's browser, no half-connected Raptor.
        let tabs = call_json(&relay, "tabs", json!({})).await.expect("tabs answers");
        assert_eq!(tabs["tabs"].as_array().map(Vec::len), Some(0), "no tab may exist: {tabs}");
        assert!(relay.st().drivers.is_empty(), "no driver may be registered after a refused launch");
        assert_eq!(own_raptor_processes().len(), before.len(), "no Chrome process may survive a refused launch");
        handle.stop();
        handle.wait().await;
        return;
    }

    // Missing executable: `OPENCODE_BROWSER_CHROME` points at a path that isn't a file.
    let missing = std::env::temp_dir().join(format!("browse-spawn-raptor-missing-{}", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    let output = run_self(
        "spawn_raptor_without_an_isolated_browser_errors_isolated_context_not_available",
        MISSING_CHROME_PROBE,
        &[("OPENCODE_BROWSER_CHROME", missing.to_str().expect("temp path is UTF-8"))],
    );
    assert!(output.contains("1 passed"), "the missing-executable probe ran: {output}");

    // Present but not executable: the launch fails in `spawn` with the same typed code.
    let plain = std::env::temp_dir().join(format!("browse-spawn-raptor-plain-{}", std::process::id()));
    std::fs::write(&plain, b"not a browser\n").expect("writing the placeholder file");
    let output = run_self(
        "spawn_raptor_without_an_isolated_browser_errors_isolated_context_not_available",
        NOT_EXECUTABLE_PROBE,
        &[("OPENCODE_BROWSER_CHROME", plain.to_str().expect("temp path is UTF-8"))],
    );
    let _ = std::fs::remove_file(&plain);
    assert!(output.contains("1 passed"), "the non-executable probe ran: {output}");
}

// ---------------------------------------------------------------------------
// Real Raptors: isolation, flank (with geolocation) and destroy cleanup

const GEOLOCATION_JS: &str = "new Promise((resolve) => {
    navigator.geolocation.getCurrentPosition(
        (position) => resolve({ latitude: position.coords.latitude, longitude: position.coords.longitude, accuracy: position.coords.accuracy }),
        (error) => resolve({ error: error.code, message: error.message }),
        { timeout: 15000, maximumAge: 0 }
    );
})";

fn geolocation(reader: &Value, who: &str) -> (f64, f64) {
    assert!(reader.get("error").is_none(), "{who}: navigator.geolocation failed: {reader}");
    let latitude = reader["latitude"].as_f64().unwrap_or_else(|| panic!("{who}: latitude in {reader}"));
    let longitude = reader["longitude"].as_f64().unwrap_or_else(|| panic!("{who}: longitude in {reader}"));
    (latitude, longitude)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spawn_raptor_isolates_two_raptors_and_destroy_raptor_leaves_no_process_or_profile() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before_processes: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let before_profiles: HashSet<PathBuf> = own_profile_dirs().into_iter().collect();
    let origin = fixture(FIXTURE_HOME);
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let spawned: Mutex<Vec<i64>> = Mutex::new(Vec::new());

    let outcome = tokio::time::timeout(Duration::from_secs(240), async {
        // Two Raptors, each its own process/profile, with different Flanks (including geolocation).
        let a = call_json(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-isolate-a",
                "allowedOrigins": [origin],
                "flank": {
                    "timezone": "Asia/Tokyo",
                    "locale": "ja-JP",
                    "userAgent": "RowserRaptor/3.0 (a)",
                    "viewport": { "width": 960, "height": 640 },
                    "geolocation": { "latitude": 35.676191, "longitude": 139.650311, "accuracy": 25 },
                },
            }),
        )
        .await?;
        let tab_a = a["tab"].as_i64().context("spawn_raptor returns a numeric tab")?;
        spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab_a);
        ensure!(a["raptor_id"] == "r-isolate-a" && a["status"] == "ready", "{a}");
        ensure!(a["tab"].as_i64().is_some(), "the first tab id comes back: {a}");
        ensure!(a["url"] == format!("{origin}/") && a["title"] == "Raptor Spawn Fixture", "{a}");
        ensure!(a["flank"]["timezone"] == "Asia/Tokyo" && a["flank"]["locale"] == "ja-JP", "the Flank is reported: {a}");
        ensure!(a["flank"]["viewport"]["width"] == 960 && a["flank"]["viewport"]["height"] == 640, "{a}");
        ensure!(a["flank"]["geolocation"]["latitude"] == 35.676191, "geolocation is reported (it is not a secret): {a}");
        ensure!(a["flank"]["geolocation"]["accuracy"] == 25.0, "{a}");

        let b = call_json(
            &relay,
            "spawn_raptor",
            json!({
                "url": format!("{origin}/"),
                "id": "r-isolate-b",
                "allowedOrigins": [origin],
                "flank": {
                    "timezone": "America/Sao_Paulo",
                    "locale": "pt-BR",
                    "viewport": [720, 480],
                    "geolocation": { "latitude": -23.55052, "longitude": -46.633308 },
                },
            }),
        )
        .await?;
        let tab_b = b["tab"].as_i64().context("spawn_raptor returns a numeric tab")?;
        spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab_b);
        ensure!(tab_a != tab_b, "each Raptor gets its own tab");
        ensure!(b["flank"]["geolocation"]["accuracy"] == 50.0, "accuracy defaults to 50 m: {b}");

        // Isolation is a process/profile per Raptor, never a tab in the user's profile.
        let alive = own_raptor_processes();
        let launched: Vec<u32> = alive.iter().copied().filter(|pid| !before_processes.contains(pid)).collect();
        ensure!(launched.len() == 2, "one Chromium process per Raptor, and no extra: {launched:?}");
        let mut profiles = Vec::new();
        for pid in &launched {
            let profile = profile_of(*pid).with_context(|| format!("Raptor process {pid} names its --user-data-dir"))?;
            ensure!(profile.is_dir(), "the Raptor profile exists while it runs: {}", profile.display());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&profile)?.permissions().mode() & 0o777;
                ensure!(mode == 0o700, "the Raptor profile is private (0700), got {mode:o}: {}", profile.display());
            }
            ensure!(profile.starts_with(std::env::temp_dir()), "the profile is a temporary dir: {}", profile.display());
            profiles.push(profile);
        }
        ensure!(profiles[0] != profiles[1], "the two Raptors do not share a profile: {profiles:?}");

        // Flank per Raptor: identity, viewport and geolocation, measured inside each page.
        let read_identity = |tab: i64| {
            let relay = relay.clone();
            async move {
                call_json(
                    &relay,
                    "eval",
                    json!({
                        "tab": tab,
                        "world": "main",
                        "expression": "({ tz: Intl.DateTimeFormat().resolvedOptions().timeZone, lang: navigator.language, ua: navigator.userAgent, w: innerWidth, h: innerHeight })",
                    }),
                )
                .await
            }
        };
        let identity_a = read_identity(tab_a).await?;
        ensure!(identity_a["tz"] == "Asia/Tokyo", "A keeps its timezone: {identity_a}");
        ensure!(identity_a["lang"] == "ja-JP", "A keeps its locale: {identity_a}");
        ensure!(identity_a["ua"] == "RowserRaptor/3.0 (a)", "A keeps its user agent: {identity_a}");
        ensure!(identity_a["w"] == 960 && identity_a["h"] == 640, "A keeps its viewport: {identity_a}");
        let geo_a = call_json(&relay, "eval", json!({ "tab": tab_a, "world": "main", "expression": GEOLOCATION_JS })).await?;
        let (lat_a, lon_a) = geolocation(&geo_a, "A");
        ensure!((lat_a - 35.676_191).abs() < 1e-4 && (lon_a - 139.650_311).abs() < 1e-4, "A reports its geolocation: {geo_a}");

        let identity_b = read_identity(tab_b).await?;
        ensure!(identity_b["tz"] == "America/Sao_Paulo", "B keeps its own timezone: {identity_b}");
        ensure!(identity_b["lang"] == "pt-BR", "B keeps its own locale: {identity_b}");
        ensure!(identity_b["w"] == 720 && identity_b["h"] == 480, "B keeps its own viewport: {identity_b}");
        ensure!(identity_b["ua"] != identity_a["ua"], "B does not inherit A's user agent: {identity_b} vs {identity_a}");
        let geo_b = call_json(&relay, "eval", json!({ "tab": tab_b, "world": "main", "expression": GEOLOCATION_JS })).await?;
        let (lat_b, lon_b) = geolocation(&geo_b, "B");
        ensure!((lat_b + 23.550_52).abs() < 1e-4 && (lon_b + 46.633_308).abs() < 1e-4, "B reports its geolocation: {geo_b}");

        // Cookies/storage stay inside their Raptor process.
        call_json(
            &relay,
            "eval",
            json!({
                "tab": tab_a,
                "world": "main",
                "expression": "(() => { localStorage.setItem('raptor', 'a'); document.cookie = 'raptor_a=1; path=/'; return document.cookie; })()",
            }),
        )
        .await?;
        let b_sees = call_json(
            &relay,
            "eval",
            json!({ "tab": tab_b, "world": "main", "expression": "({ storage: localStorage.getItem('raptor'), cookie: document.cookie })" }),
        )
        .await?;
        ensure!(b_sees["storage"].is_null() && b_sees["cookie"] == "", "B inherits no cookie or storage from A: {b_sees}");
        let a_sees = call_json(
            &relay,
            "eval",
            json!({ "tab": tab_a, "world": "main", "expression": "({ storage: localStorage.getItem('raptor'), cookie: document.cookie })" }),
        )
        .await?;
        ensure!(a_sees["storage"] == "a" && a_sees["cookie"].as_str().is_some_and(|cookie| cookie.contains("raptor_a=1")), "{a_sees}");

        // Id lifecycle: an in-use id and an invalid slug are refused before anything launches.
        let in_use = call_err(&relay, "spawn_raptor", json!({ "id": "r-isolate-a" })).await?;
        ensure!(in_use.contains("already in use"), "{in_use}");
        let invalid = call_err(&relay, "spawn_raptor", json!({ "id": "9 not a slug" })).await?;
        ensure!(invalid.contains("lowercase slug"), "{invalid}");
        let tabs = call_json(&relay, "tabs", json!({})).await?;
        ensure!(tabs["tabs"].as_array().map(Vec::len) == Some(2), "refused spawns add no tab: {tabs}");
        ensure!(own_raptor_processes().len() == before_processes.len() + 2, "refused spawns add no process");

        // destroy_raptor by tab, then by id: process, profile and tab all go.
        let destroyed_a = call_json(&relay, "destroy_raptor", json!({ "tab": tab_a })).await?;
        ensure!(destroyed_a["destroyed"] == true && destroyed_a["raptor_id"] == "r-isolate-a", "{destroyed_a}");
        ensure!(destroyed_a["tab"] == tab_a, "{destroyed_a}");
        let destroyed_b = call_json(&relay, "destroy_raptor", json!({ "raptor_id": "r-isolate-b" })).await?;
        ensure!(destroyed_b["destroyed"] == true && destroyed_b["raptor_id"] == "r-isolate-b", "{destroyed_b}");
        let tabs = call_json(&relay, "tabs", json!({})).await?;
        ensure!(tabs["tabs"].as_array().is_some_and(Vec::is_empty), "every Raptor tab is gone: {tabs}");
        ensure!(relay.st().drivers.is_empty(), "every Raptor driver is gone");
        let unknown = call_err(&relay, "destroy_raptor", json!({ "raptor_id": "r-isolate-unknown" })).await?;
        ensure!(unknown.contains("no Rowser Raptor"), "{unknown}");
        let empty = call_err(&relay, "destroy_raptor", json!({})).await?;
        ensure!(empty.contains("needs a raptor_id or a tab"), "{empty}");
        Ok::<(), anyhow::Error>(())
    })
    .await;

    // Whatever happened, this test's Raptors are gone before the process/profile checks.
    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    let new_profiles: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|profile| !before_profiles.contains(profile)).collect();
    wait_for_profile_removal(&new_profiles).await;

    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the spawn_raptor scenario didn't finish within 240 s"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failed_first_tab_shuts_the_raptor_down_without_orphans() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before_processes: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();

    // A URL the relay refuses after the Raptor registered is the failure path that must undo everything.
    let error = call_err(&relay, "spawn_raptor", json!({ "id": "r-first-tab-fails", "url": "javascript:alert(1)" })).await.expect("spawn fails");
    assert!(error.contains("couldn't be opened") || error.contains("javascript:"), "the first tab failure is reported: {error}");
    assert!(relay.st().drivers.is_empty(), "the failed Raptor is not left registered: {error}");
    let tabs = call_json(&relay, "tabs", json!({})).await.expect("tabs answers");
    assert_eq!(tabs["tabs"].as_array().map(Vec::len), Some(0), "no orphan tab: {tabs}");

    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let leaked = own_profile_dirs();
        if leaked.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "a failed spawn left profiles behind: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
