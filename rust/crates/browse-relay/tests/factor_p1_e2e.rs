//! P1 automatic factor path end to end with the Rowser profile ON: the real relay registry
//! (`human_control` action `apply` -> the real `vault_totp` page tool), a real headless Chrome
//! Raptor and a synthetic TOTP challenge page on loopback TLS.
//!
//! The page is https because the production secret-target guard only fills into https frames;
//! the certificate is self-signed and trusted only through a test-only Chrome wrapper that pins
//! its SPKI (`--ignore-certificate-errors-spki-list`), never through a production launch flag.
//!
//! Edition 2024 only lets a process set the profile environment for the child it spawns, so the
//! flag-ON and flag-OFF scenarios both run as children of this test binary. Without Chrome (or
//! the OpenSSL CLI / python3 for the TLS fixture) the real-page children are skipped, like the
//! other Chrome-backed relay tests.

#![cfg(unix)]

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail, ensure};
use async_trait::async_trait;
use base64::Engine;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, RelayHandle, ServeOptions, call_tool, start};
use serde_json::{Value, json};
use sha2::Digest;

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
/// Set in a child process: `on` runs the flag-ON scenario, `off` the flag-OFF one.
const PROBE_ENV: &str = "F8_AUTH_E2E_PROBE";
/// Set in the flag-ON child: the scratch root holding the TLS certificate/key and the pin wrapper.
const CHILD_ROOT_ENV: &str = "F8_AUTH_E2E_ROOT";
/// Keep the parent scratch root (for a manual child re-run).
const KEEP_ENV: &str = "F8_AUTH_E2E_KEEP";
const TEST_NAME: &str = "auth_p1_automatic_path_e2e_with_profile_on";
/// Synthetic canaries only: RFC 4648 base32 of RFC 4226's test secret and a logical ref.
const CANARY_REF: &str = "vault://team/app/f8-totp-seed";
const CANARY_SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const SCENARIO_LIMIT: Duration = Duration::from_secs(240);

// ---------------------------------------------------------------------------
// Harness

fn chrome_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME").map(PathBuf::from).filter(|path| path.is_file()) {
        return Some(path);
    }
    if Path::new(CONTAINER_CHROME).is_file() {
        return Some(PathBuf::from(CONTAINER_CHROME));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .find_map(|dir| ["google-chrome", "chromium", "chromium-browser", "chrome"].iter().map(|name| dir.join(name)).find(|candidate| candidate.is_file()))
}

fn chrome_available() -> bool {
    chrome_binary().is_some()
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
        .map_err(|(status, message)| anyhow::anyhow!("the relay refused {name}: {status} {message}"))
}

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

struct Scratch {
    path: PathBuf,
    keep: bool,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn scratch_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-f8-auth-e2e-{tag}-{}-{nanos}", std::process::id()))
}

/// The synthetic RFC 6238 code(s) a fixture accepts: the current step and its neighbours, so a
/// step boundary between page creation and the fill is never a false negative.
fn accepted_codes() -> Vec<String> {
    let decoded = rowser_vault::decode_base32(CANARY_SEED).expect("the canary seed is base32");
    let totp = rowser_vault::Totp::new(decoded);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("the system clock").as_secs() as i64;
    let step = now / 30;
    [-1i64, 0, 1].iter().map(|offset| totp.code_at((step + offset) * 30 + 1).expect("a canary TOTP code")).collect()
}

/// The synthetic challenge page: a text field the TOTP fill targets, an error element, and a
/// client-side check that swaps the field for the account marker only when the filled code is a
/// valid code for the canary seed. The accepted codes are canaries, never a real secret.
fn challenge_page(codes: &[String]) -> String {
    let accepted = serde_json::to_string(codes).expect("the canary codes serialize");
    format!(
        r#"<!doctype html>
<html><head><title>P1 TOTP fixture</title></head>
<body>
<h1>Two-factor authentication</h1>
<form id="totp-form">
  <label for="otp">Authentication code</label>
  <input id="otp" name="otp" type="text" autocomplete="one-time-code">
</form>
<div id="otp-error">invalid code</div>
<script>
(() => {{
  const accepted = {accepted};
  const otp = document.getElementById("otp");
  const succeed = () => {{
    if (document.getElementById("account-menu")) return;
    otp.remove();
    document.getElementById("otp-error").remove();
    const menu = document.createElement("div");
    menu.id = "account-menu";
    menu.textContent = "signed in";
    document.body.appendChild(menu);
  }};
  otp.addEventListener("input", () => {{ if (accepted.includes(otp.value)) succeed(); }});
  setInterval(() => {{ if (accepted.includes(otp.value)) succeed(); }}, 20);
}})();
</script>
</body></html>
"#
    )
}

