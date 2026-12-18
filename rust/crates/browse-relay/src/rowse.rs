//! Rowser tools, selected by the product profile. The `rowser` binary defaults to [BrowserProfile::Rower]
//! (Rowser tools on); legacy aliases (`browse`, `ephemeral-browse`) default to [BrowserProfile::Legacy]
//! (off). An explicit `--profile rowser|legacy`, `ROWSER_PROFILE`/`OPENCODE_BROWSER_PROFILE`, or the boolean
//! `OPENCODE_BROWSER_ROWSER_TOOLS`/`ROWSER_TOOLS` environment variables override the binary name, in that
//! order. The tools cover Raptor lifecycle (`spawn_raptor`/`destroy_raptor`),
//! AX-tree perception (`ax_snapshot`), element actions by AX ref/backend node id (`act`), encrypted session
//! imprints (`imprint_save`/`imprint_clone`), human flare (`request_flare`), blind secret fill delegation
//! (`vault_fill`) and parallel Raptor hunts (`hunt`). `crate::tools::tools()` only adds them when
//! [rowse_enabled] holds.
//!
//! Secrets never leave a tool here: imprint plaintext exists only between capture/decrypt and the cipher (in
//! memory, cleared after use), AX values are never emitted for fields, a flank proxy is reported only as
//! configured, and `vault_fill` returns exactly what `fill_secret` returned.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use async_trait::async_trait;
use browse_core::{
    CallOptions, DriverError, Evaluated, KeyEvent, Modifiers, MouseButton, PointerEvent, Realm, TabDriver, TabOptions, Tool, ToolContext, ToolOutput, ToolSpec,
    World,
};
use futures_util::StreamExt;
use rowser_pack::{
    AdmissionController, AdmissionLimits, AdmissionPermit, BarrierExecutor, FactoryError, Hunt, HuntMode, HuntStatus, HuntTask, LimitedExecutor, PackLimiters,
    PackLimits, PackScheduler, RaptorFactory, RaptorSpec, TaskOutcome, Telemetry,
};
use rowser_raptor::{CancellationToken, RaptorConfig, RaptorHandle, Task, TaskError, TaskExecutor, TaskOutput};
use serde_json::{Value, json};

use crate::relay::{DriverEntry, RaptorProvenance, Relay};
use crate::serve::RELAY;

fn relay() -> anyhow::Result<Arc<Relay>> {
    RELAY.try_with(Arc::clone).map_err(|_| anyhow!("This tool runs only inside the browse relay"))
}

pub(crate) fn json_output(value: Value) -> ToolOutput {
    ToolOutput::text(value.to_string())
}

pub(crate) fn string(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

pub(crate) fn object(properties: Value, required: &[&str]) -> Value {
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
pub(crate) fn clamped_int(args: &Value, key: &str, default: i64, min: i64, max: i64) -> anyhow::Result<i64> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default.clamp(min, max)),
        Some(value) => match value.as_i64() {
            Some(number) => Ok(number.clamp(min, max)),
            None => bail!("{key} must be a whole number, not {value}"),
        },
    }
}

/// The chosen tab id a numeric-or-chosen `tab` argument stands for in this relay.
pub(crate) fn resolve_tab_value(relay: &Relay, value: &Value) -> anyhow::Result<i64> {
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
// Product profile / flag

/// Product tool profile: `rowser` defaults to [BrowserProfile::Rower] (Rowser tools on), while legacy
/// aliases (`browse`, `ephemeral-browse`) and unknown names default to [BrowserProfile::Legacy] (off).
/// Explicit overrides win in order: `--profile rowser|legacy`, `ROWSER_PROFILE`/`OPENCODE_BROWSER_PROFILE`,
/// `OPENCODE_BROWSER_ROWSER_TOOLS`/`ROWSER_TOOLS`, then the binary's argv0 name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrowserProfile {
    Rower,
    Legacy,
}

impl BrowserProfile {
    /// Parses `rowser` or `legacy` (trimmed, case-insensitive); None for anything else.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "rowser" => Some(Self::Rower),
            "legacy" => Some(Self::Legacy),
            _ => None,
        }
    }

    /// The value accepted by `--profile` and [BrowserProfile::parse].
    pub fn name(self) -> &'static str {
        match self {
            Self::Rower => "rowser",
            Self::Legacy => "legacy",
        }
    }

    /// Whether this profile registers the Rowser tools.
    pub fn enabled(self) -> bool {
        matches!(self, Self::Rower)
    }
}

/// The profile implied by a binary's argv0 basename: `rowser` is ON, `browse`/`ephemeral-browse` and any
/// other name (including a test harness binary) are OFF.
pub fn profile_from_argv0(argv0: Option<&str>) -> BrowserProfile {
    let name = argv0.and_then(|arg| arg.rsplit(['/', '\\']).next()).map(|name| name.trim().to_ascii_lowercase()).map(|name| match name.strip_suffix(".exe") {
        Some(stem) => stem.to_owned(),
        None => name,
    });
    match name.as_deref() {
        Some("rowser") => BrowserProfile::Rower,
        _ => BrowserProfile::Legacy,
    }
}

/// Resolves an effective profile with precedence: explicit CLI `--profile` > `ROWSER_PROFILE` /
/// `OPENCODE_BROWSER_PROFILE` > `OPENCODE_BROWSER_ROWSER_TOOLS` / `ROWSER_TOOLS` booleans > argv0 binary
/// name (`rowser` ON; legacy aliases and unknown names OFF).
pub fn resolve_profile(
    cli: Option<&str>,
    env_profile: Option<&str>,
    env_tools: Option<&str>,
    alias_tools: Option<&str>,
    argv0: Option<&str>,
) -> BrowserProfile {
    if let Some(profile) = cli.and_then(BrowserProfile::parse) {
        return profile;
    }
    if let Some(profile) = env_profile.and_then(BrowserProfile::parse) {
        return profile;
    }
    let open = env_tools.map(|value| rowse_enabled_from(Some(value)));
    let alias = alias_tools.map(|value| rowse_enabled_from(Some(value)));
    if open == Some(true) || alias == Some(true) {
        return BrowserProfile::Rower;
    }
    if open.is_some() || alias.is_some() {
        return BrowserProfile::Legacy;
    }
    profile_from_argv0(argv0)
}

static PROFILE_OVERRIDE: AtomicU8 = AtomicU8::new(0);

/// Sets the process-wide profile parsed from the CLI (`--profile`) before tools are registered. None clears it.
pub fn set_profile_override(profile: Option<BrowserProfile>) {
    let code = match profile {
        None => 0,
        Some(BrowserProfile::Rower) => 1,
        Some(BrowserProfile::Legacy) => 2,
    };
    PROFILE_OVERRIDE.store(code, Ordering::SeqCst);
}

fn profile_override() -> Option<BrowserProfile> {
    match PROFILE_OVERRIDE.load(Ordering::SeqCst) {
        1 => Some(BrowserProfile::Rower),
        2 => Some(BrowserProfile::Legacy),
        _ => None,
    }
}

fn env_profile() -> Option<String> {
    ["ROWSER_PROFILE", "OPENCODE_BROWSER_PROFILE"].into_iter().find_map(|name| std::env::var(name).ok())
}

/// The effective profile for a process started with `argv0`, from the current environment (ignoring this
/// process's CLI override, which a spawned relay receives explicitly through `--profile`).
pub fn profile_for_binary(argv0: Option<&str>) -> BrowserProfile {
    resolve_profile(
        None,
        env_profile().as_deref(),
        std::env::var("OPENCODE_BROWSER_ROWSER_TOOLS").ok().as_deref(),
        std::env::var("ROWSER_TOOLS").ok().as_deref(),
        argv0,
    )
}

/// Whether one env value turns the Rowser tools on: `1|true|on|yes`, trimmed, case-insensitive.
pub fn rowse_enabled_from(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "on" | "yes"))
}

/// The current process's effective profile: CLI `--profile` override, then env, then argv0 binary name
/// (`rowser` ON; `browse`/`ephemeral-browse` OFF), then legacy OFF.
pub fn profile() -> BrowserProfile {
    if let Some(profile) = profile_override() {
        return profile;
    }
    let argv0 = std::env::args_os().next().map(|arg| arg.to_string_lossy().into_owned());
    profile_for_binary(argv0.as_deref())
}

/// Rowser tools are on when the effective profile is [BrowserProfile::Rower].
pub fn rowse_enabled() -> bool {
    profile().enabled()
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
        Some(value) => {
            value.as_f64().filter(|meters| *meters >= 0.0).ok_or_else(|| anyhow!("flank.geolocation.accuracy must be a non-negative number of meters"))?
        }
    };
    Ok(Some(browse_cdp::browser::FlankGeolocation { latitude, longitude, accuracy }))
}

/// The synthetic origin a `flank.proxyRef` credential must be bound to by the resolver. A proxy credential
/// has no page frame origin to pair-check against (unlike `fill_secret`), so the ref↔origin binding uses this
/// fixed, unroutable origin instead: a resolver dispenses a proxy credential only when its bound origins
/// include it, and the relay refuses any other binding. The value is an identifier, not a secret.
pub(crate) const PROXY_REF_ORIGIN: &str = "https://proxy.invalid";

/// How long a `flank.proxyRef` resolution may take before the spawn refuses (the resolver fails closed).
const PROXY_REF_RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);

/// The `flank.proxyRef` (`vault://…`) of one flank object, when present. Inline credentials are refused
/// outright: `username`/`password` keys never resolve anything and would put a secret in the caller's
/// arguments (prompt/log), so they are an error, generically worded (never echoing the supplied value).
fn flank_proxy_ref(flank: &Value) -> anyhow::Result<Option<browse_core::secrets::SecretRef>> {
    for key in ["username", "password"] {
        if flank.get(key).is_some_and(|value| !value.is_null()) {
            bail!("flank.{key} is not accepted: proxy credentials resolve from flank.proxyRef (a vault:// ref), never from tool arguments");
        }
    }
    match flank.get("proxyRef") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(browse_core::secrets::SecretRef::parse(text)?)),
        Some(Value::String(_)) => bail!("flank.proxyRef must be a vault:// ref like vault://team/proxy/credentials"),
        Some(_) => bail!("flank.proxyRef must be a string vault:// ref"),
    }
}

/// Whether a proxy URL carries userinfo (`scheme://user:password@host`), which Chrome refuses as a proxy
/// server and which would make a resolved `proxyRef` credential ambiguous. The URL itself is never echoed.
fn proxy_has_userinfo(proxy: &str) -> bool {
    let Some(authority) = proxy.split("://").nth(1) else { return false };
    authority.split(['/', '?', '#']).next().is_some_and(|authority| authority.contains('@'))
}

/// Parses a resolved proxy credential: `username:password` (split at the first `:`, so the password may
/// contain `:`) or JSON `{"username": …, "password": …}`. Anything else is `None` — the caller refuses
/// generically and never echoes the value.
fn parse_proxy_credential(value: &str) -> Option<browse_cdp::browser::ProxyAuth> {
    let trimmed = value.trim();
    if trimmed.starts_with('{') {
        let parsed: Value = serde_json::from_str(trimmed).ok()?;
        let username = parsed.get("username").and_then(Value::as_str)?;
        let password = parsed.get("password").and_then(Value::as_str)?;
        if username.is_empty() {
            return None;
        }
        return Some(browse_cdp::browser::ProxyAuth::new(username, password));
    }
    let (username, password) = trimmed.split_once(':')?;
    if username.is_empty() {
        return None;
    }
    Some(browse_cdp::browser::ProxyAuth::new(username, password))
}

/// Resolves `reference` through the caller's secret resolver (the same slot `fill_secret` uses) and attaches
/// the credential to `flank`. The resolved value never reaches output, errors or logs: the resolver's own
/// error text is dropped (it may carry the value), refusals cite only the ref, and the bound origin must be
/// [`PROXY_REF_ORIGIN`]. No resolver, a failed/timed-out resolve, a wrong binding or a malformed credential
/// all refuse before any Raptor is launched. Capability-minting resolvers need a tab/field context this call
/// has no honest source for, so they fail closed here rather than minting unbound.
async fn attach_proxy_auth(ctx: &ToolContext, flank: &mut browse_cdp::browser::FlankConfig, reference: &browse_core::secrets::SecretRef) -> anyhow::Result<()> {
    let resolver = ctx.browser.secret_resolver().ok_or_else(|| {
        let cause = ctx.browser.secret_resolver_error().map(|error| format!(": {error}")).unwrap_or_default();
        anyhow!("no secret resolver is configured{cause}, so {reference} cannot be used as flank.proxyRef; no Raptor was launched")
    })?;
    let resolved = match tokio::time::timeout(PROXY_REF_RESOLVE_TIMEOUT, resolver.resolve_in_context(reference, Some(PROXY_REF_ORIGIN))).await {
        Ok(Ok(resolved)) => resolved,
        Ok(Err(_)) => bail!("could not resolve {reference} as a proxy credential: the resolver failed, so no Raptor was launched"),
        Err(_) => bail!(
            "could not resolve {reference} as a proxy credential within {} ms: the resolver timed out, so no Raptor was launched",
            PROXY_REF_RESOLVE_TIMEOUT.as_millis()
        ),
    };
    if !resolved.origins().iter().any(|origin| origin.eq_ignore_ascii_case(PROXY_REF_ORIGIN)) {
        bail!("{reference} is not bound to {PROXY_REF_ORIGIN}, so it cannot be used as flank.proxyRef; no Raptor was launched");
    }
    let credential = parse_proxy_credential(resolved.value().expose())
        .ok_or_else(|| anyhow!("{reference} did not resolve to a proxy credential (expected `username:password` or JSON {{\"username\":…,\"password\":…}}), so no Raptor was launched"))?;
    flank.proxy_auth = Some(credential);
    Ok(())
}

/// Resolves the `flank.proxyRef` of a tool call's arguments (already validated by [`parse_flank`]) into
/// `flank`, when the call named one. Shared by `spawn_raptor` and `imprint_clone`.
async fn resolve_flank_proxy_ref(ctx: &ToolContext, args: &Value, flank: &mut browse_cdp::browser::FlankConfig) -> anyhow::Result<()> {
    let Some(flank_object) = args.get("flank").filter(|value| value.is_object()) else { return Ok(()) };
    if let Some(reference) = flank_proxy_ref(flank_object)? {
        attach_proxy_auth(ctx, flank, &reference).await?;
    }
    Ok(())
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
    let proxy = flank_string(&flank, "proxy")?;
    // `proxyRef` is only *validated* here (syntax + coherence); the credential is resolved by the calling
    // tool through its secret resolver before any launch, so `parse_flank` stays side-effect free (hunt
    // validates whole requests with it before spawning anything).
    let proxy_ref = flank_proxy_ref(&flank)?;
    if proxy_ref.is_some() && proxy.is_none() {
        bail!("flank.proxyRef needs flank.proxy: a proxyRef only credentials the proxy named in flank.proxy, it does not choose one");
    }
    if proxy_ref.is_some() && proxy.as_deref().is_some_and(proxy_has_userinfo) {
        bail!(
            "flank.proxy must not carry userinfo when flank.proxyRef is used (the credential would be ambiguous): name the proxy host without credentials and let flank.proxyRef supply them"
        );
    }
    Ok(browse_cdp::browser::FlankConfig {
        proxy,
        proxy_auth: None,
        proxy_bypass: flank_string(&flank, "proxyBypassList")?,
        timezone: flank_string(&flank, "timezone")?,
        locale: flank_string(&flank, "locale")?,
        viewport,
        user_agent: flank_string(&flank, "userAgent")?,
        geolocation: flank_geolocation(&flank)?,
        executable: None,
    })
}

/// The flank as a tool result may show it: the proxy is only ever "configured" (never its value, userinfo,
/// `proxyRef`, or the credential it resolved to).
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
        out.insert("geolocation".into(), json!({ "latitude": value.latitude, "longitude": value.longitude, "accuracy": value.accuracy }));
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

