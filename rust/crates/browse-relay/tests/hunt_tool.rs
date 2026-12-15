//! The `hunt` tool (P1-09, behind the Rowser flag): flag surface, validation before any spawn,
//! scheduler semantics against a fake factory (CollectAll/FailFast/timeout/cancel/concurrency),
//! and real headless-Chrome hunts (partial failures, fail-fast cancellation, timeout drain,
//! concurrency bound, no orphan Raptor process/profile/tab after any of them).
//!
//! Flag/Chrome probes that need process environment run in a child process of this same binary.

use std::collections::HashSet;
use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::rowse;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use rowser_pack::{FactoryError, RaptorFactory, RaptorSpec};
use rowser_raptor::{CancellationToken, RaptorConfig, RaptorHandle, Task, TaskError, TaskExecutor, TaskOutput};
use serde_json::{Value, json};
use tokio::sync::watch;

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const PROBE_ENV: &str = "BROWSE_HUNT_PROBE";
const SURFACE_PROBE: &str = "surface";
const DEFAULT_NAMES: [&str; 6] = ["status", "tabs", "handoff", "demonstrate", "settings", "lease"];
const ROWSE_RELAY_NAMES: [&str; 9] = [
    "spawn_raptor", "destroy_raptor", "ax_snapshot", "act", "imprint_save", "imprint_clone", "request_flare", "vault_fill", "hunt",
];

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

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(20), future)
        .await
        .expect("timed out (deadlock?)")
}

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
// Flag surface + schema
// ---------------------------------------------------------------------------

#[tokio::test]
async fn hunt_surface_flag_off_is_six_and_on_adds_hunt_with_its_schema() {
    if std::env::var(PROBE_ENV).ok().as_deref() == Some(SURFACE_PROBE) {
        assert!(browse_relay::rowse_enabled(), "child process must have the Rowser flag on");
        let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
        assert_eq!(names.len(), DEFAULT_NAMES.len() + ROWSE_RELAY_NAMES.len(), "{names:?}");
        for name in DEFAULT_NAMES.iter().chain(ROWSE_RELAY_NAMES.iter()) {
            assert!(names.iter().any(|listed| listed == name), "{name} missing with the flag on: {names:?}");
        }
        return;
    }

    assert!(!browse_relay::rowse_enabled(), "the test env must not set OPENCODE_BROWSER_ROWSER_TOOLS/ROWSER_TOOLS");
    let names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(names, DEFAULT_NAMES, "flag OFF: exactly the six relay tools, no hunt");

    let rowse_names: Vec<String> = browse_relay::rowse_tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(rowse_names, ROWSE_RELAY_NAMES, "explicit Rowser registration appends hunt last");

    let hunt = browse_relay::rowse_tools()
        .into_iter()
        .find(|tool| tool.spec().name == "hunt")
        .expect("hunt registered through rowse_tools()");
    let spec = hunt.spec();
    assert_eq!(spec.input_schema["type"], "object", "{spec:?}");
    let required: Vec<&str> = spec.input_schema["required"].as_array().expect("required").iter().filter_map(Value::as_str).collect();
    assert_eq!(required, ["tasks"], "{}", spec.input_schema);
    let properties = spec.input_schema["properties"].as_object().expect("properties");
    for key in ["tasks", "concurrency", "mode", "timeoutSeconds", "barrier", "flank"] {
        assert!(properties.contains_key(key), "hunt.{key} missing: {properties:?}");
    }
    let tasks = &properties["tasks"];
    assert_eq!(tasks["type"], "array");
    assert_eq!(tasks["minItems"], 1);
    assert_eq!(tasks["maxItems"], rowse::MAX_HUNT_TASKS);
    assert_eq!(tasks["items"]["additionalProperties"], false, "task items refuse extra fields: {tasks}");
    let item_keys: HashSet<&str> = tasks["items"]["properties"].as_object().expect("task properties").keys().map(String::as_str).collect();
    assert_eq!(item_keys, HashSet::from(["id", "url", "flank"]), "hunt tasks carry no eval/script/steps/tab");
    let modes: Vec<&str> = properties["mode"]["enum"].as_array().expect("mode enum").iter().filter_map(Value::as_str).collect();
    assert!(modes.contains(&"collectAll") && modes.contains(&"failFast"), "{modes:?}");
    assert_eq!(properties["concurrency"]["maximum"], rowse::MAX_HUNT_CONCURRENCY);
    assert_eq!(properties["timeoutSeconds"]["maximum"], rowse::MAX_HUNT_TIMEOUT_SECONDS);
    let output = spec.output_schema.expect("hunt declares its output");
    let output_required: Vec<&str> = output["required"].as_array().expect("output required").iter().filter_map(Value::as_str).collect();
    for key in ["hunt_id", "status", "results", "durationMs"] {
        assert!(output_required.contains(&key), "hunt output must require {key}: {output_required:?}");
    }

    run_self(
        "hunt_surface_flag_off_is_six_and_on_adds_hunt_with_its_schema",
        SURFACE_PROBE,
        &[("OPENCODE_BROWSER_ROWSER_TOOLS", "1")],
    );
}

