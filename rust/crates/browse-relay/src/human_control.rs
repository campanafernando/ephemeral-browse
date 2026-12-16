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
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{
    Arg, Browser, CallOptions, Evaluated, HandoffResult, Realm, Receiver, TabDriver, TabId, TabInfo, TabOptions, TabPolicy, TabState, Tool, ToolContext,
    ToolOutput, ToolSpec, World,
};
use rowser_flare::{EventContext, EventLog, FlareEventKind, JournalEntry, PauseJournal};
use rowser_stream::WebhookNotifier;
use rowser_stream::auth::{
    ChallengeKind, FactorBackend, FactorError, FactorOutcome, FactorProvider, FactorRequest, FactorScope, HandoffReason, HumanRelayProvider,
    OtpResolverProvider, ProviderKind, RecoveryCodeProvider, RejectReason, RelayKind, Selection, SuccessEvidence, UnavailableReason, VaultSecretFillProvider,
    VaultTotpProvider, select_factor,
};
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::crop::{CropSource, RectCss};
use rowser_stream::server::{FrameHub, StreamServer};
use rowser_stream::state::{AuthFlowStart, HumanControl, HumanControlConfig, LeaseState, LeaseView};
use rowser_stream::token::{IssuedToken, StreamKey, TokenService, unix_now, unix_now_ms};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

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
    /// Single-use state shared by every factor application of this relay.
    factor_replay: FactorReplay,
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
        factor_replay: FactorReplay::default(),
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

    /// Start one multi-step auth-flow lease for `tab` (one lease/token for all steps).
    fn begin_flow(&self, raptor_id: &str, tab: i64, origin: &str, start: AuthFlowStart<'_>, token_ttl: Duration) -> rowser_stream::Result<FlareBegin> {
        self.reconcile_terminals();
        if self.challenge_for_tab(tab).is_some() {
            return Err(rowser_stream::StreamError::Busy);
        }
        let begun = self.actor.begin_flow_at(raptor_id, &tab.to_string(), origin, start, token_ttl)?;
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
        self.record_opened(&lease, now);
        Ok(FlareBegin { challenge_id: lease.challenge_id.clone(), lease, token: Some(takeover.token) })
    }

    /// Start a multi-step auth flow (one lease for the whole flow) and pause for the first step.
    /// Journal v2 stores closed `flow_id`/`step_index`/`step_kind` metadata only; no secret.
    pub fn begin_flow_at(
        &self,
        raptor_id: &str,
        tab_id: &str,
        origin: &str,
        start: AuthFlowStart<'_>,
        token_ttl: Duration,
    ) -> rowser_stream::Result<FlareBegin> {
        let now = start.now;
        let detected = self.control.begin_flow_at(raptor_id, tab_id, origin, start)?;
        let takeover = match self.control.take_over_at(&detected.challenge_id, token_ttl, now) {
            Ok(takeover) => takeover,
            Err(error) => {
                let _ = self.control.fail(&detected.challenge_id, "setup_failed");
                let _ = self.control.state(&detected.challenge_id);
                return Err(error);
            }
        };
        let lease = takeover.lease;
        self.record_opened(&lease, now);
        Ok(FlareBegin { challenge_id: lease.challenge_id.clone(), lease, token: Some(takeover.token) })
    }

    /// Continue an existing `challenge_detected` lease into a paused one (`take_over`), journaling
    /// its deadline and auditing `opened`/`paused`. The capability is out-of-band, never logged.
    pub fn take_over(&self, challenge_id: &str, token_ttl: Duration, now: u64) -> rowser_stream::Result<rowser_stream::TakeOver> {
        let takeover = self.control.take_over_at(challenge_id, token_ttl, now)?;
        self.record_opened(&takeover.lease, now);
        Ok(takeover)
    }

    fn record_opened(&self, lease: &LeaseView, now: u64) {
        let context = self.context(&lease.raptor_id, &lease.origin, lease.expires_unix.saturating_sub(now));
        self.log.record(&context, FlareEventKind::Opened);
        self.log.record(&context, FlareEventKind::Paused);
        let mut entry = JournalEntry::new(
            &lease.challenge_id,
            &lease.raptor_id,
            &lease.tab_id,
            &lease.origin,
            &lease.challenge_kind,
            lease.expires_unix.saturating_sub(now),
            lease.expires_unix,
        );
        if let Some(flow) = &lease.flow {
            entry = entry.with_flow(flow.flow_id.clone(), flow.active_step, flow.active().map(|step| step.kind.as_str()).unwrap_or(&lease.challenge_kind));
        }
        let _ = self.journal.put(entry);
    }

    /// Advance the active step of a flow lease, updating the durable journal metadata (v2) with
    /// the new active step/deadline. Same lease/token; returns the updated lease view.
    pub fn advance_step_at(&self, challenge_id: &str, now: u64) -> rowser_stream::Result<LeaseView> {
        let view = self.control.advance_step_at(challenge_id, now)?;
        if let Some(existing) = self.journal.entries().into_iter().find(|entry| entry.challenge_id == challenge_id) {
            let step_index = view.step_index.unwrap_or(existing.step_index.unwrap_or(0));
            let step_kind = view.step_kind.map(|kind| kind.as_str().to_string()).unwrap_or(existing.kind.clone());
            let mut updated = JournalEntry::new(
                &view.challenge_id,
                &view.raptor_id,
                &view.tab_id,
                &view.origin,
                &view.challenge_kind,
                view.expires_unix.saturating_sub(now),
                view.expires_unix,
            );
            let flow_id = view.flow_id.clone().unwrap_or_default();
            updated = updated.with_flow(flow_id, step_index, step_kind);
            let _ = self.journal.put(updated);
        }
        Ok(view)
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

async fn mapping_for(driver: &Arc<dyn TabDriver>, region: Option<&Value>, forced_crop: Option<Crop>) -> anyhow::Result<(ViewMapping, &'static str)> {
    let viewport = driver.viewport().await.map_err(|error| anyhow::anyhow!("couldn't read the Raptor viewport: {error}"))?;
    let (crop, mode) = if let Some(crop) = forced_crop {
        let x = crop.x.clamp(0.0, viewport.width);
        let y = crop.y.clamp(0.0, viewport.height);
        (Crop { x, y, width: crop.width.min(viewport.width - x).max(1.0), height: crop.height.min(viewport.height - y).max(1.0) }, "crop")
    } else {
        match region {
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
        }
    };
    let mut mapping = ViewMapping::new(crop, viewport.width, viewport.height)
        .with_dpr(viewport.device_pixel_ratio)
        .with_page_zoom(viewport.page_zoom)
        .with_page_offset(viewport.page_x, viewport.page_y);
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
    if let Some(flow_id) = &view.flow_id {
        value["flow_id"] = json!(flow_id);
    }
    if let Some(step_index) = view.step_index {
        value["step_index"] = json!(step_index);
    }
    if let Some(step_kind) = view.step_kind {
        value["step_kind"] = json!(step_kind.as_str());
    }
    if let Some(flow_state) = view.flow_state {
        value["flow_state"] = json!(flow_state.as_str());
    }
    if let Some(flow) = &view.flow {
        value["flow"] = serde_json::to_value(flow).unwrap_or(Value::Null);
    }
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

// ---------------------------------------------------------------------------
// P1: real factor backend over the relay tool registry + closed page evidence
//
// The engine from `rowser-stream::auth` is wired to the real `vault_totp`/`fill_secret` tools
// (through the relay's own tool registry, so every capability/origin/registry guard of the fill
// runs unchanged) and to closed page evidence sampled through the tab driver. Only booleans and
// closed labels cross the boundary: no seed, code, filled value or page text.
// ---------------------------------------------------------------------------

/// Fixed probe declaration: selector text always travels as a JSON argument, never spliced into
/// the script. It only reports presence of elements and never reads a field value.
const EVIDENCE_PROBE: &str = "function (spec) { var s = JSON.parse(spec); var has = function (selector) { return selector ? document.querySelector(selector) !== null : false; }; return { challenge: has(s.challenge), marker: has(s.marker), error: has(s.error) }; }";

/// Selectors the caller declares for closed success evidence. Never carries a value, code or
/// field text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvidenceTargets {
    pub challenge_selector: Option<String>,
    pub authenticated_marker: Option<String>,
    pub error_selector: Option<String>,
}

/// One page sample: booleans only (never page text, URL or field value).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EvidenceSample {
    pub challenge_present: bool,
    pub marker_present: bool,
    pub error_present: bool,
    pub left_challenge_url: bool,
}

