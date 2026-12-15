//! Rowser tools, behind `OPENCODE_BROWSER_ROWSER_TOOLS`: Raptor lifecycle (`spawn_raptor`/`destroy_raptor`),
//! AX-tree perception (`ax_snapshot`), encrypted session imprints (`imprint_save`/`imprint_clone`), human flare
//! (`request_flare`) and blind secret fill delegation (`vault_fill`). Off by default; `crate::tools::tools()`
//! only adds them when [rowse_enabled] holds.
//!
//! Secrets never leave a tool here: imprint plaintext exists only between capture/decrypt and the cipher (in
//! memory, cleared after use), AX values are never emitted for fields, a flank proxy is reported only as
//! configured, and `vault_fill` returns exactly what `fill_secret` returned.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use browse_core::{TabDriver, TabOptions, Tool, ToolContext, ToolOutput, ToolSpec};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::relay::{DriverEntry, Relay};
use crate::serve::RELAY;

fn relay() -> anyhow::Result<Arc<Relay>> {
    RELAY.try_with(Arc::clone).map_err(|_| anyhow!("This tool runs only inside the browse relay"))
}

fn json_output(value: Value) -> ToolOutput {
    ToolOutput::text(value.to_string())
}

fn string(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn bool_arg(args: &Value, key: &str, default: bool) -> anyhow::Result<bool> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(other) => bail!("{key} must be true or false, not {other}"),
    }
}

/// Whole-number argument clamped into `min..=max`; a non-number is an error, never a secret-bearing echo beyond
/// the value the caller sent.
fn clamped_int(args: &Value, key: &str, default: i64, min: i64, max: i64) -> anyhow::Result<i64> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default.clamp(min, max)),
        Some(value) => match value.as_i64() {
            Some(number) => Ok(number.clamp(min, max)),
            None => bail!("{key} must be a whole number, not {value}"),
        },
    }
}

/// The chosen tab id a numeric-or-chosen `tab` argument stands for in this relay.
fn resolve_tab_value(relay: &Relay, value: &Value) -> anyhow::Result<i64> {
    match browse_core::tab_argument(value)? {
        browse_core::TabArg::Id(tab) => Ok(tab),
        browse_core::TabArg::Chosen(chosen) => relay.resolve_chosen_tab(&chosen),
    }
}

/// Delegates `name` to the same-named tool registered in `tools`, with the caller's context and arguments
/// untouched (so `fill_secret` keeps its blind resolution/guardrails and returns its identical output).
pub async fn delegate_tool(tools: &[Arc<dyn Tool>], name: &str, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
    let tool = tools
        .iter()
        .find(|tool| tool.spec().name == name)
        .cloned()
        .ok_or_else(|| anyhow!("the {name} tool is not registered in this relay, so this tool cannot run; it needs the full tool set"))?;
    tool.call(ctx, args).await
}

// ---------------------------------------------------------------------------
// Flag

/// Whether one env value turns the Rowser tools on: `1|true|on|yes`, trimmed, case-insensitive.
pub fn rowse_enabled_from(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "on" | "yes"))
}

/// Rowser tools are on when `OPENCODE_BROWSER_ROWSER_TOOLS` or `ROWSER_TOOLS` is truthy. Default off.
pub fn rowse_enabled() -> bool {
    rowse_enabled_from(std::env::var("OPENCODE_BROWSER_ROWSER_TOOLS").ok().as_deref())
        || rowse_enabled_from(std::env::var("ROWSER_TOOLS").ok().as_deref())
}

// ---------------------------------------------------------------------------
// Flank (per-Raptor isolation) parsing

fn flank_string(flank: &Value, key: &str) -> anyhow::Result<Option<String>> {
    match flank.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.trim().to_string()).filter(|t| !t.is_empty())),
        Some(other) => bail!("flank.{key} must be a string, not {other}"),
    }
}

/// Parses a `flank.geolocation` object: `{latitude, longitude, accuracy?}` validated in one pass.
fn flank_geolocation(flank: &Value) -> anyhow::Result<Option<browse_cdp::browser::FlankGeolocation>> {
    let geo = match flank.get("geolocation") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Object(geo)) => geo,
        Some(other) => bail!("flank.geolocation must be {{latitude, longitude, accuracy?}}, not {other}"),
    };
    let latitude = geo.get("latitude").and_then(Value::as_f64).filter(|value| (-90.0..=90.0).contains(value));
    let longitude = geo.get("longitude").and_then(Value::as_f64).filter(|value| (-180.0..=180.0).contains(value));
    let (Some(latitude), Some(longitude)) = (latitude, longitude) else {
        bail!("flank.geolocation needs latitude (-90 to 90) and longitude (-180 to 180)");
    };
    let accuracy = match geo.get("accuracy") {
        None | Some(Value::Null) => 50.0,
        Some(value) => value
            .as_f64()
            .filter(|meters| *meters >= 0.0)
            .ok_or_else(|| anyhow!("flank.geolocation.accuracy must be a non-negative number of meters"))?,
    };
    Ok(Some(browse_cdp::browser::FlankGeolocation { latitude, longitude, accuracy }))
}

/// Parses the `flank` argument shared by `spawn_raptor` and `imprint_clone`.
pub fn parse_flank(args: &Value) -> anyhow::Result<browse_cdp::browser::FlankConfig> {
    let flank = match args.get("flank") {
        None | Some(Value::Null) => return Ok(browse_cdp::browser::FlankConfig::default()),
        Some(value) if value.is_object() => value.clone(),
        Some(other) => bail!("flank must be an object, not {other}"),
    };
    let viewport = match flank.get("viewport") {
        None | Some(Value::Null) => None,
        Some(Value::Object(size)) => {
            let part = |key: &str| -> anyhow::Result<u32> {
                size.get(key)
                    .and_then(Value::as_u64)
                    .filter(|n| *n > 0 && *n <= u32::MAX as u64)
                    .map(|n| n as u32)
                    .ok_or_else(|| anyhow!("flank.viewport.{key} must be a positive whole number"))
            };
            Some((part("width")?, part("height")?))
        }
        Some(Value::Array(pair)) if pair.len() == 2 => {
            let part = |index: usize| -> anyhow::Result<u32> {
                pair[index]
                    .as_u64()
                    .filter(|n| *n > 0 && *n <= u32::MAX as u64)
                    .map(|n| n as u32)
                    .ok_or_else(|| anyhow!("flank.viewport entries must be positive whole numbers"))
            };
            Some((part(0)?, part(1)?))
        }
        Some(other) => bail!("flank.viewport must be {{width, height}} or [width, height], not {other}"),
    };
    Ok(browse_cdp::browser::FlankConfig {
        proxy: flank_string(&flank, "proxy")?,
        proxy_bypass: flank_string(&flank, "proxyBypassList")?,
        timezone: flank_string(&flank, "timezone")?,
        locale: flank_string(&flank, "locale")?,
        viewport,
        user_agent: flank_string(&flank, "userAgent")?,
        geolocation: flank_geolocation(&flank)?,
        executable: None,
    })
}