fn flank_schema() -> Value {
    json!({
        "type": "object",
        "description": "Per-Raptor isolation (proxy/identity). The proxy value is never echoed back.",
        "additionalProperties": false,
        "properties": {
            "proxy": { "type": "string", "description": "http://host:port, https://host:port or socks5://host:port for this Raptor only. Never embed credentials (userinfo) in it." },
            "proxyRef": { "type": "string", "description": "A vault:// secret ref the relay resolves to this Raptor's proxy credentials, answering HTTP 407 and HTTPS CONNECT challenges inside the Raptor. Requires proxy. The resolved value must be `username:password` (or JSON {\"username\":…,\"password\":…}) and bound by the resolver to the origin https://proxy.invalid. The credential and the ref are never returned; never put credentials themselves in arguments (username/password keys are refused). Failure to resolve refuses before any Raptor launches." },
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
    if is_raptor_entry(key, protocol) { Ok(()) } else { bail!("this is not a Rowser Raptor browser (driver key {key:?}); spawn one with spawn_raptor first") }
}

/// The running call's OpenCode session id, when the dispatch scoped a valid claim.
fn session_claim_id() -> Option<String> {
    crate::serve::SESSION
        .try_with(|claim| match claim {
            crate::serve::SessionClaim::Valid(session) => Some(session.clone()),
            _ => None,
        })
        .ok()
        .flatten()
}

/// Every tab driven by `entry`, sorted.
fn tabs_of_entry(st: &crate::relay::State, entry: &Arc<DriverEntry>) -> Vec<i64> {
    let mut tabs: Vec<i64> = st.tabs.values().filter(|tab| tab.direct().is_some_and(|direct| Arc::ptr_eq(&direct.entry, entry))).map(|tab| tab.id).collect();
    tabs.sort_unstable();
    tabs
}

/// Wipes (zeroized) and audits, metadata-only, the secret registry of every tab of one Raptor before
/// its driver disconnects. `clear_raptor` wipes the whole Raptor scope (not just one tab), and the line
/// names the real Raptor plus the hunt/imprint provenance recorded for it; nothing secret is logged.
async fn clear_and_audit_raptor_registries(relay: &Arc<Relay>, raptor_id: &str, tabs: &[i64], provenance: &RaptorProvenance) {
    if tabs.is_empty() {
        return;
    }
    let context = ToolContext { browser: Arc::new(crate::browser::RelayBrowser(relay.clone())), file_roots: Vec::new() };
    let session_id = session_claim_id();
    for tab in tabs {
        let Ok(registry) = browse_core::secrets::tab_registry(&context, *tab).await else { continue };
        if registry.clear_raptor() == 0 {
            continue;
        }
        crate::log::relay_vault_outcome(
            rowser_vault::VaultAuditEvent::RegistryCleared,
            Some(*tab),
            &crate::log::VaultAuditContext {
                raptor_id: Some(raptor_id),
                session_id: session_id.as_deref(),
                hunt_id: provenance.hunt_id.as_deref(),
                imprint_id: provenance.imprint_id.as_deref(),
                jti_hash: None,
            },
            None,
        );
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
pub(crate) fn raptor_for_tab(relay: &Relay, tab: i64) -> anyhow::Result<(Arc<DriverEntry>, Arc<dyn TabDriver>)> {
    if !relay.is_direct_tab(tab) {
        bail!("tab {tab} is not a Rowser Raptor tab: imprint/raptor tools need a headless Raptor tab from spawn_raptor, not an extension or profile tab");
    }
    let st = relay.st();
    let entry = st.tabs.get(&tab).ok_or_else(|| anyhow!("tab {tab} isn't attached to this relay"))?;
    let direct = entry.direct().ok_or_else(|| anyhow!("tab {tab} is not a Rowser Raptor tab"))?;
    require_raptor_entry(&direct.entry.key, &direct.entry.protocol).map_err(|error| anyhow!("tab {tab} is not a Rowser Raptor tab: {error}"))?;
    Ok((direct.entry.clone(), direct.raw_driver.clone()))
}

/// The driver tools use for raw CDP (`protocol_send`): a direct tab's raw driver (the guarded wrapper does
/// not delegate `protocol_send`), else the context browser's tab driver (tests/fakes).
async fn protocol_driver(ctx: &ToolContext, tab: i64) -> anyhow::Result<Arc<dyn TabDriver>> {
    if let Ok(relay) = relay() {
        relay.await_tab(tab).await;
        // Raw CDP is a write primitive: while a human holds this tab's lease the agent gets no
        // driver at all (the human stream injects through its own ungated driver).
        crate::human_control::refuse_if_agent_paused(&relay, tab)?;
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
            description: "Launch a fresh isolated headless Rowser Raptor (its own Chromium process and profile) and open its first tab. Returns {raptor_id, tab, url, title?, status: \"ready\", group?, flank?}; a configured proxy is only ever reported as \"configured\". With flank.proxy + flank.proxyRef (a vault:// ref) the Raptor also answers the proxy's HTTP 407 / HTTPS CONNECT auth challenges; the credential is resolved by the relay, never accepted inline and never returned. If no isolated browser can be started the call fails with `isolated_context_not_available` and never opens a tab in your own browser. Use the returned tab with every other tool, and destroy_raptor when done.".into(),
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

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let mut flank = parse_flank(&args)?;
        // Resolve `flank.proxyRef` (when named) through the secret resolver before anything launches: a
        // missing resolver, a failed resolve or a malformed credential refuses here with zero Raptors.
        resolve_flank_proxy_ref(&ctx, &args, &mut flank).await?;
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
        // No human-control lease or durable journal entry outlives the Raptor it paused.
        crate::human_control::release_raptor(&relay, &raptor_id);
        // Wipe every tab's secret registry now (zeroized, P5-09 wiring), naming the real Raptor and
        // its hunt/imprint provenance: the disconnect drops the tabs right after, and the gone-tab
        // retention must not keep filled values readable until eviction. Audited metadata-only (P5-10).
        let (raptor_tabs, provenance) = {
            let st = relay.st();
            (tabs_of_entry(&st, &entry), st.raptor_provenance.get(&raptor_id).cloned().unwrap_or_default())
        };
        clear_and_audit_raptor_registries(&relay, &raptor_id, &raptor_tabs, &provenance).await;
        relay.st().raptor_provenance.remove(&raptor_id);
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
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "option",
];

/// Box calls in flight at once while bounding AX nodes.
const AX_BOUNDS_CONCURRENCY: usize = 16;
/// Hard cap on the AX nodes one snapshot accepts from `Accessibility.getFullAXTree`. A 5,000-node page
/// (the P3-11 bench fixture) reports well under 10,000 raw nodes, so 20,000 leaves room for a larger real
/// page while keeping the parsed tree (a `serde_json::Value` per node) far from the relay's memory budget.
pub const MAX_AX_NODES: usize = 20_000;
/// Hard cap on the bytes one AX snapshot may return, projected over the kept nodes before serializing.
/// The default budgets (maxItems 200, maxTokens 2000) return a few dozen KB; the ceiling only stops a
/// pathological tree (huge role strings, thousands of long names) from being materialized and serialized.
pub const MAX_AX_BYTES: usize = 2_000_000;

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

/// Whether one AX property is on (`true`, or the string "true"): Chrome sends booleans, some drivers strings.
fn ax_property_on(node: &Value, name: &str) -> bool {
    node.get("properties").and_then(Value::as_array).is_some_and(|properties| {
        properties.iter().any(|property| {
            property.get("name").and_then(Value::as_str) == Some(name) && {
                let value = property.get("value").and_then(|value| value.get("value"));
                matches!(value, Some(Value::Bool(true))) || value.and_then(Value::as_str).is_some_and(|text| text.eq_ignore_ascii_case("true"))
            }
        })
    })
}

fn ax_state(node: &Value) -> Vec<String> {
    AX_STATE_FLAGS.iter().filter(|flag| ax_property_on(node, flag)).map(|flag| (*flag).to_string()).collect()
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
        .filter_map(|(index, node)| {
            node.get("nodeId").and_then(ax_id).map(|id| (id, index)).or_else(|| node.get("backendDOMNodeId").and_then(ax_id).map(|id| (id, index)))
        })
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
    let index_of: HashMap<i64, usize> = nodes.iter().enumerate().filter_map(|(index, node)| node.get("nodeId").and_then(ax_id).map(|id| (id, index))).collect();
    // One lowercase role per node, reused by the seed filter and the walk (roles are read many times).
    let roles: Vec<String> = nodes.iter().map(|node| ax_text(node, "role").to_ascii_lowercase()).collect();
    let mut hidden = HashSet::new();
    let mut stack: Vec<(usize, bool)> =
        nodes.iter().enumerate().filter(|(index, _)| VALUE_ROLES.contains(&roles[*index].as_str())).map(|(index, _)| (index, false)).collect();
    let mut seen = HashSet::new();
    while let Some((index, inside)) = stack.pop() {
        if inside && matches!(roles[index].as_str(), "statictext" | "inlinetextbox") {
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

/// The name a snapshot reports for an AX node: at most 100 characters (a prefix, never emptied).
pub fn normalize_ax_name(name: &str) -> String {
    name.chars().take(100).collect()
}

/// One node's fate under the generic AX pruning, plus the role and name [collect_ax] reports for it.
#[derive(Debug, Clone, PartialEq)]
pub struct AxPrune {
    pub keep: bool,
    pub role: String,
    pub name: String,
}

/// Generic AX pruning, one decision per node, before the caller's `depth`/`find`/`interactive` filters.
/// Drops `ignored` nodes and text nodes that mirror a field's value (`StaticText`/`InlineTextBox` under a
/// value-bearing role), except that a focused node is always kept and an actionable role with a backend id
/// is never dropped. Never reads a node's `value`: only role, name, state and structure decide.
pub fn prune_ax_nodes(nodes: &[Value]) -> Vec<AxPrune> {
    let value_text = ax_value_text_nodes(nodes);
    nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let role = ax_text(node, "role");
            let name = normalize_ax_name(&ax_text(node, "name"));
            let focused = ax_property_on(node, "focused");
            let ignored = node.get("ignored").and_then(Value::as_bool) == Some(true);
            let actionable = AX_INTERACTIVE_ROLES.contains(&role.as_str()) && node.get("backendDOMNodeId").and_then(Value::as_i64).is_some();
            let keep = focused || actionable || (!ignored && !value_text.contains(&index));
            AxPrune { keep, role, name }
        })
        .collect()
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
    if nodes.len() > MAX_AX_NODES {
        bail!("ResourceExhausted: the accessibility tree has {} nodes, over MAX_AX_NODES ({MAX_AX_NODES}); refusing to process it", nodes.len());
    }
    // Depths are only needed by the `depth` filter.
    let depths = opts.depth.map(|_| ax_depths(nodes));
    let pruned = prune_ax_nodes(nodes);
    let find = opts.find.as_ref().map(|find| find.to_ascii_lowercase());
    let mut kept: Vec<(String, Option<i64>, String, Vec<String>)> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        // Ignored nodes and value-mirroring text are pruned first; focus and actionable nodes survive it.
        let Some(prune) = pruned.get(index).filter(|prune| prune.keep) else { continue };
        if let Some(depth) = opts.depth
            && depths.as_ref().is_some_and(|depths| depths[index] > depth)
        {
            continue;
        }
        let (role, name) = (&prune.role, &prune.name);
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
        kept.push((role.clone(), backend_node_id, name.clone(), ax_state(node)));
    }
    let total = kept.len();
    let char_budget = opts.max_tokens.saturating_mul(4);
    let mut out: Vec<AxNode> = Vec::new();
    let mut spent = 0usize;
    let mut projected_bytes = 0usize;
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
        // The hard byte cap is checked on the projected output before a node is added, so a pathological
        // tree fails closed instead of being serialized; bounds are counted as their worst case.
        let will_bound = opts.include_bounds && backend_node_id.is_some();
        let node_bytes = ax_node_projected_bytes(&reference, &role, &name, &state, will_bound);
        if projected_bytes + node_bytes > MAX_AX_BYTES {
            bail!("ResourceExhausted: the AX snapshot output exceeds MAX_AX_BYTES ({MAX_AX_BYTES} bytes); refusing to serialize it");
        }
        spent += estimate;
        projected_bytes += node_bytes;
        out.push(AxNode { reference, backend_node_id, role, name, state, bounds: None });
    }
    if opts.include_bounds {
        // Bounds go out in a bounded window instead of one round trip at a time: 186 nodes at ~1 ms
        // sequential dominated the p95, while the CDP connection is multiplexed by request id.
        let pending: Vec<(usize, i64)> = out.iter().enumerate().filter_map(|(index, node)| node.backend_node_id.map(|id| (index, id))).collect();
        let ids: Vec<i64> = pending.iter().map(|(_, id)| *id).collect();
        let results: Vec<Option<Value>> =
            futures_util::stream::iter(ids.into_iter().map(|id| ax_bounds(driver, id))).buffered(AX_BOUNDS_CONCURRENCY).collect().await;
        for ((index, _), bounds) in pending.into_iter().zip(results) {
            out[index].bounds = bounds;
        }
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

/// Upper bound of one string's JSON-escaped length (`\"`/`\\` grow to 2, control characters to `\u00XX`).
fn json_escaped_len(text: &str) -> usize {
    text.chars()
        .map(|character| {
            if character.is_control() {
                6
            } else if matches!(character, '"' | '\\') {
                2
            } else {
                character.len_utf8()
            }
        })
        .sum()
}

/// Projected serialized size of one output node, computed before any string is built: the JSON form
/// (`mode:"ax"`) with fixed keys/punctuation plus a worst-case bounds object. The compact line is always
/// shorter than its JSON form, so this bounds both renderings.
fn ax_node_projected_bytes(reference: &str, role: &str, name: &str, state: &[String], bounds: bool) -> usize {
    // {"ref":"","backend_node_id":null,"role":"","name":"","state":[]} = 60 fixed chars + up to 12 id digits.
    const JSON_OVERHEAD: usize = 72;
    // ,"bounds":{"x":,"y":,"width":,"height":} with four f64 printed at up to 24 chars each.
    const BOUNDS_OVERHEAD: usize = 100;
    let state: usize = state.iter().map(|flag| json_escaped_len(flag) + 3).sum();
    JSON_OVERHEAD + json_escaped_len(reference) + json_escaped_len(role) + json_escaped_len(name) + state + if bounds { BOUNDS_OVERHEAD } else { 0 }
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
            // Only `mode:"ax"` returns a JSON object (compact/aria return text, which carries no structured
            // content). The schema describes that object; it is validated when the output is JSON.
            output_schema: Some(browse_core::output_schema(
                json!({
                    "nodes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "ref": { "type": "string" },
                                "backend_node_id": { "type": ["integer", "null"] },
                                "role": { "type": "string" },
                                "name": { "type": "string" },
                                "state": { "type": "array", "items": { "type": "string" } },
                                "bounds": { "type": "object", "properties": { "x": { "type": "number" }, "y": { "type": "number" }, "width": { "type": "number" }, "height": { "type": "number" } } },
                            },
                            "required": ["ref", "backend_node_id", "role", "name", "state"],
                        },
                    },
                    "count": { "type": "integer" },
                    "truncated": { "type": "boolean" },
                }),
                &["nodes", "count", "truncated"],
            )),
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
        // Seed the act ref cache: `act` resolves an `eN` ref only against the last ax_snapshot of its tab.
        let document = driver.frames().await.ok().and_then(|frames| frames.first().map(|frame| frame.document.0));
        store_ax_refs(tab, &result, document);
        Ok(if opts.mode == "ax" { json_output(render_ax_json(&result)) } else { ToolOutput::text(render_ax_compact(&result)) })
    }
}

// ---------------------------------------------------------------------------
// Act by AX ref / backendNodeId
//
// `act` is the Rowser composite over the granular page tools (click/fill/type/press/select/hover/scroll), but
// its target is never a CSS selector: a caller names the element by the `backend_node_id` an ax_snapshot
// reported, or by that snapshot's `ref` (`eN`), resolved through the per-tab cache below. No CSS is ever
// derived from a page name/id/label, and no caller JavaScript is accepted: the only scripts sent are the fixed
// function declarations in this section, run with `Runtime.callFunctionOn` on an isolated-world handle of the
// target node, with caller text passed as CDP arguments (never spliced into a declaration). Input itself goes
// through the driver's trusted pointer/key/insert pipeline, like the granular tools.
// Text typed by `act` fill/type is plain caller text (the caller already knows it); it is never echoed in the
// result or in errors. Secrets keep their blind path: `vault_fill`/`fill_secret` (and `vault_totp`) stay the
// only secret fills, and `act` registers nothing in the tab's secret registry, exactly like granular `fill`.

/// One tab's last ax_snapshot refs: `ref -> (backend_node_id, role)`, plus the main document they were minted
/// in. A new ax_snapshot replaces the map wholesale; a document change retires it (checked at act time).
#[derive(Debug, Clone)]
struct AxRefCache {
    generation: u64,
    document: Option<u64>,
    refs: HashMap<String, (i64, String)>,
}

static AX_REF_CACHE: OnceLock<Mutex<HashMap<i64, AxRefCache>>> = OnceLock::new();

fn ax_ref_cache() -> &'static Mutex<HashMap<i64, AxRefCache>> {
    AX_REF_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Replaces tab `tab`'s ref cache with `result`'s refs (nodes without a backend id cannot be acted on and are
/// not cached), stamped with the snapshot's main document when the driver could name one.
pub(crate) fn store_ax_refs(tab: i64, result: &AxResult, document: Option<u64>) {
    let refs: HashMap<String, (i64, String)> =
        result.nodes.iter().filter_map(|node| node.backend_node_id.map(|backend| (node.reference.clone(), (backend, node.role.clone())))).collect();
    let mut cache = ax_ref_cache().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let generation = cache.get(&tab).map(|entry| entry.generation + 1).unwrap_or(1);
    cache.insert(tab, AxRefCache { generation, document, refs });
}

/// The backend id (and role) `reference` stood for in tab `tab`'s last ax_snapshot, or why it cannot be used.
pub(crate) fn lookup_ax_ref(tab: i64, reference: &str) -> anyhow::Result<(i64, String, Option<u64>)> {
    let cache = ax_ref_cache().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let entry = cache.get(&tab).ok_or_else(|| {
        anyhow!("Unknown ax ref {reference} for tab {tab}: no ax_snapshot has run for this tab in this relay; call ax_snapshot first, then act on one of its refs or backend_node_id values")
    })?;
    entry
        .refs
        .get(reference)
        .map(|(backend, role)| (*backend, role.clone(), entry.document))
        .ok_or_else(|| anyhow!("Unknown ax ref {reference} for tab {tab}: the last ax_snapshot for this tab has no such ref (it may have been truncated or replaced by a newer snapshot); call ax_snapshot again"))
}

/// Drops tab `tab`'s ref cache (its refs are stale after a page change or the tab is removed).
pub(crate) fn clear_ax_refs(tab: i64) {
    ax_ref_cache().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&tab);
}

/// The `act` sub-actions; `dblclick` is a click with count 2, `setValue` and `key` are aliases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActKind {
    Click,
    DoubleClick,
    Fill,
    Type,
    Press,
    Hover,
    Select,
    Scroll,
    ScrollIntoView,
    Focus,
}

impl ActKind {
    fn canonical(self) -> &'static str {
        match self {
            ActKind::Click => "click",
            ActKind::DoubleClick => "dblclick",
            ActKind::Fill => "fill",
            ActKind::Type => "type",
            ActKind::Press => "press",
            ActKind::Hover => "hover",
            ActKind::Select => "select",
            ActKind::Scroll => "scroll",
            ActKind::ScrollIntoView => "scrollIntoView",
            ActKind::Focus => "focus",
        }
    }

    /// The granular tool whose lease/read-only gating `act` inherits for this sub-action. (`act` itself is not
    /// in the relay's lease lists yet, so the check runs under the sub-action's name: same refusal, same gate.)
    fn granular(self) -> &'static str {
        match self {
            ActKind::Click | ActKind::DoubleClick => "click",
            ActKind::Fill => "fill",
            ActKind::Type => "type",
            ActKind::Press | ActKind::Focus => "press",
            ActKind::Hover => "hover",
            ActKind::Select => "select",
            ActKind::Scroll | ActKind::ScrollIntoView => "scroll",
        }
    }

    /// Granular `scroll` may run on a read-only tab (wheel-only input); every other sub-action may not.
    fn allow_read_only(self) -> bool {
        matches!(self, ActKind::Scroll | ActKind::ScrollIntoView)
    }
}

fn parse_act_action(args: &Value) -> anyhow::Result<ActKind> {
    let action = string(args, "action")
        .ok_or_else(|| anyhow!("act needs an action: click, dblclick, fill, type, press, hover, select, scroll, scrollIntoView or focus"))?;
    let normalized: String = action.chars().filter(|c| *c != '-' && *c != '_').collect::<String>().to_ascii_lowercase();
    match normalized.as_str() {
        "click" => Ok(ActKind::Click),
        "dblclick" | "doubleclick" => Ok(ActKind::DoubleClick),
        "fill" | "setvalue" => Ok(ActKind::Fill),
        "type" => Ok(ActKind::Type),
        "press" | "key" | "keypress" => Ok(ActKind::Press),
        "hover" => Ok(ActKind::Hover),
        "select" => Ok(ActKind::Select),
        "scroll" => Ok(ActKind::Scroll),
        "scrollintoview" => Ok(ActKind::ScrollIntoView),
        "focus" => Ok(ActKind::Focus),
        _ => bail!("Unknown act action {action:?}; use click, dblclick, fill, type, press, hover, select, scroll, scrollIntoView or focus"),
    }
}

/// Refuses the targeting/input shapes `act` deliberately does not take: a CSS `selector`, a raw `expression`
/// (JS), or bare `x`/`y` coordinates. Targets are an ax_snapshot `ref` or a `backend_node_id`, never derived
/// from page text; `null` values (as in the contract's example args) are ignored.
fn act_refusals(args: &Value) -> anyhow::Result<()> {
    for key in ["selector", "expression"] {
        if args.get(key).is_some_and(|value| !value.is_null()) {
            bail!(
                "act does not take a `{key}`: target by an ax_snapshot `ref` (like \"e12\") or by `backend_node_id`, never by CSS or a JavaScript expression"
            );
        }
    }
    if ["x", "y"].iter().any(|key| args.get(key).is_some_and(Value::is_number)) {
        bail!(
            "act does not take bare x/y coordinates: target by an ax_snapshot `ref` (like \"e12\") or by `backend_node_id` (an optional `position` offsets the click inside the target element)"
        );
    }
    Ok(())
}

/// The `backendNodeId`/`backend_node_id` argument when present: a positive whole number (or its digit string).
fn backend_node_arg(args: &Value) -> anyhow::Result<Option<i64>> {
    for key in ["backendNodeId", "backend_node_id"] {
        match args.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::Number(number)) => {
                return match number.as_i64().filter(|id| *id > 0) {
                    Some(id) => Ok(Some(id)),
                    None => bail!("{key} must be a positive whole number (a backend node id from ax_snapshot)"),
                };
            }
            Some(Value::String(text)) => {
                let text = text.trim();
                return match text.parse::<i64>().ok().filter(|id| *id > 0) {
                    Some(id) => Ok(Some(id)),
                    None => bail!("{key} must be a positive whole number (a backend node id from ax_snapshot)"),
                };
            }
            Some(other) => bail!("{key} must be a positive whole number (a backend node id from ax_snapshot), not {other}"),
        }
    }
    Ok(None)
}

/// The ax_snapshot ref argument (`ref`, or `target_ref` as in `vault_fill`), `@` stripped, when present.
fn act_ref_arg(args: &Value) -> Option<String> {
    for key in ["ref", "target_ref"] {
        if let Some(text) = args.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()) {
            return Some(text.strip_prefix('@').unwrap_or(text).to_string());
        }
    }
    None
}

/// Whether `reference` looks like an ax_snapshot ref (`e12`).
fn is_ax_ref(reference: &str) -> bool {
    reference.len() > 1 && reference.starts_with('e') && reference[1..].chars().all(|c| c.is_ascii_digit())
}

/// An act target after resolution and the detached recheck: the node DOM.describeNode still reports today.
struct ActTarget {
    backend_node_id: i64,
    reference: Option<String>,
    label: String,
    node_name: String,
    attributes: HashMap<String, String>,
}