/// Flag-OFF fixture: the same challenge field, no reaction (the handoff never fills).
const CHALLENGE_HANDOFF_PAGE: &str = "<!doctype html><html><head><title>P1 handoff fixture</title></head><body><h1>Two-factor authentication</h1><input id=otp><div id=otp-error>invalid code</div></body></html>";

/// The resolver the relay fills through: answers the synthetic seed bound to the fixture origin,
/// counting calls so a handoff/replay can prove it never resolved.
struct FixtureResolver {
    origin: String,
    calls: Mutex<Vec<String>>,
}

impl FixtureResolver {
    fn new(origin: &str) -> Self {
        Self { origin: origin.to_string(), calls: Mutex::new(Vec::new()) }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

#[async_trait]
impl SecretResolver for FixtureResolver {
    async fn resolve(&self, reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
        self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(reference.path().to_string());
        ResolvedSecret::new(SecretValue::new(CANARY_SEED)?, vec![self.origin.clone()])
    }
}

/// One relay with its scratch state and the Raptor process/profile baseline of this process.
struct ScenarioRelay {
    scratch: PathBuf,
    handle: RelayHandle,
    relay: Arc<Relay>,
    spawned: Mutex<Vec<i64>>,
    before_processes: HashSet<u32>,
    before_profiles: HashSet<PathBuf>,
}

impl ScenarioRelay {
    async fn start(flag_on: bool) -> Self {
        let scratch = scratch_dir(if flag_on { "on" } else { "off" });
        std::fs::create_dir_all(&scratch).expect("the relay scratch directory is created");
        let paths = Paths::rooted(scratch.join("browse"));
        let mut tools = browse_relay::tools();
        if !flag_on {
            tools.extend(browse_relay::rowse_tools());
        }
        tools.extend(browse_page::tools());
        tools.extend(browse_page::rowse_tools());
        let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
        let handle = start(options, tools).await.expect("the test relay starts");
        let relay = handle.relay.clone();
        Self {
            scratch,
            handle,
            relay,
            spawned: Mutex::new(Vec::new()),
            before_processes: own_raptor_processes().into_iter().collect(),
            before_profiles: own_profile_dirs().into_iter().collect(),
        }
    }

    /// Destroys every Raptor this scenario spawned, stops the relay and proves no process or
    /// profile of this process outlives it, then reports the scenario outcome.
    async fn finish(self, outcome: Result<anyhow::Result<()>, tokio::time::error::Elapsed>) -> anyhow::Result<()> {
        let tabs: Vec<i64> = self.spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drain(..).collect();
        for tab in tabs {
            let _ = call_tool(&self.relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
        }
        self.handle.stop();
        self.handle.wait().await;
        wait_for_raptor_exit(&self.before_processes).await;
        wait_for_profile_removal(&self.before_profiles).await;
        if std::env::var_os(KEEP_ENV).is_none() {
            let _ = std::fs::remove_dir_all(&self.scratch);
        }
        match outcome {
            Ok(result) => result,
            Err(_) => bail!("the scenario did not finish within {} s", SCENARIO_LIMIT.as_secs()),
        }
    }
}

// ---------------------------------------------------------------------------
// Orphan inspection, scoped to this process's own Raptors.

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

async fn wait_for_profile_removal(before: &HashSet<PathBuf>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let left: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|path| !before.contains(path)).collect();
        if left.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Raptor profiles from this test were not removed: {left:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---------------------------------------------------------------------------
// Fixtures: plain HTTP (flag OFF) and loopback TLS (flag ON, self-signed + SPKI pin)

/// A one-page HTTP fixture on loopback, served by a plain thread.
fn plain_fixture(body: &'static str) -> String {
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
                let (status, page) = if path == "/" { ("200 OK", body) } else { ("404 Not Found", "<title>no</title>") };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    format!("http://127.0.0.1:{port}")
}

struct ChildGuard(Option<std::process::Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A loopback TLS static server (python3, standard library) for `root`, announcing its port on
/// stdout. The certificate is the fixture's own; Chrome trusts it only through the SPKI pin.
fn serve_tls(root: &Path, cert: &Path, key: &Path) -> anyhow::Result<(u16, ChildGuard)> {
    const SCRIPT: &str = r#"
import http.server, ssl, sys
root, cert, key = sys.argv[1], sys.argv[2], sys.argv[3]
class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=root, **kwargs)
    def log_message(self, *args):
        pass
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(cert, key)
server.socket = context.wrap_socket(server.socket, server_side=True)
print("PORT=" + str(server.server_address[1]), flush=True)
server.serve_forever()
"#;
    let mut child = std::process::Command::new("python3")
        .arg("-c")
        .arg(SCRIPT)
        .arg(root)
        .arg(cert)
        .arg(key)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("the TLS fixture server starts (python3 is required)")?;
    let stdout = child.stdout.take().context("the TLS fixture server's stdout")?;
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).context("the TLS fixture server announces its port")?;
    let port = line.trim().strip_prefix("PORT=").context("the TLS fixture port line")?.parse::<u16>().context("the TLS fixture port")?;
    Ok((port, ChildGuard(Some(child))))
}

// ---------------------------------------------------------------------------
// Certificate pinning for the test-only Chrome wrapper (openssl CLI, as the egress TLS test)

fn openssl_available() -> bool {
    std::process::Command::new("openssl")
        .arg("version")
        .output()
        .is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).starts_with("OpenSSL"))
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("the scratch path is UTF-8")
}

fn openssl(args: &[&str]) -> Vec<u8> {
    let output = std::process::Command::new("openssl").args(args).output().unwrap_or_else(|error| panic!("openssl {args:?} runs: {error}"));
    assert!(output.status.success(), "openssl {args:?} failed: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

fn openssl_stdin(args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut child = std::process::Command::new("openssl")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("openssl {args:?} spawns: {error}"));
    child.stdin.take().expect("openssl stdin").write_all(input).expect("the PEM key is written");
    let output = child.wait_with_output().expect("openssl finishes");
    assert!(output.status.success(), "openssl {args:?} failed: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

/// Base64 SHA-256 of the certificate's SubjectPublicKeyInfo, the value
/// `--ignore-certificate-errors-spki-list` pins.
fn spki_pin(cert: &Path) -> String {
    let public_pem = openssl(&["x509", "-in", path_str(cert), "-pubkey", "-noout"]);
    let spki = openssl_stdin(&["pkey", "-pubin", "-outform", "der"], &public_pem);
    base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(&spki))
}

// ---------------------------------------------------------------------------
// The test: parent orchestrates, children run the real scenarios

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auth_p1_automatic_path_e2e_with_profile_on() -> anyhow::Result<()> {
    match std::env::var(PROBE_ENV).as_deref() {
        Ok("on") => {
            run_on_scenario().await?;
            println!("F8_AUTH_E2E on ok");
        }
        Ok("off") => {
            run_off_scenario().await?;
            println!("F8_AUTH_E2E off ok");
        }
        _ => run_parent(),
    }
    Ok(())
}

fn run_parent() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir("parent");
    std::fs::create_dir_all(&root).expect("the scratch root is created");
    let _scratch = Scratch { path: root.clone(), keep: std::env::var_os(KEEP_ENV).is_some() };

    // Flag OFF (its own child, so this process's environment never matters): handoff, no fill.
    let off = run_child("off", &[]);
    assert!(off.contains("F8_AUTH_E2E off ok"), "{off}");
    println!("{off}");

    // Flag ON: the TLS fixture needs the OpenSSL CLI (certificate) and a real Chrome (pin wrapper).
    if !openssl_available() {
        eprintln!("skipping the flag-ON scenario: no OpenSSL CLI for the certificate fixture");
        return;
    }
    let Some(chrome) = chrome_binary() else {
        eprintln!("skipping the flag-ON scenario: no real Chromium/Chrome executable for the pin wrapper");
        return;
    };
    let cert = root.join("cert.pem");
    let key = root.join("key.pem");
    openssl(&[
        "req",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-keyout",
        path_str(&key),
        "-out",
        path_str(&cert),
        "-days",
        "1",
        "-nodes",
        "-subj",
        "/CN=127.0.0.1",
        "-addext",
        "subjectAltName=IP:127.0.0.1",
    ]);
    let pin = spki_pin(&cert);
    let wrapper = root.join("chrome-spki-pin");
    std::fs::write(&wrapper, format!("#!/bin/sh\nexec '{}' --ignore-certificate-errors-spki-list={pin} \"$@\"\n", chrome.display()))
        .expect("the pinning wrapper is written");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).expect("the wrapper is executable");
    }
    let on = run_child(
        "on",
        &[
            ("OPENCODE_BROWSER_CHROME", wrapper.to_str().expect("the wrapper path is UTF-8")),
            (CHILD_ROOT_ENV, root.to_str().expect("the scratch path is UTF-8")),
            ("ROWSER_PROFILE", "rowser"),
            ("OPENCODE_BROWSER_ROWSER_TOOLS", "1"),
        ],
    );
    assert!(on.contains("F8_AUTH_E2E on ok"), "{on}");
    println!("{on}");
}