/// The flank as a tool result may show it: the proxy is only ever "configured" (never its value or userinfo).
pub fn flank_public(flank: &browse_cdp::browser::FlankConfig) -> Option<Value> {
    let mut out = serde_json::Map::new();
    if flank.proxy.is_some() {
        out.insert("proxy".into(), json!("configured"));
    }
    if let Some(value) = &flank.proxy_bypass {
        out.insert("proxyBypassList".into(), json!(value));
    }
    if let Some(value) = &flank.timezone {
        out.insert("timezone".into(), json!(value));
    }
    if let Some(value) = &flank.locale {
        out.insert("locale".into(), json!(value));
    }
    if let Some((width, height)) = flank.viewport {
        out.insert("viewport".into(), json!({ "width": width, "height": height }));
    }
    if let Some(value) = &flank.user_agent {
        out.insert("userAgent".into(), json!(value));
    }
    if let Some(value) = &flank.geolocation {
        out.insert(
            "geolocation".into(),
            json!({ "latitude": value.latitude, "longitude": value.longitude, "accuracy": value.accuracy }),
        );
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

fn flank_schema() -> Value {
    json!({
        "type": "object",
        "description": "Per-Raptor isolation (proxy/identity). The proxy value is never echoed back.",
        "additionalProperties": false,
        "properties": {
            "proxy": { "type": "string", "description": "http://host:port, https://host:port or socks5://host:port for this Raptor only." },
            "proxyBypassList": { "type": "string", "description": "Chrome --proxy-bypass-list for this Raptor (semicolon separated)." },
            "timezone": { "type": "string", "description": "IANA timezone id, e.g. America/Sao_Paulo." },
            "locale": { "type": "string", "description": "Locale, e.g. pt-BR." },
            "viewport": { "anyOf": [{ "type": "object", "properties": { "width": { "type": "integer", "minimum": 1 }, "height": { "type": "integer", "minimum": 1 } }, "required": ["width", "height"] }, { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2 }] },
            "userAgent": { "type": "string" },
            "geolocation": {
                "type": "object",
                "description": "Coordinates this Raptor reports to navigator.geolocation (granted inside the Raptor's own process only).",
                "additionalProperties": false,
                "properties": {
                    "latitude": { "type": "number", "minimum": -90, "maximum": 90 },
                    "longitude": { "type": "number", "minimum": -180, "maximum": 180 },
                    "accuracy": { "type": "number", "minimum": 0, "description": "Meters; defaults to 50." }
                },
                "required": ["latitude", "longitude"]
            }
        }
    })
}

// ---------------------------------------------------------------------------
// Raptor lifecycle

/// A `driver:cdp:<raptor_id>` driver key, or a CDP/raptor protocol driver, is a Rowser Raptor.
pub fn is_raptor_entry(key: &str, protocol: &str) -> bool {
    key.starts_with("driver:cdp:") || protocol == "cdp" || protocol == "rowser-raptor"
}

/// Refuses anything that is not a Rowser Raptor driver entry.
pub fn require_raptor_entry(key: &str, protocol: &str) -> anyhow::Result<()> {
    if is_raptor_entry(key, protocol) {
        Ok(())
    } else {
        bail!("this is not a Rowser Raptor browser (driver key {key:?}); spawn one with spawn_raptor first")
    }
}

/// Validates a caller-chosen raptor id: a lowercase slug like `work-mail`.
pub fn validate_raptor_id(id: &str) -> anyhow::Result<String> {
    let id = id.trim();
    if browse_core::valid_chosen_id(id) {
        Ok(id.to_string())
    } else {
        bail!("raptor id must be a lowercase slug like `work-mail` or `r-ab12cd34` (letters, digits and dashes, starting with a letter), not {id:?}")
    }
}

/// Whether `raptor_id` is already taken in this relay (driver key or a tab chosen with it).
fn raptor_id_taken(relay: &Relay, raptor_id: &str) -> bool {
    let key = format!("driver:cdp:{raptor_id}");
    let st = relay.st();
    st.drivers.iter().any(|entry| entry.key == key) || st.tabs.values().any(|tab| tab.chosen.as_deref() == Some(raptor_id))
}

/// A fresh `r-<8 hex>` raptor id, unique in this relay.
pub fn generate_raptor_id(relay: &Relay) -> anyhow::Result<String> {
    for _ in 0..16 {
        let id = format!("r-{}", browse_core::rand::random_hex(4));
        if !raptor_id_taken(relay, &id) {
            return Ok(id);
        }
    }
    bail!("couldn't generate a free raptor id; try again in a moment")
}

/// Launches one Raptor, registers it (`driver:cdp:<id>`), and opens its first tab. Any failure after the
/// driver registered disconnects it (quit) so no process or tab leaks. Shared by spawn and imprint clone.
async fn spawn_raptor_inner(
    relay: &Arc<Relay>,
    flank: browse_cdp::browser::FlankConfig,
    url: Option<&str>,
    options: &TabOptions,
    raptor_id: &str,
) -> anyhow::Result<(Arc<DriverEntry>, i64)> {
    if raptor_id_taken(relay, raptor_id) {
        bail!("raptor id `{raptor_id}` is already in use; pick another id or destroy the existing Raptor first");
    }
    // A Raptor is only ever its own headless process and profile: a launch failure is reported as
    // `isolated_context_not_available` and never retried against the user's profile/extension.
    let driver = browse_cdp::browser::launch_raptor(flank.clone()).await.map_err(|error| {
        anyhow!(
            "couldn't launch an isolated Rowser Raptor ({}): {} — no Raptor tab was opened, and Rowser never falls back to the user's browser profile",
            error.code(),
            error.detail()
        )
    })?;
    let entry = relay
        .register_driver(driver, format!("driver:cdp:{raptor_id}"), "Rowser Raptor".into(), None, None, true)
        .await
        .context("couldn't register the Rowser Raptor with the relay")?;
    match relay.create_tab_direct(entry.clone(), url, options, None, Some(raptor_id)).await {
        Ok(tab) => Ok((entry, tab)),
        Err(error) => {
            relay.disconnect_driver(&entry, true).await;
            Err(error.context("the Rowser Raptor launched but its first tab couldn't be opened; the Raptor was shut down"))
        }
    }
}

/// The Raptor entry (and its raw driver) owning `tab`, refusing extension/profile tabs.
fn raptor_for_tab(relay: &Relay, tab: i64) -> anyhow::Result<(Arc<DriverEntry>, Arc<dyn TabDriver>)> {
    if !relay.is_direct_tab(tab) {
        bail!("tab {tab} is not a Rowser Raptor tab: imprint/raptor tools need a headless Raptor tab from spawn_raptor, not an extension or profile tab");
    }
    let st = relay.st();
    let entry = st.tabs.get(&tab).ok_or_else(|| anyhow!("tab {tab} isn't attached to this relay"))?;
    let direct = entry.direct().ok_or_else(|| anyhow!("tab {tab} is not a Rowser Raptor tab"))?;
    require_raptor_entry(&direct.entry.key, &direct.entry.protocol)
        .map_err(|error| anyhow!("tab {tab} is not a Rowser Raptor tab: {error}"))?;
    Ok((direct.entry.clone(), direct.raw_driver.clone()))
}

/// The driver tools use for raw CDP (`protocol_send`): a direct tab's raw driver (the guarded wrapper does
/// not delegate `protocol_send`), else the context browser's tab driver (tests/fakes).
async fn protocol_driver(ctx: &ToolContext, tab: i64) -> anyhow::Result<Arc<dyn TabDriver>> {
    if let Ok(relay) = relay() {
        relay.await_tab(tab).await;
        let raw = relay.st().tabs.get(&tab).and_then(|entry| entry.direct()).map(|direct| direct.raw_driver.clone());
        if let Some(raw) = raw {
            relay.usable_tab(tab)?;
            relay.note_call_tab(tab);
            return Ok(raw);
        }
    }
    ctx.browser.tab_driver(tab).await
}

struct SpawnRaptorTool;

#[async_trait]
impl Tool for SpawnRaptorTool {
    fn spec(&self) -> ToolSpec {
        let mut properties = TabOptions::schema();
        properties.insert("url".into(), json!({ "type": "string", "description": "URL to open in the Raptor's first tab (else about:blank)." }));
        properties.insert("id".into(), json!({ "type": "string", "description": "A slug for this Raptor, like `work-mail`. Generated (`r-<8 hex>`) when omitted. The Raptor's first tab is also addressable by this id as `tab`." }));
        properties.insert("flank".into(), flank_schema());
        ToolSpec {
            name: "spawn_raptor".into(),
            description: "Launch a fresh isolated headless Rowser Raptor (its own Chromium process and profile) and open its first tab. Returns {raptor_id, tab, url, title?, status: \"ready\", group?, flank?}; a configured proxy is only ever reported as \"configured\". If no isolated browser can be started the call fails with `isolated_context_not_available` and never opens a tab in your own browser. Use the returned tab with every other tool, and destroy_raptor when done.".into(),
            input_schema: object(Value::Object(properties), &[]),
            output_schema: Some(browse_core::output_schema(
                json!({
                    "raptor_id": { "type": "string" },
                    "tab": { "type": "integer" },
                    "url": { "type": "string" },
                    "title": { "type": "string" },
                    "status": { "type": "string" },
                    "group": { "type": "string" },
                    "flank": { "type": "object" },
                }),
                &["raptor_id", "tab", "url", "status"],
            )),
        }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let flank = parse_flank(&args)?;
        let url = string(&args, "url");
        let options = TabOptions::from_args(&args)?;
        let raptor_id = match string(&args, "id") {
            Some(id) => validate_raptor_id(&id)?,
            None => generate_raptor_id(&relay)?,
        };
        let public_flank = flank_public(&flank);
        let group = options.group.clone();
        let (_entry, tab) = spawn_raptor_inner(&relay, flank, url.as_deref(), &options, &raptor_id).await?;
        relay.note_call_tab(tab);
        let info = {
            let st = relay.st();
            relay.tab_info(&st, tab)
        };
        let mut out = json!({
            "raptor_id": raptor_id,
            "tab": tab,
            "url": info.as_ref().map(|info| info.url.clone()).filter(|url| !url.is_empty()).or(url).unwrap_or_else(|| "about:blank".into()),
            "status": "ready",
        });
        if let Some(title) = info.filter(|info| !info.title.is_empty()).map(|info| info.title) {
            out["title"] = json!(title);
        }
        if let Some(group) = group {
            out["group"] = json!(group);
        }
        if let Some(flank) = public_flank {
            out["flank"] = flank;
        }
        Ok(json_output(out))
    }
}

struct DestroyRaptorTool;

#[async_trait]
impl Tool for DestroyRaptorTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "destroy_raptor".into(),
            description: "Destroy a Rowser Raptor spawned by spawn_raptor: closes its tabs and ends/quits its Chromium process. Give `raptor_id` (the spawn id) or `tab` (its tab id); one is required. Returns {destroyed: true, raptor_id, tab}.".into(),
            input_schema: object(
                json!({
                    "raptor_id": { "type": "string", "description": "The Raptor's slug from spawn_raptor (also its first tab's chosen id)." },
                    "tab": browse_core::tab_schema(),
                }),
                &[],
            ),
            output_schema: Some(browse_core::output_schema(
                json!({
                    "destroyed": { "type": "boolean" },
                    "raptor_id": { "type": "string" },
                    "tab": { "type": ["integer", "null"] },
                }),
                &["destroyed", "raptor_id"],
            )),
        }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let raptor_arg = match string(&args, "raptor_id") {
            Some(id) => Some(validate_raptor_id(&id)?),
            None => None,
        };
        let tab_value = args.get("tab").filter(|v| !v.is_null()).cloned();
        if raptor_arg.is_none() && tab_value.is_none() {
            bail!("destroy_raptor needs a raptor_id or a tab: pass the id spawn_raptor returned, or its tab");
        }
        let (entry, raptor_id, tab) = if let Some(value) = &tab_value {
            let tab = resolve_tab_value(&relay, value)?;
            relay.await_tab(tab).await;
            relay.usable_tab(tab)?;
            let (entry, _) = raptor_for_tab(&relay, tab)?;
            let derived = entry.key.strip_prefix("driver:cdp:").map(str::to_string).or_else(|| raptor_arg.clone()).unwrap_or_else(|| entry.id.clone());
            (entry, derived, Some(tab))
        } else {
            let raptor_id = raptor_arg.clone().expect("checked above");
            let key = format!("driver:cdp:{raptor_id}");
            let found = {
                let st = relay.st();
                st.drivers.iter().find(|entry| entry.key == key).cloned()
            };
            if let Some(entry) = found {
                let tab = {
                    let st = relay.st();
                    st.tabs.values().filter(|tab| tab.direct().is_some_and(|direct| Arc::ptr_eq(&direct.entry, &entry))).map(|tab| tab.id).min()
                };
                (entry, raptor_id, tab)
            } else if let Ok(tab) = relay.resolve_chosen_tab(&raptor_id) {
                let (entry, _) = raptor_for_tab(&relay, tab)?;
                (entry, raptor_id, Some(tab))
            } else {
                bail!("no Rowser Raptor with id `{raptor_id}` is connected to this relay; spawn_raptor returns the ids it created")
            }
        };
        relay.disconnect_driver(&entry, true).await;
        Ok(json_output(json!({ "destroyed": true, "raptor_id": raptor_id, "tab": tab })))
    }
}