/// Closed evidence-collection failure (no page text, URL or value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceError {
    /// The tab's frames or the probe call did not answer.
    PageUnavailable,
    /// The probe returned something other than the fixed boolean shape.
    Malformed,
}

impl fmt::Display for EvidenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::PageUnavailable => "the page could not be sampled",
            Self::Malformed => "the page evidence was malformed",
        })
    }
}

impl std::error::Error for EvidenceError {}

/// Seam for page evidence: [`DriverEvidenceSource`] in production, a fake in tests.
#[async_trait]
pub trait PageEvidenceSource: Send + Sync {
    /// Whether the declared challenge element is present before the factor is applied.
    async fn before(&self, targets: &EvidenceTargets) -> Result<bool, EvidenceError>;
    /// Closed signals after the factor was applied.
    async fn after(&self, targets: &EvidenceTargets) -> Result<EvidenceSample, EvidenceError>;
}

/// Real evidence source over one tab's driver, in the isolated world, with a fixed declaration.
pub struct DriverEvidenceSource {
    driver: Arc<dyn TabDriver>,
    expected_origin: String,
    before_url: Mutex<Option<String>>,
}

impl DriverEvidenceSource {
    pub fn new(driver: Arc<dyn TabDriver>, expected_origin: impl Into<String>) -> Self {
        Self { driver, expected_origin: expected_origin.into(), before_url: Mutex::new(None) }
    }

    /// (challenge, marker, error, main-frame url) from one isolated-world probe.
    async fn probe(&self, targets: &EvidenceTargets) -> Result<(bool, bool, bool, String), EvidenceError> {
        let frame = self.driver.frames().await.ok().and_then(|frames| frames.into_iter().next()).ok_or(EvidenceError::PageUnavailable)?;
        let realm = Realm { frame: frame.id.clone(), world: World::Isolated };
        let spec = json!({
            "challenge": targets.challenge_selector,
            "marker": targets.authenticated_marker,
            "error": targets.error_selector,
        });
        let spec = serde_json::to_string(&spec).map_err(|_| EvidenceError::Malformed)?;
        let outcome = self
            .driver
            .call(&Receiver::Global(realm), EVIDENCE_PROBE, &[Arg::Json(Value::String(spec))], CallOptions::default())
            .await
            .map_err(|_| EvidenceError::PageUnavailable)?;
        let value = match outcome {
            Ok(Evaluated::Json(value)) => value,
            _ => return Err(EvidenceError::Malformed),
        };
        let flag = |key: &str| value.get(key).and_then(Value::as_bool).ok_or(EvidenceError::Malformed);
        Ok((flag("challenge")?, flag("marker")?, flag("error")?, frame.url))
    }
}