// ---------------------------------------------------------------------------
// Pure parsing/validation (no relay, no Chrome, no spawn of any kind)
// ---------------------------------------------------------------------------

fn parse_err(args: Value) -> String {
    rowse::parse_hunt_args(&args).unwrap_err().to_string()
}

#[test]
fn hunt_parse_defaults_ids_and_flank_merge() {
    let request = rowse::parse_hunt_args(&json!({
        "flank": { "locale": "pt-BR", "timezone": "UTC", "proxy": "http://user:CANARYPROXY@127.0.0.1:9" },
        "tasks": [
            { "url": "https://example.com/a" },
            { "id": "b", "url": "https://example.com/b", "flank": { "timezone": "Asia/Tokyo" } },
            { "id": "blank", "url": "about:blank" },
        ],
    }))
    .expect("valid hunt parses");
    assert!(request.hunt_id.starts_with("h-"), "{}", request.hunt_id);
    let ids: Vec<&str> = request.tasks.iter().map(|task| task.id.as_str()).collect();
    assert_eq!(ids, ["t1", "b", "blank"], "omitted ids derive from the index");
    assert_eq!(request.concurrency, 1, "concurrency defaults to 1");
    assert_eq!(request.timeout, Duration::from_secs(120));
    assert!(!request.barrier);
    assert_eq!(rowse::hunt_mode_api_name(request.mode), "collectAll");
    assert_eq!(request.resolved_raptor_id("b"), format!("{}-b", request.hunt_id));

    let merged = request.tasks[1].flank.clone();
    assert_eq!(merged.locale.as_deref(), Some("pt-BR"), "global flank flows into every task");
    assert_eq!(merged.timezone.as_deref(), Some("Asia/Tokyo"), "per-task flank overrides the global one");
    assert_eq!(merged.proxy.as_deref(), Some("http://user:CANARYPROXY@127.0.0.1:9"), "the proxy is kept for the process only");
    let public = request.tasks[1].flank_public.clone().expect("public flank");
    assert_eq!(public["proxy"], "configured", "the proxy value never leaves the relay: {public}");
    let wire = format!("{request:?}{public}");
    assert!(!wire.contains("CANARYPROXY"), "no proxy credential in Debug/public flank: {wire}");

    let barriered = rowse::parse_hunt_args(&json!({
        "tasks": [{ "id": "a" }, { "id": "b" }],
        "concurrency": 2, "mode": "fail_fast", "barrier": true, "timeoutSeconds": 30,
    }))
    .expect("barrier hunt with full concurrency parses");
    assert_eq!(rowse::hunt_mode_api_name(barriered.mode), "failFast", "snake_case mode aliases parse");
    assert_eq!(barriered.timeout, Duration::from_secs(30));
}