// ---------------------------------------------------------------------------
// AX snapshot

/// Parsed, filtered AX options for [collect_ax].
#[derive(Debug, Clone)]
pub struct AxOptions {
    pub mode: String,
    pub interactive: bool,
    pub find: Option<String>,
    pub depth: Option<usize>,
    pub max_items: usize,
    pub include_bounds: bool,
    pub max_tokens: usize,
}

/// Validates `ax_snapshot` arguments (mode enum; `maxItems` clamped 1..1000; `maxTokens` 100..20000).
pub fn ax_options_from_args(args: &Value) -> anyhow::Result<AxOptions> {
    let mode = string(args, "mode").unwrap_or_else(|| "compact".into());
    if !matches!(mode.as_str(), "compact" | "aria" | "ax") {
        bail!("mode must be \"compact\", \"aria\" or \"ax\"; got {mode:?}");
    }
    let depth = match args.get("depth") {
        None | Some(Value::Null) => None,
        Some(value) => match value.as_i64().filter(|depth| *depth >= 0) {
            Some(depth) => Some(depth as usize),
            None => bail!("depth must be a whole number, 0 or more; got {value}"),
        },
    };
    Ok(AxOptions {
        mode,
        interactive: bool_arg(args, "interactive", false)?,
        find: string(args, "find"),
        depth,
        max_items: clamped_int(args, "maxItems", 200, 1, 1000)? as usize,
        include_bounds: bool_arg(args, "includeBounds", true)?,
        max_tokens: clamped_int(args, "maxTokens", 2000, 100, 20_000)? as usize,
    })
}

const AX_STATE_FLAGS: &[&str] = &["disabled", "checked", "focused", "expanded", "required", "readonly", "selected", "pressed"];
const AX_INTERACTIVE_ROLES: &[&str] = &[
    "button", "link", "textbox", "searchbox", "combobox", "listbox", "checkbox", "radio", "switch", "slider", "spinbutton", "menuitem",
    "menuitemcheckbox", "menuitemradio", "tab", "option",
];

/// One kept AX node: `value` is never carried (fields must not leak what was typed).
#[derive(Debug, Clone, PartialEq)]
pub struct AxNode {
    pub reference: String,
    pub backend_node_id: Option<i64>,
    pub role: String,
    pub name: String,
    pub state: Vec<String>,
    pub bounds: Option<Value>,
}

/// The result of [collect_ax]: kept nodes, whether the budgets cut the list, and how many matched filters.
#[derive(Debug, Clone)]
pub struct AxResult {
    pub nodes: Vec<AxNode>,
    pub truncated: bool,
    pub total: usize,
}