/// Re-runs this test in a child with a clean profile environment plus `envs`.
fn run_child(probe: &str, envs: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().expect("the test binary path");
    let mut command = std::process::Command::new(exe);
    command
        .arg("--exact")
        .arg(TEST_NAME)
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(PROBE_ENV, probe)
        .env_remove("OPENCODE_BROWSER_ROWSER_TOOLS")
        .env_remove("ROWSER_TOOLS")
        .env_remove("ROWSER_PROFILE")
        .env_remove("OPENCODE_BROWSER_PROFILE")
        .env_remove("OPENCODE_BROWSER_CAPABILITY")
        .env_remove("OPENCODE_BROWSER_SECRET_RESOLVER_URL");
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the {probe} probe failed:\n{combined}");
    combined
}

// ---------------------------------------------------------------------------
// Flag ON: automatic policy -> real vault_totp -> closed evidence -> applied/advanced

async fn run_on_scenario() -> anyhow::Result<()> {
    ensure!(browse_relay::rowse_enabled(), "the flag-ON child must run with the Rowser profile ON");
    let root = PathBuf::from(std::env::var_os(CHILD_ROOT_ENV).context("the parent passes the TLS fixture root")?);
    let www = root.join("www");
    std::fs::create_dir_all(&www)?;
    std::fs::write(www.join("challenge.html"), challenge_page(&accepted_codes()))?;
    let (port, _server) = serve_tls(&www, &root.join("cert.pem"), &root.join("key.pem"))?;
    let origin = format!("https://127.0.0.1:{port}");

    let scenario = ScenarioRelay::start(true).await;
    let resolver = Arc::new(FixtureResolver::new(&origin));
    browse_relay::set_secret_resolver(resolver.clone());
    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario_on(&scenario.relay, &origin, &resolver, &scenario.spawned)).await;
    scenario.finish(outcome).await
}