/// Resolves the target (ref cache and/or direct backend id; both must agree when both are given), rechecks
/// that the node is still attached via `DOM.describeNode`, and reads its attributes. A ref whose snapshot was
/// minted in a different main document is stale and retired here, before anything is dispatched.
async fn resolve_act_target(driver: &dyn TabDriver, tab: i64, args: &Value) -> anyhow::Result<ActTarget> {
    let direct = backend_node_arg(args)?;
    let reference = act_ref_arg(args);
    let mut backend = direct;
    if let Some(reference) = &reference {
        if !is_ax_ref(reference) {
            bail!(
                "act ref {reference:?} doesn't look like an ax_snapshot ref (like \"e12\"); target by an ax_snapshot ref or a backend_node_id, never by CSS, name or id from the page"
            );
        }
        let (cached, _cached_role, cached_document) = lookup_ax_ref(tab, reference)?;
        if let Some(document) = cached_document
            && let Some(current) = driver.frames().await.ok().and_then(|frames| frames.first().map(|frame| frame.document.0))
            && current != document
        {
            clear_ax_refs(tab);
            bail!("ax ref {reference} is stale: the page changed (a new document) since the ax_snapshot that minted it; call ax_snapshot again");
        }
        match backend {
            Some(given) if given != cached => {
                bail!(
                    "act ref {reference} and backend_node_id {given} disagree (that ref now stands for backend node {cached}); call ax_snapshot again and pass one consistent target"
                )
            }
            _ => {
                backend = Some(cached);
            }
        }
    }
    let backend = backend.ok_or_else(|| anyhow!("act needs a target: an ax_snapshot `ref` (like \"e12\") or a `backend_node_id` from ax_snapshot"))?;
    let label = reference.clone().unwrap_or_else(|| format!("backendNodeId {backend}"));
    let (node_name, attributes) = describe_act_node(driver, backend, &label).await?;
    Ok(ActTarget { backend_node_id: backend, reference, label, node_name, attributes })
}

/// `DOM.describeNode` for `backend`: the detached/TOCTOU recheck. A node that is gone, was replaced, or is not
/// an element fails here, before any input is dispatched.
async fn describe_act_node(driver: &dyn TabDriver, backend: i64, label: &str) -> anyhow::Result<(String, HashMap<String, String>)> {
    let stale = |reason: String| anyhow!("act target {label} (backendNodeId {backend}) is stale or detached: {reason}; call ax_snapshot again for fresh refs");
    let described = driver
        .protocol_send("DOM.describeNode", json!({ "backendNodeId": backend }))
        .await
        .map_err(|error| stale(format!("DOM.describeNode failed ({error})")))?;
    let node = described.get("node").ok_or_else(|| stale("the browser described no node".into()))?;
    if let Some(reported) = node.get("backendNodeId").and_then(Value::as_i64)
        && reported != backend
    {
        return Err(stale(format!("the browser now reports backend node {reported} for it")));
    }
    if let Some(node_type) = node.get("nodeType").and_then(Value::as_i64)
        && node_type != 1
    {
        bail!(
            "act target {label} (backendNodeId {backend}) is not an element node (nodeType {node_type}); act needs the element's backend_node_id from ax_snapshot"
        );
    }
    let node_name = node.get("nodeName").and_then(Value::as_str).unwrap_or_default().to_ascii_uppercase();
    let mut attributes = parse_attributes(node.get("attributes"));
    if attributes.is_empty()
        && let Ok(result) = driver.protocol_send("DOM.getAttributes", json!({ "backendNodeId": backend })).await
    {
        attributes = parse_attributes(result.get("attributes"));
    }
    Ok((node_name, attributes))
}

/// A CDP attribute list (`[name, value, name, value, ...]`) as a lowercase-name map.
fn parse_attributes(value: Option<&Value>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(items) = value.and_then(Value::as_array) {
        let mut index = 0;
        while index + 1 < items.len() {
            if let (Some(name), Some(value)) = (items[index].as_str(), items[index + 1].as_str()) {
                out.insert(name.to_ascii_lowercase(), value.to_string());
            }
            index += 2;
        }
    }
    out
}

/// Whether the target's attributes disable it (`disabled`, or `aria-disabled="true"`).
fn act_disabled(target: &ActTarget) -> bool {
    target.attributes.contains_key("disabled") || target.attributes.get("aria-disabled").is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

/// The point to send pointer input to: the center of `bounds`, or `position` offset from its top-left corner.
/// A zero-area or missing box has no point.
fn bounds_point(bounds: &Value, position: Option<(f64, f64)>) -> Option<(f64, f64)> {
    let x = bounds.get("x").and_then(Value::as_f64)?;
    let y = bounds.get("y").and_then(Value::as_f64)?;
    let width = bounds.get("width").and_then(Value::as_f64)?;
    let height = bounds.get("height").and_then(Value::as_f64)?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(match position {
        Some((dx, dy)) => (x + dx, y + dy),
        None => (x + width / 2.0, y + height / 2.0),
    })
}

fn position_arg(args: &Value) -> Option<(f64, f64)> {
    let position = args.get("position")?;
    Some((position.get("x")?.as_f64()?, position.get("y")?.as_f64()?))
}

/// Runs one fixed `functionDeclaration` on the target element in an isolated world and returns its value.
/// The declaration is always a literal from this module; `arguments` travel as CDP values, never as source.
async fn act_call_on_node(driver: &dyn TabDriver, target: &ActTarget, declaration: &str, arguments: Vec<Value>) -> anyhow::Result<Value> {
    let stale = |reason: String| {
        anyhow!("act target {} (backendNodeId {}) is stale or detached: {reason}; call ax_snapshot again for fresh refs", target.label, target.backend_node_id)
    };
    let frame_id = driver
        .frames()
        .await
        .ok()
        .and_then(|frames| frames.first().map(|frame| frame.id.as_str().to_string()))
        .ok_or_else(|| stale("the driver could not name the main frame".into()))?;
    let created = driver
        .protocol_send("Page.createIsolatedWorld", json!({ "frameId": frame_id, "worldName": "__rowse_act", "grantUniveralAccess": true }))
        .await
        .map_err(|error| stale(format!("no isolated world could be created ({error})")))?;
    let context_id = created.get("executionContextId").and_then(Value::as_i64).ok_or_else(|| stale("the browser created no isolated world".into()))?;
    let resolved = driver
        .protocol_send("DOM.resolveNode", json!({ "backendNodeId": target.backend_node_id, "executionContextId": context_id }))
        .await
        .map_err(|error| stale(format!("DOM.resolveNode failed ({error})")))?;
    let object_id = resolved
        .get("object")
        .and_then(|object| object.get("objectId"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| stale("the browser could not resolve the node".into()))?
        .to_string();
    let called = driver
        .protocol_send(
            "Runtime.callFunctionOn",
            json!({
                "objectId": object_id,
                "functionDeclaration": declaration,
                "arguments": arguments.into_iter().map(|value| json!({ "value": value })).collect::<Vec<_>>(),
                "returnByValue": true,
                "awaitPromise": false,
            }),
        )
        .await
        .map_err(|error| stale(format!("Runtime.callFunctionOn failed ({error})")))?;
    let _ = driver.protocol_send("Runtime.releaseObject", json!({ "objectId": object_id })).await;
    if called.get("exceptionDetails").is_some_and(|details| !details.is_null()) {
        bail!(
            "act target {} (backendNodeId {}) errored in the page while acting on it; the node may have detached or its page APIs may be unavailable",
            target.label,
            target.backend_node_id
        );
    }
    Ok(called.get("result").and_then(|result| result.get("value")).cloned().unwrap_or(Value::Null))
}

const ACT_SCROLL_DECLARATION: &str =
    "function() { /*rowse-act-scroll*/ if (this.scrollIntoView) this.scrollIntoView({block:\"center\", inline:\"center\"}); return true; }";
const ACT_FOCUS_DECLARATION: &str =
    "function() { /*rowse-act-focus*/ if (this.focus) this.focus(); return !!(this.ownerDocument && this.ownerDocument.activeElement === this); }";
const ACT_PROBE_DECLARATION: &str = "function() { /*rowse-act-probe*/ return { \
    tag: this.tagName ? String(this.tagName).toUpperCase() : \"\", \
    type: String(this.getAttribute ? (this.getAttribute(\"type\") || \"\") : \"\").toLowerCase(), \
    disabled: this.disabled === true, \
    readOnly: this.readOnly === true, \
    editable: this.isContentEditable === true || this.tagName === \"INPUT\" || this.tagName === \"TEXTAREA\", \
    checked: this.checked === true, \
    multiple: this.multiple === true }; }";
const ACT_CHECKED_DECLARATION: &str = "function() { /*rowse-act-checked*/ return this.checked === true; }";
const ACT_VERIFY_DECLARATION: &str =
    "function(expected) { /*rowse-act-verify*/ if (\"value\" in this) return String(this.value) === expected; return this.textContent === expected; }";
const ACT_SELECT_DECLARATION: &str = "function(spec) { /*rowse-act-select*/ \
    if (!this || this.tagName !== \"SELECT\") return { status: \"notselect\", selected: [], options: [] }; \
    var wanted = spec.wanted; var by = spec.by; \
    var norm = function(s) { return String(s == null ? \"\" : s).replace(/\\s+/g, \" \").trim(); }; \
    var options = []; var i; for (i = 0; i < this.options.length; i++) { var o = this.options[i]; options.push({ value: o.value, label: o.label, disabled: o.disabled === true }); } \
    var matches = function(option, index) { \
        if (by === \"index\") return wanted.indexOf(index) !== -1; \
        if (by === \"value\") return wanted.some(function(w) { return String(option.value) === String(w); }); \
        if (by === \"label\") return wanted.some(function(w) { return norm(option.label) === norm(w); }); \
        return wanted.some(function(w) { return String(option.value) === String(w) || norm(option.label) === norm(w); }); }; \
    var hits = []; for (i = 0; i < this.options.length; i++) if (matches(this.options[i], i)) hits.push(i); \
    var covered = function(w) { for (var j = 0; j < this.options.length; j++) { var oo = this.options[j]; \
        var hit = by === \"index\" ? j === w : by === \"value\" ? String(oo.value) === String(w) : by === \"label\" ? norm(oo.label) === norm(w) : (String(oo.value) === String(w) || norm(oo.label) === norm(w)); \
        if (hit) return true; } return false; }.bind(this); \
    if (wanted.some(function(w) { return !covered(w); })) return { status: \"missing\", selected: [], options: options }; \
    if (hits.some(function(idx) { return this.options[idx].disabled; }.bind(this))) return { status: \"disabled\", selected: [], options: options }; \
    if (this.multiple) { for (i = 0; i < this.options.length; i++) this.options[i].selected = hits.indexOf(i) !== -1; } \
    else this.selectedIndex = hits[0]; \
    this.dispatchEvent(new Event(\"input\", { bubbles: true })); \
    this.dispatchEvent(new Event(\"change\", { bubbles: true })); \
    var selected = []; for (i = 0; i < this.selectedOptions.length; i++) selected.push(this.selectedOptions[i].value); \
    return { status: \"ok\", selected: selected, options: options }; }";

/// What the isolated-world probe says about the target (never a field value).
struct ActProbe {
    tag: String,
    input_type: String,
    disabled: bool,
    read_only: bool,
    editable: bool,
    checked: bool,
}

async fn act_probe(driver: &dyn TabDriver, target: &ActTarget) -> anyhow::Result<ActProbe> {
    let value = act_call_on_node(driver, target, ACT_PROBE_DECLARATION, Vec::new()).await?;
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(ActProbe {
        tag: {
            let tag = text("tag");
            if tag.is_empty() { target.node_name.clone() } else { tag }
        },
        input_type: text("type").to_ascii_lowercase(),
        disabled: value.get("disabled").and_then(Value::as_bool).unwrap_or(false) || act_disabled(target),
        read_only: value.get("readOnly").and_then(Value::as_bool).unwrap_or(false) || target.attributes.contains_key("readonly"),
        editable: value.get("editable").and_then(Value::as_bool).unwrap_or(false)
            || target.attributes.get("contenteditable").is_some_and(|value| !value.eq_ignore_ascii_case("false")),
        checked: value.get("checked").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Scrolls the target into view (its own call, so a detached node fails here rather than at dispatch).
async fn act_scroll_into_view(driver: &dyn TabDriver, target: &ActTarget) -> anyhow::Result<()> {
    act_call_on_node(driver, target, ACT_SCROLL_DECLARATION, Vec::new()).await?;
    Ok(())
}

/// Focuses the target and reports whether it now holds focus.
async fn act_focus(driver: &dyn TabDriver, target: &ActTarget) -> anyhow::Result<bool> {
    let value = act_call_on_node(driver, target, ACT_FOCUS_DECLARATION, Vec::new()).await?;
    Ok(value.as_bool().unwrap_or(false))
}

/// The target's box point after scrolling it into view (fresh bounds: layout may have moved).
async fn act_point(driver: &dyn TabDriver, target: &ActTarget, position: Option<(f64, f64)>) -> anyhow::Result<(f64, f64)> {
    act_scroll_into_view(driver, target).await?;
    let bounds = ax_bounds(driver, target.backend_node_id).await;
    bounds.as_ref().and_then(|bounds| bounds_point(bounds, position)).ok_or_else(|| {
        anyhow!("{} has no visible box to act on (backendNodeId {}); it may be hidden or detached, so no input was sent", target.label, target.backend_node_id)
    })
}

/// Clicks the target `count` times at its (fresh) center/`position`, with `button` and held `modifiers`.
async fn act_click(
    driver: &dyn TabDriver,
    target: &ActTarget,
    button: &str,
    count: i64,
    modifiers: Modifiers,
    position: Option<(f64, f64)>,
) -> anyhow::Result<()> {
    let (x, y) = act_point(driver, target, position).await?;
    let mouse = MouseButton::from_name(button).unwrap_or(MouseButton::Left);
    driver.pointer(PointerEvent::Move { x, y, modifiers }).await.map_err(|error| anyhow!("act could not move the pointer to {}: {error}", target.label))?;
    for n in 1..=count.max(1) {
        driver
            .pointer(PointerEvent::Down { x, y, button: mouse, click_count: n as u32, modifiers })
            .await
            .map_err(|error| anyhow!("act could not click {}: {error}", target.label))?;
        driver
            .pointer(PointerEvent::Up { x, y, button: mouse, click_count: n as u32, modifiers })
            .await
            .map_err(|error| anyhow!("act could not click {}: {error}", target.label))?;
    }
    Ok(())
}

// --- Keys: a small mirror of browse-page's US-layout definitions (that crate is only a dev-dependency here).

/// A key definition: DOM `key`/`code`/`text` for one named or single-character key.
#[derive(Debug, Clone)]
struct ActKeyDef {
    key: String,
    code: String,
    text: String,
}

fn act_def(key: &str, code: &str, text: &str) -> ActKeyDef {
    ActKeyDef { key: key.into(), code: code.into(), text: text.into() }
}

fn act_key_definition(name: &str) -> Option<ActKeyDef> {
    let named = match name {
        "Enter" | "Return" => Some(act_def("Enter", "Enter", "\r")),
        "Tab" => Some(act_def("Tab", "Tab", "")),
        "Backspace" => Some(act_def("Backspace", "Backspace", "")),
        "Escape" | "Esc" => Some(act_def("Escape", "Escape", "")),
        "Delete" => Some(act_def("Delete", "Delete", "")),
        "Insert" => Some(act_def("Insert", "Insert", "")),
        "Home" => Some(act_def("Home", "Home", "")),
        "End" => Some(act_def("End", "End", "")),
        "PageUp" => Some(act_def("PageUp", "PageUp", "")),
        "PageDown" => Some(act_def("PageDown", "PageDown", "")),
        "ArrowLeft" => Some(act_def("ArrowLeft", "ArrowLeft", "")),
        "ArrowUp" => Some(act_def("ArrowUp", "ArrowUp", "")),
        "ArrowRight" => Some(act_def("ArrowRight", "ArrowRight", "")),
        "ArrowDown" => Some(act_def("ArrowDown", "ArrowDown", "")),
        "Space" | " " => Some(act_def(" ", "Space", " ")),
        "CapsLock" => Some(act_def("CapsLock", "CapsLock", "")),
        "ContextMenu" => Some(act_def("ContextMenu", "ContextMenu", "")),
        "Shift" => Some(act_def("Shift", "ShiftLeft", "")),
        "Control" => Some(act_def("Control", "ControlLeft", "")),
        "Alt" => Some(act_def("Alt", "AltLeft", "")),
        "Meta" => Some(act_def("Meta", "MetaLeft", "")),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if let Some(number) = name.strip_prefix('F').and_then(|n| n.parse::<i64>().ok())
        && (1..=12).contains(&number)
    {
        return Some(act_def(name, name, ""));
    }
    if let Some(rest) = name.strip_prefix("Key")
        && rest.len() == 1
        && rest.chars().all(|c| c.is_ascii_uppercase())
    {
        return act_key_definition(&rest.to_ascii_lowercase());
    }
    if let Some(rest) = name.strip_prefix("Digit")
        && rest.len() == 1
        && rest.chars().all(|c| c.is_ascii_digit())
    {
        return act_key_definition(rest);
    }
    let mut chars = name.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    act_char_definition(c).map(|(def, _)| def)
}

/// The key for a typed character and whether it needs Shift held.
fn act_char_definition(c: char) -> Option<(ActKeyDef, bool)> {
    let s = c.to_string();
    if c.is_ascii_lowercase() {
        let upper = c.to_ascii_uppercase();
        return Some((act_def(&s, &format!("Key{upper}"), &s), false));
    }
    if c.is_ascii_uppercase() {
        return Some((act_def(&s, &format!("Key{c}"), &s), true));
    }
    if c.is_ascii_digit() {
        return Some((act_def(&s, &format!("Digit{c}"), &s), false));
    }
    let shifted_digits = [(')', '0'), ('!', '1'), ('@', '2'), ('#', '3'), ('$', '4'), ('%', '5'), ('^', '6'), ('&', '7'), ('*', '8'), ('(', '9')];
    if let Some((_, digit)) = shifted_digits.iter().find(|(symbol, _)| *symbol == c) {
        return Some((act_def(&s, &format!("Digit{digit}"), &s), true));
    }
    let punctuation: [(char, char, &str); 11] = [
        ('`', '~', "Backquote"),
        ('-', '_', "Minus"),
        ('=', '+', "Equal"),
        ('[', '{', "BracketLeft"),
        (']', '}', "BracketRight"),
        ('\\', '|', "Backslash"),
        (';', ':', "Semicolon"),
        ('\'', '"', "Quote"),
        (',', '<', "Comma"),
        ('.', '>', "Period"),
        ('/', '?', "Slash"),
    ];
    for (plain, shifted, code) in punctuation {
        if c == plain {
            return Some((act_def(&s, code, &s), false));
        }
        if c == shifted {
            return Some((act_def(&s, code, &s), true));
        }
    }
    match c {
        ' ' => Some((act_def(" ", "Space", " "), false)),
        '\n' | '\r' => Some((act_def("Enter", "Enter", "\r"), false)),
        '\t' => Some((act_def("Tab", "Tab", ""), false)),
        _ => None,
    }
}

fn act_modifier_flag(key: &str) -> Modifiers {
    match key {
        "Alt" => Modifiers::ALT,
        "Control" => Modifiers::CONTROL,
        "Meta" => Modifiers::META,
        "Shift" => Modifiers::SHIFT,
        _ => Modifiers::NONE,
    }
}

/// Splits "Control+Shift+K" into modifiers and the key, like the granular press tool ("Shift++" keeps "+").
fn parse_act_combo(combo: &str) -> anyhow::Result<(Vec<String>, String)> {
    let combo = combo.trim();
    if combo.is_empty() {
        bail!("Empty key");
    }
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in combo.chars() {
        if c == '+' && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    let key = parts.pop().ok_or_else(|| anyhow!("Empty key"))?;
    let mut modifiers = Vec::new();
    for part in parts {
        let name = match part.as_str() {
            "ControlOrMeta" | "CmdOrCtrl" => "Control",
            "Ctrl" => "Control",
            "Cmd" | "Command" | "Super" => "Meta",
            "Option" => "Alt",
            other => other,
        };
        if act_modifier_flag(name) == Modifiers::NONE {
            bail!("Unknown modifier {part:?} in {combo:?}; use Shift, Control, Alt, Meta or ControlOrMeta");
        }
        modifiers.push(name.to_string());
    }
    if act_key_definition(&key).is_none() {
        let mut chars = key.chars();
        let single_char = chars.next().is_some() && chars.next().is_none();
        if !single_char {
            bail!("Unknown key {key:?}. Use a character, or a name such as Enter, Tab, Escape, Backspace, ArrowDown, PageDown, F5");
        }
    }
    Ok((modifiers, key))
}

async fn act_key_send(driver: &dyn TabDriver, def: &ActKeyDef, down: bool, modifiers: Modifiers) -> anyhow::Result<()> {
    driver
        .key(KeyEvent { down, key: def.key.clone(), code: def.code.clone(), text: if down { def.text.clone() } else { String::new() }, modifiers, mac: false })
        .await
        .map_err(|error| anyhow!("act could not send key {}: {error}", def.key))
}

/// Presses one combo (modifiers down, key down/up, modifiers up): the granular press semantics, without pacing.
async fn act_press_combo(driver: &dyn TabDriver, combo: &str) -> anyhow::Result<()> {
    let mut chars = combo.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && act_char_definition(c).is_none()
        && act_key_definition(combo).is_none()
    {
        return driver.insert_text(combo).await.map_err(|error| anyhow!("act could not type text: {error}"));
    }
    let (modifiers, key) = parse_act_combo(combo)?;
    let mut held: Vec<ActKeyDef> = Vec::new();
    let mut mask = Modifiers::NONE;
    for name in &modifiers {
        let def = act_key_definition(name).expect("parse_act_combo validated the modifier");
        mask.insert(act_modifier_flag(name));
        act_key_send(driver, &def, true, mask).await?;
        held.push(def);
    }
    let mut def = act_key_definition(&key).expect("parse_act_combo validated the key");
    if mask.contains(Modifiers::SHIFT) && def.key.chars().count() == 1 && def.key.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
        let upper = def.key.to_ascii_uppercase();
        def.key = upper.clone();
        def.text = upper;
    }
    let mut outcome = act_key_send(driver, &def, true, mask).await;
    if outcome.is_ok() {
        // Released below, after recording the outcome, mirroring the granular press.
        outcome = act_key_send(driver, &def, false, mask).await;
    }
    for held_def in held.iter().rev() {
        mask.remove(act_modifier_flag(&held_def.key));
        let _ = act_key_send(driver, held_def, false, mask).await;
    }
    outcome
}

/// Types text key by key (Shift held per shifted character; characters with no US key go through insert_text).
async fn act_type_text(driver: &dyn TabDriver, text: &str, delay_ms: f64) -> anyhow::Result<()> {
    for c in text.chars() {
        match act_char_definition(c) {
            Some((def, needs_shift)) => {
                let shift = act_key_definition("Shift").expect("a static definition");
                if needs_shift {
                    act_key_send(driver, &shift, true, Modifiers::SHIFT).await?;
                }
                let mask = if needs_shift { Modifiers::SHIFT } else { Modifiers::NONE };
                let mut outcome = act_key_send(driver, &def, true, mask).await;
                if outcome.is_ok() {
                    outcome = act_key_send(driver, &def, false, mask).await;
                }
                if needs_shift {
                    let _ = act_key_send(driver, &shift, false, Modifiers::NONE).await;
                }
                outcome?;
            }
            None => {
                driver.insert_text(&c.to_string()).await.map_err(|error| anyhow!("act could not type text: {error}"))?;
            }
        }
        if delay_ms > 0.0 {
            tokio::time::sleep(Duration::from_millis(delay_ms as u64)).await;
        }
    }
    Ok(())
}

/// The click modifiers held during a click (`modifiers` arg), validated before any dispatch.
fn act_modifiers(args: &Value) -> anyhow::Result<Modifiers> {
    let mut modifiers = Modifiers::NONE;
    let items = match args.get("modifiers") {
        None | Some(Value::Null) => return Ok(modifiers),
        Some(Value::Array(items)) => items.clone(),
        Some(other) => bail!("modifiers must be an array of modifier names, not {other}"),
    };
    for item in &items {
        let Some(name) = item.as_str() else {
            bail!("modifiers must be an array of modifier names");
        };
        let canonical = match name {
            "ControlOrMeta" | "CmdOrCtrl" | "Ctrl" => "Control",
            "Cmd" | "Command" | "Super" => "Meta",
            "Option" => "Alt",
            other => other,
        };
        if act_modifier_flag(canonical) == Modifiers::NONE {
            bail!("Unknown modifier {name:?}; use Shift, Control, Alt, Meta or ControlOrMeta");
        }
        modifiers.insert(act_modifier_flag(canonical));
    }
    Ok(modifiers)
}

/// Plain caller text for fill/type: `text` or `value` (string; number/bool as in granular fill). Never echoed.
fn act_text(args: &Value) -> anyhow::Result<Option<String>> {
    match args.get("text").filter(|value| !value.is_null()).or_else(|| args.get("value").filter(|value| !value.is_null())) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(Value::Number(number)) => Ok(Some(number.to_string())),
        Some(Value::Bool(flag)) => Ok(Some(flag.to_string())),
        Some(_) => bail!("act text/value must be a string"),
    }
}

/// The `checked` argument for a checkbox/radio fill, when present.
fn act_checked_arg(args: &Value) -> anyhow::Result<Option<bool>> {
    match args.get("checked") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(*flag)),
        Some(_) => bail!("checked must be true or false"),
    }
}

/// The select wanted list (`values` or `value`): strings/numbers kept as JSON for the page-side match.
fn act_select_wanted(args: &Value) -> anyhow::Result<Vec<Value>> {
    let wanted = match args.get("values").filter(|value| !value.is_null()).or_else(|| args.get("value").filter(|value| !value.is_null())) {
        Some(Value::String(text)) => vec![json!(text)],
        Some(Value::Number(number)) => vec![json!(number)],
        Some(Value::Array(items)) => {
            for item in items {
                if !item.is_string() && !item.is_number() {
                    bail!("select values must be strings or numbers");
                }
            }
            items.clone()
        }
        _ => bail!("act select needs values: the option values or labels to select"),
    };
    if wanted.is_empty() {
        bail!("act select needs at least one value: the option values or labels to select");
    }
    Ok(wanted)
}

/// Runs the fixed select declaration on the target and turns its status into the granular select errors.
async fn act_select_node(driver: &dyn TabDriver, target: &ActTarget, by: &str, wanted: Vec<Value>) -> anyhow::Result<Value> {
    let by = if matches!(by, "value" | "label" | "index") { by.to_string() } else { "valueOrLabel".to_string() };
    let wanted: Vec<Value> = if by == "index" {
        wanted
            .into_iter()
            .map(|value| match value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse().ok())) {
                Some(index) => Ok(json!(index)),
                None => bail!("index values must be numbers"),
            })
            .collect::<anyhow::Result<Vec<_>>>()?
    } else {
        wanted.into_iter().map(|value| json!(value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string()))).collect()
    };
    let wanted_text: Vec<String> = wanted.iter().map(Value::to_string).collect();
    let outcome = act_call_on_node(driver, target, ACT_SELECT_DECLARATION, vec![json!({ "by": by, "wanted": wanted })]).await?;
    match outcome.get("status").and_then(Value::as_str) {
        Some("ok") => Ok(outcome.get("selected").cloned().unwrap_or(json!([]))),
        Some("notselect") => {
            bail!("{} is not a <select>; act select needs a select element (for a custom dropdown, click it and act on the option node)", target.label)
        }
        Some("disabled") => bail!("The option is disabled"),
        _ => {
            let shown: Vec<String> = outcome
                .get("options")
                .and_then(Value::as_array)
                .map(|options| {
                    options
                        .iter()
                        .map(|option| {
                            let (value, label) = (option["value"].as_str().unwrap_or(""), option["label"].as_str().unwrap_or(""));
                            let disabled = if option["disabled"] == true { " (disabled)" } else { "" };
                            if value == label { format!("{label:?}{disabled}") } else { format!("{label:?} (value {value:?}){disabled}") }
                        })
                        .collect()
                })
                .unwrap_or_default();
            if shown.is_empty() {
                bail!("No option matches {}; the select has no options", wanted_text.join(", "))
            }
            bail!("No option matches {}. Options: {}", wanted_text.join(", "), shown.join(", "))
        }
    }
}