impl fmt::Debug for DriverEvidenceSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DriverEvidenceSource").field("before_captured", &self.before_url.lock().map(|url| url.is_some()).unwrap_or(false)).finish()
    }
}

#[async_trait]
impl PageEvidenceSource for DriverEvidenceSource {
    async fn before(&self, targets: &EvidenceTargets) -> Result<bool, EvidenceError> {
        let (challenge, _, _, url) = self.probe(targets).await?;
        *self.before_url.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(url);
        Ok(challenge)
    }

    async fn after(&self, targets: &EvidenceTargets) -> Result<EvidenceSample, EvidenceError> {
        let (challenge_present, marker_present, error_present, url) = self.probe(targets).await?;
        let before = self.before_url.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let left_challenge_url =
            before.as_deref().is_some_and(|before| before != url) && origin_of(&url).is_some_and(|origin| origin.eq_ignore_ascii_case(&self.expected_origin));
        Ok(EvidenceSample { challenge_present, marker_present, error_present, left_challenge_url })
    }
}

/// Closed mapping from one sample to success signals. At least two distinct signals are required
/// by the provider's `validate_evidence`; this mapping never invents one.
pub fn evidence_signals(targets: &EvidenceTargets, challenge_before: bool, sample: EvidenceSample) -> Vec<SuccessEvidence> {
    let mut signals = Vec::new();
    if sample.left_challenge_url {
        signals.push(SuccessEvidence::LeftChallengeUrl);
    }
    if challenge_before && !sample.challenge_present {
        signals.push(SuccessEvidence::ChallengeElementGone);
    }
    if sample.marker_present {
        signals.push(SuccessEvidence::AuthenticatedMarker);
    }
    if targets.error_selector.is_some() && !sample.error_present {
        signals.push(SuccessEvidence::NoFactorError);
    }
    signals
}

/// Seam for running the relay's registered factor tools: the real registry in production, a stub
/// in tests.
#[async_trait]
pub trait FactorToolInvoker: Send + Sync {
    /// Runs `tool` with `args`. Errors never carry the arguments.
    async fn invoke(&self, tool: &'static str, args: Value) -> anyhow::Result<ToolOutput>;
}

/// Real invoker: finds the tool in the relay's registry and calls it with the given context, so
/// the fill keeps all of its own guards (origin, capability, lease, registry quota, TOCTOU).
pub struct RelayToolInvoker {
    relay: Arc<Relay>,
    ctx: ToolContext,
}

impl RelayToolInvoker {
    pub fn new(relay: Arc<Relay>, ctx: ToolContext) -> Self {
        Self { relay, ctx }
    }
}

/// The browser a factor tool call sees: the caller's relay browser for everything, except that
/// the tab held by the human-control lease is driven through a policy that keeps every relay
/// guard but the agent pause. The pause exists to keep the *agent* out of a tab the human
/// controls; it must not refuse the lease's authorized factor fill (which would otherwise be
/// impossible: `apply` requires the pause and the pause refuses the fill's typing). Only this
/// one tool call's context is affected.
struct FactorBrowser {
    relay: Arc<Relay>,
    inner: Arc<dyn Browser>,
    tab: i64,
}

/// The lease tab's relay policy with `check_paused` lifted for one factor call: read-only,
/// navigation allowlist and handoff guards still run.
struct FactorTabPolicy(crate::browser::RelayTabPolicy);

#[async_trait]
impl TabPolicy for FactorTabPolicy {
    fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }
    async fn check_navigation(&self, url: &str) -> Result<(), String> {
        self.0.check_navigation(url).await
    }
    fn check_input(&self, action: &str) -> Result<(), String> {
        self.0.check_input(action)
    }
    fn check_paused(&self, _action: &str) -> Result<(), String> {
        Ok(())
    }
}