async fn scenario_on(relay: &Arc<Relay>, origin: &str, resolver: &Arc<FixtureResolver>, spawned: &Mutex<Vec<i64>>) -> anyhow::Result<()> {
    // The real relay registry carries the whole factor surface.
    let names: Vec<String> = relay.tools.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().map(|tool| tool.spec().name).collect();
    for name in ["human_control", "vault_totp", "fill_secret"] {
        ensure!(names.iter().any(|listed| listed == name), "{name} is missing from the relay registry: {names:?}");
    }

    let spawned_value = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/challenge.html"),
            "id": "r-p1-e2e",
            "allowedOrigins": [origin],
        }),
    )
    .await?;
    let tab = spawned_value["tab"].as_i64().context("spawn_raptor returns the tab")?;
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
    ensure!(spawned_value["status"] == "ready", "{spawned_value}");

    let requested = call_json(
        relay,
        "human_control",
        json!({
            "action": "request", "tab": tab, "challenge_kind": "totp", "flow_steps": ["totp"],
        }),
    )
    .await?;
    let challenge = requested["challenge_id"].as_str().context("the lease id")?.to_string();
    ensure!(requested["state"] == "paused" && requested["agent_paused"] == true, "{requested}");

    // Both applies must land in one 30 s TOTP step for the single-use replay assertion.
    sleep_to_fresh_totp_step().await;

    let apply_args = json!({
        "action": "apply",
        "challenge_id": challenge,
        "secret_ref": CANARY_REF,
        "target_selector": "#otp",
        "challenge_selector": "#otp",
        "authenticated_marker": "#account-menu",
        "error_selector": "#otp-error",
    });
    let applied = call_json(relay, "human_control", apply_args.clone()).await?;

    // A duplicate in the same step is refused by the shared single-use replay, before any fill.
    let replayed = call_json(relay, "human_control", apply_args).await?;

    // The page proves the fill was the real code: only a valid canary code swaps in the marker.
    let released = call_json(relay, "human_control", json!({ "action": "release", "challenge_id": challenge })).await?;
    ensure!(released["state"] == "resumed", "{released}");
    let (challenge_present, marker_present, value_len) = page_state(relay, tab).await?;

    ensure!(applied["action"] == "apply", "{applied}");
    ensure!(applied["selection"] == "automatic", "the flag-ON policy must prove automatic: {applied}");
    ensure!(applied["provider"] == "vault_totp", "{applied}");
    ensure!(
        applied["outcome"] == "factor_accepted",
        "the real TOTP fill must be accepted: {applied} (challenge={challenge_present}, marker={marker_present}, value_len={value_len})"
    );
    ensure!(applied["advanced"] == true, "the flow step advances after an applied factor: {applied}");
    let evidence: Vec<&str> = applied["evidence"].as_array().context("the closed evidence list")?.iter().filter_map(Value::as_str).collect();
    ensure!(evidence.len() >= 2, "at least two closed signals are required: {evidence:?}");
    for signal in ["challenge_element_gone", "authenticated_marker", "no_factor_error"] {
        ensure!(evidence.contains(&signal), "missing closed signal {signal}: {evidence:?}");
    }
    ensure!(
        resolver.calls() == vec!["team/app/f8-totp-seed".to_string()],
        "the real vault_totp resolved the synthetic seed exactly once: {:?}",
        resolver.calls()
    );
    ensure!(replayed["selection"] == "automatic", "{replayed}");
    ensure!(replayed["outcome"] == "factor_rejected", "{replayed}");
    ensure!(replayed["reject_reason"] == "replayed", "the duplicate must be single-use replayed: {replayed}");
    ensure!(replayed["advanced"] == false, "{replayed}");
    ensure!(resolver.calls().len() == 1, "the replay never resolves or fills again: {:?}", resolver.calls());

    // Nothing returned, audited or journaled echoes the ref, seed or code.
    let codes = accepted_codes();
    assert_no_factor_material("apply output", &applied.to_string(), &codes);
    assert_no_factor_material("replayed output", &replayed.to_string(), &codes);
    assert_no_factor_material("flare audit", &browse_relay::human_control::flare_audit(relay).join("\n"), &codes);
    let journal = relay.paths.state.join("relays").join(relay.configured_port.to_string()).join("human-control-journal.json");
    let journal_text = std::fs::read_to_string(&journal).unwrap_or_default();
    assert_no_factor_material("pause journal", &journal_text, &codes);

    ensure!(
        !challenge_present && marker_present,
        "the challenge field was replaced by the account marker: ({challenge_present}, {marker_present}, {value_len})"
    );
    Ok(())
}

