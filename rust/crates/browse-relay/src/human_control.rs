//! `human_control`: native human takeover of one Rowser Raptor tab, behind the Rowser flag.
//!
//! This is the relay-facing surface of `rowser-stream`: it owns a process-wide
//! [`HumanControl`] plus one loopback [`StreamServer`], scopes every request to a Raptor
//! tab (`driver:cdp:<raptor_id>`), pauses the agent's lease and returns **metadata only**.
//!
//! The capability token is never part of a tool result, audit line, event or error. It is
//! queued for out-of-band delivery and can be taken exactly once through
//! [`take_pending_token`] (panel/notifier/test hook), or announced to an operator webhook
//! configured with `OPENCODE_BROWSER_HUMAN_CONTROL_WEBHOOK` (metadata only, HMAC optional
//! in the crate).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{TabDriver, Tool, ToolContext, ToolOutput, ToolSpec};
use rowser_stream::WebhookNotifier;
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::server::StreamServer;
use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState, LeaseView};
use rowser_stream::token::{IssuedToken, StreamKey, TokenService};
use serde_json::{Value, json};

use crate::relay::Relay;
use crate::rowse::{clamped_int, json_output, object, origin_of, raptor_for_tab, resolve_tab_value, string};

fn relay() -> anyhow::Result<Arc<Relay>> {
    crate::serve::RELAY.try_with(Arc::clone).map_err(|_| anyhow::anyhow!("This tool runs only inside the browse relay"))
}

/// Default pause deadline of a lease; `OPENCODE_BROWSER_HUMAN_CONTROL_PAUSE_TIMEOUT` overrides it (seconds).
const DEFAULT_PAUSE_TIMEOUT_SECS: u64 = 600;
/// Default capability TTL for the first human connection; `timeoutSeconds` overrides it (clamped by the crate).
const DEFAULT_TOKEN_TTL_SECS: i64 = 60;

/// One relay's human-control engine. The `StreamServer` binds lazily on the first takeover.
struct Runtime {
    control: Arc<HumanControl>,
    server: StreamServer,
    /// `ws://127.0.0.1:<port>/` once the loopback listener is serving.
    bound: tokio::sync::Mutex<Option<String>>,
    /// Capability tokens waiting for out-of-band delivery, keyed by challenge. Never logged.
    pending: Mutex<HashMap<String, IssuedToken>>,
    /// Active challenges and the Raptor tab they drive.
    leases: Mutex<HashMap<String, i64>>,
}

static RUNTIMES: OnceLock<Mutex<HashMap<usize, Arc<Runtime>>>> = OnceLock::new();

fn runtimes() -> &'static Mutex<HashMap<usize, Arc<Runtime>>> {
    RUNTIMES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn relay_key(relay: &Arc<Relay>) -> usize {
    Arc::as_ptr(relay) as usize
}

fn stream_error(error: rowser_stream::StreamError) -> anyhow::Error {
    // `StreamError`'s Display is generic and never carries a token, bind or page text.
    anyhow::anyhow!("human control refused the request: {error}")
}

fn pause_timeout() -> Duration {
    let seconds = std::env::var("OPENCODE_BROWSER_HUMAN_CONTROL_PAUSE_TIMEOUT")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_PAUSE_TIMEOUT_SECS)
        .clamp(1, 3600);
    Duration::from_secs(seconds)
}

fn new_runtime() -> Runtime {
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::generate())));
    let control = Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout: pause_timeout(), resume_ttl: Duration::from_secs(120) }));
    if let Ok(url) = std::env::var("OPENCODE_BROWSER_HUMAN_CONTROL_WEBHOOK")
        && let Ok(notifier) = WebhookNotifier::new(url.trim())
    {
        control.set_notifier(Arc::new(notifier));
    }
    Runtime {
        server: StreamServer::new(control.clone()),
        control,
        bound: tokio::sync::Mutex::new(None),
        pending: Mutex::new(HashMap::new()),
        leases: Mutex::new(HashMap::new()),
    }
}