#[test]
fn hunt_parse_rejects_everything_invalid_before_any_spawn() {
    let nine: Vec<Value> = (0..9).map(|index| json!({ "id": format!("t{index}") })).collect();
    let cases: Vec<(Value, &str)> = vec![
        (json!({}), "tasks array"),
        (json!({ "tasks": null }), "tasks array"),
        (json!({ "tasks": "nope" }), "tasks must be an array"),
        (json!({ "tasks": [] }), "at least one task"),
        (json!({ "tasks": nine }), "maximum is 8"),
        (json!({ "tasks": ["nope"] }), "must be an object"),
        (json!({ "tasks": [{ "id": "a" }, { "id": "a" }] }), "duplicate task id"),
        (json!({ "tasks": [{ "id": "Bad Id" }] }), ".id must be a lowercase slug"),
        (json!({ "tasks": [{ "id": "" }] }), ".id must be a lowercase slug"),
        (json!({ "tasks": [{ "id": 42 }] }), ".id must be a string"),
        (json!({ "tasks": [{ "id": format!("a{}", "x".repeat(60)) }] }), "too long"),
        (json!({ "tasks": [{ "url": "javascript:alert(1)" }] }), "scheme is not allowed"),
        (json!({ "tasks": [{ "url": "data:text/html,hi" }] }), "scheme is not allowed"),
        (json!({ "tasks": [{ "url": "file:///etc/passwd" }] }), "scheme is not allowed"),
        (json!({ "tasks": [{ "url": "mailto:a@example.com" }] }), "scheme is not allowed"),
        (json!({ "tasks": [{ "url": "vault://browser/site/password" }] }), "vault://"),
        (json!({ "tasks": [{ "url": "http://" }] }), "not a valid"),
        (json!({ "tasks": [{ "url": "https://exa mple.com/" }] }), "whitespace"),
        (json!({ "tasks": [{ "url": "" }] }), "must not be empty"),
        (json!({ "tasks": [{ "url": 42 }] }), ".url must be a string"),
        (json!({ "tasks": [{ "id": "a" }], "concurrency": 0 }), "concurrency must be"),
        (json!({ "tasks": [{ "id": "a" }], "concurrency": 9 }), "concurrency must be"),
        (json!({ "tasks": [{ "id": "a" }], "concurrency": -1 }), "concurrency must be"),
        (json!({ "tasks": [{ "id": "a" }], "concurrency": 1.5 }), "concurrency must be a whole number"),
        (json!({ "tasks": [{ "id": "a" }], "concurrency": "2" }), "concurrency must be a whole number"),
        (json!({ "tasks": [{ "id": "a" }], "timeoutSeconds": 0 }), "timeoutSeconds must be"),
        (json!({ "tasks": [{ "id": "a" }], "timeoutSeconds": 3601 }), "timeoutSeconds must be"),
        (json!({ "tasks": [{ "id": "a" }], "timeoutSeconds": "30" }), "timeoutSeconds must be a whole number"),
        (json!({ "tasks": [{ "id": "a" }], "mode": "bogus" }), "mode must be"),
        (json!({ "tasks": [{ "id": "a" }], "mode": 42 }), "mode must be"),
        (json!({ "tasks": [{ "id": "a" }], "barrier": "yes" }), "barrier must be true or false"),
        (json!({ "tasks": [{ "id": "a" }, { "id": "b" }], "barrier": true }), "barrier needs concurrency"),
        (json!({ "tasks": [{ "id": "a" }], "timeoutMs": 5000 }), "does not accept field `timeoutMs`"),
        (json!({ "tasks": [{ "id": "a" }], "eval": "1+1" }), "does not accept field `eval`"),
        (json!({ "tasks": [{ "id": "a", "eval": "document.title" }] }), "does not accept `eval`"),
        (json!({ "tasks": [{ "id": "a", "script": "document.title" }] }), "does not accept `script`"),
        (json!({ "tasks": [{ "id": "a", "steps": [] }] }), "does not accept `steps`"),
        (json!({ "tasks": [{ "id": "a", "tab": 3 }] }), "does not accept field `tab`"),
        (json!({ "tasks": [{ "id": "a", "secret_ref": "vault://x/y" }] }), "does not accept field `secret_ref`"),
        (json!({ "tasks": [{ "id": "a", "flank": "nope" }] }), ".flank must be an object"),
        (json!({ "tasks": [{ "id": "a", "flank": { "executable": "/tmp/evil" } }] }), "flank field `executable`"),
        (json!({ "tasks": [{ "id": "a", "flank": { "viewport": [0, 10] } }] }), ".flank is invalid"),
        (json!({ "tasks": [{ "id": "a" }], "flank": { "bogus": 1 } }), "flank field `bogus`"),
    ];
    for (args, needle) in cases {
        let err = parse_err(args);
        assert!(err.contains(needle), "expected {needle:?} in: {err}");
    }
    // Credential-bearing URLs are refused without echoing the credential.
    let err = parse_err(json!({ "tasks": [{ "url": "https://user:passw0rdCANARY@example.com/" }] }));
    assert!(err.contains("must not carry credentials"), "{err}");
    assert!(!err.contains("passw0rdCANARY"), "the credential must never echo: {err}");
    // A non-object argument bag is a clear error too.
    assert!(parse_err(json!(["tasks"])).contains("must be an object"));
}