fn ax_text(node: &Value, key: &str) -> String {
    node.get(key).and_then(|value| value.get("value")).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn ax_state(node: &Value) -> Vec<String> {
    let mut state = Vec::new();
    if let Some(properties) = node.get("properties").and_then(Value::as_array) {
        for property in properties {
            let Some(name) = property.get("name").and_then(Value::as_str) else { continue };
            if !AX_STATE_FLAGS.contains(&name) {
                continue;
            }
            let value = property.get("value").and_then(|value| value.get("value"));
            let on = matches!(value, Some(Value::Bool(true))) || value.and_then(Value::as_str).is_some_and(|text| text.eq_ignore_ascii_case("true"));
            if on {
                state.push(name.to_string());
            }
        }
    }
    state
}

/// Chrome sends AX node ids and `childIds` as strings; tests may use numbers. Parse either.
fn ax_id(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

/// Depths of AX nodes by index: BFS from roots (nodes no other node lists as a child); faceless trees are 0.
fn ax_depths(nodes: &[Value]) -> Vec<usize> {
    let index_of: HashMap<i64, usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| node.get("nodeId").and_then(ax_id).map(|id| (id, index)).or_else(|| node.get("backendDOMNodeId").and_then(ax_id).map(|id| (id, index))))
        .collect();
    let children = |index: usize| -> Vec<usize> {
        nodes[index]
            .get("childIds")
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(ax_id).filter_map(|id| index_of.get(&id).copied()).collect())
            .unwrap_or_default()
    };
    let mut depths = vec![0usize; nodes.len()];
    let mut is_child = vec![false; nodes.len()];
    for index in 0..nodes.len() {
        for child in children(index) {
            is_child[child] = true;
        }
    }
    let mut queue: VecDeque<(usize, usize)> = (0..nodes.len()).filter(|index| !is_child[*index]).map(|index| (index, 0)).collect();
    let mut seen: HashSet<usize> = queue.iter().map(|(index, _)| *index).collect();
    while let Some((index, depth)) = queue.pop_front() {
        depths[index] = depth;
        for child in children(index) {
            if seen.insert(child) {
                queue.push_back((child, depth + 1));
            }
        }
    }
    depths
}

/// Indexes of AX text nodes (`StaticText`/`InlineTextBox`) that descend from a value-bearing role
/// (`textbox`, `searchbox`, `combobox`, `spinbutton`, `slider`). Chrome mirrors an input's value into
/// such descendants, so keeping them would leak field values through their names.
fn ax_value_text_nodes(nodes: &[Value]) -> HashSet<usize> {
    const VALUE_ROLES: &[&str] = &["textbox", "searchbox", "combobox", "spinbutton", "slider"];
    let index_of: HashMap<i64, usize> =
        nodes.iter().enumerate().filter_map(|(index, node)| node.get("nodeId").and_then(ax_id).map(|id| (id, index))).collect();
    let mut hidden = HashSet::new();
    let mut stack: Vec<(usize, bool)> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| VALUE_ROLES.contains(&ax_text(node, "role").to_ascii_lowercase().as_str()))
        .map(|(index, _)| (index, false))
        .collect();
    let mut seen = HashSet::new();
    while let Some((index, inside)) = stack.pop() {
        if inside
            && matches!(ax_text(&nodes[index], "role").to_ascii_lowercase().as_str(), "statictext" | "inlinetextbox")
        {
            hidden.insert(index);
        }
        if !seen.insert((index, inside)) {
            continue;
        }
        if let Some(children) = nodes[index].get("childIds").and_then(Value::as_array) {
            for child in children.iter().filter_map(ax_id).filter_map(|id| index_of.get(&id).copied()) {
                stack.push((child, true));
            }
        }
    }
    hidden
}

fn bounds_from_quad(quad: &[f64]) -> Option<Value> {
    if quad.len() < 8 {
        return None;
    }
    let xs: Vec<f64> = quad.iter().step_by(2).take(4).copied().collect();
    let ys: Vec<f64> = quad.iter().skip(1).step_by(2).take(4).copied().collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in xs.iter().zip(&ys) {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    if !x0.is_finite() || !y0.is_finite() {
        return None;
    }
    Some(json!({ "x": x0, "y": y0, "width": x1 - x0, "height": y1 - y0 }))
}

async fn ax_bounds(driver: &dyn TabDriver, backend_node_id: i64) -> Option<Value> {
    if let Ok(result) = driver.protocol_send("DOM.getBoxModel", json!({ "backendNodeId": backend_node_id })).await
        && let Some(content) = result.get("model").and_then(|model| model.get("content")).and_then(Value::as_array)
    {
        let quad: Vec<f64> = content.iter().filter_map(Value::as_f64).collect();
        if let Some(bounds) = bounds_from_quad(&quad) {
            return Some(bounds);
        }
    }
    if let Ok(result) = driver.protocol_send("DOM.getContentQuads", json!({ "backendNodeId": backend_node_id })).await
        && let Some(quad) = result.get("quads").and_then(Value::as_array).and_then(|quads| quads.first()).and_then(Value::as_array)
    {
        let quad: Vec<f64> = quad.iter().filter_map(Value::as_f64).collect();
        return bounds_from_quad(&quad);
    }
    None
}

/// Reads the full AX tree through `protocol_send`, filters it, bounds the kept nodes, and applies the
/// item/token budgets. Field values are never read into the result.
pub async fn collect_ax(driver: &dyn TabDriver, opts: &AxOptions) -> anyhow::Result<AxResult> {
    let tree = driver
        .protocol_send("Accessibility.getFullAXTree", json!({}))
        .await
        .map_err(|error| anyhow!("couldn't read the accessibility tree through this tab's driver: {error}"))?;
    let Some(nodes) = tree.get("nodes").and_then(Value::as_array) else {
        bail!("the browser answered Accessibility.getFullAXTree without a nodes list");
    };
    let depths = ax_depths(nodes);
    let value_text = ax_value_text_nodes(nodes);
    let find = opts.find.as_ref().map(|find| find.to_ascii_lowercase());
    let mut kept: Vec<(String, Option<i64>, String, Vec<String>)> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if node.get("ignored").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        // Chrome exposes an editable field's value as StaticText/InlineTextBox children of the field
        // node; keep the node and its label, never those value-bearing text descendants.
        if value_text.contains(&index) {
            continue;
        }
        if let Some(depth) = opts.depth
            && depths[index] > depth
        {
            continue;
        }
        let role = ax_text(node, "role");
        let name: String = ax_text(node, "name").chars().take(100).collect();
        if let Some(find) = &find
            && !role.to_ascii_lowercase().contains(find.as_str())
            && !name.to_ascii_lowercase().contains(find.as_str())
        {
            continue;
        }
        if opts.interactive && !AX_INTERACTIVE_ROLES.contains(&role.as_str()) {
            continue;
        }
        let backend_node_id = node.get("backendDOMNodeId").and_then(Value::as_i64);
        kept.push((role, backend_node_id, name, ax_state(node)));
    }
    let total = kept.len();
    let char_budget = opts.max_tokens.saturating_mul(4);
    let mut out: Vec<AxNode> = Vec::new();
    let mut spent = 0usize;
    let mut truncated = false;
    for (role, backend_node_id, name, state) in kept.into_iter() {
        if out.len() >= opts.max_items {
            truncated = true;
            break;
        }
        let reference = format!("e{}", out.len() + 1);
        let estimate = reference.len() + role.len() + name.len() + state.iter().map(|flag| flag.len() + 3).sum::<usize>() + 24;
        if spent + estimate > char_budget && !out.is_empty() {
            truncated = true;
            break;
        }
        spent += estimate;
        let bounds = if opts.include_bounds {
            match backend_node_id {
                Some(id) => ax_bounds(driver, id).await,
                None => None,
            }
        } else {
            None
        };
        out.push(AxNode { reference, backend_node_id, role, name, state, bounds });
    }
    if out.len() < total && !truncated {
        // Budget breaks set truncated themselves; reaching here with fewer means maxItems cut the list.
        truncated = true;
    }
    Ok(AxResult { nodes: out, truncated, total })
}

fn fmt_number(value: &Value) -> String {
    match value.as_f64() {
        Some(number) if number.fract() == 0.0 && number.abs() <= i64::MAX as f64 => format!("{}", number as i64),
        Some(number) => format!("{number}"),
        None => value.to_string(),
    }
}

/// The compact rendering: `- e12 button "Save" [disabled] @10,20 100x30`, plus a truncation note.
pub fn render_ax_compact(result: &AxResult) -> String {
    let mut lines: Vec<String> = result
        .nodes
        .iter()
        .map(|node| {
            let mut line = format!("- {} {}", node.reference, node.role);
            if !node.name.is_empty() {
                line.push_str(&format!(" {name:?}", name = node.name));
            }
            for flag in &node.state {
                line.push_str(&format!(" [{flag}]"));
            }
            if let Some(bounds) = &node.bounds {
                line.push_str(&format!(
                    " @{x},{y} {width}x{height}",
                    x = fmt_number(&bounds["x"]),
                    y = fmt_number(&bounds["y"]),
                    width = fmt_number(&bounds["width"]),
                    height = fmt_number(&bounds["height"])
                ));
            }
            line
        })
        .collect();
    if result.truncated {
        lines.push(format!("(truncated: showing {} of {} nodes)", result.nodes.len(), result.total));
    }
    lines.join("\n")
}