fn runtime_for(relay: &Arc<Relay>) -> Arc<Runtime> {
    let mut map = runtimes().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    map.entry(relay_key(relay)).or_insert_with(|| Arc::new(new_runtime())).clone()
}

fn existing_runtime(relay: &Arc<Relay>) -> Option<Arc<Runtime>> {
    runtimes().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&relay_key(relay)).cloned()
}

impl Runtime {
    async fn ws_url(&self) -> anyhow::Result<String> {
        let mut bound = self.bound.lock().await;
        if let Some(url) = bound.as_ref() {
            return Ok(url.clone());
        }
        let addr = self.server.bind().await.map_err(stream_error)?;
        let url = format!("ws://{addr}/");
        *bound = Some(url.clone());
        Ok(url)
    }

    fn challenge_for_tab(&self, tab: i64) -> Option<String> {
        self.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().find(|(_, leased)| **leased == tab).map(|(challenge, _)| challenge.clone())
    }

    fn tab_for_challenge(&self, challenge_id: &str) -> Option<i64> {
        self.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(challenge_id).copied()
    }
}

/// Takes the pending capability for `challenge_id`, exactly once. Internal panel/notifier/test
/// hook: the value is a credential and must never be printed, logged, audited or put in a tool
/// result. The agent-facing `human_control` tool never returns it.
pub fn take_pending_token(relay: &Arc<Relay>, challenge_id: &str) -> Option<String> {
    let runtime = existing_runtime(relay)?;
    let token = runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(challenge_id)?;
    Some(token.token().to_string())
}

/// Drops a pending capability without delivering it (release/revoke paths).
fn forget_pending(runtime: &Runtime, challenge_id: &str) {
    runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(challenge_id);
}

/// One validated Raptor-tab scope: the caller-supplied ids/origin never override the tab's own.
struct Scope {
    tab: i64,
    raptor_id: String,
    origin: String,
    driver: Arc<dyn TabDriver>,
}

async fn scope_for(relay: &Arc<Relay>, args: &Value) -> anyhow::Result<Scope> {
    let tab_value = args.get("tab").filter(|value| !value.is_null()).ok_or_else(|| anyhow::anyhow!("{}", browse_core::MISSING_TAB))?;
    let tab = resolve_tab_value(relay, tab_value)?;
    relay.await_tab(tab).await;
    relay.usable_tab(tab)?;
    relay.note_call_tab(tab);
    let (entry, driver) = raptor_for_tab(relay, tab)?;
    let raptor_id =
        entry.key.strip_prefix("driver:cdp:").map(str::to_string).ok_or_else(|| anyhow::anyhow!("tab {tab} is not owned by a named Rowser Raptor"))?;
    if let Some(given) = string(args, "raptor_id")
        && given != raptor_id
    {
        anyhow::bail!("raptor_id {given:?} does not match tab {tab}'s Raptor ({raptor_id}); the tab is authoritative");
    }
    let url = {
        let st = relay.st();
        st.tabs.get(&tab).map(|entry| entry.url.clone()).unwrap_or_default()
    };
    let origin = origin_of(&url).ok_or_else(|| anyhow::anyhow!("tab {tab} has no http(s) origin yet ({url}); navigate it to the page before taking over"))?;
    if let Some(given) = string(args, "origin")
        && given != origin
    {
        anyhow::bail!("origin {given:?} does not match tab {tab}'s origin ({origin}); the tab is authoritative");
    }
    Ok(Scope { tab, raptor_id, origin, driver })
}

fn number_field(region: &serde_json::Map<String, Value>, key: &str) -> anyhow::Result<f64> {
    region.get(key).and_then(Value::as_f64).ok_or_else(|| anyhow::anyhow!("region.{key} must be a number"))
}