async fn sleep_to_fresh_totp_step() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("the system clock").as_secs();
    let into = now % 30;
    if into + 10 > 30 {
        tokio::time::sleep(Duration::from_secs(30 - into + 1)).await;
    }
}

fn assert_no_factor_material(label: &str, text: &str, codes: &[String]) {
    assert!(!text.contains(CANARY_REF), "{label} echoed the ref: {text}");
    assert!(!text.contains("vault://"), "{label} echoed a vault ref: {text}");
    assert!(!text.contains(CANARY_SEED), "{label} echoed the seed: {text}");
    for code in codes {
        assert!(!text.contains(code.as_str()), "{label} echoed a TOTP code: {text}");
    }
}

// ---------------------------------------------------------------------------
// Flag OFF: the existing closed handoff, and the page is untouched

async fn run_off_scenario() -> anyhow::Result<()> {
    ensure!(!browse_relay::rowse_enabled(), "the flag-OFF child must run with the Rowser profile OFF");
    let origin = plain_fixture(CHALLENGE_HANDOFF_PAGE);
    let scenario = ScenarioRelay::start(false).await;
    let resolver = Arc::new(FixtureResolver::new(&origin));
    browse_relay::set_secret_resolver(resolver.clone());
    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario_off(&scenario.relay, &origin, &resolver, &scenario.spawned)).await;
    scenario.finish(outcome).await
}