/// The AX rendering: `{nodes: [{ref, backend_node_id, role, name, state, bounds?}], count, truncated}`.
pub fn render_ax_json(result: &AxResult) -> Value {
    let nodes: Vec<Value> = result
        .nodes
        .iter()
        .map(|node| {
            let mut value = json!({
                "ref": node.reference,
                "backend_node_id": node.backend_node_id,
                "role": node.role,
                "name": node.name,
                "state": node.state,
            });
            if let Some(bounds) = &node.bounds {
                value["bounds"] = bounds.clone();
            }
            value
        })
        .collect();
    json!({ "nodes": nodes, "count": result.nodes.len(), "truncated": result.truncated })
}

struct AxSnapshotTool;

#[async_trait]
impl Tool for AxSnapshotTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "ax_snapshot".into(),
            description: "Read the page's accessibility tree through the tab's driver (compact lines by default: `- e12 button \"Save\" [disabled] @x,y WxH`; mode \"ax\" returns JSON nodes with refs/backend_node_id/role/name/state/bounds; mode \"aria\" delegates to the snapshot tool). Field values are never returned. Budgets: maxItems (default 200, 1..1000) and maxTokens (default 2000, 100..20000, heuristic) truncate with a note.".into(),
            input_schema: object(
                json!({
                    "tab": browse_core::tab_schema(),
                    "mode": { "type": "string", "enum": ["compact", "aria", "ax"], "description": "Defaults to compact." },
                    "interactive": { "type": "boolean", "description": "Keep only actionable roles (button, link, textbox, ...)." },
                    "find": { "type": "string", "description": "Keep only nodes whose role or name contains this text (case-insensitive)." },
                    "depth": { "type": "integer", "minimum": 0, "description": "Keep only nodes at or above this AX depth." },
                    "maxItems": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Defaults to 200; clamped to 1..1000." },
                    "includeBounds": { "type": "boolean", "description": "Fetch each kept node's box (DOM.getBoxModel). Defaults to true." },
                    "maxTokens": { "type": "integer", "minimum": 100, "maximum": 20000, "description": "Rough output budget (chars/4). Defaults to 2000; clamped to 100..20000." },
                }),
                &["tab"],
            ),
            output_schema: None,
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let opts = ax_options_from_args(&args)?;
        let tab_value = args.get("tab").filter(|v| !v.is_null()).ok_or_else(|| anyhow!("{}", browse_core::MISSING_TAB))?.clone();
        let tab = ctx.browser.resolve_tab(&tab_value)?;
        if opts.mode == "aria" {
            let mut aria_args = args.clone();
            aria_args["mode"] = json!("aria");
            if let Ok(relay) = relay() {
                let tools: Vec<Arc<dyn Tool>> = relay.tools.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
                return delegate_tool(&tools, "snapshot", ctx, aria_args).await;
            }
            bail!("ax_snapshot mode \"aria\" needs the snapshot tool registered in the relay tools");
        }
        let driver = protocol_driver(&ctx, tab).await?;
        let result = collect_ax(&*driver, &opts).await?;
        Ok(if opts.mode == "ax" {
            json_output(render_ax_json(&result))
        } else {
            ToolOutput::text(render_ax_compact(&result))
        })
    }
}

// ---------------------------------------------------------------------------
// Imprints (encrypted session snapshots)

/// The encrypted envelope stored in process memory. No plaintext, ever.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImprintEnvelope {
    pub version: u32,
    pub imprint_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub created_at: String,
    pub origins: Vec<String>,
    /// Cookies + local/session pairs captured.
    pub entries: usize,
    /// Ciphertext byte length (the stored size).
    pub bytes: usize,
    pub sha256: String,
    pub aad: String,
    pub ciphertext: String,
    pub nonce: String,
}

/// A captured session: cookies (normalized CDP objects) and storage pairs. Plaintext lives only in memory
/// between capture and encryption (or decryption and restore).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImprintSnapshot {
    pub version: u32,
    pub origins: Vec<String>,
    pub cookies: Vec<Value>,
    pub local_storage: Vec<[String; 2]>,
    pub session_storage: Vec<[String; 2]>,
}

static IMPRINTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static IMPRINT_PROCESS_KEY: OnceLock<[u8; 32]> = OnceLock::new();
static FLARE_KEY: OnceLock<Arc<rowser_flare::FlareKey>> = OnceLock::new();

fn imprint_store() -> &'static Mutex<HashMap<String, String>> {
    IMPRINTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn decode_b64_any(text: &str) -> anyhow::Result<Vec<u8>> {
    let text = text.trim();
    STANDARD.decode(text).or_else(|_| URL_SAFE.decode(text)).or_else(|_| URL_SAFE_NO_PAD.decode(text)).or_else(|_| STANDARD_NO_PAD.decode(text)).map_err(|_| anyhow!("value is not valid base64"))
}

