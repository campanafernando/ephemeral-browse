//! P5-02 end to end at the relay layer: `OpenBaoSecretResolver` (the relay's
//! opt-in OpenBao resolver) over a real `OpenBaoClient` against a fake
//! loopback OpenBao. Proves retry/backoff timing and attempt counts,
//! typed `vault_unavailable`/`vault_forbidden`/`vault_not_found`/
//! `vault_bad_response` labels with zero token/URL/value/body leakage, no
//! env/plaintext fallback, bound origins with no network on refusal, and a
//! real relay dispatch whose closed audit line is metadata-only.
//!
//! No live OpenBao, no live relay, no Chrome: the fake vault is a loopback
//! listener owned by this file, the relay is a test relay with stub tools.
//! All canaries are fake test strings.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use browse_core::secrets::{SecretRef, SecretResolver};
use browse_core::{Content, Tool, ToolCallRequest, ToolContext, ToolOutput, ToolSpec};
use browse_relay::log::{VaultAuditContext, relay_vault_outcome};
use browse_relay::paths::Paths;
use browse_relay::vault_resolver::{OpenBaoBinding, OpenBaoSecretResolver};
use rowser_vault::{OpenBaoClient, OpenBaoConfig, RetryPolicy, VaultAuditEvent, VaultAuditReason};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const TOKEN: &str = "fake-openbao-token-loopback-only";
const CANARY: &str = "CANARY-openbao-resolved-value";
const ENV_CANARY: &str = "CANARY-env-must-never-be-read";
const BODY_CANARY: &str = "CANARY-in-openbao-error-body";
const ORIGIN: &str = "https://app.example";
const REF: &str = "vault://team/app/password";

// ---------------------------------------------------------------------------
// fake loopback OpenBao (sequential replies, last one repeats)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Reply {
    status: u16,
    body: String,
}

struct FakeVault {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl FakeVault {
    async fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let task = tokio::spawn(async move {
            let mut index = 0usize;
            loop {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            buffer.extend_from_slice(&chunk[..read]);
                            if buffer.windows(4).any(|window| window == b"\r\n\r\n") || buffer.len() > 64 * 1024 {
                                break;
                            }
                        }
                    }
                }
                recorded.lock().unwrap().push(String::from_utf8_lossy(&buffer).into_owned());
                let reply = replies.get(index).or_else(|| replies.last()).cloned();
                index += 1;
                if let Some(reply) = reply {
                    let reason = match reply.status {
                        200 => "OK",
                        403 => "Forbidden",
                        404 => "Not Found",
                        503 => "Service Unavailable",
                        _ => "Status",
                    };
                    let response = format!(
                        "HTTP/1.1 {} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        reply.status,
                        reply.body.len(),
                        reply.body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.flush().await;
                }
            }
        });
        Self { url, requests, task }
    }

    fn request_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