#[async_trait]
impl Browser for FactorBrowser {
    async fn open_tab(&self, url: Option<&str>, options: &TabOptions) -> anyhow::Result<TabInfo> {
        self.inner.open_tab(url, options).await
    }
    async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>> {
        self.inner.tabs().await
    }
    async fn close_tab(&self, tab: TabId) -> anyhow::Result<()> {
        self.inner.close_tab(tab).await
    }
    async fn tab_driver(&self, tab: TabId) -> anyhow::Result<Arc<dyn TabDriver>> {
        if tab == self.tab {
            let (_, driver) = crate::rowse::raptor_for_tab(&self.relay, tab)?;
            let policy = Arc::new(FactorTabPolicy(crate::browser::RelayTabPolicy { relay: self.relay.clone(), tab }));
            return Ok(browse_core::GuardedTabDriver::new(driver, policy));
        }
        self.inner.tab_driver(tab).await
    }
    async fn state(&self, tab: TabId) -> anyhow::Result<Arc<TabState>> {
        self.inner.state(tab).await
    }
    async fn handoff(&self, tab: TabId, message: &str) -> anyhow::Result<HandoffResult> {
        self.inner.handoff(tab, message).await
    }
    async fn bring_to_front(&self, tab: TabId) -> anyhow::Result<()> {
        self.inner.bring_to_front(tab).await
    }
    async fn human_input(&self, tab: TabId) -> bool {
        self.inner.human_input(tab).await
    }
    async fn connected_locally(&self, tab: TabId) -> bool {
        self.inner.connected_locally(tab).await
    }
    async fn lab_enabled(&self, tab: TabId, lab: &str) -> bool {
        self.inner.lab_enabled(tab, lab).await
    }
    async fn read_only(&self, tab: TabId) -> bool {
        self.inner.read_only(tab).await
    }
    async fn check_input(&self, tab: TabId, action: &str) -> Result<(), String> {
        self.inner.check_input(tab, action).await
    }
    async fn check_lease(&self, tool: &str, tab: TabId) -> anyhow::Result<()> {
        self.inner.check_lease(tool, tab).await
    }
    fn secret_resolver(&self) -> Option<Arc<dyn browse_core::secrets::SecretResolver>> {
        self.inner.secret_resolver()
    }
    fn raptor_id(&self, tab: TabId) -> Option<String> {
        self.inner.raptor_id(tab)
    }
    fn secret_resolver_error(&self) -> Option<String> {
        self.inner.secret_resolver_error()
    }
    async fn check_secret_target(&self, tab: TabId, frame_url: &str, origins: &[String]) -> anyhow::Result<()> {
        self.inner.check_secret_target(tab, frame_url, origins).await
    }
    fn set_busy(&self, tab: TabId, key: &str, busy: bool) {
        self.inner.set_busy(tab, key, busy)
    }
    fn resolve_tab(&self, value: &Value) -> anyhow::Result<TabId> {
        self.inner.resolve_tab(value)
    }
}

#[async_trait]
impl FactorToolInvoker for RelayToolInvoker {
    async fn invoke(&self, tool: &'static str, args: Value) -> anyhow::Result<ToolOutput> {
        let tools: Vec<Arc<dyn Tool>> = self.relay.tools.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let tab = args.get("tab").and_then(Value::as_i64).unwrap_or_default();
        let browser = Arc::new(FactorBrowser { relay: self.relay.clone(), inner: self.ctx.browser.clone(), tab });
        let context = ToolContext { browser, file_roots: self.ctx.file_roots.clone() };
        crate::rowse::delegate_tool(&tools, tool, context, args).await
    }
}

/// How the declared target is addressed: a CSS selector or a snapshot ref.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Selector,
    Ref,
}

/// Real [`FactorBackend`]: executes the registered vault tool and derives closed evidence from the
/// page. The feature flag, when off, keeps every automatic path unavailable (rollback).
pub struct RelayFactorBackend {
    invoker: Arc<dyn FactorToolInvoker>,
    evidence: Arc<dyn PageEvidenceSource>,
    feature_enabled: bool,
    targets: EvidenceTargets,
    target_kind: TargetKind,
}

impl RelayFactorBackend {
    pub fn new(
        invoker: Arc<dyn FactorToolInvoker>,
        evidence: Arc<dyn PageEvidenceSource>,
        feature_enabled: bool,
        targets: EvidenceTargets,
        target_kind: TargetKind,
    ) -> Self {
        Self { invoker, evidence, feature_enabled, targets, target_kind }
    }

    async fn fill(&self, tool: &'static str, request: &FactorRequest) -> FactorOutcome {
        if !self.feature_enabled {
            return FactorOutcome::Unavailable { reason: UnavailableReason::FeatureDisabled };
        }
        let Ok(tab) = request.scope.tab_id.parse::<i64>() else {
            return FactorOutcome::Rejected { reason: RejectReason::BindingMismatch };
        };
        let Some(reference) = request.vault_ref.as_deref() else {
            return FactorOutcome::Unavailable { reason: UnavailableReason::NoVaultRef };
        };
        let Some(target) = request.target_spec.as_deref() else {
            return FactorOutcome::Rejected { reason: RejectReason::TargetMismatch };
        };
        let challenge_before = match self.evidence.before(&self.targets).await {
            Ok(present) => present,
            Err(_) => return FactorOutcome::Unavailable { reason: UnavailableReason::EvidenceUnavailable },
        };
        let args = match self.target_kind {
            TargetKind::Selector => json!({ "tab": tab, "secret_ref": reference, "selector": target }),
            TargetKind::Ref => json!({ "tab": tab, "secret_ref": reference, "target_ref": target }),
        };
        let output = match self.invoker.invoke(tool, args).await {
            Ok(output) => output,
            Err(_) => return FactorOutcome::Rejected { reason: RejectReason::ProviderError },
        };
        if output.is_error {
            return FactorOutcome::Rejected { reason: RejectReason::ProviderError };
        }
        let sample = match self.evidence.after(&self.targets).await {
            Ok(sample) => sample,
            Err(_) => return FactorOutcome::Unavailable { reason: UnavailableReason::EvidenceUnavailable },
        };
        FactorOutcome::Applied { evidence: evidence_signals(&self.targets, challenge_before, sample) }
    }
}

#[async_trait]
impl FactorBackend for RelayFactorBackend {
    async fn vault_totp(&self, request: &FactorRequest) -> FactorOutcome {
        self.fill("vault_totp", request).await
    }

    async fn vault_fill(&self, request: &FactorRequest) -> FactorOutcome {
        self.fill("fill_secret", request).await
    }