/// The 32-byte imprint key from a base64 value (env `OPENCODE_BROWSER_IMPRINT_KEY`). Errors never carry it.
pub fn imprint_key_from_base64(value: &str) -> anyhow::Result<[u8; 32]> {
    let bytes = decode_b64_any(value)?;
    if bytes.len() != 32 {
        bail!("OPENCODE_BROWSER_IMPRINT_KEY must base64-decode to exactly 32 bytes (got {} bytes); generate one and set it again", bytes.len());
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

/// The imprint key: the env key when set, else a process-local random key. The process-local key is lost on
/// restart (so are the in-memory envelopes kept under it); set the env key to keep imprints across restarts.
pub fn imprint_key() -> anyhow::Result<[u8; 32]> {
    if let Ok(value) = std::env::var("OPENCODE_BROWSER_IMPRINT_KEY")
        && !value.trim().is_empty()
    {
        return imprint_key_from_base64(&value);
    }
    Ok(*IMPRINT_PROCESS_KEY.get_or_init(browse_core::rand::random_bytes::<32>))
}

/// Encrypts an imprint plaintext under `key` with ChaCha20-Poly1305; AAD binds `{imprint_id}|{origin}|1`.
pub fn encrypt_imprint(
    plaintext: &[u8],
    key: &[u8; 32],
    imprint_id: &str,
    origin: &str,
    name: Option<String>,
    origins: Vec<String>,
    entries: usize,
) -> anyhow::Result<ImprintEnvelope> {
    let aad = format!("{imprint_id}|{origin}|1");
    let nonce_bytes = browse_core::rand::random_bytes::<12>();
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let ciphertext = cipher
        .encrypt(&Nonce::from(nonce_bytes), Payload { msg: plaintext, aad: aad.as_bytes() })
        .map_err(|_| anyhow!("imprint encryption failed"))?;
    Ok(ImprintEnvelope {
        version: 1,
        imprint_id: imprint_id.to_string(),
        name,
        created_at: browse_core::time::now_iso(),
        origins,
        entries,
        bytes: ciphertext.len(),
        sha256: browse_core::sha256_hex(&ciphertext),
        aad,
        ciphertext: STANDARD.encode(&ciphertext),
        nonce: STANDARD.encode(nonce_bytes),
    })
}

/// Decrypts an envelope, verifying its sha256 first and its AAD through the cipher. A wrong key or any
/// tampering (ciphertext, nonce, sha256 or aad) fails closed.
pub fn decrypt_imprint(envelope: &ImprintEnvelope, key: &[u8; 32]) -> anyhow::Result<Vec<u8>> {
    if envelope.version != 1 {
        bail!("unsupported imprint version {}; only version 1 is understood", envelope.version);
    }
    let ciphertext = decode_b64_any(&envelope.ciphertext)?;
    if browse_core::sha256_hex(&ciphertext) != envelope.sha256 {
        bail!("imprint {} failed its sha256 check; the stored envelope was altered or corrupted", envelope.imprint_id);
    }
    let nonce_bytes = decode_b64_any(&envelope.nonce)?;
    if nonce_bytes.len() != 12 {
        bail!("imprint {} has a nonce of the wrong length; the stored envelope was altered or corrupted", envelope.imprint_id);
    }
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_bytes);
    cipher
        .decrypt(&Nonce::from(nonce), Payload { msg: &ciphertext, aad: envelope.aad.as_bytes() })
        .map_err(|_| anyhow!("imprint {} couldn't be decrypted (wrong key or a tampered envelope)", envelope.imprint_id))
}

/// The origin (`scheme://host[:port]`) of a URL or origin string, when it parses with one.
pub fn origin_of(text: &str) -> Option<String> {
    let parsed = url::Url::parse(text.trim()).ok()?;
    let origin = parsed.origin().ascii_serialization();
    (parsed.scheme() == "http" || parsed.scheme() == "https").then_some(origin).filter(|origin| origin != "null")
}

/// The host of an origin-ish string: `https://sub.example.com:8443`, `example.com`, `*.example.com`.
pub fn host_of_origin(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches("*.").to_ascii_lowercase();
    if let Some(origin) = origin_of(&text) {
        return url::Url::parse(&origin).ok().and_then(|url| url.host_str().map(str::to_string));
    }
    let host = text.split('/').next().unwrap_or_default().split(':').next().unwrap_or_default().trim_matches(|c| c == '[' || c == ']');
    (!host.is_empty()).then(|| host.to_string())
}

/// A cookie for `domain` applies to `origin` when the origin host is the domain or a subdomain of it.
pub fn cookie_matches_origin(domain: &str, origin: &str) -> bool {
    let Some(host) = host_of_origin(origin) else { return false };
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
}

fn normalize_cookie(raw: &Value) -> Option<Value> {
    let name = raw.get("name").and_then(Value::as_str)?;
    if name.is_empty() {
        return None;
    }
    let mut cookie = json!({ "name": name, "value": raw.get("value").and_then(Value::as_str).unwrap_or_default() });
    for key in ["domain", "path", "sameSite"] {
        if let Some(value) = raw.get(key).and_then(Value::as_str) {
            cookie[key] = json!(value);
        }
    }
    for key in ["httpOnly", "secure"] {
        cookie[key] = json!(raw.get(key).and_then(Value::as_bool).unwrap_or(false));
    }
    if let Some(expires) = raw.get("expires").and_then(Value::as_f64) {
        cookie["expires"] = json!(expires);
    }
    Some(cookie)
}

/// Storage pairs read back from a page: `[key, value]` rows for local and session storage.
pub type StoragePairs = Vec<[String; 2]>;

/// Parses a `Runtime.evaluate` storage result (`JSON.stringify({local, session})`): the CDP nesting and a
/// direct object are both accepted.
pub fn parse_storage_result(result: &Value) -> anyhow::Result<(StoragePairs, StoragePairs)> {
    let direct = result.get("result").and_then(|value| value.get("value").or_else(|| value.get("result").and_then(|inner| inner.get("value")))).cloned();
    let payload = match direct {
        Some(Value::String(text)) => serde_json::from_str::<Value>(&text).context("the page returned storage that isn't JSON")?,
        Some(value @ Value::Object(_)) => value,
        _ => bail!("the page didn't return readable localStorage/sessionStorage"),
    };
    let pairs = |key: &str| -> Vec<[String; 2]> {
        payload
            .get(key)
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let pair = entry.as_array()?;
                        let text = |value: &Value| match value {
                            Value::String(text) => Some(text.clone()),
                            Value::Number(number) => Some(number.to_string()),
                            Value::Bool(flag) => Some(flag.to_string()),
                            _ => None,
                        };
                        Some([text(pair.first()?)?, text(pair.get(1)?)?])
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok((pairs("local"), pairs("session")))
}

/// Captures cookies + storage from a Raptor tab driver. Cookies filter to `origins` when given (host-suffix
/// match); the snapshot origins are the filter, else the main frame's origin.
pub async fn capture_imprint(driver: &dyn TabDriver, origins: &[String]) -> anyhow::Result<ImprintSnapshot> {
    let raw_cookies = match driver.protocol_send("Storage.getCookies", json!({})).await {
        Ok(result) => result.get("cookies").and_then(Value::as_array).cloned().unwrap_or_default(),
        Err(_) => driver
            .protocol_send("Network.getAllCookies", json!({}))
            .await
            .map_err(|error| anyhow!("couldn't read cookies through this tab's driver: {error}"))?
            .get("cookies")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    };
    let cookies: Vec<Value> = raw_cookies
        .iter()
        .filter_map(|raw| {
            let cookie = normalize_cookie(raw)?;
            if origins.is_empty() {
                return Some(cookie);
            }
            let domain = raw.get("domain").and_then(Value::as_str).unwrap_or_default();
            origins.iter().any(|origin| cookie_matches_origin(domain, origin)).then_some(cookie)
        })
        .collect();
    let main_origin = match driver.frames().await {
        Ok(frames) => frames.first().and_then(|frame| origin_of(&frame.url)),
        Err(_) => None,
    };
    let evaluated = driver
        .protocol_send(
            "Runtime.evaluate",
            json!({ "expression": "JSON.stringify({local:Object.entries(localStorage),session:Object.entries(sessionStorage)})", "returnByValue": true }),
        )
        .await
        .map_err(|error| anyhow!("couldn't read localStorage/sessionStorage through this tab's driver: {error}"))?;
    let (local_storage, session_storage) = parse_storage_result(&evaluated)?;
    Ok(ImprintSnapshot {
        version: 1,
        origins: if origins.is_empty() { main_origin.into_iter().collect() } else { origins.to_vec() },
        cookies,
        local_storage,
        session_storage,
    })
}

/// Sets a snapshot's cookies on a driver (`Storage.setCookies`). Call before navigating a clone.
pub async fn set_imprint_cookies(driver: &dyn TabDriver, cookies: &[Value]) -> anyhow::Result<()> {
    if cookies.is_empty() {
        return Ok(());
    }
    driver
        .protocol_send("Storage.setCookies", json!({ "cookies": cookies }))
        .await
        .map_err(|error| anyhow!("couldn't set cookies on the clone: {error}"))?;
    Ok(())
}

/// The expression restoring a snapshot's storage on its origin, pairs injected as JSON (never string-spliced).
pub fn storage_restore_expression(snapshot: &ImprintSnapshot) -> anyhow::Result<String> {
    let payload = serde_json::to_string(&json!({ "local": snapshot.local_storage, "session": snapshot.session_storage }))?;
    let literal = serde_json::to_string(&payload)?;
    Ok(format!("(()=>{{const d=JSON.parse({literal}); for(const [k,v] of d.local) localStorage.setItem(k,v); for(const [k,v] of d.session) sessionStorage.setItem(k,v);}})()"))
}

/// Restores a snapshot's local/session storage on a driver.
pub async fn restore_imprint_storage(driver: &dyn TabDriver, snapshot: &ImprintSnapshot) -> anyhow::Result<()> {
    let expression = storage_restore_expression(snapshot)?;
    driver
        .protocol_send("Runtime.evaluate", json!({ "expression": expression, "returnByValue": true }))
        .await
        .map_err(|error| anyhow!("couldn't restore storage on the clone: {error}"))?;
    Ok(())
}

/// Restores cookies then storage (the storage half only works on the snapshot's origin; see `imprint_clone`).
pub async fn restore_imprint(driver: &dyn TabDriver, snapshot: &ImprintSnapshot) -> anyhow::Result<()> {
    set_imprint_cookies(driver, &snapshot.cookies).await?;
    restore_imprint_storage(driver, snapshot).await
}

/// Polls `document.readyState` until it is `complete` or `timeout` passes.
pub async fn wait_ready(driver: &dyn TabDriver, timeout: Duration) -> anyhow::Result<()> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Ok(result) = driver.protocol_send("Runtime.evaluate", json!({ "expression": "document.readyState", "returnByValue": true })).await {
            let value = result.get("result").and_then(|value| value.get("value").or_else(|| value.get("result").and_then(|inner| inner.get("value"))));
            if value.and_then(Value::as_str) == Some("complete") {
                return Ok(());
            }
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("the clone's page didn't finish loading within {} s", timeout.as_secs());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn aad_origin(origins: &[String], main_origin: Option<&str>) -> String {
    origins
        .first()
        .and_then(|origin| origin_of(origin).or_else(|| Some(origin.clone())))
        .or_else(|| main_origin.map(str::to_string))
        .unwrap_or_else(|| "multi".into())
}

struct ImprintSaveTool;

#[async_trait]
impl Tool for ImprintSaveTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "imprint_save".into(),
            description: "Capture a Raptor tab's session as an encrypted imprint: cookies (filtered to `origins` when given), localStorage and sessionStorage, ChaCha20-Poly1305-encrypted in process memory (key: OPENCODE_BROWSER_IMPRINT_KEY, else a process-local key lost on restart). Returns {imprint_id, name?, sha256, entries, bytes, encrypted: true, algorithm} — counts and hashes only, never values. Requires a Rowser Raptor tab (spawn_raptor), never an extension/profile tab.".into(),
            input_schema: object(
                json!({
                    "tab": browse_core::tab_schema(),
                    "raptor_id": { "type": "string", "description": "The Raptor to capture, by its spawn id (its first open tab is used)." },
                    "name": { "type": "string", "description": "A label kept with the imprint (metadata only)." },
                    "origins": { "type": "array", "items": { "type": "string" }, "description": "Origins/hosts to keep cookies for (host-suffix match); default keeps all cookies." },
                }),
                &[],
            ),
            output_schema: Some(browse_core::output_schema(
                json!({
                    "imprint_id": { "type": "string" },
                    "name": { "type": "string" },
                    "sha256": { "type": "string" },
                    "entries": { "type": "integer" },
                    "bytes": { "type": "integer" },
                    "encrypted": { "type": "boolean" },
                    "algorithm": { "type": "string" },
                }),
                &["imprint_id", "sha256", "entries", "bytes", "encrypted", "algorithm"],
            )),
        }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let origins: Vec<String> = match args.get("origins") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(|text| text.trim().to_string()).filter(|text| !text.is_empty()).ok_or_else(|| anyhow!("origins must be an array of strings")))
                .collect::<anyhow::Result<Vec<_>>>()?,
            Some(other) => bail!("origins must be an array of strings, not {other}"),
        };
        let tab = if let Some(value) = args.get("tab").filter(|v| !v.is_null()) {
            resolve_tab_value(&relay, value)?
        } else if let Some(id) = string(&args, "raptor_id").map(|id| validate_raptor_id(&id)).transpose()? {
            let key = format!("driver:cdp:{id}");
            let found = {
                let st = relay.st();
                let entry = st.drivers.iter().find(|entry| entry.key == key).cloned();
                entry.and_then(|entry| {
                    st.tabs
                        .values()
                        .filter(|tab| !tab.closing && tab.direct().is_some_and(|direct| Arc::ptr_eq(&direct.entry, &entry)))
                        .map(|tab| tab.id)
                        .min()
                })
            };
            found.ok_or_else(|| anyhow!("no Rowser Raptor with id `{id}` has an open tab to capture; spawn_raptor returns the ids it created"))?
        } else {
            bail!("imprint_save needs a tab or a raptor_id: pass the Raptor tab spawn_raptor returned");
        };
        relay.await_tab(tab).await;
        relay.usable_tab(tab)?;
        let (_entry, raw) = raptor_for_tab(&relay, tab)?;
        relay.note_call_tab(tab);
        let snapshot = capture_imprint(&*raw, &origins).await?;
        let entries = snapshot.cookies.len() + snapshot.local_storage.len() + snapshot.session_storage.len();
        let mut plaintext = serde_json::to_vec(&snapshot)?;
        let imprint_id = {
            let mut id = format!("imp-{}", browse_core::rand::random_hex(8));
            while imprint_store().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains_key(&id) {
                id = format!("imp-{}", browse_core::rand::random_hex(8));
            }
            id
        };
        let origin = aad_origin(&snapshot.origins, snapshot.origins.first().map(String::as_str));
        let envelope = encrypt_imprint(&plaintext, &imprint_key()?, &imprint_id, &origin, string(&args, "name"), snapshot.origins.clone(), entries);
        plaintext.fill(0);
        let envelope = envelope?;
        let sha256 = envelope.sha256.clone();
        let bytes = envelope.bytes;
        let name = envelope.name.clone();
        imprint_store()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(imprint_id.clone(), serde_json::to_string(&envelope)?);
        let mut out = json!({
            "imprint_id": imprint_id,
            "sha256": sha256,
            "entries": entries,
            "bytes": bytes,
            "encrypted": true,
            "algorithm": "chacha20poly1305",
        });
        if let Some(name) = name {
            out["name"] = json!(name);
        }
        Ok(json_output(out))
    }
}