// ---------------------------------------------------------------------------
// Fake factory: scheduler semantics through the real hunt request runner
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct FakeStats {
    gate: watch::Sender<bool>,
    started: Arc<AtomicUsize>,
    inside: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
}

struct FakeExecutor {
    stats: FakeStats,
}

async fn wait_gate(rx: &mut watch::Receiver<bool>) {
    loop {
        if *rx.borrow() {
            return;
        }
        if rx.changed().await.is_err() {
            return;
        }
    }
}

impl TaskExecutor for FakeExecutor {
    fn execute(
        &self,
        task: Task,
        cancel: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let mut gate_rx = self.stats.gate.subscribe();
        let started = self.stats.started.clone();
        let inside = self.stats.inside.clone();
        let peak = self.stats.peak.clone();
        Box::pin(async move {
            let seq = started.fetch_add(1, Ordering::SeqCst);
            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            let result = if task.id == "bad" {
                Err(TaskError::failed("boom"))
            } else {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(TaskError::cancelled("cancelled by token")),
                    () = wait_gate(&mut gate_rx) => Ok(TaskOutput::new(
                        task.id.clone(),
                        json!({ "tab": 9100 + seq, "url": task.url.clone().unwrap_or_else(|| "about:blank".into()) }).to_string(),
                    )),
                }
            };
            inside.fetch_sub(1, Ordering::SeqCst);
            result
        })
    }
}

struct FakeFactory {
    calls: Arc<AtomicUsize>,
    handles: Arc<Mutex<Vec<RaptorHandle>>>,
    executor: Arc<dyn TaskExecutor>,
    stats: FakeStats,
}

impl FakeFactory {
    fn new(gate_open: bool) -> Arc<Self> {
        let (gate, _rx) = watch::channel(gate_open);
        let stats = FakeStats {
            gate,
            started: Arc::new(AtomicUsize::new(0)),
            inside: Arc::new(AtomicUsize::new(0)),
            peak: Arc::new(AtomicUsize::new(0)),
        };
        Arc::new(Self {
            calls: Arc::new(AtomicUsize::new(0)),
            handles: Arc::new(Mutex::new(Vec::new())),
            executor: Arc::new(FakeExecutor { stats: stats.clone() }),
            stats,
        })
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
    fn exec(&self) -> &FakeStats {
        &self.stats
    }
    async fn assert_all_exited(&self) {
        let handles: Vec<RaptorHandle> = self.handles.lock().expect("handles mutex").clone();
        for handle in handles {
            within(handle.exited()).await;
        }
    }
}

impl RaptorFactory for FakeFactory {
    fn create(
        &self,
        spec: RaptorSpec,
    ) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, FactoryError>> + Send + '_>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let handle = RaptorHandle::spawn(
            RaptorConfig::new(spec.raptor_id)
                .with_executor(self.executor.clone())
                .with_shutdown_timeout(Duration::from_millis(300))
                .with_parent_token(spec.parent_token),
        );
        self.handles.lock().expect("handles mutex").push(handle.clone());
        Box::pin(async move { Ok(handle) })
    }
}

async fn wait_until(mut cond: impl FnMut() -> bool) {
    within(async move {
        while !cond() {
            tokio::task::yield_now().await;
        }
    })
    .await;
}