/// The main document's scroll state after an act scroll (best-effort zeros when a driver cannot report it).
async fn act_scroll_state(driver: &dyn TabDriver) -> Value {
    let fallback = json!({ "x": 0.0, "y": 0.0, "height": 0.0, "clientHeight": 0.0 });
    let Ok(result) = driver
        .protocol_send(
            "Runtime.evaluate",
            json!({ "expression": "JSON.stringify({x:window.scrollX||0,y:window.scrollY||0,height:document.documentElement.scrollHeight,clientHeight:document.documentElement.clientHeight})", "returnByValue": true }),
        )
        .await
    else {
        return fallback;
    };
    let value = result.get("result").and_then(|value| value.get("value").or_else(|| value.get("result").and_then(|inner| inner.get("value"))));
    match value {
        Some(Value::String(text)) => serde_json::from_str::<Value>(text).ok().filter(Value::is_object).unwrap_or(fallback),
        Some(value @ Value::Object(_)) => value.clone(),
        _ => fallback,
    }
}

/// The act arguments that are validated up front (before any dispatch), so a bad call is side-effect free.
struct ActCall {
    text: Option<String>,
    checked: Option<bool>,
    keys: Vec<String>,
    count: u64,
    button: String,
    click_count: i64,
    modifiers: Modifiers,
    position: Option<(f64, f64)>,
    force: bool,
    submit: bool,
    delay_ms: f64,
    delta_x: f64,
    delta_y: f64,
    to: Option<String>,
    select_by: String,
    select_wanted: Vec<Value>,
}

fn parse_act_call(kind: ActKind, args: &Value) -> anyhow::Result<ActCall> {
    let force = bool_arg(args, "force", false)?;
    let submit = bool_arg(args, "submit", false)?;
    let text = act_text(args)?;
    let checked = act_checked_arg(args)?;
    let keys: Vec<String> = if kind == ActKind::Press {
        let raw = args.get("key").filter(|value| !value.is_null()).or_else(|| args.get("keys").filter(|value| !value.is_null()));
        let keys: Vec<String> = match raw {
            Some(Value::String(key)) => vec![key.clone()],
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(str::to_string).ok_or_else(|| anyhow!("key must be a string or an array of strings")))
                .collect::<anyhow::Result<Vec<_>>>()?,
            _ => bail!("press needs a key, like \"Enter\", \"Control+A\" or [\"Tab\", \"Tab\", \"Enter\"]"),
        };
        if keys.is_empty() {
            bail!("press needs a key, like \"Enter\", \"Control+A\" or [\"Tab\", \"Tab\", \"Enter\"]");
        }
        for combo in &keys {
            parse_act_combo(combo)?;
        }
        keys
    } else {
        Vec::new()
    };
    let count = args.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, 100);
    let button = string(args, "button").unwrap_or_else(|| "left".into());
    if matches!(kind, ActKind::Click | ActKind::DoubleClick) && !matches!(button.as_str(), "left" | "right" | "middle") {
        bail!("button must be left, right or middle");
    }
    let default_count = match kind {
        ActKind::DoubleClick => 2,
        _ if bool_arg(args, "double", false)? => 2,
        _ => 1,
    };
    let click_count = args.get("clickCount").and_then(Value::as_i64).unwrap_or(default_count).clamp(1, 3);
    let modifiers = if matches!(kind, ActKind::Click | ActKind::DoubleClick) { act_modifiers(args)? } else { Modifiers::NONE };
    let to = string(args, "to");
    if let Some(edge) = &to
        && !matches!(edge.as_str(), "top" | "bottom" | "left" | "right")
    {
        bail!("to must be top, bottom, left or right");
    }
    Ok(ActCall {
        text,
        checked,
        keys,
        count,
        button,
        click_count,
        modifiers,
        position: position_arg(args),
        force,
        submit,
        delay_ms: args.get("delay").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 2_000.0),
        delta_x: args.get("deltaX").and_then(Value::as_f64).unwrap_or(0.0),
        delta_y: args.get("deltaY").and_then(Value::as_f64).unwrap_or(0.0),
        to,
        select_by: string(args, "by").unwrap_or_else(|| "valueOrLabel".into()),
        select_wanted: if kind == ActKind::Select { act_select_wanted(args)? } else { Vec::new() },
    })
}

/// Focuses the target for a key/text action, with the granular non-human tool's refusal wording.
async fn act_focus_for_keys(driver: &dyn TabDriver, target: &ActTarget) -> anyhow::Result<()> {
    act_scroll_into_view(driver, target).await?;
    if !act_focus(driver, target).await? {
        bail!("{} did not take focus (it may be disabled, hidden or not focusable), so no keys were sent", target.label);
    }
    Ok(())
}

/// Performs one sub-action on an already-resolved target and returns its result fields (never any typed text).
async fn execute_act(driver: &dyn TabDriver, target: &ActTarget, kind: ActKind, call: &ActCall) -> anyhow::Result<serde_json::Map<String, Value>> {
    let mut out = serde_json::Map::new();
    let label = &target.label;
    match kind {
        ActKind::Click | ActKind::DoubleClick => {
            if act_disabled(target) && !call.force {
                bail!("{label} is disabled; pass force: true to click anyway")
            }
            act_click(driver, target, &call.button, call.click_count, call.modifiers, call.position).await?;
            out.insert("clicked".into(), json!(label));
        }
        ActKind::Hover => {
            let (x, y) = act_point(driver, target, call.position).await?;
            driver.pointer(PointerEvent::Move { x, y, modifiers: Modifiers::NONE }).await.map_err(|error| anyhow!("act could not hover {label}: {error}"))?;
            out.insert("hovered".into(), json!(label));
        }
        ActKind::Focus => {
            if act_disabled(target) && !call.force {
                bail!("{label} is disabled; pass force: true to focus anyway")
            }
            act_scroll_into_view(driver, target).await?;
            if !act_focus(driver, target).await? {
                bail!("{label} did not take focus (it may be disabled, hidden or not focusable)");
            }
            out.insert("focused".into(), json!(true));
        }
        ActKind::Press => {
            act_focus_for_keys(driver, target).await?;
            for _ in 0..call.count {
                for combo in &call.keys {
                    act_press_combo(driver, combo).await?;
                }
            }
            out.insert("pressed".into(), json!(call.keys));
        }
        ActKind::Type => {
            let text = call.text.clone().ok_or_else(|| anyhow!("act type needs text"))?;
            act_focus_for_keys(driver, target).await?;
            act_type_text(driver, &text, call.delay_ms).await?;
            if call.submit {
                act_press_combo(driver, "Enter").await?;
                out.insert("submitted".into(), json!(true));
            }
            out.insert("typed".into(), json!(text.chars().count()));
        }
        ActKind::Fill => {
            let probe = act_probe(driver, target).await?;
            if probe.tag == "SELECT" {
                let text = call.text.clone().ok_or_else(|| anyhow!("{label} is a select; pass the option's value or label as text"))?;
                let selected = act_select_node(driver, target, "valueOrLabel", vec![json!(text)]).await?;
                out.insert("filled".into(), json!(label));
                out.insert("selected".into(), selected);
            } else if probe.input_type == "file" {
                bail!("{label} is a file input; use upload");
            } else if probe.input_type == "checkbox" || probe.input_type == "radio" {
                let desired = match (call.checked, &call.text) {
                    (Some(checked), _) => checked,
                    (None, Some(value)) => !matches!(value.to_ascii_lowercase().as_str(), "false" | "off" | "no" | "0" | "unchecked" | ""),
                    (None, None) => bail!("{label} is a {}; pass checked: true or false", probe.input_type),
                };
                if probe.checked != desired {
                    if probe.input_type == "radio" && !desired {
                        bail!("{label} is a radio button; check another option instead of unchecking it");
                    }
                    act_click(driver, target, "left", 1, Modifiers::NONE, None).await?;
                    let now = act_call_on_node(driver, target, ACT_CHECKED_DECLARATION, Vec::new()).await?;
                    if now.as_bool() != Some(desired) {
                        bail!("Clicking {label} did not change its checked state");
                    }
                }
                out.insert("filled".into(), json!(label));
                out.insert("checked".into(), json!(desired));
            } else {
                if call.checked.is_some() {
                    bail!("{label} is not a checkbox; pass text instead of checked");
                }
                let text = call.text.clone().ok_or_else(|| anyhow!("act fill needs text (or value): the text to set"))?;
                if !call.force {
                    if probe.disabled {
                        bail!("{label} is disabled");
                    }
                    if probe.read_only {
                        bail!("{label} is read-only");
                    }
                    if !probe.editable {
                        bail!("{label} is not editable; act fill needs a text field, textarea or contenteditable (use click/press for other elements)");
                    }
                    match ax_bounds(driver, target.backend_node_id).await {
                        Some(bounds) if bounds_point(&bounds, None).is_some() => {}
                        _ => bail!("{label} is not visible; pass force: true to fill anyway"),
                    }
                }
                act_scroll_into_view(driver, target).await?;
                if !act_focus(driver, target).await? {
                    bail!("{label} did not take focus (it may be disabled, hidden, covered or not editable), so nothing was typed");
                }
                act_press_combo(driver, "Control+A").await?;
                if text.is_empty() {
                    act_press_combo(driver, "Backspace").await?;
                } else {
                    act_type_text(driver, &text, call.delay_ms).await?;
                }
                if call.submit {
                    act_press_combo(driver, "Enter").await?;
                    out.insert("submitted".into(), json!(true));
                }
                if probe.tag == "INPUT" || probe.tag == "TEXTAREA" {
                    let verified = act_call_on_node(driver, target, ACT_VERIFY_DECLARATION, vec![json!(text)]).await?;
                    if verified.as_bool() != Some(true) {
                        bail!("act fill did not set the value on {label} (the field may have rejected or reformatted the input)");
                    }
                }
                out.insert("filled".into(), json!(label));
                out.insert("valueLength".into(), json!(text.chars().count()));
            }
        }
        ActKind::Select => {
            let probe = act_probe(driver, target).await?;
            if probe.tag != "SELECT" {
                bail!("{label} is not a <select>; act select needs a select element (for a custom dropdown, click it and act on the option node)");
            }
            let selected = act_select_node(driver, target, &call.select_by, call.select_wanted.clone()).await?;
            out.insert("selected".into(), selected);
        }
        ActKind::Scroll | ActKind::ScrollIntoView => {
            act_scroll_into_view(driver, target).await?;
            if kind == ActKind::Scroll
                && let Some(edge) = &call.to
            {
                let expression = match edge.as_str() {
                    "top" => "window.scrollTo(0, 0)",
                    "left" => "window.scrollTo(0, window.scrollY)",
                    "right" => "window.scrollTo(document.documentElement.scrollWidth, window.scrollY)",
                    _ => "window.scrollTo(0, document.documentElement.scrollHeight)",
                };
                driver
                    .protocol_send("Runtime.evaluate", json!({ "expression": expression, "returnByValue": false }))
                    .await
                    .map_err(|error| anyhow!("act could not scroll {label} to the {edge}: {error}"))?;
            } else if kind == ActKind::Scroll && (call.delta_x != 0.0 || call.delta_y != 0.0) {
                let bounds = ax_bounds(driver, target.backend_node_id).await;
                let (x, y) = bounds.as_ref().and_then(|bounds| bounds_point(bounds, None)).ok_or_else(|| {
                    anyhow!(
                        "{label} has no visible box to scroll over (backendNodeId {}); it may be hidden or detached, so no input was sent",
                        target.backend_node_id
                    )
                })?;
                driver
                    .pointer(PointerEvent::Wheel { x, y, delta_x: call.delta_x, delta_y: call.delta_y, modifiers: Modifiers::NONE })
                    .await
                    .map_err(|error| anyhow!("act could not scroll over {label}: {error}"))?;
            }
            let state = act_scroll_state(driver).await;
            out.insert("scrollX".into(), state.get("x").cloned().unwrap_or(json!(0.0)));
            out.insert("scrollY".into(), state.get("y").cloned().unwrap_or(json!(0.0)));
            out.insert("scrollHeight".into(), state.get("height").cloned().unwrap_or(json!(0.0)));
            out.insert("viewportHeight".into(), state.get("clientHeight").cloned().unwrap_or(json!(0.0)));
            let (y, height, client) = (
                state.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                state.get("height").and_then(Value::as_f64).unwrap_or(0.0),
                state.get("clientHeight").and_then(Value::as_f64).unwrap_or(0.0),
            );
            out.insert("atBottom".into(), json!(height > 0.0 && y + client >= height - 2.0));
        }
    }
    Ok(out)
}