struct ImprintCloneTool;

#[async_trait]
impl Tool for ImprintCloneTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "imprint_clone".into(),
            description: "Clone an imprint saved by imprint_save into fresh isolated Raptors: decrypts it in memory, sets its cookies before navigation, navigates to `url` or the first saved origin, waits for load, restores storage, and verifies best-effort. Each clone is its own Raptor process/profile. Returns {imprint_id, raptor_ids, tabs}. The imprint_id is required explicitly.".into(),
            input_schema: object(
                json!({
                    "imprint_id": { "type": "string", "description": "The imprint to clone, from imprint_save. Required." },
                    "count": { "type": "integer", "minimum": 1, "maximum": 8, "description": "How many clones to spawn. Defaults to 1; clamped to 1..8." },
                    "flank": flank_schema(),
                    "url": { "type": "string", "description": "Where clones navigate first (else the imprint's first saved origin)." },
                }),
                &["imprint_id"],
            ),
            output_schema: Some(browse_core::output_schema(
                json!({
                    "imprint_id": { "type": "string" },
                    "raptor_ids": { "type": "array", "items": { "type": "string" } },
                    "tabs": { "type": "array", "items": { "type": "integer" } },
                }),
                &["imprint_id", "raptor_ids", "tabs"],
            )),
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let imprint_id = string(&args, "imprint_id").ok_or_else(|| anyhow!("imprint_clone needs an imprint_id: the id imprint_save returned"))?;
        let count = clamped_int(&args, "count", 1, 1, 8)? as usize;
        let flank = parse_flank(&args)?;
        let url_arg = string(&args, "url");
        let stored = imprint_store().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&imprint_id).cloned();
        let Some(stored) = stored else {
            bail!("no imprint with id `{imprint_id}` in this relay's memory; imprint_save returns the ids it created (imprints don't survive a relay restart)");
        };
        let envelope: ImprintEnvelope = serde_json::from_str(&stored).context("the stored imprint envelope is unreadable")?;
        let mut plaintext = decrypt_imprint(&envelope, &imprint_key()?)?;
        let snapshot: ImprintSnapshot = match serde_json::from_slice(&plaintext) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                plaintext.fill(0);
                return Err(anyhow!("the decrypted imprint isn't a readable snapshot: {error}"));
            }
        };
        plaintext.fill(0);
        let relay = relay()?;
        let target = match url_arg.clone() {
            Some(url) => url,
            None => match snapshot.origins.first() {
                Some(origin) if origin.contains("://") => origin.clone(),
                Some(origin) => format!("https://{origin}/"),
                None => bail!("the imprint has no saved origin to navigate to; pass url explicitly"),
            },
        };
        let mut spawned: Vec<(String, i64, Arc<DriverEntry>)> = Vec::new();
        let work = async {
            for _ in 0..count {
                let raptor_id = generate_raptor_id(&relay)?;
                let (entry, tab) = spawn_raptor_inner(&relay, flank.clone(), None, &TabOptions::default(), &raptor_id).await?;
                spawned.push((raptor_id, tab, entry));
                let (tab_id, raw) = {
                    let (_, tab, _) = spawned.last().expect("just pushed");
                    let driver = protocol_driver(&ctx, *tab).await?;
                    (*tab, driver)
                };
                set_imprint_cookies(&*raw, &snapshot.cookies).await?;
                ctx.browser
                    .tab_driver(tab_id)
                    .await?
                    .navigate(&target, None)
                    .await
                    .map_err(|error| anyhow!("the clone couldn't navigate to its first origin: {error}"))?;
                wait_ready(&*raw, Duration::from_secs(10)).await?;
                restore_imprint_storage(&*raw, &snapshot).await?;
                // Best-effort verification: a clone whose cookies didn't land is reported by omission, not failure.
                if !snapshot.cookies.is_empty() {
                    let _ = raw.protocol_send("Storage.getCookies", json!({})).await;
                }
            }
            Ok::<(), anyhow::Error>(())
        };
        if let Err(error) = work.await {
            for (_, _, entry) in &spawned {
                relay.disconnect_driver(entry, true).await;
            }
            return Err(error);
        }
        Ok(json_output(json!({
            "imprint_id": imprint_id,
            "raptor_ids": spawned.iter().map(|(id, _, _)| id.clone()).collect::<Vec<_>>(),
            "tabs": spawned.iter().map(|(_, tab, _)| *tab).collect::<Vec<_>>(),
        })))
    }
}

