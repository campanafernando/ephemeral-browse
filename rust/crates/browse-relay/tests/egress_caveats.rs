//! Acceptance caveats of the egress work that need no browser: `flank.proxyRef` with a
//! capability-minting secret resolver fails closed before any launch.
//!
//! A proxy credential has no page frame, tab or field to bind a capability to, so the relay
//! resolves `proxyRef` through `resolve_in_context(reference, Some("https://proxy.invalid"))`
//! only. A capability-minting resolver refuses without a tab/field context, and the relay turns
//! that refusal into a generic error: no Raptor is launched and no resolver-supplied text (which
//! may carry a canary, a capability or a ref) reaches the tool output.
//!
//! Runs under `--test-threads=1` (it owns the process-wide secret resolver slot). No Chrome, no
//! network: the resolver and mint endpoints are loopback listeners that must stay untouched.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::ensure;
use async_trait::async_trait;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::http_resolver::HttpSecretResolver;
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const SCRATCH_LIMIT: Duration = Duration::from_secs(60);

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-egress-caveats-{}-{nanos}", std::process::id()))
}

async fn start_relay(root: &std::path::Path) -> browse_relay::RelayHandle {
    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    start(options, tools).await.expect("the test relay starts")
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

async fn call_err_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match call_tool(relay, ToolCallRequest { name: name.to_string(), arguments }, None).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(output.is_error, "{name} was expected to fail, but it returned: {text}");
            Ok(text)
        }
        Err((_, message)) => Ok(message),
    }
}

async fn ensure_no_drivers(relay: &Arc<Relay>) -> anyhow::Result<()> {
    ensure!(relay.st().drivers.is_empty(), "a refused proxyRef spawn left a driver registered");
    ensure!(relay.st().tabs.is_empty(), "a refused proxyRef spawn left a tab registered");
    Ok(())
}

/// Clears the process-wide resolver slot on drop (success or panic).
struct ResolverGuard;

impl ResolverGuard {
    fn install(resolver: Arc<dyn SecretResolver>) -> Self {
        browse_relay::set_secret_resolver(resolver);
        Self
    }
}

impl Drop for ResolverGuard {
    fn drop(&mut self) {
        browse_relay::clear_secret_resolver();
    }
}

/// A capability-minting resolver with no tab/field context: it records the origin the relay asks
/// for and refuses, with text that must never reach the tool output.
#[derive(Default)]
struct CapabilityMintCanaryResolver {
    seen_origin: Mutex<Option<String>>,
}

#[async_trait]
impl SecretResolver for CapabilityMintCanaryResolver {
    async fn resolve(&self, _reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
        anyhow::bail!("CANARY-resolve-without-context cap:v1.canary.capability")
    }

    fn supports_capability_context(&self) -> bool {
        true
    }

    async fn resolve_in_context(&self, _reference: &SecretRef, frame_origin: Option<&str>) -> anyhow::Result<ResolvedSecret> {
        *self.seen_origin.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = frame_origin.map(str::to_string);
        anyhow::bail!("CANARY-capability-mint-needs-a-tab-and-field ref=cap:v1.canary.capability")
    }
}

/// Asserts a loopback endpoint received no connection: a fail-closed resolve never reaches it.
async fn ensure_no_connection(listener: &TcpListener, what: &str) -> anyhow::Result<()> {
    match tokio::time::timeout(Duration::from_millis(200), listener.accept()).await {
        Err(_) => Ok(()),
        Ok(Ok(_)) => Err(anyhow::anyhow!("{what} received a connection, but the resolve must fail before any network call")),
        Ok(Err(error)) => Err(anyhow::anyhow!("{what} accept failed: {error}")),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proxy_ref_with_a_capability_minting_resolver_fails_closed_before_any_launch() {
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let handle = start_relay(&root).await;
    let relay = handle.relay.clone();

    let resolver_listener = TcpListener::bind("127.0.0.1:0").await.expect("the resolver endpoint binds");
    let resolver_port = resolver_listener.local_addr().expect("the resolver address").port();
    let mint_listener = TcpListener::bind("127.0.0.1:0").await.expect("the mint endpoint binds");
    let mint_port = mint_listener.local_addr().expect("the mint address").port();

    let outcome: Result<anyhow::Result<()>, _> = tokio::time::timeout(SCRATCH_LIMIT, async {
        // 1. The production resolver with capability mint on and no tab/field context bound: it
        //    refuses before any network call, and the relay reports a generic refusal.
        let resolver = HttpSecretResolver::new(format!("http://127.0.0.1:{resolver_port}"), None)
            .expect("the loopback resolver URL is valid")
            .with_capability_mint(format!("http://127.0.0.1:{mint_port}"), None)
            .expect("the loopback mint URL is valid");
        let _guard = ResolverGuard::install(Arc::new(resolver));
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-cap-mint", "flank": { "proxy": "http://127.0.0.1:9", "proxyRef": "vault://test/capability" } }),
        )
        .await?;
        ensure!(error.contains("could not resolve vault://test/capability as a proxy credential"), "{error}");
        ensure!(error.contains("no Raptor was launched"), "{error}");
        ensure!(!error.contains("tab or field context"), "the resolver's internal reason leaked into the tool error: {error}");
        ensure!(!error.contains("cap:v1.canary.capability"), "a capability leaked into the tool error: {error}");
        ensure_no_drivers(&relay).await?;
        ensure_no_connection(&resolver_listener, "the secret resolver endpoint").await?;
        ensure_no_connection(&mint_listener, "the capability mint endpoint").await?;
        drop(_guard);

        // 2. A resolver that mints capabilities and refuses without context: the relay asks in the
        //    proxy origin context, then reports a generic error with no canary/ref from the resolver.
        let canary = Arc::new(CapabilityMintCanaryResolver::default());
        let _guard = ResolverGuard::install(canary.clone());
        let error = call_err_text(
            &relay,
            "spawn_raptor",
            json!({ "id": "r-cap-canary", "flank": { "proxy": "http://127.0.0.1:9", "proxyRef": "vault://test/capability" } }),
        )
        .await?;
        ensure!(error.contains("could not resolve vault://test/capability as a proxy credential"), "{error}");
        ensure!(error.contains("no Raptor was launched"), "{error}");
        ensure!(!error.contains("CANARY"), "the resolver's canary leaked into the tool error: {error}");
        ensure!(!error.contains("cap:v1.canary.capability"), "the resolver's capability ref leaked into the tool error: {error}");
        ensure!(
            canary.seen_origin.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_deref() == Some("https://proxy.invalid"),
            "the proxyRef resolve must run in the proxy origin context"
        );
        ensure_no_drivers(&relay).await?;
        Ok(())
    })
    .await;

    handle.stop();
    handle.wait().await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the capability-mint caveat didn't finish within {} s", SCRATCH_LIMIT.as_secs()),
    }
}