struct ActTool;

#[async_trait]
impl Tool for ActTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "act".into(),
            description: "Act on one element by its ax_snapshot identity: pass `ref` (like \"e12\", from this tab's last ax_snapshot) and/or `backend_node_id` (the same snapshot's backend_node_id); the two must agree when both are given. Never a CSS selector, name or id from the page, and never JavaScript. Actions: click (button, clickCount/double, modifiers, position, force), dblclick, fill/setValue (text replaces the field; a <select> picks the option, a checkbox/radio takes `checked`), type (text appended key by key; optional delay, submit), press/key (key combo or list, count repeats), hover, select (values/value by valueOrLabel default, or by value/label/index), scroll (deltaX/deltaY wheel over the element, or `to` top/bottom/left/right, else scrolls it into view), scrollIntoView, focus. The target is rechecked right before dispatch (a detached or replaced node, an unknown/stale ref, or a page change fails clearly and sends nothing). Text is plain caller text, never echoed in the result or errors; secrets use vault_fill/fill_secret instead. Returns {ok, action, target, backend_node_id, ref?, aftermath:{urlChanged, navigated, dialog, challenges}, plus the sub-action's fields (clicked/hovered/focused/filled/typed/pressed/selected/scroll*)}. Inherits the granular tools' read-only, handoff and lease gating.".into(),
            input_schema: object(
                json!({
                    "tab": browse_core::tab_schema(),
                    "action": { "type": "string", "enum": ["click", "dblclick", "fill", "setValue", "type", "press", "key", "hover", "select", "scroll", "scrollIntoView", "focus"], "description": "The sub-action. Required." },
                    "ref": { "type": "string", "description": "ax_snapshot ref of the target, like \"e12\" (from this tab's last ax_snapshot)." },
                    "target_ref": { "type": "string", "description": "Alias for `ref`." },
                    "backendNodeId": { "type": "integer", "minimum": 1, "description": "CDP backend node id of the target, as reported by ax_snapshot." },
                    "backend_node_id": { "type": "integer", "minimum": 1, "description": "Alias for `backendNodeId`." },
                    "text": { "type": "string", "description": "Text for fill (replaces) and type (appends). Plain text only; never returned." },
                    "value": { "description": "Alias for `text` (fill/type), or the option(s) for select." },
                    "checked": { "type": "boolean", "description": "For fill on a checkbox/radio/switch." },
                    "key": { "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }], "description": "For press: \"Enter\", \"Control+A\", or a list pressed in order." },
                    "keys": { "type": "array", "items": { "type": "string" }, "description": "Alias list form of `key`." },
                    "count": { "type": "integer", "description": "For press: repeat the key(s) (1..100, default 1)." },
                    "values": { "description": "For select: the option value(s) or label(s) to select." },
                    "by": { "type": "string", "enum": ["valueOrLabel", "value", "label", "index"], "description": "For select: how `values` match options. Defaults to valueOrLabel." },
                    "button": { "type": "string", "enum": ["left", "right", "middle"], "description": "For click. Defaults to left." },
                    "clickCount": { "type": "integer", "description": "For click: 2 for a double click (1..3)." },
                    "double": { "type": "boolean", "description": "For click: shorthand for clickCount 2." },
                    "modifiers": { "type": "array", "items": { "type": "string", "enum": ["Shift", "Control", "Alt", "Meta", "ControlOrMeta"] }, "description": "Keys held during a click." },
                    "position": { "type": "object", "properties": { "x": { "type": "number" }, "y": { "type": "number" } }, "required": ["x", "y"], "description": "Click/hover point relative to the element's top-left corner instead of its center." },
                    "deltaX": { "type": "number", "description": "For scroll: horizontal wheel delta in pixels." },
                    "deltaY": { "type": "number", "description": "For scroll: vertical wheel delta (positive scrolls down)." },
                    "to": { "type": "string", "enum": ["top", "bottom", "left", "right"], "description": "For scroll: jump the document to an edge." },
                    "force": { "type": "boolean", "description": "Skip the disabled/visible/editable checks (a box is still required to click or hover)." },
                    "submit": { "type": "boolean", "description": "For fill/type: press Enter afterwards." },
                    "delay": { "type": "number", "description": "For type/fill: extra milliseconds between keys (0..2000)." },
                    "timeout": { "type": "integer", "description": "Milliseconds bounding the whole act call (default 10000, plus dispatch room)." },
                }),
                &["tab", "action"],
            ),
            output_schema: Some(browse_core::output_schema(
                json!({
                    "ok": { "type": "boolean" },
                    "action": { "type": "string" },
                    "target": { "type": "string" },
                    "backend_node_id": { "type": "integer" },
                    "ref": { "type": "string" },
                    "aftermath": { "type": "object" },
                    "clicked": { "type": "string" },
                    "hovered": { "type": "string" },
                    "focused": { "type": "boolean" },
                    "filled": { "type": "string" },
                    "valueLength": { "type": "integer" },
                    "checked": { "type": "boolean" },
                    "typed": { "type": "integer" },
                    "submitted": { "type": "boolean" },
                    "pressed": { "type": "array", "items": { "type": "string" } },
                    "selected": { "type": "array" },
                    "scrollX": { "type": "number" },
                    "scrollY": { "type": "number" },
                    "scrollHeight": { "type": "number" },
                    "viewportHeight": { "type": "number" },
                    "atBottom": { "type": "boolean" },
                }),
                &["ok", "action", "target", "backend_node_id"],
            )),
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let kind = parse_act_action(&args)?;
        act_refusals(&args)?;
        let call = parse_act_call(kind, &args)?;
        let tab_value = args.get("tab").filter(|value| !value.is_null()).ok_or_else(|| anyhow!("{}", browse_core::MISSING_TAB))?.clone();
        let tab = ctx.browser.resolve_tab(&tab_value)?;
        // The granular tools' gates, inherited before any CDP work: read-only/handoff through check_input
        // (scroll keeps its read-only exemption) and the lease through the sub-action's granular name.
        ctx.check_input(tab, kind.granular(), kind.allow_read_only()).await?;
        ctx.browser.check_lease(kind.granular(), tab).await?;
        let driver = protocol_driver(&ctx, tab).await?;
        let target = resolve_act_target(&*driver, tab, &args).await?;
        let before = driver.frames().await.ok().and_then(|frames| frames.first().map(|frame| (frame.document.0, frame.url.clone())));
        let limit_ms = clamped_int(&args, "timeout", 10_000, 0, 300_000)?;
        let limit = Duration::from_millis(((limit_ms + 10_000).max(11_000)) as u64);
        let work = execute_act(&*driver, &target, kind, &call);
        let extra = match tokio::time::timeout(limit, work).await {
            Ok(result) => result?,
            Err(_) => bail!("act did not finish within {} s: the browser stopped answering; try again, or check the tab", limit.as_secs()),
        };
        let after = driver.frames().await.ok().and_then(|frames| frames.first().map(|frame| (frame.document.0, frame.url.clone())));
        let (url_changed, navigated) = match (&before, &after) {
            (Some((before_doc, before_url)), Some((after_doc, after_url))) => (before_url != after_url, before_doc != after_doc),
            _ => (false, false),
        };
        let mut out = json!({
            "ok": true,
            "action": kind.canonical(),
            "target": target.label,
            "backend_node_id": target.backend_node_id,
            "aftermath": { "urlChanged": url_changed, "navigated": navigated, "dialog": null, "challenges": [] },
        });
        if let Some(reference) = &target.reference {
            out["ref"] = json!(reference);
        }
        if let Some(map) = out.as_object_mut() {
            map.extend(extra);
        }
        Ok(json_output(out))
    }
}

// ---------------------------------------------------------------------------
// Imprints (encrypted session snapshots)
//
// The pure snapshot/envelope/store core lives in `rowser-imprint` (extracted in P2); this module
// re-exports it for compatibility (`rowse::ImprintEnvelope`, `encrypt_imprint`, `origin_of`, ...) and
// keeps only the driver-bound half: capture/restore against a `TabDriver` plus the
// `imprint_save`/`imprint_clone` tools. No plaintext is ever written to disk, and no imprint value is
// ever returned by a tool: only counts, hashes and the declared coverage.

pub use rowser_imprint::{
    CaptureInfo, ImprintEnvelope, ImprintFileStore, ImprintKeySource, ImprintSnapshot, IndexedDbCapture, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES,
    MAX_STORAGE_BYTES, MAX_STORED_IMPRINTS, StoragePairs, cookie_matches_origin, decrypt_imprint, decrypt_snapshot, default_imprint_dir, drop_expired_cookies,
    encrypt_imprint, encrypt_imprint_with_capture, host_of_origin, imprint_dir_from_env, imprint_key, imprint_key_from_base64, imprint_key_source,
    imprint_persistence_enabled, is_cookie_expired, max_imprint_file_bytes, normalize_cookie, normalize_cookies, origin_in_scope, origin_of,
    parse_storage_result, persistent_imprint_store, persistent_store_decision, resolve_imprint_dir, storage_payload_bytes, storage_restore_expression,
    validate_imprint_id, validate_storage_caps, validate_storage_caps_for, validate_storage_scope, validate_storage_scope_for,
};

static IMPRINTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn imprint_store() -> &'static Mutex<HashMap<String, String>> {
    IMPRINTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Refuses a new in-memory imprint once the cache holds as many entries as the file store allows
/// (`MAX_STORED_IMPRINTS`); nothing is evicted silently. An existing id may still be replaced.
fn insert_memory_imprint(store: &mut HashMap<String, String>, imprint_id: &str, serialized: String) -> anyhow::Result<()> {
    if !store.contains_key(imprint_id) && store.len() >= MAX_STORED_IMPRINTS {
        bail!("ResourceExhausted: the in-memory imprint store already holds {MAX_STORED_IMPRINTS} imprints ({MAX_STORED_IMPRINTS} max); refusing another");
    }
    store.insert(imprint_id.to_string(), serialized);
    Ok(())
}

/// Early capacity check before capture/encryption; [`insert_memory_imprint`] re-checks atomically on insert.
fn ensure_memory_imprint_capacity(store: &HashMap<String, String>) -> anyhow::Result<()> {
    if store.len() >= MAX_STORED_IMPRINTS {
        bail!("ResourceExhausted: the in-memory imprint store already holds {MAX_STORED_IMPRINTS} imprints ({MAX_STORED_IMPRINTS} max); refusing another");
    }
    Ok(())
}

fn now_unix() -> i64 {
    (browse_core::time::now_ms() / 1000) as i64
}

/// The main frame id and its origin: capture/restore run in that frame's isolated world, so a tab
/// without a readable main frame is an error, never a silent skip.
async fn main_frame(driver: &dyn TabDriver) -> anyhow::Result<(browse_core::FrameId, Option<String>)> {
    let frames = driver.frames().await.map_err(|error| anyhow!("couldn't read the tab's frames: {error}"))?;
    let main = frames.first().ok_or_else(|| anyhow!("the tab reported no main frame; refusing an imprint operation without a realm"))?;
    Ok((main.id.clone(), origin_of(&main.url)))
}

/// Runs `expression` in the driver's isolated world for `frame` and returns its JSON value. The
/// isolated world is the point: page scripts that poison `Object.entries`, `Storage.prototype` or the
/// `localStorage` global in the main world cannot see or alter this execution.
async fn evaluate_isolated(driver: &dyn TabDriver, frame: &browse_core::FrameId, expression: &str) -> anyhow::Result<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Isolated };
    match driver.evaluate(&realm, expression, CallOptions::default()).await {
        Ok(Ok(Evaluated::Json(value))) => Ok(value),
        Ok(Ok(Evaluated::Node(_) | Evaluated::Object(_))) => bail!("the page returned a non-JSON value for the storage script"),
        Ok(Err(error)) => bail!("the page rejected the storage script: {}", error.message),
        Err(error) => bail!("couldn't run the storage script in the tab's isolated world: {error}"),
    }
}

/// The storage capture expression (`JSON.stringify` of both storages), evaluated in the isolated world.
const STORAGE_CAPTURE_EXPRESSION: &str = "JSON.stringify({local:Object.entries(localStorage),session:Object.entries(sessionStorage)})";

/// Captures cookies + storage from a Raptor tab driver.
///
/// - Cookies use the crate's CHIPS-aware normalization ([`normalize_cookies`]): `partitionKey`,
///   `sourceScheme`, `sourcePort`, `sameParty`, `priority` and `expires` are preserved, and cookies
///   already expired at capture time are dropped.
/// - Storage is read in the main frame's **isolated world**, so page scripts that overwrite
///   `Object.entries`, `Storage.prototype.getItem` or the `localStorage` global in the main world
///   cannot poison the capture.
/// - With a non-empty `origins` filter the main frame origin must be inside it (exact origin match
///   after normalization) before storage is read: no silently partial capture. Entries are capped by
///   [`MAX_IMPRINT_ENTRIES`] and storage bytes by [`MAX_STORAGE_BYTES`], both fail-closed without
///   truncation.
///
/// The snapshot origins are the filter when given, else the main frame's origin.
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
    let cookies = normalize_cookies(&raw_cookies, origins, now_unix());
    let (frame, main_origin) = main_frame(driver).await?;
    if !origins.is_empty() {
        let current = main_origin.clone().ok_or_else(|| {
            anyhow!("the main frame has no http(s) origin, so it cannot be checked against the origins filter; pass no origins or open an http(s) page")
        })?;
        if !origin_in_scope(origins, &current) {
            bail!(
                "capture scope: the main frame origin {current} is outside the requested origins; refusing to read storage for a capture that would be silently partial (host-only filters must also name the tab's full origin)"
            );
        }
    }
    let value = evaluate_isolated(driver, &frame, STORAGE_CAPTURE_EXPRESSION).await?;
    let (local_storage, session_storage) = parse_storage_result(&json!({ "result": { "value": value } }))?;
    validate_storage_caps_for(&local_storage, &session_storage)?;
    let entries = cookies.len() + local_storage.len() + session_storage.len();
    if entries > MAX_IMPRINT_ENTRIES {
        bail!("ResourceExhausted: the captured session exceeds MAX_IMPRINT_ENTRIES ({MAX_IMPRINT_ENTRIES} entries); refusing to capture it as an imprint");
    }
    Ok(ImprintSnapshot {
        version: 1,
        origins: if origins.is_empty() { main_origin.into_iter().collect() } else { origins.to_vec() },
        cookies,
        local_storage,
        session_storage,
        // IndexedDB is not captured here: the snapshot declares the exclusion (PartialCapture, P2-04).
        capture: CaptureInfo::partial_without_indexed_db(),
    })
}

/// Sets a snapshot's cookies on a driver (`Storage.setCookies`). Call before navigating a clone.
/// Cookies already expired at restore time are dropped first (a snapshot can outlive them);
/// CHIPS fields ride along untouched.
pub async fn set_imprint_cookies(driver: &dyn TabDriver, cookies: &[Value]) -> anyhow::Result<()> {
    let cookies = drop_expired_cookies(cookies.to_vec(), now_unix());
    if cookies.is_empty() {
        return Ok(());
    }
    driver.protocol_send("Storage.setCookies", json!({ "cookies": cookies })).await.map_err(|error| anyhow!("couldn't set cookies on the clone: {error}"))?;
    Ok(())
}