    async fn otp_resolve(&self, _request: &FactorRequest) -> FactorOutcome {
        // No mailbox/TLS wiring exists: the OTP path always hands off.
        FactorOutcome::Unavailable { reason: UnavailableReason::OtpResolverUnavailable }
    }
}

/// Single-use state shared by every factor call of one relay (TOTP step, recovery ref).
#[derive(Clone, Default)]
pub struct FactorReplay {
    totp: Arc<Mutex<rowser_stream::auth::ReplayCache>>,
    recovery: Arc<Mutex<rowser_stream::auth::ReplayCache>>,
}

/// One selection + application result: closed metadata only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactorRun {
    Handoff { relay: RelayKind, reason: HandoffReason },
    Refused { error: FactorError },
    Outcome { provider: ProviderKind, outcome: FactorOutcome },
}

impl FactorRun {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Handoff { relay, reason } => json!({
                "selection": "handoff",
                "relay": relay.as_str(),
                "handoff_reason": reason.as_str(),
            }),
            Self::Refused { error } => json!({
                "selection": "refused",
                "refuse_reason": error.as_str(),
            }),
            Self::Outcome { provider, outcome } => {
                let mut value = json!({
                    "selection": "automatic",
                    "provider": provider.as_str(),
                    "outcome": outcome.label(),
                });
                match outcome {
                    FactorOutcome::Applied { evidence } => {
                        value["evidence"] = json!(evidence.iter().map(|signal| signal.as_str()).collect::<Vec<_>>());
                    }
                    FactorOutcome::NeedsHuman { relay } => {
                        value["relay"] = json!(relay.as_str());
                        value["handoff_reason"] = json!(HandoffReason::ProviderNeedsHuman.as_str());
                    }
                    FactorOutcome::Rejected { reason } => {
                        value["reject_reason"] = json!(reason.as_str());
                    }
                    FactorOutcome::Unavailable { reason } => {
                        value["unavailable_reason"] = json!(reason.as_str());
                    }
                    FactorOutcome::Expired => {}
                }
                value
            }
        }
    }
}

/// The P0 providers over one real backend, with the relay's shared single-use state.
pub struct FactorEngine {
    totp: VaultTotpProvider,
    recovery: RecoveryCodeProvider,
    fill: VaultSecretFillProvider,
    otp: OtpResolverProvider,
    human: HumanRelayProvider,
}

impl FactorEngine {
    pub fn new(backend: Arc<dyn FactorBackend>, replay: &FactorReplay) -> Self {
        Self {
            totp: VaultTotpProvider::with_replay(backend.clone(), replay.totp.clone()),
            recovery: RecoveryCodeProvider::with_replay(backend.clone(), replay.recovery.clone()),
            fill: VaultSecretFillProvider::new(backend.clone()),
            otp: OtpResolverProvider::new(backend),
            human: HumanRelayProvider,
        }
    }

    /// Selects one factor for `request` and applies it only when the policy proves automatic;
    /// any doubt is a handoff.
    pub async fn run(&self, request: &FactorRequest) -> FactorRun {
        let providers: [&dyn FactorProvider; 5] = [&self.totp, &self.recovery, &self.fill, &self.otp, &self.human];
        match select_factor(&providers, request) {
            Selection::Handoff { relay, reason } => FactorRun::Handoff { relay, reason },
            Selection::Automatic { provider, .. } => {
                let Some(chosen) = providers.iter().find(|candidate| candidate.provider() == provider) else {
                    return FactorRun::Handoff { relay: request.kind.relay_kind(), reason: HandoffReason::NoProviderRegistered };
                };
                match chosen.prepare(request).await {
                    Err(error) => FactorRun::Refused { error },
                    Ok(prepared) => FactorRun::Outcome { provider, outcome: chosen.apply(request, prepared).await },
                }
            }
        }
    }
}

/// Binding hash of the declared target (origin/tab/target), metadata only: it proves the policy
/// saw a complete binding, never that a field exists (the fill resolves and checks that).
fn field_binding(origin: &str, tab_id: &str, target: Option<&str>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"rowser-factor-field-binding-v1|");
    hasher.update(origin.as_bytes());
    hasher.update(b"|");
    hasher.update(tab_id.as_bytes());
    hasher.update(b"|");
    hasher.update(target.unwrap_or_default().as_bytes());
    let digest = hasher.finalize();
    digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// `apply`: runs the active flow step's factor when the policy proves it automatic.