async fn mapping_for(driver: &Arc<dyn TabDriver>, region: Option<&Value>) -> anyhow::Result<(ViewMapping, &'static str)> {
    let viewport = driver.viewport().await.map_err(|error| anyhow::anyhow!("couldn't read the Raptor viewport: {error}"))?;
    let (crop, mode) = match region {
        None | Some(Value::Null) => (Crop::viewport(viewport.width, viewport.height), "full"),
        Some(Value::Object(region)) => {
            let x = number_field(region, "x")?;
            let y = number_field(region, "y")?;
            let width = number_field(region, "width")?;
            let height = number_field(region, "height")?;
            if width <= 0.0 || height <= 0.0 {
                anyhow::bail!("region.width and region.height must be positive");
            }
            let x = x.clamp(0.0, viewport.width);
            let y = y.clamp(0.0, viewport.height);
            let crop = Crop { x, y, width: width.min(viewport.width - x).max(1.0), height: height.min(viewport.height - y).max(1.0) };
            (crop, "crop")
        }
        Some(other) => anyhow::bail!("region must be an object {{x, y, width, height}}, not {other}"),
    };
    let mut mapping = ViewMapping::new(crop, viewport.width, viewport.height).with_dpr(viewport.device_pixel_ratio);
    mapping.page_zoom = viewport.page_zoom.max(0.1);
    Ok((mapping, mode))
}

fn lease_json(view: &LeaseView, runtime: &Runtime, ws_url: &str, mode: &str, mapping: Option<&ViewMapping>) -> Value {
    let mut value = json!({
        "challenge_id": view.challenge_id,
        "state": view.state.as_str(),
        "raptor_id": view.raptor_id,
        "tab_id": view.tab_id,
        "origin": view.origin,
        "challenge_kind": view.challenge_kind,
        "created_unix": view.created_unix,
        "expires_unix": view.expires_unix,
        "outcome": view.outcome,
        "agent_paused": runtime.control.is_agent_paused_challenge(&view.challenge_id),
        "ws_url": ws_url,
        "view": mode,
        "token_delivery": "out_of_band",
    });
    if let Some(mapping) = mapping {
        value["crop"] = json!({
            "x": mapping.crop.x, "y": mapping.crop.y,
            "width": mapping.crop.width, "height": mapping.crop.height,
        });
        value["viewport"] = json!({ "width": mapping.viewport_width, "height": mapping.viewport_height });
        value["device_pixel_ratio"] = json!(mapping.device_pixel_ratio);
    }
    value
}

fn audit_json(runtime: &Runtime, challenge_id: &str) -> Vec<Value> {
    runtime
        .control
        .audit()
        .into_iter()
        .filter(|record| record.challenge_id == challenge_id)
        .rev()
        .take(20)
        .map(|record| {
            json!({
                "at_unix": record.at_unix,
                "event": record.event,
                "outcome": record.outcome,
            })
        })
        .collect()
}

async fn start_takeover(relay: &Arc<Relay>, args: &Value) -> anyhow::Result<Value> {
    let scope = scope_for(relay, args).await?;
    let runtime = runtime_for(relay);
    let kind = string(args, "challenge_kind").unwrap_or_else(|| "generic".to_string());
    let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);

    let detected = runtime.control.begin_challenge(&scope.raptor_id, &scope.tab.to_string(), &scope.origin, &kind).map_err(stream_error)?;
    let takeover = match runtime.control.take_over(&detected.challenge_id, token_ttl) {
        Ok(takeover) => takeover,
        Err(error) => {
            let _ = runtime.control.release(&detected.challenge_id);
            return Err(stream_error(error));
        }
    };
    let lease = takeover.lease;
    runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), takeover.token);
    runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), scope.tab);

    let prepared = async {
        let ws_url = runtime.ws_url().await?;
        let (mapping, mode) = mapping_for(&scope.driver, args.get("region")).await?;
        if mode == "crop" {
            runtime.server.register_tab_cropped(&lease.challenge_id, scope.driver.clone(), mapping, 70, 10);
        } else {
            runtime.server.register_tab(&lease.challenge_id, scope.driver.clone(), mapping);
        }
        Ok::<_, anyhow::Error>((ws_url, mapping, mode))
    }
    .await;
    let (ws_url, mapping, mode) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            runtime.server.unregister(&lease.challenge_id);
            forget_pending(&runtime, &lease.challenge_id);
            runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&lease.challenge_id);
            let _ = runtime.control.release(&lease.challenge_id);
            return Err(error);
        }
    };
    Ok(lease_json(&lease, &runtime, &ws_url, mode, Some(&mapping)))
}