/// Restores a snapshot's local/session storage on a driver, in the main frame's isolated world.
///
/// Refuses unless the tab's current origin is one of the snapshot origins: restoring storage on a
/// foreign origin would write a session into a stranger's `localStorage`. The expression is the
/// crate's [`storage_restore_expression`] (JSON-injected, escaped, capped at [`MAX_STORAGE_BYTES`]).
pub async fn restore_imprint_storage(driver: &dyn TabDriver, snapshot: &ImprintSnapshot) -> anyhow::Result<()> {
    let (frame, main_origin) = main_frame(driver).await?;
    let current = main_origin.ok_or_else(|| anyhow!("the tab has no http(s) origin; refusing to restore storage off-origin"))?;
    validate_storage_scope(snapshot, &current)?;
    let expression = storage_restore_expression(snapshot)?;
    evaluate_isolated(driver, &frame, &expression).await.map(|_| ())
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
            description: "Capture a Raptor tab's session as an encrypted imprint: cookies (filtered to `origins` when given), localStorage and sessionStorage, ChaCha20-Poly1305-encrypted. IndexedDB is NOT captured: the result always declares partial:true with capture.indexedDB {included:false, reason:\"not_implemented\", explicit_partial:true}. With OPENCODE_BROWSER_IMPRINT_KEY set the envelope persists atomically (0600, dir OPENCODE_BROWSER_IMPRINT_DIR or the relay state dir) and survives restarts (persisted:true); without it the imprint lives only in this process's memory (persisted:false). Returns {imprint_id, name?, sha256, entries, bytes, encrypted: true, algorithm, persisted, partial, capture} — counts and hashes only, never values. Requires a Rowser Raptor tab (spawn_raptor), never an extension/profile tab.".into(),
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
                    "persisted": { "type": "boolean" },
                    "partial": { "type": "boolean" },
                    "capture": { "type": "object" },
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
                .map(|item| {
                    item.as_str()
                        .map(|text| text.trim().to_string())
                        .filter(|text| !text.is_empty())
                        .ok_or_else(|| anyhow!("origins must be an array of strings"))
                })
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
                    st.tabs.values().filter(|tab| !tab.closing && tab.direct().is_some_and(|direct| Arc::ptr_eq(&direct.entry, &entry))).map(|tab| tab.id).min()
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
        {
            let memory = imprint_store().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            ensure_memory_imprint_capacity(&memory)?;
        }
        let snapshot = capture_imprint(&*raw, &origins).await?;
        snapshot.capture.validate()?;
        let capture = snapshot.capture.clone();
        let partial = capture.is_partial();
        let entries = snapshot.cookies.len() + snapshot.local_storage.len() + snapshot.session_storage.len();
        let mut plaintext = serde_json::to_vec(&snapshot)?;
        if plaintext.len() > MAX_IMPRINT_BYTES {
            plaintext.fill(0);
            bail!("ResourceExhausted: the captured session exceeds MAX_IMPRINT_BYTES ({MAX_IMPRINT_BYTES} bytes); refusing to save it as an imprint");
        }
        // Persistence needs a stable env key (see persistent_store_decision); without one the imprint is
        // memory-only and the result says so (`persisted:false`) instead of leaving unreadable ciphertext.
        let store = persistent_imprint_store()?;
        let persisted = store.is_some();
        let imprint_id = {
            let mut id = format!("imp-{}", browse_core::rand::random_hex(8));
            loop {
                let in_memory = imprint_store().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains_key(&id);
                let on_disk = match &store {
                    Some(store) => store.exists(&id)?,
                    None => false,
                };
                if !in_memory && !on_disk {
                    break id;
                }
                id = format!("imp-{}", browse_core::rand::random_hex(8));
            }
        };
        let origin = aad_origin(&snapshot.origins, snapshot.origins.first().map(String::as_str));
        let envelope = encrypt_imprint_with_capture(
            &plaintext,
            &imprint_key()?,
            &imprint_id,
            &origin,
            string(&args, "name"),
            snapshot.origins.clone(),
            entries,
            capture.clone(),
        );
        plaintext.fill(0);
        let envelope = envelope?;
        let sha256 = envelope.sha256.clone();
        let bytes = envelope.bytes;
        let name = envelope.name.clone();
        // Fail closed: a configured store that cannot persist the envelope fails the save outright;
        // the in-memory cache is only a cache, never a silent fallback for a configured store.
        if let Some(store) = &store {
            store.save(&envelope)?;
        }
        {
            let mut memory = imprint_store().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            insert_memory_imprint(&mut memory, &imprint_id, serde_json::to_string(&envelope)?)?;
        }
        let mut out = json!({
            "imprint_id": imprint_id,
            "sha256": sha256,
            "entries": entries,
            "bytes": bytes,
            "encrypted": true,
            "algorithm": "chacha20poly1305",
            "persisted": persisted,
            "partial": partial,
            "capture": serde_json::to_value(&capture)?,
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
            description: "Clone an imprint saved by imprint_save into fresh isolated Raptors: decrypts it in memory, sets its cookies before navigation, navigates to `url` or the first saved origin, waits for load, restores storage, and verifies best-effort. Each clone is its own Raptor process/profile. Returns {imprint_id, raptor_ids, tabs, partial, capture} — partial/capture repeat the imprint's declared coverage (IndexedDB is excluded by PartialCapture; clones never pretend to restore it). The imprint_id is required explicitly.".into(),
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
                    "partial": { "type": "boolean" },
                    "capture": { "type": "object" },
                }),
                &["imprint_id", "raptor_ids", "tabs"],
            )),
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let requested_id = string(&args, "imprint_id").ok_or_else(|| anyhow!("imprint_clone needs an imprint_id: the id imprint_save returned"))?;
        let imprint_id = validate_imprint_id(&requested_id)?;
        let count = clamped_int(&args, "count", 1, 1, 8)? as usize;
        let mut flank = parse_flank(&args)?;
        resolve_flank_proxy_ref(&ctx, &args, &mut flank).await?;
        let url_arg = string(&args, "url");
        // Lookup: in-memory cache first, then the on-disk store (only when an env key configures it). A
        // present-but-corrupt on-disk envelope fails closed here; it never falls back to "not found".
        let envelope: ImprintEnvelope = {
            let cached = imprint_store().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&imprint_id).cloned();
            match cached {
                Some(stored) => serde_json::from_str(&stored).context("the stored imprint envelope is unreadable")?,
                None => match persistent_imprint_store()? {
                    Some(store) => match store.load(&imprint_id)? {
                        Some(envelope) => envelope,
                        None => bail!(
                            "no imprint with id `{imprint_id}` in this relay's memory or its imprint store; imprint_save returns the ids it created (without OPENCODE_BROWSER_IMPRINT_KEY imprints live only in memory and don't survive a relay restart)"
                        ),
                    },
                    None => bail!(
                        "no imprint with id `{imprint_id}` in this relay's memory; imprint_save returns the ids it created (without OPENCODE_BROWSER_IMPRINT_KEY imprints live only in memory and don't survive a relay restart)"
                    ),
                },
            }
        };
        let snapshot = decrypt_snapshot(&envelope, &imprint_key()?)?;
        // Caps are checked before any Raptor spawns: an oversize restore must fail with no process opened.
        validate_storage_caps(&snapshot)?;
        let capture = snapshot.capture.clone();
        let partial = capture.is_partial();
        let relay = relay()?;
        let target = match url_arg.clone() {
            Some(url) => url,
            None => match snapshot.origins.first() {
                Some(origin) if origin.contains("://") => origin.clone(),
                Some(origin) => format!("https://{origin}/"),
                None => bail!("the imprint has no saved origin to navigate to; pass url explicitly"),
            },
        };
        // Scope is checked before any Raptor spawns too: storage restored on a foreign origin would land in
        // a stranger's localStorage. With no storage to restore a different origin is a legitimate target.
        if !(snapshot.local_storage.is_empty() && snapshot.session_storage.is_empty()) {
            let target_origin = origin_of(&target)
                .ok_or_else(|| anyhow!("the clone target has no http(s) origin; refusing to spawn a clone whose storage could not be restored"))?;
            validate_storage_scope(&snapshot, &target_origin)?;
        }
        let mut spawned: Vec<(String, i64, Arc<DriverEntry>)> = Vec::new();
        let work = async {
            for _ in 0..count {
                let raptor_id = generate_raptor_id(&relay)?;
                let (entry, tab) = spawn_raptor_inner(&relay, flank.clone(), None, &TabOptions::default(), &raptor_id).await?;
                // Real provenance: a later vault audit of a clone names its source imprint.
                relay.st().raptor_provenance.insert(raptor_id.clone(), RaptorProvenance { hunt_id: None, imprint_id: Some(imprint_id.clone()) });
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
            for (raptor_id, _, entry) in &spawned {
                relay.st().raptor_provenance.remove(raptor_id);
                relay.disconnect_driver(entry, true).await;
            }
            return Err(error);
        }
        Ok(json_output(json!({
            "imprint_id": imprint_id,
            "raptor_ids": spawned.iter().map(|(id, _, _)| id.clone()).collect::<Vec<_>>(),
            "tabs": spawned.iter().map(|(_, tab, _)| *tab).collect::<Vec<_>>(),
            "partial": partial,
            "capture": serde_json::to_value(&capture)?,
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
        // One HITL owner for a Raptor tab: the HumanControl lease (pauses the agent, audited,
        // journaled) with the in-tab card as its human surface. The legacy relay handoff is kept
        // only for tabs that are not Rowser Raptors (extension/profile).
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
        let outcome = match relay() {
            Ok(relay) => {
                relay.await_tab(tab).await;
                relay.usable_tab(tab)?;
                relay.note_call_tab(tab);
                if relay.is_direct_tab(tab) {
                    crate::human_control::run_flare(&relay, tab, &origin, &raptor_id, &message, timeout).await?
                } else {
                    flare_outcome(&relay.run_handoff(tab, &message, timeout).await?.outcome)
                }
            }
            Err(_) => flare_outcome(&ctx.browser.handoff(tab, &message).await?.outcome),
        };
        Ok(json_output(json!({ "outcome": outcome })))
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
            // Mirrors fill_secret's outputSchema (browse-page/src/schemas.rs, `output_schema("fill_secret")`):
            // vault_fill delegates and returns its output unchanged. Keep the two in sync; the relay can't reuse
            // the page crate's private schema helper.
            output_schema: Some(browse_core::output_schema(
                json!({
                    "url": { "type": "string" },
                    "title": { "type": "string" },
                    "navigated": { "type": "boolean" },
                    "urlChanged": { "type": "object", "properties": { "from": { "type": "string" } } },
                    "from": { "type": "string" },
                    "status": { "type": "integer" },
                    "redirects": { "type": "integer" },
                    "pending": {},
                    "dialog": { "type": "object", "description": "A dialog the page opened; it is paused until you call dialog" },
                    "newTabs": { "type": "array" },
                    "warning": { "type": "string" },
                    "ref": { "type": "string" },
                    "target": { "type": "string" },
                    "filled": { "type": "string" },
                }),
                &["filled"],
            )),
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

// ---------------------------------------------------------------------------
// Hunt (`hunt`): validated parallel Raptor tasks over the rowser-pack scheduler
//
// Contract v1, deliberately minimal and safe:
// - A task may carry only `id` (optional slug, unique), `url` (optional http/https or
//   about:blank, never credentials/userinfo) and `flank` (optional, merged over the
//   hunt-level `flank`). There is no `eval`/`script`/`steps` and no secret field: arbitrary
//   JavaScript is not exposed by hunt, so no secret-registry/egress question arises here.
//   Stored secrets keep their blind path (`vault_fill`/`fill_secret`) in a live Raptor tab.
// - Everything is validated BEFORE any Raptor spawns (shape, ids, urls, concurrency,
//   timeout, mode, barrier): an invalid hunt creates zero Raptors/processes/tabs.
//   A *reachable* URL that fails at load time is per-task `ok:false`, not a validation error.
// - Admission: every hunt of this tool set shares one relay-wide Raptor budget
//   (`OPENCODE_BROWSER_HUNT_MAX_INFLIGHT`, default the hunt Raptor cap) and holds one
//   slot per concurrent Raptor for its whole run. When the budget is saturated, up to
//   `OPENCODE_BROWSER_HUNT_MAX_QUEUE` hunts wait (bounded queue) and further calls are
//   refused with a typed error before any Raptor spawns.
// - Each task runs on its own freshly spawned isolated Raptor process/profile
//   (`spawn_raptor_inner`), optionally opened at `url`, and the Raptor is destroyed when
//   the task ends — on success, failure, FailFast cancellation and global timeout alike.
// - `mode:"collectAll"` (default) returns per-task results including partial failures;
//   `mode:"failFast"` cancels siblings cooperatively and spawns nothing more.
//   `timeoutSeconds` (default 120, 1..=3600) is the global hunt deadline; when it fires
//   the hunt token is cancelled and in-flight tasks drain (Raptors destroyed, no orphans).
// - Supervisor (`supervise`, default true, effective only in `collectAll`): a task whose
//   Raptor driver was lost mid-task (`driver_lost`: Chrome killed/disconnected while the
//   task ran) is retried ONCE on a fresh Raptor under a replacement hunt id, within the
//   remaining global deadline. Only `driver_lost` retries — a refused/unreachable URL
//   (`navigate_failed`) or any other task failure stands as-is, and `failFast` never
//   replaces. A replaced result keeps `previous_raptor_id`/`previous_error` alongside the
//   new `raptor_id`. This is the relay-layer equivalent of `rowser-pack`'s
//   `run_supervised` (behind its test-only `fail` feature, and retrying every `Failed`
//   task under the scheduler root token): classification and the caller parent token both
//   live here, so the supervisor runs here instead of shipping the failpoint feature.
// - `barrier:true` synchronizes all tasks before their executors spawn their Raptors; it
//   requires `concurrency >= tasks.len()` (validated, so it cannot deadlock on the bound).
// - Results are metadata only: hunt/task/raptor ids, tab, outcome, url/title when read,
//   duration. A flank proxy is only ever reported as "configured"; errors are generic
//   codes and never echo a URL, title, proxy or page value. Telemetry is the pack's
//   metadata-only hub (ids/outcome/duration, no free text).
// - Lease: `hunt` names no `tab` (it creates and destroys its own Raptors), so it is
//   deliberately NOT added to the lease write/all lists in `tools.rs`; the per-tab gate
//   only applies to calls that name an existing tab.

/// Maximum tasks in one hunt (also the PackLimits Raptor cap for a hunt).
pub const MAX_HUNT_TASKS: usize = 8;
/// Maximum hunt concurrency (never above [`MAX_HUNT_TASKS`]).
pub const MAX_HUNT_CONCURRENCY: usize = 8;
/// Default global hunt timeout, in seconds.
pub const DEFAULT_HUNT_TIMEOUT_SECONDS: u64 = 120;
/// Maximum global hunt timeout, in seconds.
pub const MAX_HUNT_TIMEOUT_SECONDS: u64 = 3600;
/// Supervisor replacements attempted per `driver_lost` task in `collectAll` (see the
/// hunt contract above). Bounded at 1: a second fresh Chrome for the same task after a
/// kill is a caller decision (re-run the hunt), not an automatic loop.
pub const MAX_HUNT_REPLACEMENTS_PER_TASK: usize = 1;
/// Default Raptor cap across all admitted hunts (one admission slot per concurrent
/// Raptor): the pilot's hunt task cap. Lower it on a smaller host.
pub const DEFAULT_HUNT_MAX_RAPTORS: usize = MAX_HUNT_TASKS;
/// Default number of hunts allowed to wait for admission (bounded queue).
pub const DEFAULT_HUNT_MAX_QUEUE: usize = MAX_HUNT_TASKS;

/// A positive `usize` env override, clamped into `min..=max`; unset, blank or
/// unparsable values fall back to `default` (never a panic).
fn hunt_env_usize(name: &str, default: usize, min: usize, max: usize) -> usize {
    std::env::var(name).ok().and_then(|raw| raw.trim().parse::<usize>().ok()).map(|value| value.clamp(min, max)).unwrap_or(default)
}

/// The Raptor cap for hunts on this host: `OPENCODE_BROWSER_HUNT_MAX_RAPTORS`
/// (1..=[`MAX_HUNT_TASKS`], default [`DEFAULT_HUNT_MAX_RAPTORS`]).
#[must_use]
pub fn hunt_max_raptors() -> usize {
    hunt_env_usize("OPENCODE_BROWSER_HUNT_MAX_RAPTORS", DEFAULT_HUNT_MAX_RAPTORS, 1, MAX_HUNT_TASKS)
}

/// The Pack limits a hunt runs under: one Raptor process and one context per task slot,
/// and one in-flight CDP slot per concurrent task (the executor holds it from barrier
/// release until its Raptor is destroyed). `OPENCODE_BROWSER_HUNT_MAX_RAPTORS` lowers
/// the Raptor/context cap for a smaller host (default [`MAX_HUNT_TASKS`]).
#[must_use]
pub fn hunt_limits() -> PackLimits {
    let raptors = hunt_max_raptors();
    PackLimits { max_raptors: raptors, max_contexts: raptors, max_cdp_inflight: MAX_HUNT_CONCURRENCY.min(raptors) }
}

/// Admission limits for hunts: `max_in_flight` Raptor slots shared by every admitted
/// hunt and `max_waiters` hunts allowed to queue. From
/// `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT` (1..=[`MAX_HUNT_TASKS`], default = the hunt
/// Raptor cap) and `OPENCODE_BROWSER_HUNT_MAX_QUEUE` (0..=[`MAX_HUNT_TASKS`], default
/// [`DEFAULT_HUNT_MAX_QUEUE`]; 0 refuses instead of queueing).
#[must_use]
pub fn hunt_admission_limits() -> AdmissionLimits {
    let max_in_flight = hunt_env_usize("OPENCODE_BROWSER_HUNT_MAX_INFLIGHT", hunt_max_raptors(), 1, MAX_HUNT_TASKS);
    let max_waiters = hunt_env_usize("OPENCODE_BROWSER_HUNT_MAX_QUEUE", DEFAULT_HUNT_MAX_QUEUE, 0, MAX_HUNT_TASKS);
    AdmissionLimits { max_in_flight, max_waiters }
}

/// The admission gate for one relay's hunt tool, from the environment. Hunting more
/// Raptors than the host safely holds is refused (or queued within the bound) before
/// any Chrome spawns, instead of overcommitting the pid cgroup or memory.
#[must_use]
pub fn hunt_admission_controller() -> Arc<AdmissionController> {
    match AdmissionController::new(hunt_admission_limits()) {
        Ok(controller) => Arc::new(controller),
        // The limits come from clamped env values (>= 1 slot), so this is unreachable;
        // a strict gate refuses rather than admitting unbounded work if it ever changes.
        Err(_) => Arc::new(AdmissionController::strict()),
    }
}

/// One validated hunt task: its slug id, optional URL and merged flank. The flank's
/// public form (proxy only ever "configured") is what results may show; the raw flank
/// (which may carry proxy userinfo) never leaves the relay process.
#[derive(Clone)]
pub struct HuntTaskSpec {
    pub id: String,
    pub url: Option<String>,
    pub flank: browse_cdp::browser::FlankConfig,
    pub flank_public: Option<Value>,
    /// The task's validated `flank.proxyRef`, when it named one: resolved into `flank.proxy_auth` by the
    /// hunt tool before any Raptor spawns (parsing stays side-effect free). Never shown in results.
    pub proxy_ref: Option<browse_core::secrets::SecretRef>,
}

impl std::fmt::Debug for HuntTaskSpec {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("HuntTaskSpec").field("id", &self.id).field("url", &self.url).field("flank", &self.flank_public).finish()
    }
}

/// A validated hunt, ready to hand to the pack scheduler. Building one (via
/// [parse_hunt_args]) has no side effects: no Raptor, process or tab exists yet.
#[derive(Clone)]
pub struct HuntRequest {
    pub hunt_id: String,
    pub tasks: Vec<HuntTaskSpec>,
    pub concurrency: usize,
    pub mode: HuntMode,
    pub timeout: Duration,
    pub barrier: bool,
    /// Supervisor on/off as requested (`supervise` argument). Effective only in
    /// `collectAll`; `failFast` never replaces regardless of this flag.
    pub supervise: bool,
}

impl std::fmt::Debug for HuntRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HuntRequest")
            .field("hunt_id", &self.hunt_id)
            .field("tasks", &self.tasks.iter().map(|task| task.id.as_str()).collect::<Vec<_>>())
            .field("concurrency", &self.concurrency)
            .field("mode", &hunt_mode_api_name(self.mode))
            .field("timeout_seconds", &self.timeout.as_secs())
            .field("barrier", &self.barrier)
            .field("supervise", &self.supervise)
            .finish()
    }
}

impl HuntRequest {
    /// The Raptor id this hunt derives for `task_id` (`<hunt_id>-<task_id>`).
    #[must_use]
    pub fn resolved_raptor_id(&self, task_id: &str) -> String {
        format!("{}-{task_id}", self.hunt_id)
    }

    /// The pack [`Hunt`] for this request (validation already done by [parse_hunt_args];
    /// the scheduler re-validates against [`hunt_limits`] before spawning anything).
    #[must_use]
    pub fn to_hunt(&self) -> Hunt {
        let tasks: Vec<HuntTask> = self
            .tasks
            .iter()
            .map(|task| {
                let hunt_task = HuntTask::new(task.id.clone(), task.id.clone());
                match &task.url {
                    Some(url) => hunt_task.with_url(url.clone()),
                    None => hunt_task,
                }
            })
            .collect();
        let mut hunt = Hunt::new(self.hunt_id.clone(), tasks).with_concurrency(self.concurrency).with_mode(self.mode).with_timeout(self.timeout);
        if self.barrier {
            hunt = hunt.with_barrier(Arc::new(tokio::sync::Barrier::new(self.tasks.len())));
        }
        hunt
    }
}

/// The API label of a hunt mode (`collectAll`/`failFast`).
#[must_use]
pub fn hunt_mode_api_name(mode: HuntMode) -> &'static str {
    match mode {
        HuntMode::CollectAll => "collectAll",
        HuntMode::FailFast => "failFast",
    }
}

fn hunt_strict_int(value: &Value) -> Option<i64> {
    if let Some(number) = value.as_u64() {
        i64::try_from(number).ok()
    } else if let Some(number) = value.as_i64() {
        Some(number)
    } else if let Some(number) = value.as_f64() {
        (number.fract() == 0.0 && number >= i64::MIN as f64 && number <= i64::MAX as f64).then_some(number as i64)
    } else {
        None
    }
}

/// Validates one task URL before anything spawns: http/https with a host and no
/// credentials/userinfo, or exactly `about:blank`. Dangerous schemes (`javascript:`,
/// `data:`, `file:`, app schemes, `vault://`) and credential-bearing URLs are refused
/// here, with a generic error that never echoes the URL.
fn validate_hunt_url(raw: &str, index: usize) -> anyhow::Result<String> {
    let url = raw.trim();
    if url.is_empty() {
        bail!("tasks[{index}].url must not be empty; omit it for about:blank");
    }
    if url.len() > 2048 {
        bail!("tasks[{index}].url is too long (at most 2048 characters)");
    }
    if url.chars().any(|character| character.is_whitespace() || character.is_control()) {
        bail!("tasks[{index}].url must not contain whitespace or control characters");
    }
    if url.eq_ignore_ascii_case("about:blank") {
        return Ok("about:blank".into());
    }
    if url.to_ascii_lowercase().contains("vault://") {
        bail!("tasks[{index}].url must not contain a vault:// ref; hunt never takes secrets in a URL");
    }
    let parsed = url::Url::parse(url).map_err(|_| anyhow!("tasks[{index}].url is not a valid http(s) URL"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("tasks[{index}].url scheme is not allowed: hunt only opens http, https or about:blank (javascript:, data: and app URLs are refused)");
    }
    if parsed.host_str().is_none_or(|host| host.is_empty()) {
        bail!("tasks[{index}].url needs a host, like https://example.com/page");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("tasks[{index}].url must not carry credentials (userinfo); hunt never takes secrets in a URL");
    }
    Ok(parsed.to_string())
}

const HUNT_FLANK_KEYS: &[&str] = &["proxy", "proxyBypassList", "timezone", "locale", "viewport", "userAgent", "geolocation"];

fn hunt_flank_object(value: Option<&Value>, where_label: &str) -> anyhow::Result<serde_json::Map<String, Value>> {
    match value {
        None | Some(Value::Null) => Ok(serde_json::Map::new()),
        Some(Value::Object(object)) => {
            for key in object.keys() {
                if !HUNT_FLANK_KEYS.contains(&key.as_str()) {
                    bail!("{where_label}.flank field `{key}` is not supported (allowed: {})", HUNT_FLANK_KEYS.join(", "));
                }
            }
            Ok(object.clone())
        }
        Some(_) => bail!("{where_label}.flank must be an object"),
    }
}

/// Parses and fully validates `hunt` arguments. Every rejection happens here, before
/// any Raptor exists: unknown fields (including `eval`/`script`/`steps`/`tab`), task
/// count/shape, duplicate or invalid ids, dangerous or credential-bearing URLs,
/// concurrency/timeout/mode/barrier values, and flanks. Error messages are generic
/// (field names and task indexes only, never caller values such as a proxy or URL).
pub fn parse_hunt_args(args: &Value) -> anyhow::Result<HuntRequest> {
    let object = args.as_object().ok_or_else(|| anyhow!("hunt arguments must be an object with a tasks array"))?;
    for key in object.keys() {
        if !matches!(key.as_str(), "tasks" | "concurrency" | "mode" | "timeoutSeconds" | "barrier" | "flank" | "supervise") {
            bail!("hunt does not accept field `{key}` (allowed: tasks, concurrency, mode, timeoutSeconds, barrier, flank, supervise)");
        }
    }
    let global_flank = hunt_flank_object(object.get("flank"), "hunt")?;
    let Some(tasks_value) = object.get("tasks").filter(|value| !value.is_null()) else {
        bail!("hunt needs a tasks array with 1 to {MAX_HUNT_TASKS} tasks");
    };
    let task_values = tasks_value.as_array().ok_or_else(|| anyhow!("tasks must be an array of task objects"))?;
    if task_values.is_empty() {
        bail!("tasks must contain at least one task");
    }
    if task_values.len() > MAX_HUNT_TASKS {
        bail!("tasks has {} tasks; the maximum is {MAX_HUNT_TASKS}", task_values.len());
    }
    let concurrency = match object.get("concurrency") {
        None | Some(Value::Null) => 1,
        Some(value) => {
            let number = hunt_strict_int(value).ok_or_else(|| anyhow!("concurrency must be a whole number from 1 to {MAX_HUNT_CONCURRENCY}"))?;
            if !(1..=MAX_HUNT_CONCURRENCY as i64).contains(&number) {
                bail!("concurrency must be from 1 to {MAX_HUNT_CONCURRENCY} (the hunt Raptor cap); got {number}");
            }
            number as usize
        }
    };
    let timeout = match object.get("timeoutSeconds") {
        None | Some(Value::Null) => Duration::from_secs(DEFAULT_HUNT_TIMEOUT_SECONDS),
        Some(value) => {
            let number =
                hunt_strict_int(value).ok_or_else(|| anyhow!("timeoutSeconds must be a whole number of seconds from 1 to {MAX_HUNT_TIMEOUT_SECONDS}"))?;
            if !(1..=MAX_HUNT_TIMEOUT_SECONDS as i64).contains(&number) {
                bail!("timeoutSeconds must be from 1 to {MAX_HUNT_TIMEOUT_SECONDS}; got {number}");
            }
            Duration::from_secs(number as u64)
        }
    };
    let mode = match object.get("mode") {
        None | Some(Value::Null) => HuntMode::CollectAll,
        Some(Value::String(text)) => match text.trim() {
            "collectAll" | "collect_all" => HuntMode::CollectAll,
            "failFast" | "fail_fast" => HuntMode::FailFast,
            _ => bail!("mode must be \"collectAll\" or \"failFast\""),
        },
        Some(_) => bail!("mode must be \"collectAll\" or \"failFast\""),
    };
    let barrier = match object.get("barrier") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => bail!("barrier must be true or false"),
    };
    // Supervisor default on: it only ever retries `driver_lost` in collectAll (see the
    // hunt contract), so enabling it by default cannot turn a refused URL into a retry.
    let supervise = match object.get("supervise") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => bail!("supervise must be true or false"),
    };
    if barrier && concurrency < task_values.len() {
        bail!(
            "barrier needs concurrency >= number of tasks ({}), because tasks wait for each other before spawning; raise concurrency or drop barrier",
            task_values.len()
        );
    }
    let hunt_id = format!("h-{}", browse_core::rand::random_hex(4));
    let mut seen: HashSet<String> = HashSet::new();
    let mut tasks: Vec<HuntTaskSpec> = Vec::with_capacity(task_values.len());
    for (index, item) in task_values.iter().enumerate() {
        let Some(task_object) = item.as_object() else {
            bail!("tasks[{index}] must be an object with id, url and flank");
        };
        for key in task_object.keys() {
            if matches!(key.as_str(), "eval" | "script" | "steps" | "expression") {
                bail!(
                    "tasks[{index}] does not accept `{key}`: hunt v1 takes no arbitrary JavaScript; a task only spawns its Raptor, opens url and reports url/title"
                );
            }
            if !matches!(key.as_str(), "id" | "url" | "flank") {
                bail!("tasks[{index}] does not accept field `{key}` (allowed: id, url, flank)");
            }
        }
        let id = match task_object.get("id") {
            None | Some(Value::Null) => format!("t{}", index + 1),
            Some(Value::String(text)) => validate_raptor_id(text)
                .map_err(|_| anyhow!("tasks[{index}].id must be a lowercase slug like `work-mail` (letters, digits and dashes, starting with a letter)"))?,
            Some(_) => bail!("tasks[{index}].id must be a string slug like `work-mail`"),
        };
        if !seen.insert(id.clone()) {
            bail!("duplicate task id `{id}`: task ids must be unique within a hunt");
        }
        if hunt_id.len() + 1 + id.len() > 64 {
            bail!("tasks[{index}].id is too long: its hunt Raptor id would exceed 64 characters");
        }
        let url = match task_object.get("url") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(validate_hunt_url(text, index)?),
            Some(_) => bail!("tasks[{index}].url must be a string"),
        };
        let mut merged_flank = global_flank.clone();
        for (key, value) in hunt_flank_object(task_object.get("flank"), &format!("tasks[{index}]"))? {
            merged_flank.insert(key, value);
        }
        let proxy_ref = flank_proxy_ref(&Value::Object(merged_flank.clone())).map_err(|_| anyhow!("tasks[{index}].flank.proxyRef is invalid"))?;
        let flank = parse_flank(&json!({ "flank": Value::Object(merged_flank) })).map_err(|_| anyhow!("tasks[{index}].flank is invalid"))?;
        let flank_public = flank_public(&flank);
        tasks.push(HuntTaskSpec { id, url, flank, flank_public, proxy_ref });
    }
    Ok(HuntRequest { hunt_id, tasks, concurrency, mode, timeout, barrier, supervise })
}

