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
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{TabDriver, Tool, ToolContext, ToolOutput, ToolSpec};
use rowser_flare::{EventContext, EventLog, FlareEventKind, JournalEntry, PauseJournal};
use rowser_stream::WebhookNotifier;
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::server::StreamServer;
use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState, LeaseView};
use rowser_stream::token::{IssuedToken, StreamKey, TokenService, unix_now};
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
    /// The one HITL actor: `HumanControl` owns the lease, this EventLog records the Flare
    /// lifecycle (closed fields only) and the journal makes expiry survive a restart.
    actor: FlareActor,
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

/// How often the relay reaps expired pauses from the durable journal (the startup pass runs
/// when the runtime is first touched; a status call also reaps).
const REAPER_TICK: Duration = Duration::from_secs(15);

fn journal_path(relay: &Arc<Relay>) -> PathBuf {
    relay.paths.state.join("relays").join(relay.configured_port.to_string()).join("human-control-journal.json")
}

fn new_runtime(relay: &Arc<Relay>) -> Runtime {
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::generate())));
    let control = Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout: pause_timeout(), resume_ttl: Duration::from_secs(120) }));
    if let Ok(url) = std::env::var("OPENCODE_BROWSER_HUMAN_CONTROL_WEBHOOK")
        && let Ok(notifier) = WebhookNotifier::new(url.trim())
    {
        control.set_notifier(Arc::new(notifier));
    }
    let actor = FlareActor::new(control.clone(), EventLog::new(), Arc::new(PauseJournal::open(journal_path(relay))));
    Runtime {
        server: StreamServer::new(control.clone()),
        control,
        bound: tokio::sync::Mutex::new(None),
        pending: Mutex::new(HashMap::new()),
        leases: Mutex::new(HashMap::new()),
        actor,
    }
}

fn runtime_for(relay: &Arc<Relay>) -> Arc<Runtime> {
    let mut map = runtimes().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    map.entry(relay_key(relay))
        .or_insert_with(|| {
            let runtime = Arc::new(new_runtime(relay));
            // Startup reap: pauses whose deadline passed while the relay was down are audited
            // and forgotten instead of lingering in the journal forever.
            runtime.actor.reap_due(unix_now());
            spawn_reaper(&runtime);
            runtime
        })
        .clone()
}

fn existing_runtime(relay: &Arc<Relay>) -> Option<Arc<Runtime>> {
    runtimes().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&relay_key(relay)).cloned()
}

/// Periodic reap so an expired pause is released even if nothing calls the tools again.
fn spawn_reaper(runtime: &Arc<Runtime>) {
    let weak = Arc::downgrade(runtime);
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(REAPER_TICK).await;
            let Some(runtime) = weak.upgrade() else { break };
            // Reconcile first: a lease already resumed must leave the journal before a reap
            // could mistake its old deadline for a timeout.
            runtime.reconcile_terminals();
            runtime.actor.reap_due(unix_now());
        }
    });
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

    /// Start one pause for `tab`: refuses a second HITL on a tab already leased, then creates
    /// the lease, pauses the agent, journals the deadline and audits the start.
    fn begin(&self, raptor_id: &str, tab: i64, origin: &str, kind: &str, token_ttl: Duration) -> rowser_stream::Result<FlareBegin> {
        // A lease resolved outside the actor frees the tab now, not at the next reaper tick.
        self.reconcile_terminals();
        if self.challenge_for_tab(tab).is_some() {
            return Err(rowser_stream::StreamError::Busy);
        }
        let begun = self.actor.begin(raptor_id, &tab.to_string(), origin, kind, token_ttl)?;
        self.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(begun.challenge_id.clone(), tab);
        Ok(begun)
    }

    /// Forget every in-memory trace of a finished pause; the journal entry is removed by the actor.
    fn finish(&self, challenge_id: &str) {
        self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(challenge_id);
        self.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(challenge_id);
        self.server.unregister(challenge_id);
    }

    /// Finish pauses resolved outside the actor (the stream's own `release` message, the
    /// disconnect grace, a deadline seen by `state()`): records the terminal audit line once with
    /// the lease's true outcome, revokes any leftover capability and forgets the pause. Without
    /// this a journal entry could outlive its lease and a later reap would audit `timed_out` for
    /// a pause that was actually resumed (and the tab would stay "busy" for a new takeover).
    fn reconcile_terminals(&self) {
        let challenges: Vec<String> = self.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).keys().cloned().collect();
        for challenge in challenges {
            let Ok(view) = self.control.state(&challenge) else { continue };
            if !view.state.is_terminal() {
                continue;
            }
            self.control.tokens().revoke_challenge(&challenge);
            self.actor.reconcile(&view);
            self.finish(&challenge);
        }
    }
}