fn outcomes(value: &Value) -> Vec<&str> {
    value["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|item| item["outcome"].as_str().expect("outcome"))
        .collect()
}

fn oks(value: &Value) -> Vec<bool> {
    value["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|item| item["ok"].as_bool().expect("ok"))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_fake_collect_all_partial_peak_bounded_and_no_proxy_secret() {
    let factory = FakeFactory::new(false);
    let exec = factory.exec();
    let request = rowse::parse_hunt_args(&json!({
        "tasks": [
            { "id": "ok1", "url": "https://example.com/one", "flank": { "proxy": "http://user:CANARYPROXY@127.0.0.1:9" } },
            { "id": "bad", "url": "https://example.com/bad" },
            { "id": "ok2", "url": "https://example.com/two" },
        ],
        "concurrency": 2, "mode": "collectAll", "timeoutSeconds": 30,
    }))
    .expect("valid hunt");
    let hunt_id = request.hunt_id.clone();
    let runner = tokio::spawn({
        let factory: Arc<dyn RaptorFactory> = factory.clone();
        async move { rowse::run_hunt_request(request, factory).await }
    });
    wait_until(|| exec.started.load(Ordering::SeqCst) >= 2).await;
    assert!(exec.peak.load(Ordering::SeqCst) <= 2, "concurrency bound holds while gated");
    let _ = exec.gate.send(true);
    let value = within(runner).await.expect("hunt task joins").expect("hunt runs");
    assert_eq!(value["status"], "partial_failure", "{value}");
    assert_eq!(value["hunt_id"], hunt_id);
    assert_eq!(value["mode"], "collectAll");
    assert_eq!(oks(&value), [true, false, true], "{value}");
    assert_eq!(outcomes(&value), ["ok", "failed", "ok"], "{value}");
    assert_eq!(value["results"][1]["error"], "boom");
    assert_eq!(value["results"][0]["url"], "https://example.com/one");
    assert_eq!(value["results"][0]["raptor_id"], format!("{hunt_id}-ok1"));
    assert_eq!(value["results"][0]["flank"]["proxy"], "configured", "{}", value["results"][0]);
    let wire = value.to_string();
    assert!(!wire.contains("CANARYPROXY") && !wire.contains("user:"), "proxy credential leaked into the hunt result: {wire}");
    assert_eq!(factory.calls(), 3);
    assert_eq!(exec.inside.load(Ordering::SeqCst), 0);
    factory.assert_all_exited().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_fake_fail_fast_cancels_sibling_and_spawns_nothing_more() {
    let factory = FakeFactory::new(false);
    let request = rowse::parse_hunt_args(&json!({
        "tasks": [
            { "id": "bad", "url": "https://example.com/bad" },
            { "id": "slow", "url": "https://example.com/slow" },
            { "id": "never1", "url": "https://example.com/never1" },
            { "id": "never2", "url": "https://example.com/never2" },
        ],
        "concurrency": 2, "mode": "failFast", "timeoutSeconds": 30,
    }))
    .expect("valid hunt");
    let factory_dyn: Arc<dyn RaptorFactory> = factory.clone();
    let value = within(rowse::run_hunt_request(request, factory_dyn)).await.expect("hunt runs");
    assert_eq!(value["status"], "failed_fast", "{value}");
    assert_eq!(outcomes(&value), ["failed", "cancelled", "not_run", "not_run"], "{value}");
    assert_eq!(oks(&value), [false, false, false, false]);
    assert_eq!(factory.calls(), 2, "nothing spawns after fail-fast");
    factory.assert_all_exited().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_fake_timeout_and_parent_cancel_drain() {
    // Global timeout: gated tasks are cancelled and drained, no actor left running.
    let factory = FakeFactory::new(false);
    let request = rowse::parse_hunt_args(&json!({
        "tasks": [{ "id": "slow1" }, { "id": "slow2" }],
        "concurrency": 2, "timeoutSeconds": 1,
    }))
    .expect("valid hunt");
    let factory_dyn: Arc<dyn RaptorFactory> = factory.clone();
    let started_at = Instant::now();
    let value = within(rowse::run_hunt_request(request, factory_dyn)).await.expect("hunt returns after timeout");
    assert!(started_at.elapsed() < Duration::from_secs(10), "timeout returns promptly: {:?}", started_at.elapsed());
    assert_eq!(value["status"], "timed_out", "{value}");
    assert_eq!(outcomes(&value), ["cancelled", "cancelled"], "{value}");
    factory.assert_all_exited().await;
    assert_eq!(factory.exec().inside.load(Ordering::SeqCst), 0);

    // Caller (parent token) cancellation: same cooperative drain, status cancelled.
    let factory = FakeFactory::new(false);
    let exec = factory.exec();
    let parent = CancellationToken::new();
    let request = rowse::parse_hunt_args(&json!({
        "tasks": [{ "id": "slow1" }, { "id": "slow2" }],
        "concurrency": 2, "timeoutSeconds": 60,
    }))
    .expect("valid hunt");
    let runner = tokio::spawn({
        let factory: Arc<dyn RaptorFactory> = factory.clone();
        let parent = parent.clone();
        async move { rowse::run_hunt_request_with_parent(request, factory, parent).await }
    });
    wait_until(|| exec.started.load(Ordering::SeqCst) >= 2).await;
    parent.cancel();
    let value = within(runner).await.expect("hunt task joins").expect("hunt runs");
    assert_eq!(value["status"], "cancelled", "{value}");
    assert_eq!(outcomes(&value), ["cancelled", "cancelled"], "{value}");
    factory.assert_all_exited().await;
}

// ---------------------------------------------------------------------------
// Relay harness (real headless Chrome, scoped to this test process)
// ---------------------------------------------------------------------------

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-hunt-{}-{nanos}", std::process::id()))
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
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains(prefix.as_str()) && cmdline.contains("--headless") && !cmdline.contains("--type=") {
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

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(20);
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
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left: Vec<&PathBuf> = profiles.iter().filter(|profile| profile.exists()).collect();
        if left.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "hunt profiles were not removed: {left:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

const FIXTURE_ONE: &str = "<!doctype html><html><head><title>Hunt One</title></head><body><h1>one</h1></body></html>";
const FIXTURE_TWO: &str = "<!doctype html><html><head><title>Hunt Two</title></head><body><h1>two</h1></body></html>";
const FIXTURE_SLOW: &str = "<!doctype html><html><head><title>Hunt Slow</title></head><body><h1>slow</h1></body></html>";

struct Fixture {
    origin: String,
    slow_peak: Arc<AtomicUsize>,
}

fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    let slow_inside = Arc::new(AtomicUsize::new(0));
    let slow_peak = Arc::new(AtomicUsize::new(0));
    let inside = slow_inside.clone();
    let peak = slow_peak.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let inside = inside.clone();
            let peak = peak.clone();
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let raw_path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/").to_string();
                let (path_only, query) = raw_path.split_once('?').map(|(path, query)| (path.to_string(), query.to_string())).unwrap_or((raw_path.clone(), String::new()));
                if path_only == "/slow" {
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    let ms: u64 = query
                        .split('&')
                        .find_map(|pair| pair.strip_prefix("ms="))
                        .and_then(|digits| digits.parse().ok())
                        .unwrap_or(500)
                        .min(30_000);
                    std::thread::sleep(Duration::from_millis(ms));
                    inside.fetch_sub(1, Ordering::SeqCst);
                }
                let (status, page) = match path_only.as_str() {
                    "/" => ("200 OK", FIXTURE_ONE),
                    "/two" => ("200 OK", FIXTURE_TWO),
                    "/slow" => ("200 OK", FIXTURE_SLOW),
                    _ => ("404 Not Found", "<!doctype html><html><head><title>Not found</title></head><body>no</body></html>"),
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
    Fixture {
        origin: format!("http://127.0.0.1:{port}"),
        slow_peak,
    }
}

/// An origin whose port is closed (bound, read, then dropped): connections are refused.
fn closed_origin() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port to close it");
    let port = listener.local_addr().expect("the closed port").port();
    drop(listener);
    format!("http://127.0.0.1:{port}")
}

async fn assert_relay_drained(relay: &Arc<Relay>) -> anyhow::Result<()> {
    let tabs = call_json(relay, "tabs", json!({})).await?;
    ensure!(tabs["tabs"].as_array().is_some_and(Vec::is_empty), "every hunt Raptor tab must be gone: {tabs}");
    ensure!(relay.st().drivers.is_empty(), "every hunt Raptor driver must be gone");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hunt_validation_errors_create_no_raptor_in_relay() {
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    for (args, needle) in [
        (json!({ "tasks": [{ "id": "a" }, { "id": "a" }] }), "duplicate task id"),
        (json!({ "tasks": [{ "url": "javascript:alert(1)" }] }), "scheme is not allowed"),
        (json!({ "tasks": [{ "id": "a" }], "concurrency": 99 }), "concurrency must be"),
        (json!({ "tasks": [] }), "at least one task"),
        (json!({ "tasks": [{ "id": "a", "eval": "1" }] }), "does not accept `eval`"),
    ] {
        let err = call_err(&relay, "hunt", args).await.expect("invalid hunt must fail");
        assert!(err.contains(needle), "expected {needle:?} in: {err}");
        let tabs = call_json(&relay, "tabs", json!({})).await.expect("tabs answers");
        assert_eq!(tabs["tabs"].as_array().map(Vec::len), Some(0), "a refused hunt opens no tab: {tabs}");
        assert!(relay.st().drivers.is_empty(), "a refused hunt registers no driver");
    }
    drop(relay);
    handle.stop();
    handle.wait().await;
    let after = own_raptor_processes();
    assert!(after.iter().all(|pid| before.contains(pid)), "a refused hunt must not spawn any Chrome process: before={before:?} after={after:?}");
}

async fn scenario_collect_all(relay: &Arc<Relay>, origin: &str, closed: &str) -> anyhow::Result<()> {
    let hunt = call_json(
        relay,
        "hunt",
        json!({
            "tasks": [
                { "id": "one", "url": format!("{origin}/"), "flank": { "timezone": "Asia/Tokyo" } },
                { "id": "bad", "url": format!("{closed}/") },
                { "id": "two", "url": format!("{origin}/two") },
            ],
            "concurrency": 2, "mode": "collectAll", "timeoutSeconds": 120,
        }),
    )
    .await?;
    ensure!(hunt["status"] == "partial_failure", "collectAll reports partial failure: {hunt}");
    let hunt_id = hunt["hunt_id"].as_str().context("hunt_id")?.to_string();
    ensure!(hunt_id.starts_with("h-"), "{hunt}");
    ensure!(hunt["mode"] == "collectAll" && hunt["concurrency"] == 2, "{hunt}");
    ensure!(hunt["durationMs"].as_u64().is_some(), "{hunt}");
    let results = hunt["results"].as_array().context("results")?;
    ensure!(results.len() == 3, "{hunt}");
    let ids: Vec<&str> = results.iter().map(|item| item["id"].as_str().unwrap_or_default()).collect();
    ensure!(ids == ["one", "bad", "two"], "results keep submission order: {ids:?}");
    let oks: Vec<bool> = results.iter().map(|item| item["ok"].as_bool().unwrap_or_default()).collect();
    ensure!(oks == [true, false, true], "the refused sibling is ok:false, the rest succeed: {results:?}");
    ensure!(results[1]["outcome"] == "failed", "{results:?}");
    let bad_error = results[1]["error"].as_str().unwrap_or_default();
    ensure!(!bad_error.is_empty() && !bad_error.contains(closed), "per-task errors are generic (no URL echo): {bad_error}");
    ensure!(results[0]["title"] == "Hunt One" && results[0]["url"] == format!("{origin}/"), "task one read its fixture: {results:?}");
    ensure!(results[2]["title"] == "Hunt Two" && results[2]["url"] == format!("{origin}/two"), "{results:?}");
    ensure!(results[0]["raptor_id"] == format!("{hunt_id}-one"), "{results:?}");
    ensure!(results[0]["flank"]["timezone"] == "Asia/Tokyo", "{results:?}");
    let tabs: Vec<i64> = results.iter().filter_map(|item| item["tab"].as_i64()).collect();
    ensure!(tabs.len() == 2 && tabs.windows(2).all(|pair| pair[0] != pair[1]), "each successful task had its own tab; the failed spawn reports none: {tabs:?}");
    ensure!(results[1]["tab"].as_i64().is_none(), "a task that failed to spawn reports no tab: {results:?}");
    let wire = hunt.to_string();
    ensure!(!wire.contains("CANARY"), "no canary/secret in the hunt result: {wire}");
    assert_relay_drained(relay).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_collect_all_real_chrome_partial_failure_and_no_orphans() {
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
    let closed = closed_origin();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let origin = fixture.origin.clone();
    let outcome = tokio::time::timeout(Duration::from_secs(180), scenario_collect_all(&relay, &origin, &closed)).await;
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    let new_profiles: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|profile| !before_profiles.contains(profile)).collect();
    wait_for_profile_removal(&new_profiles).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the collectAll hunt scenario didn't finish within 180 s"),
    }
}

async fn scenario_fail_fast(relay: &Arc<Relay>, origin: &str, closed: &str) -> anyhow::Result<()> {
    let hunt = call_json(
        relay,
        "hunt",
        json!({
            "tasks": [
                { "id": "bad", "url": format!("{closed}/") },
                { "id": "slow", "url": format!("{origin}/slow?ms=5000") },
                { "id": "never", "url": format!("{origin}/") },
            ],
            "concurrency": 2, "mode": "failFast", "timeoutSeconds": 120,
        }),
    )
    .await?;
    ensure!(hunt["status"] == "failed_fast", "{hunt}");
    let results = hunt["results"].as_array().context("results")?;
    let outcomes: Vec<&str> = results.iter().map(|item| item["outcome"].as_str().unwrap_or_default()).collect();
    ensure!(outcomes == ["failed", "cancelled", "not_run"], "fail-fast cancels the sibling and never spawns the third: {outcomes:?}");
    ensure!(results.iter().all(|item| item["ok"] == false), "{results:?}");
    assert_relay_drained(relay).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_fail_fast_real_chrome_cancels_sibling_and_leaves_no_orphans() {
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
    let closed = closed_origin();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let origin = fixture.origin.clone();
    let outcome = tokio::time::timeout(Duration::from_secs(180), scenario_fail_fast(&relay, &origin, &closed)).await;
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    let new_profiles: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|profile| !before_profiles.contains(profile)).collect();
    wait_for_profile_removal(&new_profiles).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the failFast hunt scenario didn't finish within 180 s"),
    }
}

async fn scenario_timeout(relay: &Arc<Relay>, origin: &str) -> anyhow::Result<()> {
    let started = Instant::now();
    let hunt = call_json(
        relay,
        "hunt",
        json!({
            "tasks": [{ "id": "slow", "url": format!("{origin}/slow?ms=5000") }],
            "concurrency": 1, "timeoutSeconds": 1,
        }),
    )
    .await?;
    ensure!(started.elapsed() < Duration::from_secs(60), "the global timeout drains promptly: {:?}", started.elapsed());
    ensure!(hunt["status"] == "timed_out", "{hunt}");
    let results = hunt["results"].as_array().context("results")?;
    ensure!(results.len() == 1 && results[0]["outcome"] == "cancelled" && results[0]["ok"] == false, "{results:?}");
    assert_relay_drained(relay).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_timeout_real_chrome_drains_and_leaves_no_orphans() {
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
    let origin = fixture.origin.clone();
    let outcome = tokio::time::timeout(Duration::from_secs(180), scenario_timeout(&relay, &origin)).await;
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    let new_profiles: Vec<PathBuf> = own_profile_dirs().into_iter().filter(|profile| !before_profiles.contains(profile)).collect();
    wait_for_profile_removal(&new_profiles).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the timeout hunt scenario didn't finish within 180 s"),
    }
}

async fn scenario_barrier(relay: &Arc<Relay>, origin: &str) -> anyhow::Result<()> {
    let hunt = call_json(
        relay,
        "hunt",
        json!({
            "tasks": [
                { "id": "one", "url": format!("{origin}/") },
                { "id": "two", "url": format!("{origin}/two") },
            ],
            "concurrency": 2, "mode": "collectAll", "barrier": true, "timeoutSeconds": 120,
        }),
    )
    .await?;
    ensure!(hunt["status"] == "completed" && hunt["barrier"] == true, "{hunt}");
    let results = hunt["results"].as_array().context("results")?;
    ensure!(results.iter().all(|item| item["ok"] == true), "{results:?}");
    ensure!(results[0]["title"] == "Hunt One" && results[1]["title"] == "Hunt Two", "{results:?}");
    assert_relay_drained(relay).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_barrier_real_chrome_starts_together_and_leaves_no_orphans() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before_processes: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let fixture = fixture();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let origin = fixture.origin.clone();
    let outcome = tokio::time::timeout(Duration::from_secs(180), scenario_barrier(&relay, &origin)).await;
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the barrier hunt scenario didn't finish within 180 s"),
    }
}

async fn scenario_concurrency_one(relay: &Arc<Relay>, fixture: &Fixture) -> anyhow::Result<()> {
    let hunt = call_json(
        relay,
        "hunt",
        json!({
            "tasks": [
                { "id": "s1", "url": format!("{}/slow?ms=1500", fixture.origin) },
                { "id": "s2", "url": format!("{}/slow?ms=1500", fixture.origin) },
            ],
            "concurrency": 1, "mode": "collectAll", "timeoutSeconds": 120,
        }),
    )
    .await?;
    ensure!(hunt["status"] == "completed", "{hunt}");
    ensure!(hunt["results"].as_array().is_some_and(|results| results.iter().all(|item| item["ok"] == true)), "{hunt}");
    ensure!(
        fixture.slow_peak.load(Ordering::SeqCst) == 1,
        "the fixture saw at most one slow load at a time (concurrency 1): peak {}",
        fixture.slow_peak.load(Ordering::SeqCst)
    );
    assert_relay_drained(relay).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hunt_concurrency_one_real_chrome_never_overlaps_loads() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before_processes: HashSet<u32> = own_raptor_processes().into_iter().collect();
    let fixture = fixture();
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();
    let outcome = tokio::time::timeout(Duration::from_secs(180), scenario_concurrency_one(&relay, &fixture)).await;
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before_processes).await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the concurrency hunt scenario didn't finish within 180 s"),
    }
}