/// Maps a spawn failure to a generic per-task error: never the underlying error text,
/// which can carry a URL or navigation detail, and never a proxy value.
///
/// A dead Chrome (killed/disconnected mid-spawn or mid-navigation) surfaces through the
/// driver's typed disconnect texts ("the browser disconnected", "its tab went away",
/// "Target closed", the relay's own "Browser '...' disconnected.", or the 30 s
/// navigation-start timeout in `create_tab_direct`): those classify as
/// [`TaskError::driver_lost`] with the stable message `driver_lost`, which is the only
/// failure the supervisor retries. A refused/unreachable URL fails navigation with its
/// `net::ERR_*` detail and no disconnect text, so it stays `navigate_failed` and is
/// never retried.
fn hunt_task_error(error: &anyhow::Error) -> TaskError {
    let text = format!("{error:#}").to_ascii_lowercase();
    if text.contains("isolated_context_not_available") {
        TaskError::failed("isolated_context_not_available")
    } else if text.contains("already in use") {
        TaskError::failed("raptor_id_in_use")
    } else if text.contains("disconnected")
        || text.contains("tab went away")
        || text.contains("target closed")
        || text.contains("detached while handling")
        || text.contains("didn't start loading within 30 s")
    {
        TaskError::driver_lost("driver_lost")
    } else if text.contains("navigating it failed") {
        TaskError::failed("navigate_failed")
    } else {
        TaskError::failed("raptor_start_failed")
    }
}

/// Destroys the Raptor `raptor_id` belongs to: the known driver entry when the spawn
/// completed, else the entry currently registered under `driver:cdp:<raptor_id>`
/// (the lookup is what makes a cancelled spawn — dropped after registration, before
/// its first tab opened — still drain instead of orphaning the process/profile).
async fn destroy_hunt_raptor(relay: &Arc<Relay>, raptor_id: &str, known: Option<&Arc<DriverEntry>>) {
    let entry = match known {
        Some(entry) => Some(entry.clone()),
        None => {
            let key = format!("driver:cdp:{raptor_id}");
            relay.st().drivers.iter().find(|entry| entry.key == key).cloned()
        }
    };
    if let Some(entry) = entry {
        // Wipe and audit the secret registries of every tab of this hunt Raptor before it disconnects,
        // naming the hunt provenance recorded for it (metadata-only, zero values).
        let (raptor_tabs, provenance) = {
            let st = relay.st();
            (tabs_of_entry(&st, &entry), st.raptor_provenance.get(raptor_id).cloned().unwrap_or_default())
        };
        clear_and_audit_raptor_registries(relay, raptor_id, &raptor_tabs, &provenance).await;
        relay.disconnect_driver(&entry, true).await;
    }
    relay.st().raptor_provenance.remove(raptor_id);
}

/// Last-resort cleanup for a hunt executor future that is dropped without finishing
/// (actor abort after its shutdown grace, or the calling tool future dropped): when
/// armed it spawns the destroy-by-raptor-id cleanup on the current runtime. Normal
/// completion disarms it after awaiting the destroy itself.
struct HuntCleanupGuard {
    relay: Arc<Relay>,
    raptor_id: String,
    armed: bool,
}

impl Drop for HuntCleanupGuard {
    fn drop(&mut self) {
        if self.armed
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            let relay = self.relay.clone();
            let raptor_id = self.raptor_id.clone();
            handle.spawn(async move {
                destroy_hunt_raptor(&relay, &raptor_id, None).await;
            });
        }
    }
}

/// Whether this spawned Raptor's driver is gone (Chrome killed/disconnected).
///
/// A Chrome killed mid-load can still let `spawn_raptor_inner` return `Ok`: navigation
/// was already initiated, and `create_tab_direct`'s load wait ends on the tab-closed
/// event while its frame/title refreshes are best-effort. So a successful spawn is not
/// proof of life. This bounded probe is: the entry must still be connected, the tab
/// must still be registered, and a `frames()` round-trip must still answer (a dead
/// socket fails it typed `Closed`/`Stale`, never a hang past the 5 s bound).
async fn hunt_driver_gone(relay: &Relay, entry: &DriverEntry, tab: i64) -> bool {
    if !entry.connected() {
        return true;
    }
    let raw = {
        let st = relay.st();
        st.tabs.get(&tab).and_then(|tab| tab.direct()).map(|direct| direct.raw_driver.clone())
    };
    let Some(raw) = raw else {
        return true;
    };
    match tokio::time::timeout(Duration::from_secs(5), raw.frames()).await {
        Ok(Ok(_)) => !entry.connected(),
        Ok(Err(error)) => matches!(error, DriverError::Closed(_) | DriverError::Stale) || !entry.connected(),
        Err(_) => !entry.connected(),
    }
}

/// One real hunt task: spawn its isolated Raptor (at `url` when given), read the
/// committed url/title, then ALWAYS destroy the Raptor before returning — including
/// on cancellation, where the spawn/join races the task token and the destroy runs
/// from the registered entry (or the cleanup guard if this future is aborted).
async fn hunt_chrome_task(
    relay: Arc<Relay>,
    task_id: String,
    raptor_id: String,
    url: Option<String>,
    flank: browse_cdp::browser::FlankConfig,
    cancel: CancellationToken,
) -> Result<TaskOutput, TaskError> {
    let mut guard = HuntCleanupGuard { relay: relay.clone(), raptor_id: raptor_id.clone(), armed: true };
    let mut known_entry: Option<Arc<DriverEntry>> = None;
    let outcome: Result<TaskOutput, TaskError> = async {
        let options = TabOptions::default();
        let spawned = tokio::select! {
            biased;
            _ = cancel.cancelled() => None,
            result = spawn_raptor_inner(&relay, flank.clone(), url.as_deref(), &options, &raptor_id) => Some(result),
        };
        let Some(spawned) = spawned else {
            return Err(TaskError::cancelled("hunt task cancelled before its Raptor started"));
        };
        let (entry, tab) = match spawned {
            Ok(pair) => pair,
            Err(error) => return Err(hunt_task_error(&error)),
        };
        known_entry = Some(entry.clone());
        if cancel.is_cancelled() {
            return Err(TaskError::cancelled("hunt task cancelled"));
        }
        // A Chrome killed while its page was still loading can reach here as a
        // "successful" spawn (see hunt_driver_gone): report the lost driver instead
        // of a hollow Ok, so the supervisor can replace this Raptor.
        if hunt_driver_gone(&relay, &entry, tab).await {
            return Err(TaskError::driver_lost("driver_lost"));
        }
        if cancel.is_cancelled() {
            return Err(TaskError::cancelled("hunt task cancelled"));
        }
        let info = {
            let st = relay.st();
            relay.tab_info(&st, tab)
        };
        let resolved_url =
            info.as_ref().map(|info| info.url.clone()).filter(|url| !url.is_empty()).or_else(|| url.clone()).unwrap_or_else(|| "about:blank".into());
        let mut detail = serde_json::Map::new();
        detail.insert("tab".into(), json!(tab));
        detail.insert("url".into(), json!(resolved_url));
        if let Some(title) = info.map(|info| info.title).filter(|title| !title.is_empty()) {
            detail.insert("title".into(), json!(title));
        }
        Ok(TaskOutput::new(task_id, Value::Object(detail).to_string()))
    }
    .await;
    let _ = tokio::time::timeout(Duration::from_secs(15), destroy_hunt_raptor(&relay, &raptor_id, known_entry.as_ref())).await;
    guard.armed = false;
    outcome
}

/// Per-task executor for the real factory: one fresh isolated Raptor per task
/// execution, destroyed by [`hunt_chrome_task`] on every path.
struct HuntChromeExecutor {
    relay: Arc<Relay>,
    raptor_id: String,
    url: Option<String>,
    flank: browse_cdp::browser::FlankConfig,
}

impl TaskExecutor for HuntChromeExecutor {
    fn execute(&self, task: Task, cancel: CancellationToken) -> Pin<Box<dyn Future<Output = Result<TaskOutput, TaskError>> + Send + '_>> {
        let relay = self.relay.clone();
        let task_id = task.id.clone();
        let raptor_id = self.raptor_id.clone();
        let url = self.url.clone();
        let flank = self.flank.clone();
        Box::pin(async move { hunt_chrome_task(relay, task_id, raptor_id, url, flank, cancel).await })
    }
}

/// The real [`RaptorFactory`]: looks the task spec up by task id and builds a
/// per-task executor (CDP-limited inside, barrier outside when the hunt asked for
/// one) on a fresh actor whose parent token is the hunt token. Spawning the Chrome
/// process itself happens inside the executor, so scheduler permits, cancellation
/// and shutdown all drain through the same path as the fake factories in the pack.
struct HuntChromeFactory {
    relay: Arc<Relay>,
    specs: Arc<HashMap<String, HuntTaskSpec>>,
    limiters: Option<Arc<PackLimiters>>,
    /// The hunt that spawned these Raptors: recorded as their provenance for the vault audit.
    hunt_id: String,
}

impl RaptorFactory for HuntChromeFactory {
    fn create(&self, spec: RaptorSpec) -> Pin<Box<dyn Future<Output = Result<RaptorHandle, FactoryError>> + Send + '_>> {
        let task_id = spec.task_id.clone();
        let Some(task_spec) = self.specs.get(&task_id).cloned() else {
            return Box::pin(async move { Err(FactoryError("unknown hunt task".into())) });
        };
        let relay = self.relay.clone();
        let limiters = self.limiters.clone();
        let parent = spec.parent_token.clone();
        let barrier = spec.barrier.clone();
        let raptor_id = spec.raptor_id.clone();
        let hunt_id = self.hunt_id.clone();
        Box::pin(async move {
            // Real provenance: a later vault audit of this Raptor names the hunt without
            // trusting caller arguments. Removed when the Raptor is destroyed.
            relay.st().raptor_provenance.insert(raptor_id.clone(), RaptorProvenance { hunt_id: Some(hunt_id), imprint_id: None });
            let chrome: Arc<dyn TaskExecutor> =
                Arc::new(HuntChromeExecutor { relay, raptor_id: raptor_id.clone(), url: task_spec.url.clone(), flank: task_spec.flank.clone() });
            let mut executor = chrome;
            if let Some(limiters) = limiters {
                executor = Arc::new(LimitedExecutor::new(executor, limiters));
            }
            if let Some(barrier) = barrier {
                executor = Arc::new(BarrierExecutor::new(executor, barrier));
            }
            // Generous grace: a cancelled task must finish destroying its Raptor
            // (disconnect/quit is bounded at ~10 s) instead of being aborted mid-cleanup.
            let config = RaptorConfig::new(raptor_id).with_shutdown_timeout(Duration::from_secs(20)).with_executor(executor).with_parent_token(parent);
            Ok(RaptorHandle::spawn(config))
        })
    }
}

/// Marks a replacement task's detail as recovered by the supervisor: JSON details keep
/// their shape and gain `replaced`/`previous_raptor_id`/`previous_error`; plain-text
/// details (fake executors) get the pack's `replaced raptor after failure` prefix.
fn hunt_replaced_detail(detail: Option<String>, previous_raptor_id: &str) -> Option<String> {
    match detail {
        Some(text) => {
            if let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(&text) {
                object.insert("replaced".into(), json!(true));
                object.insert("previous_raptor_id".into(), json!(previous_raptor_id));
                object.insert("previous_error".into(), json!("driver_lost"));
                Some(Value::Object(object).to_string())
            } else {
                Some(format!("replaced raptor after failure: {text}"))
            }
        }
        None => Some("replaced raptor after failure".to_string()),
    }
}