/// One relay's unified HITL actor: `HumanControl` (rowser-stream) is the single owner of the
/// lease/challenge/TTL/revocation and the out-of-band capability, the `EventLog`
/// (rowser-flare) records the pause lifecycle with its closed field set, and the
/// [`PauseJournal`] persists the deadline so expiry survives a relay restart.
///
/// Nothing here stores a token, code, typed text or page content: the token is returned to the
/// caller once ([`FlareBegin::take_token`]) for out-of-band delivery, and the audit/journal only
/// carry ids, origin, kind, ttl and deadline.
pub struct FlareActor {
    control: Arc<HumanControl>,
    log: EventLog,
    journal: Arc<PauseJournal>,
}

/// A started pause: the lease view and the single-use capability (never serialized).
pub struct FlareBegin {
    pub challenge_id: String,
    pub lease: LeaseView,
    token: Option<IssuedToken>,
}

impl FlareBegin {
    /// The capability for out-of-band delivery, exactly once. It is never part of a tool result.
    pub fn take_token(&mut self) -> Option<IssuedToken> {
        self.token.take()
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }
}

impl FlareActor {
    pub fn new(control: Arc<HumanControl>, log: EventLog, journal: Arc<PauseJournal>) -> Self {
        Self { control, log, journal }
    }

    pub fn control(&self) -> &Arc<HumanControl> {
        &self.control
    }

    pub fn journal(&self) -> &Arc<PauseJournal> {
        &self.journal
    }

    /// Closed-field audit lines (rowser-flare `EventLog`): no token, code or page text.
    pub fn audit_lines(&self) -> Vec<String> {
        self.log.lines()
    }

    pub fn audit_events(&self) -> Vec<rowser_flare::FlareEvent> {
        self.log.snapshot()
    }

    pub fn journal_entries(&self) -> Vec<JournalEntry> {
        self.journal.entries()
    }

    pub fn begin(&self, raptor_id: &str, tab_id: &str, origin: &str, kind: &str, token_ttl: Duration) -> rowser_stream::Result<FlareBegin> {
        self.begin_at(raptor_id, tab_id, origin, kind, token_ttl, unix_now())
    }

    /// [`Self::begin`] on an injected clock (tests).
    pub fn begin_at(&self, raptor_id: &str, tab_id: &str, origin: &str, kind: &str, token_ttl: Duration, now: u64) -> rowser_stream::Result<FlareBegin> {
        let detected = self.control.begin_challenge_at(raptor_id, tab_id, origin, kind, now)?;
        let takeover = match self.control.take_over_at(&detected.challenge_id, token_ttl, now) {
            Ok(takeover) => takeover,
            Err(error) => {
                // Never leave a half-started challenge blocking the next attempt.
                let _ = self.control.release(&detected.challenge_id);
                return Err(error);
            }
        };
        let lease = takeover.lease;
        let context = self.context(&lease.raptor_id, &lease.origin, lease.expires_unix.saturating_sub(now));
        self.log.record(&context, FlareEventKind::Opened);
        self.log.record(&context, FlareEventKind::Paused);
        let entry = JournalEntry::new(
            &lease.challenge_id,
            &lease.raptor_id,
            &lease.tab_id,
            &lease.origin,
            kind,
            lease.expires_unix.saturating_sub(now),
            lease.expires_unix,
        );
        let _ = self.journal.put(entry);
        Ok(FlareBegin { challenge_id: lease.challenge_id.clone(), lease, token: Some(takeover.token) })
    }