async fn continue_takeover(relay: &Arc<Relay>, args: &Value) -> anyhow::Result<Value> {
    let scope = scope_for(relay, args).await?;
    let Some(runtime) = existing_runtime(relay) else {
        return start_takeover(relay, args).await;
    };
    let Some(challenge_id) = runtime.challenge_for_tab(scope.tab) else {
        return start_takeover(relay, args).await;
    };
    let view = runtime.control.state(&challenge_id).map_err(stream_error)?;
    if view.state == LeaseState::ChallengeDetected {
        let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);
        let takeover = runtime.control.take_over(&challenge_id, token_ttl).map_err(stream_error)?;
        let lease = takeover.lease;
        runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), takeover.token);
        runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), scope.tab);
        let ws_url = runtime.ws_url().await?;
        let (mapping, mode) = mapping_for(&scope.driver, args.get("region")).await?;
        if mode == "crop" {
            runtime.server.register_tab_cropped(&lease.challenge_id, scope.driver.clone(), mapping, 70, 10);
        } else {
            runtime.server.register_tab(&lease.challenge_id, scope.driver.clone(), mapping);
        }
        return Ok(lease_json(&lease, &runtime, &ws_url, mode, Some(&mapping)));
    }
    let ws_url = runtime.bound.lock().await.clone().unwrap_or_default();
    Ok(lease_json(&view, &runtime, &ws_url, "existing", None))
}

async fn release(relay: &Arc<Relay>, args: &Value) -> anyhow::Result<Value> {
    let runtime = existing_runtime(relay).ok_or_else(|| anyhow::anyhow!("no human control session exists in this relay"))?;
    let challenge_id = resolve_challenge(relay, args, &runtime).await?;
    let view = runtime.control.release(&challenge_id).map_err(stream_error)?;
    runtime.server.unregister(&challenge_id);
    forget_pending(&runtime, &challenge_id);
    runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&challenge_id);
    let ws_url = runtime.bound.lock().await.clone().unwrap_or_default();
    if runtime.server.session_count() == 0 {
        runtime.server.shutdown().await;
        *runtime.bound.lock().await = None;
    }
    Ok(lease_json(&view, &runtime, &ws_url, "released", None))
}

async fn resolve_challenge(relay: &Arc<Relay>, args: &Value, runtime: &Runtime) -> anyhow::Result<String> {
    if let Some(challenge_id) = string(args, "challenge_id") {
        if runtime.tab_for_challenge(&challenge_id).is_none() {
            anyhow::bail!("challenge {challenge_id:?} is not an active human control session in this relay");
        }
        return Ok(challenge_id);
    }
    let tab = match args.get("tab").filter(|value| !value.is_null()) {
        Some(tab_value) => resolve_tab_value(relay, tab_value)?,
        None => anyhow::bail!("pass `challenge_id` or `tab` (the Raptor tab from spawn_raptor)"),
    };
    runtime.challenge_for_tab(tab).ok_or_else(|| anyhow::anyhow!("tab {tab} has no active human control session; request one first"))
}

async fn status(relay: &Arc<Relay>, args: &Value) -> anyhow::Result<Value> {
    let runtime = existing_runtime(relay).ok_or_else(|| anyhow::anyhow!("no human control session exists in this relay"))?;
    let challenges: Vec<String> = if let Some(challenge_id) = string(args, "challenge_id") {
        vec![challenge_id]
    } else if args.get("tab").filter(|value| !value.is_null()).is_some() {
        let tab = resolve_tab_value(relay, &args["tab"])?;
        runtime.challenge_for_tab(tab).into_iter().collect()
    } else {
        runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).keys().cloned().collect()
    };
    if challenges.is_empty() {
        anyhow::bail!("no active human control session matches; request one first");
    }
    let ws_url = runtime.bound.lock().await.clone().unwrap_or_default();
    let mut views = Vec::new();
    for challenge_id in challenges {
        let view = runtime.control.state(&challenge_id).map_err(stream_error)?;
        let mut value = lease_json(&view, &runtime, &ws_url, "status", None);
        value["audit"] = Value::Array(audit_json(&runtime, &challenge_id));
        views.push(value);
    }
    Ok(json!({
        "sessions": runtime.server.session_count(),
        "ws_url": ws_url,
        "challenges": views,
    }))
}