async fn apply_factor(relay: &Arc<Relay>, ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let runtime = existing_runtime(relay).ok_or_else(|| anyhow::anyhow!("no human control session exists in this relay"))?;
    let challenge_id = resolve_challenge(relay, args, &runtime).await?;
    let view = runtime.control.state(&challenge_id).map_err(stream_error)?;
    if view.state.is_terminal() {
        anyhow::bail!("challenge {challenge_id:?} is already finished");
    }
    if !runtime.control.is_agent_paused_challenge(&challenge_id) {
        anyhow::bail!("challenge {challenge_id:?} is not holding the agent pause; nothing to apply");
    }
    let tab: i64 = view.tab_id.parse().map_err(|_| anyhow::anyhow!("the lease tab id is not a tab number"))?;
    let (_, driver) = raptor_for_tab(relay, tab)?;
    let kind = view.step_kind.or_else(|| ChallengeKind::parse(&view.challenge_kind).ok()).unwrap_or(ChallengeKind::Generic);
    let secret_ref = string(args, "secret_ref");
    let (target, target_kind) = match (string(args, "target_selector"), string(args, "target_ref")) {
        (Some(selector), _) => (Some(selector), TargetKind::Selector),
        (None, Some(reference)) => (Some(reference), TargetKind::Ref),
        (None, None) => (None, TargetKind::Selector),
    };
    let targets = EvidenceTargets {
        challenge_selector: string(args, "challenge_selector"),
        authenticated_marker: string(args, "authenticated_marker"),
        error_selector: string(args, "error_selector"),
    };
    let scope = FactorScope {
        origin: view.origin.clone(),
        tab_id: view.tab_id.clone(),
        field_hash: field_binding(&view.origin, &view.tab_id, target.as_deref()),
        // The resolver's presence is the only capability fact knowable before a fill; the fill
        // itself mints and verifies the capability (never bypassed by this pre-check).
        capability_valid: ctx.browser.secret_resolver().is_some(),
        lease_active: true,
        quota_ok: browse_core::secrets::tab_registry(ctx, tab).await.is_ok(),
        feature_enabled: crate::rowse::rowse_enabled(),
        vault_ref_present: secret_ref.is_some(),
        // No OTP resolver is wired in this relay.
        otp_resolver_configured: false,
    };
    let request = FactorRequest {
        flow_id: view.flow_id.clone().unwrap_or_else(|| challenge_id.clone()),
        step_index: view.step_index.unwrap_or(0),
        kind,
        scope,
        target_spec: target,
        vault_ref: secret_ref,
        timeout_secs: view.expires_unix.saturating_sub(unix_now()).clamp(1, 300),
        now_unix: unix_now() as i64,
    };
    let invoker = Arc::new(RelayToolInvoker::new(relay.clone(), ctx.clone()));
    let evidence = Arc::new(DriverEvidenceSource::new(driver, view.origin.clone()));
    let backend = Arc::new(RelayFactorBackend::new(invoker, evidence, request.scope.feature_enabled, targets, target_kind));
    let engine = FactorEngine::new(backend, &runtime.factor_replay);
    let run = engine.run(&request).await;
    let mut value = run.to_json();
    value["action"] = json!("apply");
    value["challenge_id"] = json!(challenge_id);
    value["step_kind"] = json!(kind.as_str());
    value["step_index"] = json!(request.step_index);
    value["advanced"] = json!(false);
    if matches!(run, FactorRun::Outcome { outcome: FactorOutcome::Applied { .. }, .. }) && view.flow.is_some() {
        let advanced = runtime.actor.advance_step_at(&challenge_id, unix_now()).map_err(stream_error)?;
        value["advanced"] = json!(true);
        value["step_index"] = json!(advanced.step_index);
        if let Some(step_kind) = advanced.step_kind {
            value["step_kind"] = json!(step_kind.as_str());
        }
        if let Some(flow_state) = advanced.flow_state {
            value["flow_state"] = json!(flow_state.as_str());
        }
    }
    Ok(value)
}

fn parse_challenge_kind(args: &Value) -> anyhow::Result<ChallengeKind> {
    match string(args, "challenge_kind") {
        Some(raw) => ChallengeKind::parse(&raw).map_err(|_| anyhow::anyhow!("challenge_kind is not in the closed challenge taxonomy")),
        None => Ok(ChallengeKind::Generic),
    }
}

fn parse_flow_steps(args: &Value) -> anyhow::Result<Option<Vec<ChallengeKind>>> {
    match args.get("flow_steps") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => {
            if items.is_empty() || items.len() > 8 {
                anyhow::bail!("flow_steps must list 1 to 8 challenge steps");
            }
            let mut steps = Vec::with_capacity(items.len());
            for item in items {
                let raw = item.as_str().ok_or_else(|| anyhow::anyhow!("each flow_steps entry must be a challenge kind string"))?;
                steps.push(ChallengeKind::parse(raw).map_err(|_| anyhow::anyhow!("flow_steps contains a kind outside the closed challenge taxonomy"))?);
            }
            Ok(Some(steps))
        }
        Some(_) => anyhow::bail!("flow_steps must be an array of challenge kinds"),
    }
}

struct SelectorPlan {
    selector: String,
    padding: f64,
    crop: Crop,
}

async fn selector_plan(ctx: &ToolContext, tab: i64, args: &Value) -> anyhow::Result<Option<SelectorPlan>> {
    let Some(selector) = string(args, "selector") else { return Ok(None) };
    let padding = match args.get("padding") {
        None | Some(Value::Null) => 12.0,
        Some(value) => {
            value.as_f64().filter(|value| value.is_finite()).ok_or_else(|| anyhow::anyhow!("padding must be a finite number of CSS pixels (clamped 8..24)"))?
        }
    };
    let target = browse_page::challenge::target_crop_for_tab(ctx, tab, &selector, padding)
        .await
        .ok_or_else(|| anyhow::anyhow!("the challenge selector did not resolve to a visible target; nothing was streamed"))?;
    Ok(Some(SelectorPlan {
        selector,
        padding,
        crop: Crop { x: target.padded.x, y: target.padded.y, width: target.padded.width, height: target.padded.height },
    }))
}

fn crop_source_from(label: &str) -> CropSource {
    match label {
        "dom" => CropSource::Dom,
        "ax" => CropSource::Ax,
        "owner_chain" => CropSource::OwnerChain,
        _ => CropSource::Detector,
    }
}