impl Drop for FakeVault {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn kv_body(key: &str, value: &str) -> String {
    format!(r#"{{"request_id":"r","data":{{"data":{{"{key}":"{value}"}},"metadata":{{"version":1}}}}}}"#)
}

fn binding(origins: &[&str]) -> OpenBaoBinding {
    OpenBaoBinding::new(REF, REF, "password", origins.iter().copied()).unwrap()
}

fn resolver_for(vault_url: &str, retry: RetryPolicy, bindings: Vec<OpenBaoBinding>) -> OpenBaoSecretResolver {
    let config = OpenBaoConfig::new(vault_url, [vault_url]).unwrap().with_timeout(Duration::from_secs(2)).unwrap().with_retry(retry);
    let client = OpenBaoClient::new(config, rowser_vault::SecretValue::from(TOKEN)).unwrap();
    OpenBaoSecretResolver::new(client, bindings).unwrap()
}

fn fast_retry() -> RetryPolicy {
    RetryPolicy::new(3, Duration::from_millis(10), Duration::from_millis(20)).unwrap()
}

/// Error text plus Debug, with every leak the contract forbids checked out.
fn assert_no_leak(shown: &str, vault_url: &str) {
    for forbidden in [TOKEN, CANARY, BODY_CANARY, vault_url, "127.0.0.1"] {
        assert!(!shown.contains(forbidden), "leaked {forbidden:?} in: {shown}");
    }
}

// ---------------------------------------------------------------------------
// backoff end to end: 503, 503, 200 succeeds; 503 exhaust is unavailable
// ---------------------------------------------------------------------------

#[tokio::test]
async fn vault_unavailable_backoff_end_to_end_with_fake_openbao() {
    let reference = SecretRef::parse(REF).unwrap();

    // Two retryable 503s, then success on the 3rd attempt. Backoffs are
    // 100 ms + 200 ms, so elapsed must cover (most of) their sum.
    let vault = FakeVault::start(vec![
        Reply { status: 503, body: format!("{{\"error\":\"{BODY_CANARY}\"}}") },
        Reply { status: 503, body: "{}".into() },
        Reply { status: 200, body: kv_body("password", CANARY) },
    ])
    .await;
    let retry = RetryPolicy::new(3, Duration::from_millis(100), Duration::from_millis(200)).unwrap();
    let resolver = resolver_for(&vault.url, retry, vec![binding(&[ORIGIN])]);
    let started = Instant::now();
    let resolved = resolver.resolve_in_context(&reference, Some(ORIGIN)).await.unwrap();
    let elapsed = started.elapsed();
    assert_eq!(resolved.value().expose(), CANARY);
    assert_eq!(resolved.origins(), [ORIGIN]);
    assert_eq!(vault.request_count(), 3, "503, 503, 200 must be exactly three attempts");
    assert!(elapsed >= Duration::from_millis(250), "backoff 100+200ms must be waited out, elapsed {elapsed:?}");
    assert!(!format!("{:?}", resolved).contains(CANARY), "ResolvedSecret Debug must stay redacted");

    // Exhaustion: every attempt 503 -> vault_unavailable after exactly the
    // configured attempts, with the same measurable backoff and no leak of
    // token, URL, value or error body in the error text or Debug output.
    let vault = FakeVault::start(vec![Reply { status: 503, body: format!("{{\"error\":\"{BODY_CANARY}\"}}") }]).await;
    let resolver = resolver_for(&vault.url, retry, vec![binding(&[ORIGIN])]);
    let started = Instant::now();
    let error = resolver.resolve(&reference).await.unwrap_err();
    let elapsed = started.elapsed();
    let shown = format!("{error:#} {error:?}");
    assert!(shown.contains("vault_unavailable"), "{shown}");
    assert_no_leak(&shown, &vault.url);
    assert_eq!(vault.request_count(), 3, "exhaustion must stop at max_attempts");
    assert!(elapsed >= Duration::from_millis(250), "exhausted backoff must be waited out, elapsed {elapsed:?}");
    let debug = format!("{:?}", resolver);
    assert_no_leak(&debug, &vault.url);
    assert!(!debug.contains("team/app"), "{debug}");
}

// ---------------------------------------------------------------------------
// no env/plaintext fallback: canaries in the environment are never read
// (child process carries the env, edition 2024 has no safe `set_var`)
// ---------------------------------------------------------------------------

const ENV_PROBE: &str = "P5_OPENBAO_ENV_PROBE";
const ENV_NAMES: [&str; 4] = ["OPENBAO_TOKEN", "VAULT_TOKEN", "BROWSER_SECRET_PASSWORD", "OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN"];

fn run_self(test: &str, env: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().expect("the test binary path");
    let mut command = std::process::Command::new(exe);
    command.arg("--exact").arg(test).arg("--nocapture").arg("--test-threads=1").env(ENV_PROBE, "1");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("re-running this test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the env-fallback probe failed:\n{combined}");
    combined
}

#[tokio::test]
async fn vault_unavailable_no_env_or_plaintext_fallback() {
    if std::env::var(ENV_PROBE).is_ok() {
        // Child: the canary env vars are really set in this process. The
        // vault is down (503 exhaust); resolution must fail typed and the
        // canary must appear nowhere in the error.
        for name in ENV_NAMES {
            assert_eq!(std::env::var(name).unwrap_or_default(), ENV_CANARY, "{name} must carry the canary in the child");
        }
        let vault = FakeVault::start(vec![Reply { status: 503, body: "{}".into() }]).await;
        let retry = RetryPolicy::new(2, Duration::from_millis(20), Duration::from_millis(20)).unwrap();
        let resolver = resolver_for(&vault.url, retry, vec![binding(&[ORIGIN])]);
        let reference = SecretRef::parse(REF).unwrap();
        let error = resolver.resolve(&reference).await.unwrap_err();
        let shown = format!("{error:#} {error:?}");
        assert!(shown.contains("vault_unavailable"), "{shown}");
        assert!(!shown.contains(ENV_CANARY), "{shown}");
        assert!(!shown.contains(TOKEN), "{shown}");
        assert_eq!(vault.request_count(), 2);
        println!("P5_OPENBAO_ENV_PROBE_OK");
        return;
    }

    // Parent: spawn this same test with the canary environment attached.
    let env: Vec<(&str, &str)> = ENV_NAMES.iter().map(|name| (*name, ENV_CANARY)).collect();
    let combined = run_self("vault_unavailable_no_env_or_plaintext_fallback", &env);
    assert!(combined.contains("P5_OPENBAO_ENV_PROBE_OK"), "{combined}");
    assert!(!combined.contains(ENV_CANARY), "the canary must not reach any output:\n{combined}");
}

// ---------------------------------------------------------------------------
// typed 403 / 404 / malformed without leak
// ---------------------------------------------------------------------------

#[tokio::test]
async fn vault_resolver_forbidden_notfound_bad_response_typed_without_leak() {
    let reference = SecretRef::parse(REF).unwrap();
    let cases: Vec<(Reply, &str)> = vec![
        (Reply { status: 403, body: format!("{{\"error\":\"{BODY_CANARY}\"}}") }, "vault_forbidden"),
        (Reply { status: 404, body: format!("{{\"error\":\"{BODY_CANARY}\"}}") }, "vault_not_found"),
        (Reply { status: 200, body: format!("not json {BODY_CANARY}") }, "vault_bad_response"),
        (Reply { status: 200, body: format!(r#"{{"data":{{"data":{{"password":42,"note":"{BODY_CANARY}"}}}}}}"#) }, "vault_bad_response"),
    ];
    for (reply, label) in cases {
        let count = {
            let vault = FakeVault::start(vec![reply]).await;
            let resolver = resolver_for(&vault.url, fast_retry(), vec![binding(&[ORIGIN])]);
            let error = resolver.resolve(&reference).await.unwrap_err();
            let shown = format!("{error:#} {error:?}");
            assert!(shown.contains(label), "expected {label} in: {shown}");
            assert_no_leak(&shown, &vault.url);
            assert!(!format!("{:?}", resolver).contains(TOKEN), "resolver Debug must not name the token");
            vault.request_count()
        };
        assert_eq!(count, 1, "non-retryable answers must be read exactly once");
    }
}

// ---------------------------------------------------------------------------
// success: zeroizing secret value, exact bound origins, refusals offline
// ---------------------------------------------------------------------------

#[tokio::test]
async fn vault_resolver_success_returns_zeroizing_secret_and_bound_origins() {
    let vault = FakeVault::start(vec![Reply { status: 200, body: kv_body("password", CANARY) }]).await;
    // Un-normalized input (case + default port) is stored normalized, deduped.
    let resolver = resolver_for(&vault.url, fast_retry(), vec![binding(&["https://App.Example:443", ORIGIN])]);
    assert!(!resolver.supports_capability_context(), "capability context stays unsupported (fail-closed upstream)");

    let reference = SecretRef::parse(REF).unwrap();
    let resolved = resolver.resolve_in_context(&reference, Some(ORIGIN)).await.unwrap();
    assert_eq!(resolved.value().expose(), CANARY);
    assert_eq!(resolved.origins(), [ORIGIN], "origins are exactly the normalized binding set");
    let value_debug = format!("{:?}", resolved.value());
    assert!(value_debug.starts_with("SecretValue([hidden:"), "{value_debug}");
    assert!(!value_debug.contains(CANARY), "{value_debug}");
    assert!(!format!("{:?}", resolved).contains(CANARY), "ResolvedSecret Debug must not print the value");
    assert_eq!(vault.request_count(), 1);

    // Unknown ref: typed refusal, zero network.
    let unknown = SecretRef::parse("vault://team/app/other").unwrap();
    let before = vault.request_count();
    let error = resolver.resolve(&unknown).await.unwrap_err();
    assert!(format!("{error:#}").contains("vault_not_found"), "{error:#}");
    assert_eq!(vault.request_count(), before, "an unbound ref must not touch the network");

    // Frame origin outside the binding: typed refusal, zero network, and a
    // userinfo-bearing origin is refused without echoing it.
    let error = resolver.resolve_in_context(&reference, Some("https://evil.example")).await.unwrap_err();
    assert!(format!("{error:#}").contains("vault_forbidden"), "{error:#}");
    let error = resolver.resolve_in_context(&reference, Some(&format!("https://user:{BODY_CANARY}@app.example"))).await.unwrap_err();
    let shown = format!("{error:#} {error:?}");
    assert!(shown.contains("vault_forbidden"), "{shown}");
    assert!(!shown.contains(BODY_CANARY), "{shown}");
    assert_eq!(vault.request_count(), before, "an unbound origin must not touch the network");

    // Misconfiguration fails at construction and never echoes its input.
    let empty_origins = OpenBaoBinding::new(REF, REF, "password", Vec::<String>::new()).unwrap_err();
    assert!(format!("{empty_origins:#}").contains("vault_bad_response"), "{empty_origins:#}");
    let bad_origin = OpenBaoBinding::new(REF, REF, "password", [format!("https://user:{BODY_CANARY}@app.example")]).unwrap_err();
    let shown = format!("{bad_origin:#}");
    assert!(shown.contains("vault_bad_response") && !shown.contains(BODY_CANARY), "{shown}");
    let no_bindings = OpenBaoSecretResolver::new(
        OpenBaoClient::new(OpenBaoConfig::new(&vault.url, [&vault.url]).unwrap(), rowser_vault::SecretValue::from(TOKEN)).unwrap(),
        Vec::new(),
    )
    .unwrap_err();
    assert!(format!("{no_bindings:#}").contains("vault_bad_response"), "{no_bindings:#}");
    let duplicate = OpenBaoSecretResolver::new(
        OpenBaoClient::new(OpenBaoConfig::new(&vault.url, [&vault.url]).unwrap(), rowser_vault::SecretValue::from(TOKEN)).unwrap(),
        vec![binding(&[ORIGIN]), binding(&[ORIGIN])],
    )
    .unwrap_err();
    assert!(format!("{duplicate:#}").contains("vault_bad_response"), "{duplicate:#}");
}

// ---------------------------------------------------------------------------
// relay dispatch: stub tool over the resolver, metadata-only audit line
// ---------------------------------------------------------------------------

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A stub fill tool that resolves through the real `OpenBaoSecretResolver`
/// and answers in the blind-fill shape (error text carries only the typed
/// label, never a value).
struct ResolverFill {
    name: &'static str,
    resolver: Arc<OpenBaoSecretResolver>,
}

#[async_trait]
impl Tool for ResolverFill {
    fn spec(&self) -> ToolSpec {
        ToolSpec { name: self.name.to_string(), description: "stub".into(), input_schema: json!({ "type": "object", "properties": {} }), output_schema: None }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        // Like the live fill tool, record the refusal reason structurally at the refusal point
        // (the dispatch never reads error text); the resolver failure here is the vault being down.
        let audit = browse_core::secrets::begin_fill_audit(args.get("tab").and_then(Value::as_i64));
        let reference_text = args.get("secret_ref").and_then(Value::as_str).unwrap_or(REF);
        let reference = match SecretRef::parse(reference_text) {
            Ok(reference) => reference,
            Err(_) => {
                browse_core::secrets::refuse_fill_audit(audit, VaultAuditReason::InvalidRequest);
                return Ok(ToolOutput::error("could not resolve vault secret: vault_bad_response, so nothing was filled"));
            }
        };
        match self.resolver.resolve_in_context(&reference, Some(ORIGIN)).await {
            Ok(resolved) => {
                browse_core::secrets::finish_fill_audit(audit, None);
                Ok(ToolOutput::text(format!("[hidden: {} characters]", resolved.value().chars())))
            }
            Err(error) => {
                browse_core::secrets::refuse_fill_audit(audit, VaultAuditReason::VaultUnavailable);
                Ok(ToolOutput::error(format!("{error:#}")))
            }
        }
    }
}

fn output_text(output: &ToolOutput) -> String {
    output
        .content
        .iter()
        .filter_map(|content| match content {
            Content::Text { text } => Some(text.as_str()),
            Content::Image { .. } => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[tokio::test]
async fn vault_unavailable_relay_dispatch_audit_metadata_only() {
    // Vault down for every attempt (503 exhaust, 2 tries per resolve).
    let vault = FakeVault::start(vec![Reply { status: 503, body: format!("{{\"error\":\"{BODY_CANARY}\"}}") }]).await;
    let retry = RetryPolicy::new(2, Duration::from_millis(20), Duration::from_millis(20)).unwrap();
    let resolver = Arc::new(resolver_for(&vault.url, retry, vec![binding(&[ORIGIN])]));

    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let scratch = Scratch(std::env::temp_dir().join(format!("browse-vault-unavailable-{}-{nanos}", std::process::id())));
    let paths = Paths::rooted(scratch.0.join("browse"));
    let tools: Vec<Arc<dyn Tool>> =
        vec![Arc::new(ResolverFill { name: "fill_secret", resolver: resolver.clone() }), Arc::new(ResolverFill { name: "vault_fill", resolver })];
    let options = browse_relay::ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..Default::default() };
    let handle = browse_relay::start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();

    let log_path = scratch.0.join("relay.log");
    browse_relay::log::set_path(log_path.clone());

    for name in ["fill_secret", "vault_fill"] {
        let output = browse_relay::call_tool(
            &relay,
            ToolCallRequest { name: name.to_string(), arguments: json!({ "tab": 7, "secret_ref": REF, "selector": "#pw" }) },
            None,
        )
        .await
        .expect("the dispatch returns a tool output");
        assert!(output.is_error, "{name}: {output:?}");
        let text = output_text(&output);
        assert!(text.contains("vault_unavailable"), "{name}: {text}");
        assert_no_leak(&text, &vault.url);
    }
    assert_eq!(vault.request_count(), 4, "two resolves x two attempts (backoff exhausted each time)");

    // The direct helper path (closed VaultAuditRecord -> relay_vault_outcome).
    relay_vault_outcome(VaultAuditEvent::FillRefused, Some(7), &VaultAuditContext::default(), Some(VaultAuditReason::VaultUnavailable));

    handle.stop();
    let _ = tokio::time::timeout(Duration::from_secs(10), handle.wait()).await;

    let logged = std::fs::read_to_string(&log_path).unwrap();
    let audit_lines: Vec<&str> = logged.lines().filter(|line| line.contains("vault_audit")).collect();
    assert_eq!(audit_lines.len(), 3, "fill_secret + vault_fill dispatch lines + helper line:\n{logged}");
    for line in &audit_lines {
        assert!(line.contains("event=vault.fill_refused"), "{line}");
        assert!(line.contains("reason=vault_unavailable"), "{line}");
        assert_no_leak(line, &vault.url);
        assert!(!line.contains("vault://"), "no secret ref reaches an audit line: {line}");
    }
}