    /// Continue an existing `challenge_detected` lease into a paused one (`take_over`), journaling
    /// its deadline and auditing `opened`/`paused`. The capability is out-of-band, never logged.
    pub fn take_over(&self, challenge_id: &str, token_ttl: Duration, now: u64) -> rowser_stream::Result<rowser_stream::TakeOver> {
        let takeover = self.control.take_over_at(challenge_id, token_ttl, now)?;
        let lease = &takeover.lease;
        let context = self.context(&lease.raptor_id, &lease.origin, lease.expires_unix.saturating_sub(now));
        self.log.record(&context, FlareEventKind::Opened);
        self.log.record(&context, FlareEventKind::Paused);
        let entry = JournalEntry::new(
            &lease.challenge_id,
            &lease.raptor_id,
            &lease.tab_id,
            &lease.origin,
            &lease.challenge_kind,
            lease.expires_unix.saturating_sub(now),
            lease.expires_unix,
        );
        let _ = self.journal.put(entry);
        Ok(takeover)
    }

    /// The human handed control back: lease `resumed`, audit `resumed`, journal entry gone.
    pub fn resume(&self, challenge_id: &str) -> rowser_stream::Result<LeaseView> {
        let view = self.control.release(challenge_id)?;
        self.finish(&view, FlareEventKind::Resumed);
        Ok(view)
    }

    /// The pause was aborted (client gone, revoked): terminal `failed`, audit `cancelled`.
    pub fn cancel(&self, challenge_id: &str, reason: &str) -> rowser_stream::Result<LeaseView> {
        let view = self.control.fail(challenge_id, reason)?;
        self.finish(&view, FlareEventKind::Cancelled);
        Ok(view)
    }

    /// The pause deadline passed: terminal `failed`, outcome `timed_out`, audit `timed_out`.
    pub fn timeout(&self, challenge_id: &str) -> rowser_stream::Result<LeaseView> {
        let view = self.control.fail(challenge_id, "timed_out")?;
        self.finish(&view, FlareEventKind::TimedOut);
        Ok(view)
    }

    /// Record the terminal audit line of a pause exactly once (idempotent: no journal entry,
    /// nothing to record) and drop its journal entry. Used when the outcome is already known
    /// but the lease was resolved elsewhere (expired by deadline, released out of band).
    pub fn record_outcome(&self, challenge_id: &str, outcome: rowser_flare::FlareOutcome) {
        let Some(entry) = self.journal.entries().into_iter().find(|entry| entry.challenge_id == challenge_id) else {
            return;
        };
        let context = self.context(&entry.raptor_id, &entry.origin, entry.ttl_seconds);
        let kind = match outcome {
            rowser_flare::FlareOutcome::Resumed => FlareEventKind::Resumed,
            rowser_flare::FlareOutcome::Timeout => FlareEventKind::TimedOut,
            rowser_flare::FlareOutcome::Cancelled => FlareEventKind::Cancelled,
        };
        self.log.record(&context, kind);
        let _ = self.journal.remove(challenge_id);
    }

    /// Finish a pause resolved outside the actor (stream release, disconnect grace, deadline
    /// seen by a state read): records the terminal audit line once, with the lease's true
    /// outcome, and drops the journal entry. Idempotent: a pause the actor already finished has
    /// no journal entry and records nothing.
    pub fn reconcile(&self, view: &LeaseView) -> bool {
        let Some(entry) = self.journal.entries().into_iter().find(|entry| entry.challenge_id == view.challenge_id) else {
            return false;
        };
        let kind = match view.state {
            LeaseState::Resumed => FlareEventKind::Resumed,
            LeaseState::Expired => FlareEventKind::TimedOut,
            LeaseState::Failed if view.outcome.as_deref() == Some("timed_out") => FlareEventKind::TimedOut,
            LeaseState::Failed => FlareEventKind::Cancelled,
            _ => return false,
        };
        let context = self.context(&entry.raptor_id, &entry.origin, entry.ttl_seconds);
        self.log.record(&context, kind);
        let _ = self.journal.remove(&view.challenge_id);
        true
    }

    /// Reap journal entries whose deadline passed at `now_unix` (after a restart there is no
    /// in-memory lease left to fail, which is not an error). Each reaped entry is audited
    /// `timed_out`; a lease still alive in this process is terminated first.
    pub fn reap_due(&self, now_unix: u64) -> usize {
        let reaped = self.journal.reap(now_unix).unwrap_or_default();
        for entry in &reaped {
            let _ = self.control.fail_at(&entry.challenge_id, "timed_out", now_unix);
            let context = self.context(&entry.raptor_id, &entry.origin, entry.ttl_seconds);
            self.log.record(&context, FlareEventKind::TimedOut);
        }
        reaped.len()
    }