async fn scenario_off(relay: &Arc<Relay>, origin: &str, resolver: &Arc<FixtureResolver>, spawned: &Mutex<Vec<i64>>) -> anyhow::Result<()> {
    let spawned_value = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/"),
            "id": "r-p1-off",
            "allowedOrigins": [origin],
        }),
    )
    .await?;
    let tab = spawned_value["tab"].as_i64().context("spawn_raptor returns the tab")?;
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);

    let requested = call_json(
        relay,
        "human_control",
        json!({
            "action": "request", "tab": tab, "challenge_kind": "totp", "flow_steps": ["totp"],
        }),
    )
    .await?;
    let challenge = requested["challenge_id"].as_str().context("the lease id")?.to_string();

    let applied = call_json(
        relay,
        "human_control",
        json!({
            "action": "apply",
            "challenge_id": challenge,
            "secret_ref": CANARY_REF,
            "target_selector": "#otp",
            "challenge_selector": "#otp",
            "authenticated_marker": "#account-menu",
            "error_selector": "#otp-error",
        }),
    )
    .await?;
    ensure!(applied["selection"] == "handoff", "flag OFF keeps the human handoff: {applied}");
    ensure!(applied["advanced"] == false, "{applied}");
    ensure!(resolver.calls().is_empty(), "a handoff never resolves the secret: {applied}");

    let released = call_json(relay, "human_control", json!({ "action": "release", "challenge_id": challenge })).await?;
    ensure!(released["state"] == "resumed", "{released}");
    let (challenge_present, marker_present, _) = page_state(relay, tab).await?;
    ensure!(challenge_present && !marker_present, "the flag-OFF path filled nothing: ({challenge_present}, {marker_present})");
    Ok(())
}

// ---------------------------------------------------------------------------
// Closed page probe (booleans only), after the lease is released.

async fn page_state(relay: &Arc<Relay>, tab: i64) -> anyhow::Result<(bool, bool, u64)> {
    let ctx = browse_core::ToolContext { browser: Arc::new(browse_relay::RelayBrowser(relay.clone())), file_roots: Vec::new() };
    let driver = ctx.browser.tab_driver(tab).await?;
    let frame = driver.frames().await?.into_iter().next().context("the tab has a main frame")?;
    let realm = browse_core::Realm { frame: frame.id, world: browse_core::World::Isolated };
    let script = "function () { var otp = document.querySelector('#otp'); return { challenge: otp !== null, marker: document.querySelector('#account-menu') !== null, value_len: otp ? otp.value.length : 0 }; }";
    let outcome = driver.call(&browse_core::Receiver::Global(realm), script, &[], browse_core::CallOptions::default()).await?;
    let value = match outcome {
        Ok(browse_core::Evaluated::Json(value)) => value,
        other => bail!("unexpected probe answer: {other:?}"),
    };
    Ok((value["challenge"].as_bool().unwrap_or(false), value["marker"].as_bool().unwrap_or(false), value["value_len"].as_u64().unwrap_or(0)))
}