/// Follow the challenge element every ~300 ms (within 250–500 ms) and update the hub's crop
/// tracker; missing target marks stale (last known rect, never a wrong region). Stops at lease
/// terminal or when the stream hub stops; no secret or page text is involved.
fn spawn_crop_follow(runtime: &Arc<Runtime>, ctx: ToolContext, tab: i64, plan_selector: String, plan_padding: f64, challenge_id: String, hub: Arc<FrameHub>) {
    let weak = Arc::downgrade(runtime);
    tokio::spawn(async move {
        let mut missing_samples = 0u32;
        loop {
            tokio::time::sleep(Duration::from_millis(300)).await;
            if hub.is_stopped() {
                break;
            }
            let Some(runtime) = weak.upgrade() else { break };
            let Ok(view) = runtime.control.state(&challenge_id) else { break };
            if view.state.is_terminal() {
                break;
            }
            drop(runtime);
            match browse_page::challenge::target_crop_for_tab(&ctx, tab, &plan_selector, plan_padding).await {
                Some(crop) => {
                    missing_samples = 0;
                    let source = crop_source_from(crop.source);
                    let rect = RectCss { x: crop.rect.x, y: crop.rect.y, width: crop.rect.width, height: crop.rect.height };
                    if hub.update_crop_target(rect, source, unix_now_ms()).is_none() {
                        break;
                    }
                }
                None => {
                    // Fail closed: keep the last known region marked stale, never a wrong region.
                    hub.mark_crop_missing(unix_now_ms());
                    missing_samples = missing_samples.saturating_add(1);
                    if missing_samples >= 3 {
                        // Re-probe sustained missing: end the stream (terminal/re-probe) instead of
                        // streaming a stale region indefinitely.
                        hub.stop();
                        break;
                    }
                }
            }
        }
    });
}