    fn finish(&self, view: &LeaseView, kind: FlareEventKind) {
        let context = self.context(&view.raptor_id, &view.origin, view.expires_unix.saturating_sub(view.created_unix));
        self.log.record(&context, kind);
        let _ = self.journal.remove(&view.challenge_id);
    }

    fn context(&self, raptor_id: &str, origin: &str, ttl_seconds: u64) -> EventContext {
        EventContext::new(raptor_id).with_origin(origin).with_ttl_seconds(ttl_seconds)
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

/// The stream capture gate: consults the relay's B10 revealed-password guard before every frame.
struct BrowsePageFrameGate {
    ctx: ToolContext,
    tab: i64,
}

#[async_trait]
impl rowser_stream::FrameGate for BrowsePageFrameGate {
    async fn allow_frame(&self) -> rowser_stream::Result<()> {
        // The guard's refusal is generic (no element, ref, HTML or value): safe to drop here.
        browse_page::refuse_if_password_revealed(&self.ctx, self.tab).await.map_err(|_| rowser_stream::StreamError::CaptureRefused)
    }
}

/// The B10 frame gate for a tab, for the stream server (and tests): the guard is `browse_page`'s,
/// the hook is `rowser-stream`'s `FrameGate`, the stream crate never depends on a page crate.
pub fn browse_page_frame_gate(ctx: &ToolContext, tab: i64) -> Arc<dyn rowser_stream::FrameGate> {
    Arc::new(BrowsePageFrameGate { ctx: ctx.clone(), tab })
}

fn frame_gate(ctx: &ToolContext, tab: i64) -> Option<Arc<dyn rowser_stream::FrameGate>> {
    Some(browse_page_frame_gate(ctx, tab))
}

async fn start_takeover(relay: &Arc<Relay>, ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let scope = scope_for(relay, args).await?;
    // B10: a revealed filled password is not streamable at all; refuse before a lease exists.
    browse_page::refuse_if_password_revealed(ctx, scope.tab).await?;
    let runtime = runtime_for(relay);
    let kind = string(args, "challenge_kind").unwrap_or_else(|| "generic".to_string());
    let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);

    let mut begun = match runtime.begin(&scope.raptor_id, scope.tab, &scope.origin, &kind, token_ttl) {
        Ok(begun) => begun,
        Err(error) => return Err(stream_error(error)),
    };
    let lease = begun.lease.clone();
    if let Some(token) = begun.take_token() {
        runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), token);
    }

    let prepared = async {
        let ws_url = runtime.ws_url().await?;
        let (mapping, mode) = mapping_for(&scope.driver, args.get("region")).await?;
        if mode == "crop" {
            runtime.server.register_tab_cropped_gated(&lease.challenge_id, scope.driver.clone(), mapping, 70, 10, frame_gate(ctx, scope.tab));
        } else {
            runtime.server.register_tab_gated(&lease.challenge_id, scope.driver.clone(), mapping, frame_gate(ctx, scope.tab));
        }
        Ok::<_, anyhow::Error>((ws_url, mapping, mode))
    }
    .await;
    let (ws_url, mapping, mode) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            let _ = runtime.actor.cancel(&lease.challenge_id, "setup_failed");
            runtime.finish(&lease.challenge_id);
            return Err(error);
        }
    };
    Ok(lease_json(&lease, &runtime, &ws_url, mode, Some(&mapping)))
}