/// Runs a validated hunt through the pack scheduler and maps the report to the tool's
/// JSON result: `{hunt_id, status, mode, concurrency, barrier, results, durationMs}` with
/// one metadata-only result per task in submission order. Per-task failures (including
/// partial failure, fail-fast cancellation and timeout) are data in `results`, never a
/// tool error; only scheduling/validation refusals (which happen before any spawn) error.
///
/// Supervisor (see the hunt contract): after a `collectAll` partial-failure report, each
/// `driver_lost` task is retried on a fresh Raptor (new replacement hunt id, caller
/// parent token, remaining global deadline) up to [`MAX_HUNT_REPLACEMENTS_PER_TASK`]
/// times; a recovered result is patched in place with the new `raptor_id` and the
/// `previous_raptor_id`/`previous_error` kept in the result. Nothing else retries.
pub async fn run_hunt_with_factory(
    request: HuntRequest,
    factory: Arc<dyn RaptorFactory>,
    limiters: Arc<PackLimiters>,
    parent: CancellationToken,
) -> anyhow::Result<Value> {
    let mode_label = hunt_mode_api_name(request.mode);
    let concurrency = request.concurrency;
    let barrier = request.barrier;
    let meta: HashMap<String, HuntTaskSpec> = request.tasks.iter().map(|task| (task.id.clone(), task.clone())).collect();
    let hunt = request.to_hunt();
    let pack_tasks = hunt.tasks().to_vec();
    let (telemetry, _sink) = Telemetry::in_memory();
    let scheduler = PackScheduler::with_limiters(factory, limiters).with_telemetry(telemetry);
    let started = tokio::time::Instant::now();
    let mut report =
        scheduler.run_hunt_with_token(hunt, parent.clone()).await.map_err(|error| anyhow!("hunt was refused before any Raptor started: {error}"))?;
    // Supervisor: only `driver_lost` in collectAll retries (see the hunt contract), once
    // per affected task, on a fresh Raptor under a replacement hunt id so the new
    // `raptor_id` always differs from the dead one. The replacement runs under the same
    // caller parent token and only within the hunt's remaining global deadline; a
    // replacement that also fails keeps the original failure report untouched.
    let supervise = request.supervise && request.mode == HuntMode::CollectAll;
    let mut replacements = 0usize;
    let mut replacement_attempts = 0usize;
    let mut replaced_previous: HashMap<String, String> = HashMap::new();
    if supervise && report.status == HuntStatus::PartialFailure {
        for (index, pack_task) in pack_tasks.iter().enumerate() {
            let original = report.results[index].clone();
            if original.outcome != TaskOutcome::Failed || !original.error.as_deref().is_some_and(|error| error.contains("driver_lost")) {
                continue;
            }
            for attempt in 1..=MAX_HUNT_REPLACEMENTS_PER_TASK {
                if parent.is_cancelled() {
                    break;
                }
                let Some(remaining) = request.timeout.checked_sub(started.elapsed()) else { break };
                if remaining.is_zero() {
                    break;
                }
                replacement_attempts += 1;
                let single = Hunt::new(format!("{}-replace-{attempt}", report.hunt_id), vec![pack_task.clone()])
                    .with_concurrency(1)
                    .with_mode(HuntMode::CollectAll)
                    .with_timeout(remaining);
                let Ok(outcome) = scheduler.run_hunt_with_token(single, parent.clone()).await else { break };
                let Some(replacement) = outcome.results.into_iter().next() else { break };
                if replacement.ok {
                    let mut patched = replacement.clone();
                    patched.task_id = original.task_id.clone();
                    patched.browser_context_id = original.browser_context_id.clone();
                    patched.target_id = original.target_id.clone();
                    patched.detail = hunt_replaced_detail(replacement.detail.clone(), &original.raptor_id);
                    patched.duration_ms = original.duration_ms + replacement.duration_ms;
                    report.results[index] = patched;
                    replaced_previous.insert(original.task_id.clone(), original.raptor_id.clone());
                    replacements += 1;
                    break;
                }
            }
        }
        if report.all_ok() {
            report.status = HuntStatus::Completed;
        }
        report.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    }
    let mut results: Vec<Value> = Vec::with_capacity(report.results.len());
    for result in &report.results {
        let detail = result.detail.as_deref().and_then(|detail| serde_json::from_str::<Value>(detail).ok());
        let task_spec = meta.get(&result.task_id);
        let mut item = json!({
            "id": result.task_id,
            "task_id": result.task_id,
            "raptor_id": result.raptor_id,
            "ok": result.ok,
            "outcome": result.outcome.as_str(),
            "error": result.error,
            "durationMs": result.duration_ms,
        });
        if let Some(tab) = detail.as_ref().and_then(|detail| detail.get("tab")).and_then(Value::as_i64) {
            item["tab"] = json!(tab);
        }
        let url = detail
            .as_ref()
            .and_then(|detail| detail.get("url"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| task_spec.and_then(|spec| spec.url.clone()));
        if let Some(url) = url {
            item["url"] = json!(url);
        }
        if let Some(title) = detail.as_ref().and_then(|detail| detail.get("title")).and_then(Value::as_str) {
            item["title"] = json!(title);
        }
        if let Some(flank) = task_spec.and_then(|spec| spec.flank_public.clone()) {
            item["flank"] = flank;
        }
        if let Some(previous_raptor_id) = replaced_previous.get(&result.task_id) {
            item["replaced"] = json!(true);
            item["previous_raptor_id"] = json!(previous_raptor_id);
            item["previous_error"] = json!("driver_lost");
        }
        results.push(item);
    }
    Ok(json!({
        "hunt_id": report.hunt_id,
        "status": report.status.as_str(),
        "mode": mode_label,
        "concurrency": concurrency,
        "barrier": barrier,
        "supervise": supervise,
        "replacements": replacements,
        "replacementAttempts": replacement_attempts,
        "results": results,
        "durationMs": report.duration_ms,
    }))
}

/// Runs a validated hunt under [`hunt_limits`] with a fresh parent token.
pub async fn run_hunt_request(request: HuntRequest, factory: Arc<dyn RaptorFactory>) -> anyhow::Result<Value> {
    run_hunt_request_with_parent(request, factory, CancellationToken::new()).await
}

/// Runs a validated hunt under a caller parent token: cancelling it cancels the hunt
/// cooperatively (in-flight Raptors drain and are destroyed, nothing new spawns).
pub async fn run_hunt_request_with_parent(request: HuntRequest, factory: Arc<dyn RaptorFactory>, parent: CancellationToken) -> anyhow::Result<Value> {
    let limiters = Arc::new(PackLimiters::new(hunt_limits()).map_err(|_| anyhow!("the hunt pack limits are invalid"))?);
    run_hunt_with_factory(request, factory, limiters, parent).await
}

/// Takes `slots` admission units for a hunt (one per concurrent Raptor), mapping the
/// typed refusal into the tool error before any Raptor exists.
async fn admit_hunt(admission: &AdmissionController, slots: usize, cancel: &CancellationToken) -> anyhow::Result<AdmissionPermit> {
    admission.admit(slots, cancel).await.map_err(|error| anyhow!("hunt refused: {error}"))
}

/// Runs a validated hunt under an explicit admission gate: overload of the Raptor
/// budget is answered with a typed refusal (or a bounded wait) before any Raptor
/// spawns. The `hunt` tool holds its relay-wide gate; tests and the capacity bench
/// pass their own.
pub async fn run_hunt_request_admitted(
    request: HuntRequest,
    factory: Arc<dyn RaptorFactory>,
    admission: &AdmissionController,
    parent: CancellationToken,
) -> anyhow::Result<Value> {
    let _admission = admit_hunt(admission, request.concurrency, &parent).await?;
    let limiters = Arc::new(PackLimiters::new(hunt_limits()).map_err(|_| anyhow!("the hunt pack limits are invalid"))?);
    run_hunt_with_factory(request, factory, limiters, parent).await
}

struct HuntTool {
    /// Relay-wide admission shared by every hunt call of this tool set: a hunt holds
    /// one slot per concurrent Raptor for its whole run.
    admission: Arc<AdmissionController>,
}

#[async_trait]
impl Tool for HuntTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "hunt".into(),
            description: format!(
                "Run a validated batch of parallel hunt tasks, each on its own freshly spawned isolated Rowser Raptor (its own headless Chromium process and profile), then destroy every Raptor when its task ends. Tasks (1 to {MAX_HUNT_TASKS}) take only `id` (optional unique slug, generated when omitted), `url` (optional http/https or about:blank; javascript:, data:, credential-bearing and vault:// URLs are refused before anything spawns) and `flank` (optional per-Raptor isolation, merged over a hunt-level `flank`; a proxy is only ever reported as \"configured\"). There is no eval/script/steps and no secret field in a hunt task: each task only spawns its Raptor, opens `url` and reports the committed url/title. `concurrency` (default 1, max {MAX_HUNT_CONCURRENCY}) bounds tasks in flight; hunts share a relay-wide Raptor budget, so a saturated relay queues a hunt (bounded) or refuses it before spawning anything; `mode` is \"collectAll\" (default; partial failures come back per task with ok:false) or \"failFast\" (first failure cancels siblings and spawns nothing more); `timeoutSeconds` (default {DEFAULT_HUNT_TIMEOUT_SECONDS}, 1..={MAX_HUNT_TIMEOUT_SECONDS}) is the global deadline that cancels and drains the hunt; `barrier: true` starts all tasks together (needs concurrency >= tasks). `supervise` (default true, collectAll only) replaces a task whose Raptor driver was lost mid-task (Chrome killed/disconnected): it retries once on a fresh Raptor (new raptor_id) within the remaining deadline and marks the result `replaced` with `previous_raptor_id`/`previous_error: \"driver_lost\"`. Navigation failures (e.g. a refused URL) and failFast hunts are never retried. Everything is validated before any Raptor spawns. Returns {{hunt_id, status, mode, concurrency, barrier, supervise, replacements, replacementAttempts, results: [{{id, raptor_id, tab?, ok, outcome, error, url?, title?, flank?, replaced?, previous_raptor_id?, previous_error?, durationMs}}], durationMs}}; the tab/raptor no longer exists once its task has ended."
            ),
            input_schema: object(
                json!({
                    "tasks": {
                        "type": "array", "minItems": 1, "maxItems": MAX_HUNT_TASKS,
                        "description": "The hunt tasks, 1 to 8. Each task spawns its own isolated Raptor, opens its url (else about:blank) and is destroyed when the task ends.",
                        "items": {
                            "type": "object", "additionalProperties": false,
                            "properties": {
                                "id": { "type": "string", "description": "Unique lowercase slug for this task, like `price-check`. Generated (`t1`, `t2`, ...) when omitted." },
                                "url": { "type": "string", "description": "http(s) URL to open in this task's Raptor (no credentials/userinfo). Omit for about:blank." },
                                "flank": flank_schema(),
                            },
                        },
                    },
                    "concurrency": { "type": "integer", "minimum": 1, "maximum": MAX_HUNT_CONCURRENCY, "description": "Max tasks in flight at once. Defaults to 1." },
                    "mode": { "type": "string", "enum": ["collectAll", "failFast"], "description": "collectAll (default): every task runs, failures are per-task ok:false. failFast: the first failure cancels siblings and spawns nothing more." },
                    "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": MAX_HUNT_TIMEOUT_SECONDS, "description": format!("Global hunt deadline in seconds; on expiry in-flight tasks are cancelled and drained. Defaults to {DEFAULT_HUNT_TIMEOUT_SECONDS}.") },
                    "barrier": { "type": "boolean", "description": "Start all tasks together at a barrier before any Raptor spawns. Requires concurrency >= number of tasks." },
                    "supervise": { "type": "boolean", "description": "In collectAll, retry a driver_lost task (Chrome killed/disconnected mid-task) once on a fresh Raptor with a new raptor_id. Defaults to true. Never retries navigation failures; failFast never replaces." },
                    "flank": flank_schema(),
                }),
                &["tasks"],
            ),
            output_schema: Some(browse_core::output_schema(
                json!({
                    "hunt_id": { "type": "string" },
                    "status": { "type": "string" },
                    "mode": { "type": "string" },
                    "concurrency": { "type": "integer" },
                    "barrier": { "type": "boolean" },
                    "supervise": { "type": "boolean" },
                    "replacements": { "type": "integer" },
                    "replacementAttempts": { "type": "integer" },
                    "results": { "type": "array", "items": { "type": "object" } },
                    "durationMs": { "type": "integer" },
                }),
                &["hunt_id", "status", "results", "durationMs"],
            )),
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        // Validation first: an invalid hunt is refused before the relay is even
        // consulted for spawning, so zero Raptors/processes/tabs can be created by it.
        let mut request = parse_hunt_args(&args)?;
        // Then resolve any task `flank.proxyRef` — still before the first spawn, so an unresolvable
        // credential refuses the whole hunt with zero Raptors (never a half-authenticated task).
        for task in &mut request.tasks {
            if let Some(reference) = task.proxy_ref.clone() {
                attach_proxy_auth(&ctx, &mut task.flank, &reference).await?;
            }
        }
        let relay = relay()?;
        for task in &request.tasks {
            let raptor_id = request.resolved_raptor_id(&task.id);
            if raptor_id_taken(&relay, &raptor_id) {
                bail!("hunt Raptor id `{raptor_id}` is already in use in this relay; destroy that Raptor first, then retry");
            }
        }
        // Admission before any Raptor exists: one slot per concurrent Raptor, held for
        // the whole hunt. A saturated relay refuses (bounded queue) instead of piling
        // up Chrome processes past the host's safe capacity.
        let _admission = admit_hunt(&self.admission, request.concurrency, &CancellationToken::new()).await?;
        let limiters = Arc::new(PackLimiters::new(hunt_limits()).map_err(|_| anyhow!("the hunt pack limits are invalid"))?);
        let specs: Arc<HashMap<String, HuntTaskSpec>> = Arc::new(request.tasks.iter().map(|task| (task.id.clone(), task.clone())).collect());
        let factory: Arc<dyn RaptorFactory> =
            Arc::new(HuntChromeFactory { relay: relay.clone(), specs, limiters: Some(limiters.clone()), hunt_id: request.hunt_id.clone() });
        let value = run_hunt_with_factory(request, factory, limiters, CancellationToken::new()).await?;
        Ok(json_output(value))
    }
}

/// The Rowser tools. `crate::tools::tools()` appends these only when [rowse_enabled] holds; callers may
/// register them explicitly through this function regardless of the product profile or environment.
pub fn rowse_tools() -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(SpawnRaptorTool),
        Arc::new(DestroyRaptorTool),
        Arc::new(AxSnapshotTool),
        Arc::new(ActTool),
        Arc::new(ImprintSaveTool),
        Arc::new(ImprintCloneTool),
        Arc::new(RequestFlareTool),
        Arc::new(VaultFillTool),
        Arc::new(HuntTool { admission: hunt_admission_controller() }),
        crate::human_control::human_control_tool(),
    ]
}

#[cfg(test)]
mod proxy_ref_tests {
    use super::*;

    #[test]
    fn proxy_credential_parses_plain_and_json_forms() {
        // Plain: everything after the first `:` is the password (it may itself contain `:`).
        assert_eq!(parse_proxy_credential("user:pa:ss"), Some(browse_cdp::browser::ProxyAuth::new("user", "pa:ss")));
        assert_eq!(parse_proxy_credential("{\"username\":\"user\",\"password\":\"pa:ss\"}"), Some(browse_cdp::browser::ProxyAuth::new("user", "pa:ss")));
        for bad in
            ["", "no-colon-here", ":password-only", "{\"username\":\"user\"}", "{\"password\":\"x\"}", "{\"username\":\"\",\"password\":\"x\"}", "{not json"]
        {
            assert!(parse_proxy_credential(bad).is_none(), "{bad:?} must not parse as a proxy credential");
        }
    }

    #[test]
    fn flank_proxy_ref_is_coherent_and_never_echoes_values() {
        const CANARY: &str = "canary-inline-pass";

        // proxyRef without a proxy refuses (a ref credentials a proxy; it does not choose one).
        let error = parse_flank(&json!({ "flank": { "proxyRef": "vault://test/proxy" } })).unwrap_err().to_string();
        assert!(error.contains("proxyRef"), "{error}");

        // Inline credentials are refused generically, without echoing the supplied value.
        for key in ["username", "password"] {
            let error = parse_flank(&json!({ "flank": { "proxy": "http://127.0.0.1:8080", key: CANARY } })).unwrap_err().to_string();
            assert!(error.contains("proxyRef"), "{error}");
            assert!(!error.contains(CANARY), "the inline value was echoed: {error}");
        }

        // A proxy with userinfo plus a proxyRef is ambiguous and refuses, again without echoing credentials.
        let error = parse_flank(&json!({ "flank": { "proxy": format!("http://user:{CANARY}@127.0.0.1:8080"), "proxyRef": "vault://test/proxy" } }))
            .unwrap_err()
            .to_string();
        assert!(error.contains("userinfo"), "{error}");
        assert!(!error.contains(CANARY), "the proxy userinfo was echoed: {error}");

        // A well-formed pair parses, stays unresolved (auth arrives only via the resolver), and the
        // public flank shows only "configured" — no ref, no credential.
        let flank = parse_flank(&json!({ "flank": { "proxy": "http://127.0.0.1:8080", "proxyRef": "vault://test/proxy" } })).unwrap();
        assert!(flank.proxy_auth.is_none(), "parsing never resolves a credential");
        let public = flank_public(&flank).expect("a configured proxy is reported");
        assert_eq!(public["proxy"], "configured");
        assert!(public.get("proxyRef").is_none(), "{public}");
        assert!(!public.to_string().contains("vault://"), "{public}");
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn binary_name_defaults_rowser_on_and_legacy_aliases_off() {
        for on in ["rowser", "/usr/local/bin/rowser", "C:\\bin\\rowser.exe", "ROWSER"] {
            assert_eq!(profile_from_argv0(Some(on)), BrowserProfile::Rower, "{on}");
        }
        for off in ["browse", "/usr/bin/browse", "ephemeral-browse", "/opt/ephemeral-browse.exe", "rowse_tools-abc123", "cargo"] {
            assert_eq!(profile_from_argv0(Some(off)), BrowserProfile::Legacy, "{off}");
        }
        assert_eq!(profile_from_argv0(None), BrowserProfile::Legacy);
    }

    #[test]
    fn explicit_cli_and_env_override_argv0_both_ways() {
        // CLI beats env and argv0, in both directions.
        assert_eq!(resolve_profile(Some("legacy"), Some("rowser"), Some("1"), None, Some("rowser")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(Some("rowser"), Some("legacy"), Some("0"), Some("false"), Some("ephemeral-browse")), BrowserProfile::Rower);
        // Env profile beats argv0 and the boolean tool envs.
        assert_eq!(resolve_profile(None, Some("legacy"), None, None, Some("rowser")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, Some("rowser"), None, None, Some("browse")), BrowserProfile::Rower);
        // Boolean env overrides both ways; any present non-truthy value is an explicit OFF.
        assert_eq!(resolve_profile(None, None, Some("0"), None, Some("rowser")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, None, Some("off"), None, Some("rowser")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, None, None, Some("1"), Some("ephemeral-browse")), BrowserProfile::Rower);
        assert_eq!(resolve_profile(None, None, None, Some(" true "), Some("browse")), BrowserProfile::Rower);
        assert_eq!(resolve_profile(None, None, Some("0"), Some("0"), Some("rowser")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, None, Some("0"), Some("1"), Some("browse")), BrowserProfile::Rower);
        // No explicit override: argv0 decides, unknown/test binary defaults legacy OFF.
        assert_eq!(resolve_profile(None, None, None, None, Some("rowser")), BrowserProfile::Rower);
        assert_eq!(resolve_profile(None, None, None, None, Some("ephemeral-browse")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, None, None, None, Some("browse")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, None, None, None, Some("rowse_tools-deadbeef")), BrowserProfile::Legacy);
        assert_eq!(resolve_profile(None, None, None, None, None), BrowserProfile::Legacy);
    }

    #[test]
    fn profile_parsing_is_closed_to_rowser_and_legacy() {
        assert_eq!(BrowserProfile::parse("rowser"), Some(BrowserProfile::Rower));
        assert_eq!(BrowserProfile::parse(" ROWSER "), Some(BrowserProfile::Rower));
        assert_eq!(BrowserProfile::parse("legacy"), Some(BrowserProfile::Legacy));
        assert_eq!(BrowserProfile::parse("Legacy"), Some(BrowserProfile::Legacy));
        for invalid in ["", "rowse", "browse", "off", "on", "1"] {
            assert_eq!(BrowserProfile::parse(invalid), None, "{invalid}");
        }
        assert_eq!(BrowserProfile::Rower.name(), "rowser");
        assert_eq!(BrowserProfile::Legacy.name(), "legacy");
        assert!(BrowserProfile::Rower.enabled());
        assert!(!BrowserProfile::Legacy.enabled());
    }
}

#[cfg(test)]
mod hardening_tests {
    use super::*;

    #[test]
    fn memory_imprint_map_enforces_the_store_cap_without_eviction() {
        let mut store = HashMap::new();
        insert_memory_imprint(&mut store, "imp-existing", "envelope-existing".into()).expect("insert below cap");
        assert_eq!(store.get("imp-existing").map(String::as_str), Some("envelope-existing"));
        ensure_memory_imprint_capacity(&store).expect("room below cap");
        for i in 0..(MAX_STORED_IMPRINTS - 1) {
            insert_memory_imprint(&mut store, &format!("imp-{i}"), format!("envelope-{i}")).expect("below cap");
        }
        assert_eq!(store.len(), MAX_STORED_IMPRINTS);

        let error = insert_memory_imprint(&mut store, "imp-overflow", "envelope-overflow".into()).unwrap_err().to_string();
        assert!(error.contains("ResourceExhausted"), "{error}");
        assert!(error.contains(&MAX_STORED_IMPRINTS.to_string()), "{error}");
        assert_eq!(store.len(), MAX_STORED_IMPRINTS, "the cap is not overshot");
        assert!(!store.contains_key("imp-overflow"), "the refused imprint is not stored");
        assert_eq!(store.get("imp-existing").map(String::as_str), Some("envelope-existing"), "nothing is silently evicted");
        let error = ensure_memory_imprint_capacity(&store).unwrap_err().to_string();
        assert!(error.contains("ResourceExhausted"), "{error}");

        // Overwriting an existing key at capacity still works (mirrors the file store's path.exists check).
        insert_memory_imprint(&mut store, "imp-existing", "envelope-updated".into()).expect("existing key may be replaced");
        assert_eq!(store.get("imp-existing").map(String::as_str), Some("envelope-updated"));
        assert_eq!(store.len(), MAX_STORED_IMPRINTS);
    }
}