struct HumanControlTool;

#[async_trait]
impl Tool for HumanControlTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "human_control".into(),
            description: "Native human takeover of one Rowser Raptor tab (behind the Rowser flag). `request` opens a lease, pauses the agent and returns metadata {challenge_id, state, raptor_id, tab_id, origin, expires_unix, ws_url, view}; `take_over` continues it; `status` shows state/audit; `release` gives the tab back. The capability token is never returned by this tool: delivery is out-of-band (operator webhook/panel). Only Raptor tabs from spawn_raptor are accepted.".into(),
            input_schema: object(
                json!({
                    "action": { "type": "string", "enum": ["request", "take_over", "release", "status"] },
                    "tab": browse_core::tab_schema(),
                    "raptor_id": { "type": "string", "description": "Optional, must match the tab's Raptor (the tab is authoritative)." },
                    "origin": { "type": "string", "description": "Optional, must match the tab's http(s) origin (the tab is authoritative)." },
                    "challenge_id": { "type": "string", "description": "For take_over/release/status: the lease id returned by request." },
                    "challenge_kind": { "type": "string", "description": "What the human handles: captcha, 2fa, consent, generic (default)." },
                    "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": 300, "description": "TTL of the first human capability (default 60). The lease pause deadline is the engine's." },
                    "region": {
                        "type": "object",
                        "description": "Optional viewport region to stream (server-side crop). Defaults to the full viewport.",
                        "properties": {
                            "x": { "type": "number" }, "y": { "type": "number" },
                            "width": { "type": "number" }, "height": { "type": "number" }
                        },
                        "required": ["x", "y", "width", "height"]
                    }
                }),
                &["action"],
            ),
            // One flexible object for every action: request/take_over/release return one lease (metadata only),
            // status returns {sessions, ws_url, challenges:[lease + audit]}. The capability token is never here.
            output_schema: Some(browse_core::output_schema(
                json!({
                    "challenge_id": { "type": "string" },
                    "state": { "type": "string" },
                    "raptor_id": { "type": "string" },
                    "tab_id": { "type": "string" },
                    "origin": { "type": "string" },
                    "challenge_kind": { "type": "string" },
                    "created_unix": { "type": "integer" },
                    "expires_unix": { "type": "integer" },
                    "outcome": { "type": ["string", "null"] },
                    "agent_paused": { "type": "boolean" },
                    "ws_url": { "type": "string" },
                    "view": { "type": "string" },
                    "token_delivery": { "type": "string", "description": "Always out_of_band: the capability is delivered outside the tool result" },
                    "crop": { "type": "object" },
                    "viewport": { "type": "object" },
                    "device_pixel_ratio": { "type": "number" },
                    "audit": { "type": "array" },
                    "sessions": { "type": "integer" },
                    "challenges": { "type": "array" },
                }),
                &[],
            )),
        }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let action = string(&args, "action").ok_or_else(|| anyhow::anyhow!("action is required: request, take_over, release or status"))?;
        let value = match action.as_str() {
            "request" => start_takeover(&relay, &args).await?,
            "take_over" => continue_takeover(&relay, &args).await?,
            "release" => release(&relay, &args).await?,
            "status" => status(&relay, &args).await?,
            other => anyhow::bail!("unknown action {other:?}; use request, take_over, release or status"),
        };
        Ok(json_output(value))
    }
}

/// The Rowser tools append this one behind the same flag.
pub fn human_control_tool() -> Arc<dyn Tool> {
    Arc::new(HumanControlTool)
}