async fn continue_takeover(relay: &Arc<Relay>, ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let scope = scope_for(relay, args).await?;
    let Some(runtime) = existing_runtime(relay) else {
        return start_takeover(relay, ctx, args).await;
    };
    let Some(challenge_id) = runtime.challenge_for_tab(scope.tab) else {
        return start_takeover(relay, ctx, args).await;
    };
    let view = runtime.control.state(&challenge_id).map_err(stream_error)?;
    if view.state == LeaseState::ChallengeDetected {
        browse_page::refuse_if_password_revealed(ctx, scope.tab).await?;
        let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);
        let takeover = runtime.actor.take_over(&challenge_id, token_ttl, unix_now()).map_err(stream_error)?;
        let lease = takeover.lease;
        runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), takeover.token);
        runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), scope.tab);
        let ws_url = runtime.ws_url().await?;
        let (mapping, mode) = mapping_for(&scope.driver, args.get("region")).await?;
        if mode == "crop" {
            runtime.server.register_tab_cropped_gated(&lease.challenge_id, scope.driver.clone(), mapping, 70, 10, frame_gate(ctx, scope.tab));
        } else {
            runtime.server.register_tab_gated(&lease.challenge_id, scope.driver.clone(), mapping, frame_gate(ctx, scope.tab));
        }
        return Ok(lease_json(&lease, &runtime, &ws_url, mode, Some(&mapping)));
    }
    // The token lives 60 s by default while the pause lives 600 s: a human who connects late
    // gets a renewed single-use capability (the previous one is superseded and never
    // authenticates again). The pause deadline is untouched; only metadata is audited.
    if view.state == LeaseState::Paused {
        let now = unix_now();
        if runtime.control.tokens().auth_expiry(&challenge_id).is_none_or(|exp| exp <= now) {
            let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);
            let token = runtime.control.renew_auth_at(&challenge_id, token_ttl, now).map_err(stream_error)?;
            runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(challenge_id.clone(), token);
            let ws_url = runtime.bound.lock().await.clone().unwrap_or_default();
            let mut value = lease_json(&view, &runtime, &ws_url, "renewed", None);
            value["token_renewed"] = true.into();
            return Ok(value);
        }
    }
    let ws_url = runtime.bound.lock().await.clone().unwrap_or_default();
    Ok(lease_json(&view, &runtime, &ws_url, "existing", None))
}

async fn release(relay: &Arc<Relay>, args: &Value) -> anyhow::Result<Value> {
    let runtime = existing_runtime(relay).ok_or_else(|| anyhow::anyhow!("no human control session exists in this relay"))?;
    let challenge_id = resolve_challenge(relay, args, &runtime).await?;
    let view = runtime.actor.resume(&challenge_id).map_err(stream_error)?;
    runtime.finish(&challenge_id);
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
    // Status also drives the durable reaper, so a long-idle relay still releases expired pauses.
    runtime.reconcile_terminals();
    runtime.actor.reap_due(unix_now());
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

/// One Raptor flare through the unified actor: create the pause (lease + audit + journal), show
/// the in-tab card, wait for the human decision or the lease outcome, then resolve exactly once.
///
/// The card is the human surface of `request_flare`; the lease is what pauses the agent and what
/// the dispatch gate enforces. The capability token is never returned: it stays in the relay's
/// out-of-band pending map and is dropped when the pause ends. Outcome vocabulary is the tool's:
/// `resumed` (continued), `timeout`, `cancelled` (cancelled, closed, released or revoked).
pub async fn run_flare(relay: &Arc<Relay>, tab: i64, origin: &str, raptor_id: &str, message: &str, timeout: Duration) -> anyhow::Result<&'static str> {
    let runtime = runtime_for(relay);
    // Subscribe before the lease exists so an early release/expiry event is never missed.
    let mut events = runtime.control.subscribe();
    let token_ttl = Duration::from_secs(timeout.as_secs().clamp(1, 300));
    let mut begun = runtime.begin(raptor_id, tab, origin, "flare", token_ttl).map_err(stream_error)?;
    let challenge_id = begun.challenge_id.clone();
    if let Some(token) = begun.take_token() {
        runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(challenge_id.clone(), token);
    }
    // The lease and the card race: the human answers the card, or releases/revokes/expires the
    // lease out of band (human_control tool, deadline). Either way the flare resolves once.
    let outcome = {
        let card = relay.run_handoff(tab, message, timeout);
        tokio::pin!(card);
        loop {
            tokio::select! {
                card_result = &mut card => {
                    break match card_result {
                        Ok(result) => Ok(match result.outcome.as_str() {
                            "continued" => rowser_flare::FlareOutcome::Resumed,
                            "timeout" => rowser_flare::FlareOutcome::Timeout,
                            _ => rowser_flare::FlareOutcome::Cancelled,
                        }),
                        Err(error) => Err(error),
                    };
                }
                event = events.recv() => {
                    let Ok(event) = event else { break Ok(rowser_flare::FlareOutcome::Cancelled) };
                    if event.challenge_id != challenge_id { continue; }
                    match event.state {
                        LeaseState::Resumed => {
                            // The lease was resolved outside the card (stream/tool release):
                            // record its true terminal outcome before the card's own cancelled
                            // bookkeeping runs, so the two audit trails agree.
                            if let Ok(view) = runtime.control.state(&challenge_id) {
                                runtime.actor.reconcile(&view);
                            }
                            break Ok(rowser_flare::FlareOutcome::Cancelled);
                        }
                        LeaseState::Expired => break Ok(rowser_flare::FlareOutcome::Timeout),
                        LeaseState::Failed => break Ok(if event.outcome.as_deref() == Some("timed_out") { rowser_flare::FlareOutcome::Timeout } else { rowser_flare::FlareOutcome::Cancelled }),
                        _ => {}
                    }
                }
            }
        }
    };
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = runtime.actor.cancel(&challenge_id, "card_failed");
            runtime.finish(&challenge_id);
            return Err(error);
        }
    };
    match outcome {
        rowser_flare::FlareOutcome::Resumed => {
            let _ = runtime.actor.resume(&challenge_id);
        }
        rowser_flare::FlareOutcome::Timeout => {
            let _ = runtime.actor.timeout(&challenge_id);
        }
        rowser_flare::FlareOutcome::Cancelled => {
            let _ = runtime.actor.cancel(&challenge_id, "cancelled");
        }
    }
    // Idempotent: records the terminal line only when the lease was resolved elsewhere.
    runtime.actor.record_outcome(&challenge_id, outcome);
    runtime.finish(&challenge_id);
    Ok(match outcome {
        rowser_flare::FlareOutcome::Resumed => "resumed",
        rowser_flare::FlareOutcome::Timeout => "timeout",
        rowser_flare::FlareOutcome::Cancelled => "cancelled",
    })
}