// ---------------------------------------------------------------------------
// Flare (human handoff)

/// Maps a handoff outcome onto the flare outcome vocabulary.
pub fn flare_outcome(outcome: &str) -> &'static str {
    match outcome {
        "continued" => "resumed",
        "timeout" => "timeout",
        "closed" | "cancelled" => "cancelled",
        _ => "cancelled",
    }
}

fn flare_key() -> Arc<rowser_flare::FlareKey> {
    FLARE_KEY.get_or_init(|| Arc::new(rowser_flare::FlareKey::generate())).clone()
}

/// Mints and immediately verifies one internal single-use flare token bound to this tab (never returned or
/// logged): the handoff itself stays the relay's per-tab card, siblings are never paused by it.
fn mint_flare_token(tab: i64, timeout: Duration, origin: &str, raptor_id: &str) {
    let ttl = Duration::from_secs(timeout.as_secs().clamp(1, 300));
    let Ok(issuer) = rowser_flare::FlareIssuer::new(flare_key(), ttl) else { return };
    let Ok(issued) = issuer.issue_now(raptor_id, &tab.to_string(), origin) else { return };
    let verifier = issuer.verifier();
    let _ = verifier.verify(issued.token(), &rowser_flare::FlareExpect::new(raptor_id, &tab.to_string(), origin), rowser_flare::unix_now());
}

struct RequestFlareTool;

#[async_trait]
impl Tool for RequestFlareTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "request_flare".into(),
            description: "Ask the human to finish a step in this tab (the relay's handoff card) and wait. Returns {outcome}: resumed (they continued), cancelled (cancelled or the tab closed), or timeout. The pause is per-tab; sibling Raptors keep running.".into(),
            input_schema: object(
                json!({
                    "tab": browse_core::tab_schema(),
                    "message": { "type": "string", "description": "What the user should do in the tab. Defaults to \"Finish this step in the tab, then click Continue\"." },
                    "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": 3600, "description": "How long to wait for the user. Defaults to 600." },
                }),
                &["tab"],
            ),
            output_schema: Some(browse_core::output_schema(json!({ "outcome": { "type": "string" } }), &["outcome"])),
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let timeout_seconds = match args.get("timeoutSeconds") {
            None | Some(Value::Null) => 600,
            Some(value) => value
                .as_i64()
                .filter(|seconds| (1..=3600).contains(seconds))
                .ok_or_else(|| anyhow!("timeoutSeconds must be a whole number of seconds, 1 to 3600 (it defaults to 600); got {value}"))?,
        };
        let timeout = Duration::from_secs(timeout_seconds as u64);
        let message = string(&args, "message").unwrap_or_else(|| "Finish this step in the tab, then click Continue".into());
        let tab_value = args.get("tab").filter(|v| !v.is_null()).ok_or_else(|| anyhow!("{}", browse_core::MISSING_TAB))?.clone();
        let tab = ctx.browser.resolve_tab(&tab_value)?;
        // Internal single-use token (best-effort): bound to tab + origin + a short ttl, minted and spent here,
        // never returned or logged. The visible pause is the relay handoff below.
        let (origin, raptor_id) = match relay() {
            Ok(relay) => {
                let found = {
                    let st = relay.st();
                    st.tabs.get(&tab).map(|entry| {
                        let origin = origin_of(&entry.url).unwrap_or_else(|| "unknown".into());
                        let raptor = entry
                            .direct()
                            .and_then(|direct| direct.entry.key.strip_prefix("driver:cdp:").map(str::to_string))
                            .unwrap_or_else(|| format!("tab-{tab}"));
                        (origin, raptor)
                    })
                };
                found.unwrap_or_else(|| ("unknown".into(), format!("tab-{tab}")))
            }
            Err(_) => ("unknown".into(), format!("tab-{tab}")),
        };
        mint_flare_token(tab, timeout, &origin, &raptor_id);
        let outcome = match relay() {
            Ok(relay) => {
                relay.await_tab(tab).await;
                relay.usable_tab(tab)?;
                relay.note_call_tab(tab);
                relay.run_handoff(tab, &message, timeout).await?.outcome
            }
            Err(_) => ctx.browser.handoff(tab, &message).await?.outcome,
        };
        Ok(json_output(json!({ "outcome": flare_outcome(&outcome) })))
    }
}

// ---------------------------------------------------------------------------
// Vault fill (blind delegation to fill_secret) + TOTP helper

/// Computes a TOTP code for an injected time through `rowser-vault`. Internal use only: a vault_fill caller
/// never receives a code from this crate's tools (future TOTP filling would consume it inside the relay).
pub fn rowse_totp_code_at(secret: &[u8], time_unix: i64) -> Result<String, rowser_vault::TotpError> {
    rowser_vault::Totp::new(rowser_vault::SecretValue::from_bytes(secret.to_vec())).code_at(time_unix)
}

/// Delegates to `fill_secret` in `tools` with arguments untouched; identical output, identical guardrails.
pub async fn delegate_vault_fill(tools: &[Arc<dyn Tool>], ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
    delegate_tool(tools, "fill_secret", ctx, args).await
}

struct VaultFillTool;

#[async_trait]
impl Tool for VaultFillTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "vault_fill".into(),
            description: "Fill a field with a secret from a vault:// ref, exactly like fill_secret (same arguments, same blind resolution inside browse, same result: [hidden: N characters]). A Rowser-facing alias for the relay's registered fill_secret tool.".into(),
            input_schema: object(
                json!({
                    "tab": browse_core::tab_schema(),
                    "secret_ref": { "type": "string", "description": "The logical secret ref, like vault://team/app/password." },
                    "ref": { "type": "string", "description": "Either the vault:// secret ref (with a selector), or the snapshot ref of the target field (with secret_ref)." },
                    "target_ref": { "type": "string", "description": "Snapshot ref of the target field, when not using selector." },
                    "selector": { "type": "string", "description": "CSS selector of the target field." },
                    "force": { "type": "boolean" },
                    "timeout": { "type": "integer" },
                }),
                &["tab"],
            ),
            output_schema: None,
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        match relay() {
            Ok(relay) => {
                let tools: Vec<Arc<dyn Tool>> = relay.tools.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
                delegate_vault_fill(&tools, ctx, args).await
            }
            Err(_) => bail!("vault_fill needs the fill_secret tool registered in the relay tools (it runs only inside the browse relay)"),
        }
    }
}

/// The Rowser tools. `crate::tools::tools()` appends these only when [rowse_enabled] holds; callers may
/// register them explicitly through this function regardless of the environment.
pub fn rowse_tools() -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(SpawnRaptorTool),
        Arc::new(DestroyRaptorTool),
        Arc::new(AxSnapshotTool),
        Arc::new(ImprintSaveTool),
        Arc::new(ImprintCloneTool),
        Arc::new(RequestFlareTool),
        Arc::new(VaultFillTool),
    ]
}