async fn start_takeover(relay: &Arc<Relay>, ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let scope = scope_for(relay, args).await?;
    // B10: a revealed filled password (or active TOTP sensitive window) is not streamable at all;
    // refuse before a lease exists.
    browse_page::refuse_if_password_revealed(ctx, scope.tab).await?;
    let runtime = runtime_for(relay);
    let kind = parse_challenge_kind(args)?;
    let flow_steps = parse_flow_steps(args)?;
    let plan = selector_plan(ctx, scope.tab, args).await?;
    let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);

    let mut begun = match &flow_steps {
        Some(steps) => {
            let step_timeout = Duration::from_secs(clamped_int(args, "stepTimeoutSeconds", 600, 1, 3600)? as u64);
            let flow_id = string(args, "flow_id");
            let start = AuthFlowStart { flow_id: flow_id.as_deref(), steps, step_timeout, now: unix_now() };
            runtime.begin_flow(&scope.raptor_id, scope.tab, &scope.origin, start, token_ttl)
        }
        None => runtime.begin(&scope.raptor_id, scope.tab, &scope.origin, kind.as_str(), token_ttl),
    }
    .map_err(stream_error)?;
    let lease = begun.lease.clone();
    if let Some(token) = begun.take_token() {
        runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), token);
    }

    let prepared = async {
        let ws_url = runtime.ws_url().await?;
        let (mapping, mode) = mapping_for(&scope.driver, args.get("region"), plan.as_ref().map(|plan| plan.crop)).await?;
        if mode == "crop" {
            runtime.server.register_tab_cropped_gated(&lease.challenge_id, scope.driver.clone(), mapping, 70, 10, frame_gate(ctx, scope.tab));
        } else {
            runtime.server.register_tab_gated(&lease.challenge_id, scope.driver.clone(), mapping, frame_gate(ctx, scope.tab));
        }
        if let Some(plan) = &plan
            && let Some(hub) = runtime.server.hub(&lease.challenge_id)
        {
            hub.set_crop_padding(plan.padding);
            spawn_crop_follow(&runtime, ctx.clone(), scope.tab, plan.selector.clone(), plan.padding, lease.challenge_id.clone(), hub);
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
        let plan = selector_plan(ctx, scope.tab, args).await?;
        let token_ttl = Duration::from_secs(clamped_int(args, "timeoutSeconds", DEFAULT_TOKEN_TTL_SECS, 1, 300)? as u64);
        let takeover = runtime.actor.take_over(&challenge_id, token_ttl, unix_now()).map_err(stream_error)?;
        let lease = takeover.lease;
        runtime.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), takeover.token);
        runtime.leases.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(lease.challenge_id.clone(), scope.tab);
        let ws_url = runtime.ws_url().await?;
        let (mapping, mode) = mapping_for(&scope.driver, args.get("region"), plan.as_ref().map(|plan| plan.crop)).await?;
        if mode == "crop" {
            runtime.server.register_tab_cropped_gated(&lease.challenge_id, scope.driver.clone(), mapping, 70, 10, frame_gate(ctx, scope.tab));
        } else {
            runtime.server.register_tab_gated(&lease.challenge_id, scope.driver.clone(), mapping, frame_gate(ctx, scope.tab));
        }
        if let Some(plan) = &plan
            && let Some(hub) = runtime.server.hub(&lease.challenge_id)
        {
            hub.set_crop_padding(plan.padding);
            spawn_crop_follow(&runtime, ctx.clone(), scope.tab, plan.selector.clone(), plan.padding, lease.challenge_id.clone(), hub);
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
        let kinds: Vec<&'static str> = ChallengeKind::all().iter().map(|kind| kind.as_str()).collect();
        ToolSpec {
            name: "human_control".into(),
            description: "Native human takeover of one Rowser Raptor tab (behind the Rowser flag). `request` opens a lease, pauses the agent and returns metadata {challenge_id, state, raptor_id, tab_id, origin, expires_unix, ws_url, view}; `take_over` continues it; `status` shows state/audit; `release` gives the tab back; `apply` runs the active flow step's factor only when the policy proves it automatic (Rowser flag + capability + lease + origin/tab/target binding + registry quota), otherwise it returns a closed handoff reason and fills nothing. The capability token is never returned by this tool: delivery is out-of-band (operator webhook/panel). Only Raptor tabs from spawn_raptor are accepted. The caller declares `challenge_kind` from the closed taxonomy (default generic); unknown values are refused. Optional `flow_steps` opens one multi-step auth flow lease (flow_id/step metadata only; no seed/code/value). Optional `selector` + `padding` binds the stream crop to the challenge element (padding clamped 8-24 CSS px) with follow/freeze/stale fail-closed.".into(),
            input_schema: object(
                json!({
                    "action": { "type": "string", "enum": ["request", "take_over", "release", "status", "apply"] },
                    "tab": browse_core::tab_schema(),
                    "raptor_id": { "type": "string", "description": "Optional, must match the tab's Raptor (the tab is authoritative)." },
                    "origin": { "type": "string", "description": "Optional, must match the tab's http(s) origin (the tab is authoritative)." },
                    "challenge_id": { "type": "string", "description": "For take_over/release/status: the lease id returned by request." },
                    "challenge_kind": { "type": "string", "enum": kinds, "description": "Closed challenge taxonomy: what the page/challenge asks for. Default generic; legacy 2fa maps to generic; unknown labels are refused. The agent declares it, the engine never infers a login kind." },
                    "flow_steps": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 8,
                        "items": { "type": "string", "enum": kinds },
                        "description": "Optional multi-step auth flow: one lease/token serves every step; steps carry closed kind metadata only (no seed/code/value)."
                    },
                    "flow_id": { "type": "string", "description": "Optional caller flow id when flow_steps is given (generated when absent; duplicate active flow refused busy)." },
                    "stepTimeoutSeconds": { "type": "integer", "minimum": 1, "maximum": 3600, "description": "Per-step timeout for a flow lease (default 600 s)." },
                    "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": 300, "description": "TTL of the human capability (default 60, max 300): take_over renews it when the previous one expired. The lease pause deadline is the engine's." },
                    "selector": { "type": "string", "description": "Optional challenge element selector: binds the stream crop to that element (detector/DOM/AX/owner-chain fallbacks, padding 8-24 CSS px, follow every ~300 ms, freeze between pointerdown/up, stale fail-closed). Unresolvable selector refuses before streaming." },
                    "padding": { "type": "number", "minimum": 8, "maximum": 24, "description": "Padding around the challenge element for selector crops in CSS pixels (default 12, clamped 8-24)." },
                    "secret_ref": { "type": "string", "description": "For action apply: the vault:// ref holding the factor secret (TOTP seed, recovery code, password). Never echoed." },
                    "target_selector": { "type": "string", "description": "For action apply: CSS selector of the field that receives the factor. Never echoed." },
                    "target_ref": { "type": "string", "description": "For action apply: snapshot ref of the field, when not using target_selector." },
                    "challenge_selector": { "type": "string", "description": "For action apply: selector of the challenge element, for the closed `challenge_element_gone` evidence." },
                    "authenticated_marker": { "type": "string", "description": "For action apply: selector of an authenticated marker (account menu/avatar), for the closed `authenticated_marker` evidence." },
                    "error_selector": { "type": "string", "description": "For action apply: selector of the factor-error element; its absence is the closed `no_factor_error` evidence." },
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
                    "flow_id": { "type": "string" },
                    "step_index": { "type": "integer" },
                    "step_kind": { "type": "string" },
                    "flow_state": { "type": "string" },
                    "flow": { "type": "object" },
                    "audit": { "type": "array" },
                    "sessions": { "type": "integer" },
                    "challenges": { "type": "array" },
                    "action": { "type": "string" },
                    "selection": { "type": "string" },
                    "provider": { "type": "string" },
                    "evidence": { "type": "array", "items": { "type": "string" } },
                    "reject_reason": { "type": "string" },
                    "unavailable_reason": { "type": "string" },
                    "handoff_reason": { "type": "string" },
                    "relay": { "type": "string" },
                    "refuse_reason": { "type": "string" },
                    "advanced": { "type": "boolean" },
                }),
                &[],
            )),
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        let relay = relay()?;
        let action = string(&args, "action").ok_or_else(|| anyhow::anyhow!("action is required: request, take_over, release, status or apply"))?;
        let value = match action.as_str() {
            "request" => start_takeover(&relay, &ctx, &args).await?,
            "take_over" => continue_takeover(&relay, &ctx, &args).await?,
            "release" => release(&relay, &args).await?,
            "status" => status(&relay, &args).await?,
            "apply" => apply_factor(&relay, &ctx, &args).await?,
            other => anyhow::bail!("unknown action {other:?}; use request, take_over, release, status or apply"),
        };
        Ok(json_output(value))
    }
}

/// The Rowser tools append this one behind the same flag.
pub fn human_control_tool() -> Arc<dyn Tool> {
    Arc::new(HumanControlTool)
}