/// The unified Flare audit lines of this relay (metadata only: ids, origin, ttl, event/outcome).
/// Empty before any pause exists.
pub fn flare_audit(relay: &Arc<Relay>) -> Vec<String> {
    existing_runtime(relay).map(|runtime| runtime.actor.audit_lines()).unwrap_or_default()
}

/// Best-effort: cancel every human-control lease of one Raptor and clear its stream/journal state.
/// Called when the Raptor is destroyed, so no pause or journal entry outlives its tab.
pub fn release_raptor(relay: &Arc<Relay>, raptor_id: &str) {
    let Some(runtime) = existing_runtime(relay) else { return };
    let challenges: Vec<String> = runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).keys().cloned().collect();
    for challenge in challenges {
        if runtime.control.scope_of(&challenge).is_some_and(|scope| scope.raptor_id == raptor_id) {
            let _ = runtime.actor.cancel(&challenge, "raptor_destroyed");
            runtime.finish(&challenge);
        }
    }
}

/// Tools that may run on a tab while a human holds its lease: the human-control surface itself,
/// bookkeeping and cleanup. Everything that drives the page is refused by [`agent_pause_refusal`].
const PAUSE_EXEMPT_TOOLS: &[&str] = &["human_control", "tabs", "status", "lease", "destroy_raptor"];

/// The agent-side gate at dispatch: while a human lease holds `tab`, tool calls on it are refused
/// before any page work (the human drives the same tab through the ungated stream driver).
pub(crate) fn agent_pause_refusal(relay: &Arc<Relay>, tool: &str, tab: i64) -> Option<String> {
    if PAUSE_EXEMPT_TOOLS.contains(&tool) {
        return None;
    }
    let runtime = existing_runtime(relay)?;
    let challenge_id = runtime.challenge_for_tab(tab)?;
    if !runtime.control.is_agent_paused_challenge(&challenge_id) {
        return None;
    }
    Some(format!(
        "paused_for_human: tab {tab} is under human control; the agent cannot drive it until the human releases it (human_control status shows the lease)"
    ))
}

/// Refuse a raw-CDP path (protocol driver) on a tab paused for a human; generic message only.
pub(crate) fn refuse_if_agent_paused(relay: &Arc<Relay>, tab: i64) -> anyhow::Result<()> {
    match agent_pause_refusal(relay, "protocol_send", tab) {
        Some(message) => anyhow::bail!("{message}"),
        None => Ok(()),
    }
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
                    "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": 300, "description": "TTL of the human capability (default 60, max 300): take_over renews it when the previous one expired. The lease pause deadline is the engine's." },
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

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let action = string(&args, "action").ok_or_else(|| anyhow::anyhow!("action is required: request, take_over, release or status"))?;
        let value = match action.as_str() {
            "request" => start_takeover(&relay, &ctx, &args).await?,
            "take_over" => continue_takeover(&relay, &ctx, &args).await?,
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
