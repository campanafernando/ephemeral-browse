//! `HumanControl` / `SessionLease`: the native takeover state machine of the Rowser engine.
//!
//! One lease per `(raptor_id, tab_id, origin, challenge_id)`. The agent pauses only in its own lease;
//! sibling Raptors keep running. Status is observable as versioned JSON events (`protocol: 1`) on a
//! broadcast channel and as an append-only audit trail of metadata only (ids, timestamps, outcome —
//! never a token, typed text, cookie, secret or frame).

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::auth::{AuthFlow, ChallengeKind, FlowState, Step, StepState};
use crate::notify::{HandoffEvent, HandoffNotifier};
use crate::token::{IssuedToken, TokenExpect, TokenKind, TokenService, random_id, unix_now, unix_now_ms};
use crate::{Result, StreamError};

pub const PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_PAUSE_TIMEOUT: Duration = Duration::from_secs(600);
pub const DEFAULT_RESUME_TTL: Duration = Duration::from_secs(120);
/// How long a dropped human connection may resume with its ticket before the lease fails.
pub const DEFAULT_DISCONNECT_GRACE: Duration = Duration::from_secs(5);
const MAX_AUDIT: usize = 10_000;

/// Observable lease state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaseState {
    /// Agent in control, no challenge seen yet.
    Running,
    /// A challenge (captcha/2fa/consent/...) was detected on this session.
    ChallengeDetected,
    /// Takeover was requested; a capability token was minted for the human.
    HandoffRequested,
    /// Agent is paused waiting for the human to connect.
    Paused,
    /// Human is connected and driving the session.
    HumanActive,
    /// Human released; the session is being handed back to the agent.
    Verifying,
    /// Control returned to the agent (terminal for this challenge).
    Resumed,
    /// The takeover failed or was revoked (terminal).
    Failed,
    /// The pause/token deadline passed (terminal).
    Expired,
}

impl LeaseState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::ChallengeDetected => "challenge_detected",
            Self::HandoffRequested => "handoff_requested",
            Self::Paused => "paused",
            Self::HumanActive => "human_active",
            Self::Verifying => "verifying",
            Self::Resumed => "resumed",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Resumed | Self::Failed | Self::Expired)
    }
    /// True while the agent must not write to this session.
    pub fn agent_paused(self) -> bool {
        matches!(self, Self::HandoffRequested | Self::Paused | Self::HumanActive | Self::Verifying)
    }
    /// Every state, in lifecycle order (contract/CLI listing).
    pub const fn all() -> [Self; 9] {
        [
            Self::Running,
            Self::ChallengeDetected,
            Self::HandoffRequested,
            Self::Paused,
            Self::HumanActive,
            Self::Verifying,
            Self::Resumed,
            Self::Failed,
            Self::Expired,
        ]
    }
}

/// The scope of one lease.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LeaseScope {
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub challenge_id: String,
}

impl LeaseScope {
    pub fn new(raptor_id: &str, tab_id: &str, origin: &str, challenge_id: &str) -> Self {
        Self { raptor_id: raptor_id.to_string(), tab_id: tab_id.to_string(), origin: origin.to_string(), challenge_id: challenge_id.to_string() }
    }
    fn expect(&self) -> TokenExpect {
        TokenExpect::new(&self.raptor_id, &self.tab_id, &self.origin, &self.challenge_id)
    }
    /// Same session, different challenge (a new challenge after a terminal one).
    fn session_key(&self) -> (&str, &str, &str) {
        (&self.raptor_id, &self.tab_id, &self.origin)
    }
}

/// Public snapshot of a lease: ids and timestamps only (plus optional auth-flow/step metadata).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseView {
    pub protocol: u32,
    pub challenge_id: String,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub challenge_kind: String,
    pub state: LeaseState,
    pub created_unix: u64,
    /// Pause deadline: after this the lease expires.
    pub expires_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// Optional auth-flow id when this lease carries a multi-step flow (v1 rollback: absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_id: Option<String>,
    /// Active step index in the flow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_index: Option<u32>,
    /// Active step kind (closed `ChallengeKind` label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_kind: Option<ChallengeKind>,
    /// Flow lifecycle state (closed label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_state: Option<FlowState>,
    /// Full flow/step metadata (never a seed/code/value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<AuthFlow>,
}

/// Versioned status event broadcast to subscribers. Metadata only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusEvent {
    pub protocol: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub challenge_id: String,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub state: LeaseState,
    pub at_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

/// One audit line: start/end/outcome and ids. Never content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    pub at_unix: u64,
    pub challenge_id: String,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    /// `start|flow|step|take_over|auth|resume_auth|auth_renewed|release|revoke|fail|expire|disconnect|auth_failed`
    pub event: String,
    pub outcome: String,
}

/// Parameters to begin one multi-step auth flow lease (metadata only).
#[derive(Debug, Clone, Copy)]
pub struct AuthFlowStart<'a> {
    pub flow_id: Option<&'a str>,
    pub steps: &'a [ChallengeKind],
    pub step_timeout: Duration,
    pub now: u64,
}

/// What `take_over` hands to the caller: the single-use capability for the human client
/// (delivered out of band, never logged) plus the lease snapshot.
pub struct TakeOver {
    pub token: IssuedToken,
    pub lease: LeaseView,
}

impl fmt::Debug for TakeOver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TakeOver").field("token", &"[redacted]").field("lease", &self.lease).finish()
    }
}

struct Lease {
    scope: LeaseScope,
    challenge_kind: String,
    state: LeaseState,
    created_unix: u64,
    expires_unix: u64,
    outcome: Option<String>,
    /// WebSocket connection currently driving this lease (set on auth/resume, cleared on
    /// release/terminal). A second `auth` while another connection controls is refused `busy`.
    controller: Option<String>,
    /// Unix milliseconds when the controller connection dropped without release. While set the
    /// lease stays `human_active` for `disconnect_grace` so a resume ticket can reconnect.
    disconnected_at_ms: Option<u64>,
    /// Optional multi-step auth flow; one lease serves the whole flow.
    flow: Option<AuthFlow>,
    /// Per-step timeout for a flow lease (seconds); plain leases use the pause timeout.
    step_timeout_secs: Option<u64>,
}

impl Lease {
    fn view(&self) -> LeaseView {
        let flow_id = self.flow.as_ref().map(|flow| flow.flow_id.clone());
        let step_index = self.flow.as_ref().map(|flow| flow.active_step);
        let step_kind = self.flow.as_ref().and_then(|flow| flow.active().map(|step| step.kind));
        let flow_state = self.flow.as_ref().map(|flow| flow.state);
        LeaseView {
            protocol: PROTOCOL_VERSION,
            challenge_id: self.scope.challenge_id.clone(),
            raptor_id: self.scope.raptor_id.clone(),
            tab_id: self.scope.tab_id.clone(),
            origin: self.scope.origin.clone(),
            challenge_kind: self.challenge_kind.clone(),
            state: self.state,
            created_unix: self.created_unix,
            expires_unix: self.expires_unix,
            outcome: self.outcome.clone(),
            flow_id,
            step_index,
            step_kind,
            flow_state,
            flow: self.flow.clone(),
        }
    }
}

struct Inner {
    leases: HashMap<String, Lease>,
    audit: VecDeque<AuditRecord>,
}

pub struct HumanControlConfig {
    pub pause_timeout: Duration,
    pub resume_ttl: Duration,
}

/// Native human-control engine: owns leases, tokens, status broadcast and audit for all Raptors.
pub struct HumanControl {
    tokens: Arc<TokenService>,
    pause_timeout: Duration,
    resume_ttl: Duration,
    disconnect_grace: Duration,
    notifier: Mutex<Option<Arc<dyn HandoffNotifier>>>,
    inner: Mutex<Inner>,
    events: broadcast::Sender<StatusEvent>,
}

impl HumanControl {
    pub fn new(tokens: Arc<TokenService>) -> Self {
        Self::with_config(tokens, HumanControlConfig { pause_timeout: DEFAULT_PAUSE_TIMEOUT, resume_ttl: DEFAULT_RESUME_TTL })
    }

    pub fn with_config(tokens: Arc<TokenService>, config: HumanControlConfig) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self {
            tokens,
            pause_timeout: config.pause_timeout.clamp(Duration::from_secs(1), Duration::from_secs(3600)),
            resume_ttl: config.resume_ttl,
            disconnect_grace: DEFAULT_DISCONNECT_GRACE,
            notifier: Mutex::new(None),
            inner: Mutex::new(Inner { leases: HashMap::new(), audit: VecDeque::new() }),
            events,
        }
    }

    /// Override the reconnect grace window (default 5s; short values for tests).
    pub fn with_disconnect_grace(mut self, grace: Duration) -> Self {
        self.disconnect_grace = grace.clamp(Duration::from_millis(10), Duration::from_secs(3600));
        self
    }

    pub fn disconnect_grace(&self) -> Duration {
        self.disconnect_grace
    }

    /// Best-effort operator notifications (webhook). The lease never waits on delivery.
    pub fn set_notifier(&self, notifier: Arc<dyn HandoffNotifier>) {
        *self.notifier.lock().unwrap() = Some(notifier);
    }

    pub fn tokens(&self) -> &Arc<TokenService> {
        &self.tokens
    }

    pub fn subscribe(&self) -> broadcast::Receiver<StatusEvent> {
        self.events.subscribe()
    }

    pub fn audit(&self) -> Vec<AuditRecord> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).audit.iter().cloned().collect()
    }

    /// Register a detected challenge: `running → challenge_detected`. Fails `busy` when the same
    /// session already has a non-terminal lease.
    pub fn begin_challenge(&self, raptor_id: &str, tab_id: &str, origin: &str, challenge_kind: &str) -> Result<LeaseView> {
        self.begin_challenge_at(raptor_id, tab_id, origin, challenge_kind, unix_now())
    }

    pub fn begin_challenge_at(&self, raptor_id: &str, tab_id: &str, origin: &str, challenge_kind: &str, now: u64) -> Result<LeaseView> {
        if raptor_id.is_empty() || tab_id.is_empty() || origin.is_empty() || challenge_kind.is_empty() {
            return Err(StreamError::BadRequest);
        }
        // Closed taxonomy: unknown labels are refused (`BadRequest`), legacy `2fa`/`generic` map
        // explicitly to `generic`, never silently.
        let kind = ChallengeKind::parse(challenge_kind)?;
        let mut inner = self.inner.lock().unwrap();
        self.expire_due_locked(&mut inner, now);
        let session = (raptor_id, tab_id, origin);
        if inner.leases.values().any(|l| !l.state.is_terminal() && l.scope.session_key() == session) {
            return Err(StreamError::Busy);
        }
        let scope = LeaseScope::new(raptor_id, tab_id, origin, &random_id(12));
        let lease = Lease {
            scope: scope.clone(),
            challenge_kind: kind.as_str().to_string(),
            state: LeaseState::ChallengeDetected,
            created_unix: now,
            expires_unix: now.saturating_add(self.pause_timeout.as_secs()),
            outcome: None,
            controller: None,
            disconnected_at_ms: None,
            flow: None,
            step_timeout_secs: None,
        };
        let view = lease.view();
        inner.leases.insert(scope.challenge_id.clone(), lease);
        push_audit(&mut inner, &scope, now, "start", "challenge_detected");
        drop(inner);
        self.emit(&view, now);
        Ok(view)
    }

    /// Begin a multi-step auth flow on one lease (`one lease per flow`). The lease's
    /// `challenge_kind` is the initial step kind; per-step metadata lives in `flow`; a duplicate
    /// flow id (active) or second live lease for the same session is refused `busy`. Each step
    /// gets its own timeout (`step_timeout` clamped 1..3600 s); the active step deadline is the
    /// lease deadline.
    pub fn begin_flow_at(&self, raptor_id: &str, tab_id: &str, origin: &str, start: AuthFlowStart<'_>) -> Result<LeaseView> {
        let AuthFlowStart { flow_id, steps, step_timeout, now } = start;
        if raptor_id.is_empty() || tab_id.is_empty() || origin.is_empty() || steps.is_empty() || steps.len() > 8 {
            return Err(StreamError::BadRequest);
        }
        let flow_id = match flow_id {
            Some(id) if !id.trim().is_empty() && id.len() <= 128 => id.trim().to_string(),
            Some(_) => return Err(StreamError::BadRequest),
            None => format!("flow-{}", random_id(8)),
        };
        let timeout_secs = step_timeout.as_secs().clamp(1, 3600);
        let deadline = now.saturating_add(timeout_secs);
        let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.expire_due_locked(&mut inner, now);
        let session = (raptor_id, tab_id, origin);
        if inner.leases.values().any(|l| !l.state.is_terminal() && l.scope.session_key() == session) {
            return Err(StreamError::Busy);
        }
        if inner.leases.values().any(|l| !l.state.is_terminal() && l.flow.as_ref().is_some_and(|flow| flow.flow_id == flow_id)) {
            return Err(StreamError::Busy);
        }
        let scope = LeaseScope::new(raptor_id, tab_id, origin, &random_id(12));
        let flow_steps: Vec<Step> = steps
            .iter()
            .enumerate()
            .map(|(index, kind)| Step {
                index: index as u32,
                kind: *kind,
                provider_class: Some(kind.factor_class()),
                target_spec: None,
                state: StepState::Pending,
                started_unix: now,
                deadline_unix: deadline,
            })
            .collect();
        let flow =
            AuthFlow { flow_id: flow_id.clone(), steps: flow_steps, active_step: 0, state: FlowState::Detected, created_unix: now, deadline_unix: deadline };
        let lease = Lease {
            scope: scope.clone(),
            challenge_kind: steps[0].as_str().to_string(),
            state: LeaseState::ChallengeDetected,
            created_unix: now,
            expires_unix: deadline,
            outcome: None,
            controller: None,
            disconnected_at_ms: None,
            flow: Some(flow),
            step_timeout_secs: Some(timeout_secs),
        };
        let view = lease.view();
        inner.leases.insert(scope.challenge_id.clone(), lease);
        push_audit(&mut inner, &scope, now, "start", steps[0].as_str());
        push_audit(&mut inner, &scope, now, "flow", &flow_id);
        drop(inner);
        self.emit(&view, now);
        Ok(view)
    }

    /// Start a flow with a generated flow id and the engine pause timeout per step.
    pub fn begin_flow(&self, raptor_id: &str, tab_id: &str, origin: &str, steps: &[ChallengeKind]) -> Result<LeaseView> {
        self.begin_flow_at(raptor_id, tab_id, origin, AuthFlowStart { flow_id: None, steps, step_timeout: self.pause_timeout, now: unix_now() })
    }

    /// Mark the active step succeeded and start the next step (same lease, same token/stream).
    /// On the last step the flow enters `verifying` (lease terminal resolution closes it).
    /// Idempotence/cleanup: terminal/expired flows refuse with `InvalidTransition`/`Expired`; a
    /// duplicate begin is `busy`; terminal cleanup removes tokens/lease as usual.
    pub fn advance_step_at(&self, challenge_id: &str, now: u64) -> Result<LeaseView> {
        let (view, next_kind) = {
            let mut inner = self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            self.expire_due_locked(&mut inner, now);
            let (scope, view, next_kind) = {
                let lease = inner.leases.get_mut(challenge_id).ok_or(StreamError::NotFound)?;
                if lease.state == LeaseState::Expired {
                    return Err(StreamError::Expired);
                }
                if lease.state.is_terminal() {
                    return Err(StreamError::InvalidTransition);
                }
                let step_timeout = lease.step_timeout_secs.unwrap_or_else(|| self.pause_timeout.as_secs().clamp(1, 3600));
                let deadline = now.saturating_add(step_timeout);
                let Some(flow) = lease.flow.as_mut() else {
                    return Err(StreamError::InvalidTransition);
                };
                if flow.state.is_terminal() || flow.state == FlowState::Verifying {
                    return Err(StreamError::InvalidTransition);
                }
                let active_index = flow.active_step as usize;
                let Some(step) = flow.steps.get_mut(active_index) else {
                    return Err(StreamError::InvalidTransition);
                };
                if step.state.is_terminal() {
                    return Err(StreamError::InvalidTransition);
                }
                step.state = StepState::Succeeded;
                let next = if active_index + 1 < flow.steps.len() {
                    let next_index = active_index + 1;
                    flow.active_step = next_index as u32;
                    flow.state = FlowState::AwaitingFactor;
                    flow.deadline_unix = deadline;
                    if let Some(next_step) = flow.steps.get_mut(next_index) {
                        next_step.state = StepState::AwaitingFactor;
                        next_step.started_unix = now;
                        next_step.deadline_unix = deadline;
                        Some(next_step.kind)
                    } else {
                        None
                    }
                } else {
                    flow.state = FlowState::Verifying;
                    flow.deadline_unix = deadline;
                    None
                };
                lease.expires_unix = deadline;
                if next.is_some() && lease.state == LeaseState::ChallengeDetected {
                    lease.state = LeaseState::Paused;
                }
                (lease.scope.clone(), lease.view(), next)
            };
            let outcome = next_kind.map(ChallengeKind::as_str).unwrap_or("verifying");
            push_audit(&mut inner, &scope, now, "step", outcome);
            (view, next_kind)
        };
        let _ = next_kind;
        self.emit(&view, now);
        Ok(view)
    }

    pub fn flow_of(&self, challenge_id: &str) -> Option<AuthFlow> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).leases.get(challenge_id).and_then(|lease| lease.flow.clone())
    }

    /// `challenge_detected → handoff_requested → paused`: mint the human's single-use capability.
    pub fn take_over(&self, challenge_id: &str, token_ttl: Duration) -> Result<TakeOver> {
        self.take_over_at(challenge_id, token_ttl, unix_now())
    }

    pub fn take_over_at(&self, challenge_id: &str, token_ttl: Duration, now: u64) -> Result<TakeOver> {
        let (scope, view) = {
            let mut inner = self.inner.lock().unwrap();
            self.expire_due_locked(&mut inner, now);
            let (scope, requested) = {
                let lease = inner.leases.get_mut(challenge_id).ok_or(StreamError::NotFound)?;
                if lease.state == LeaseState::Expired {
                    return Err(StreamError::Expired);
                }
                if lease.state != LeaseState::ChallengeDetected && lease.state != LeaseState::Running {
                    return Err(StreamError::Busy);
                }
                lease.state = LeaseState::HandoffRequested;
                let timeout_secs = lease.step_timeout_secs.unwrap_or_else(|| self.pause_timeout.as_secs().clamp(1, 3600));
                let deadline = now.saturating_add(timeout_secs);
                lease.expires_unix = deadline;
                if let Some(flow) = lease.flow.as_mut() {
                    flow.state = FlowState::AwaitingFactor;
                    flow.deadline_unix = deadline;
                    if let Some(step) = flow.active_mut() {
                        step.state = StepState::AwaitingFactor;
                        step.started_unix = now;
                        step.deadline_unix = deadline;
                    }
                }
                (lease.scope.clone(), lease.view())
            };
            push_audit(&mut inner, &scope, now, "take_over", "handoff_requested");
            let view = {
                let lease = inner.leases.get_mut(challenge_id).ok_or(StreamError::NotFound)?;
                lease.state = LeaseState::Paused;
                lease.view()
            };
            push_audit(&mut inner, &scope, now, "take_over", "paused");
            (scope, (requested, view))
        };
        self.emit(&view.0, now);
        self.emit(&view.1, now);
        self.fire("handoff.requested", &view.1, now);
        let token = self.tokens.issue(TokenKind::Auth, &scope.expect(), token_ttl, now).map_err(|_| StreamError::Internal)?;
        Ok(TakeOver { token, lease: view.1 })
    }

    /// Convenience: begin + take over in one call.
    pub fn take_over_for(&self, raptor_id: &str, tab_id: &str, origin: &str, challenge_kind: &str, token_ttl: Duration) -> Result<TakeOver> {
        let view = self.begin_challenge(raptor_id, tab_id, origin, challenge_kind)?;
        self.take_over(&view.challenge_id, token_ttl)
    }

    /// Renew the out-of-band capability of a `Paused` lease whose `Auth` token expired: a fresh
    /// single-use token replaces the previous one (which never authenticates again), the pause
    /// deadline is untouched and only metadata (`auth_renewed`) is audited. Refused `busy` when
    /// the lease is not paused, already has a controller, or still holds an unexpired capability.
    pub fn renew_auth(&self, challenge_id: &str, token_ttl: Duration) -> Result<IssuedToken> {
        self.renew_auth_at(challenge_id, token_ttl, unix_now())
    }

    pub fn renew_auth_at(&self, challenge_id: &str, token_ttl: Duration, now: u64) -> Result<IssuedToken> {
        let scope = {
            let mut inner = self.inner.lock().unwrap();
            self.expire_due_locked(&mut inner, now);
            let lease = inner.leases.get(challenge_id).ok_or(StreamError::NotFound)?;
            if lease.state == LeaseState::Expired {
                return Err(StreamError::Expired);
            }
            if lease.state != LeaseState::Paused || lease.controller.is_some() {
                return Err(StreamError::Busy);
            }
            lease.scope.clone()
        };
        if self.tokens.auth_expiry(challenge_id).is_some_and(|exp| exp > now) {
            return Err(StreamError::Busy);
        }
        let token = self.tokens.issue(TokenKind::Auth, &scope.expect(), token_ttl, now)?;
        let mut inner = self.inner.lock().unwrap();
        push_audit(&mut inner, &scope, now, "auth_renewed", "paused");
        Ok(token)
    }

    /// Verify a client credential (auth or rotating resume) against the lease scope, mark the human
    /// active and mint the next resume ticket. On failure the attempt is rate-limited and audited
    /// without the token. Returns `(lease, resume_token)`.
    ///
    /// This legacy form does not bind the caller to a connection; the transport uses
    /// [`Self::authenticate_conn`], which arbitrates concurrent operators.
    pub fn authenticate(&self, presented: &str, kind: TokenKind) -> Result<(LeaseView, IssuedToken)> {
        self.authenticate_conn_at(presented, kind, None, unix_now())
    }

    pub fn authenticate_at(&self, presented: &str, kind: TokenKind, now: u64) -> Result<(LeaseView, IssuedToken)> {
        self.authenticate_conn_at(presented, kind, None, now)
    }

    /// Authenticate a transport connection. A second `auth` while another connection controls the
    /// lease is refused `busy` (checked before the token is spent); a `resume` is the sanctioned
    /// reconnect and explicitly replaces the previous controller (its input stops being accepted).
    pub fn authenticate_conn(&self, presented: &str, kind: TokenKind, conn_id: &str) -> Result<(LeaseView, IssuedToken)> {
        self.authenticate_conn_at(presented, kind, Some(conn_id), unix_now())
    }

    pub fn authenticate_conn_at(&self, presented: &str, kind: TokenKind, conn_id: Option<&str>, now: u64) -> Result<(LeaseView, IssuedToken)> {
        let peeked = TokenService::peek(presented).ok_or(StreamError::AuthFailed)?;
        let rate_id = peeked.challenge_id.clone();
        if self.tokens.rate_limited(&rate_id, now) {
            return Err(StreamError::RateLimited);
        }
        let fail = |control: &HumanControl, scope: &LeaseScope, outcome: &str| {
            control.tokens.note_failed_attempt(&scope.challenge_id, now);
            let mut inner = control.inner.lock().unwrap();
            push_audit(&mut inner, scope, now, "auth_failed", outcome);
        };
        let scope = {
            let mut inner = self.inner.lock().unwrap();
            self.expire_due_locked(&mut inner, now);
            let Some(lease) = inner.leases.get(&peeked.challenge_id) else {
                // Unknown challenge: still spend a rate-limit slot under the claimed id.
                self.tokens.note_failed_attempt(&rate_id, now);
                return Err(StreamError::AuthFailed);
            };
            if lease.state == LeaseState::Expired {
                return Err(StreamError::Expired);
            }
            if lease.state.is_terminal() {
                let scope = lease.scope.clone();
                drop(inner);
                fail(self, &scope, "terminal");
                return Err(StreamError::Revoked);
            }
            // Refuse a second operator before spending the presented token.
            if kind == TokenKind::Auth
                && let Some(conn) = conn_id
                && let Some(controller) = lease.controller.as_deref()
                && controller != conn
            {
                return Err(StreamError::Busy);
            }
            lease.scope.clone()
        };
        // Scope/kind/expiry/replay are checked inside verify; a wrong scope does not spend the jti.
        if let Err(error) = self.tokens.verify(presented, kind, &scope.expect(), now) {
            fail(self, &scope, error.code());
            return Err(if error == StreamError::Expired {
                StreamError::Expired
            } else if error == StreamError::Revoked {
                StreamError::Revoked
            } else {
                StreamError::AuthFailed
            });
        }
        let resume = self.tokens.issue(TokenKind::Resume, &scope.expect(), self.resume_ttl, now).map_err(|_| StreamError::Internal)?;
        let view = {
            let mut inner = self.inner.lock().unwrap();
            let view = {
                let lease = inner.leases.get_mut(&scope.challenge_id).ok_or(StreamError::NotFound)?;
                if lease.state.is_terminal() {
                    return Err(StreamError::Revoked);
                }
                // Lost a race with another operator: refuse without touching the lease (the
                // token is already spent, which is the worst case of a concurrent double auth).
                if kind == TokenKind::Auth
                    && let Some(conn) = conn_id
                    && let Some(controller) = lease.controller.as_deref()
                    && controller != conn
                {
                    return Err(StreamError::Busy);
                }
                lease.state = LeaseState::HumanActive;
                lease.outcome = None;
                lease.disconnected_at_ms = None;
                if let Some(conn) = conn_id {
                    lease.controller = Some(conn.to_string());
                }
                lease.view()
            };
            push_audit(&mut inner, &scope, now, if kind == TokenKind::Auth { "auth" } else { "resume_auth" }, "human_active");
            view
        };
        self.emit(&view, now);
        self.fire("handoff.active", &view, now);
        Ok((view, resume))
    }

    /// `human_active/paused → verifying → resumed`: revoke the human's credentials and hand the
    /// session back to the agent. Emits both states.
    pub fn release(&self, challenge_id: &str) -> Result<LeaseView> {
        self.release_at(challenge_id, unix_now())
    }

    pub fn release_at(&self, challenge_id: &str, now: u64) -> Result<LeaseView> {
        let (verifying, resumed) = {
            let mut inner = self.inner.lock().unwrap();
            let (scope, verifying) = {
                let lease = inner.leases.get_mut(challenge_id).ok_or(StreamError::NotFound)?;
                if lease.state.is_terminal() {
                    return Err(StreamError::InvalidTransition);
                }
                lease.state = LeaseState::Verifying;
                (lease.scope.clone(), lease.view())
            };
            push_audit(&mut inner, &scope, now, "release", "verifying");
            let resumed = {
                let lease = inner.leases.get_mut(challenge_id).ok_or(StreamError::NotFound)?;
                lease.state = LeaseState::Resumed;
                lease.outcome = Some("resumed".into());
                lease.controller = None;
                lease.disconnected_at_ms = None;
                if let Some(flow) = lease.flow.as_mut() {
                    flow.state = FlowState::Succeeded;
                    if let Some(step) = flow.active_mut() {
                        step.state = StepState::Succeeded;
                    }
                }
                lease.view()
            };
            push_audit(&mut inner, &scope, now, "release", "resumed");
            (verifying, resumed)
        };
        self.tokens.revoke_challenge(challenge_id);
        self.emit(&verifying, now);
        self.emit(&resumed, now);
        self.fire("handoff.resolved", &resumed, now);
        Ok(resumed)
    }

    /// Revoke a lease immediately: credentials die now, state becomes `failed` (outcome `revoked`).
    pub fn revoke(&self, challenge_id: &str) -> Result<LeaseView> {
        self.fail_at(challenge_id, "revoked", unix_now())
    }

    /// Fail a lease (terminal). `outcome` is a static caller label such as `revoked`/`human_error`.
    pub fn fail(&self, challenge_id: &str, outcome: &str) -> Result<LeaseView> {
        self.fail_at(challenge_id, outcome, unix_now())
    }

    pub fn fail_at(&self, challenge_id: &str, outcome: &str, now: u64) -> Result<LeaseView> {
        let view = {
            let mut inner = self.inner.lock().unwrap();
            let (scope, view) = {
                let lease = inner.leases.get_mut(challenge_id).ok_or(StreamError::NotFound)?;
                if lease.state.is_terminal() {
                    return Err(StreamError::InvalidTransition);
                }
                lease.state = LeaseState::Failed;
                lease.outcome = Some(outcome.to_string());
                lease.controller = None;
                lease.disconnected_at_ms = None;
                if let Some(flow) = lease.flow.as_mut() {
                    flow.state = FlowState::Failed;
                    if let Some(step) = flow.active_mut() {
                        step.state = StepState::Failed;
                    }
                }
                (lease.scope.clone(), lease.view())
            };
            push_audit(&mut inner, &scope, now, "revoke", outcome);
            view
        };
        self.tokens.revoke_challenge(challenge_id);
        self.emit(&view, now);
        self.fire("handoff.failed", &view, now);
        Ok(view)
    }

    /// Expire every lease past its pause deadline.
    pub fn expire_due(&self) -> usize {
        self.expire_due_at(unix_now())
    }

    pub fn expire_due_at(&self, now: u64) -> usize {
        let mut inner = self.inner.lock().unwrap();
        let views = self.expire_locked(&mut inner, now.saturating_mul(1000), now);
        let count = views.len();
        drop(inner);
        self.finish_expired(&views, now);
        count
    }

    /// Expire leases whose disconnected-controller grace ran out, on the real millisecond clock.
    /// Called by the transport timer after a connection drops; a resumed lease is a no-op.
    pub fn expire_disconnected_now(&self) -> usize {
        let now_ms = unix_now_ms();
        let now = now_ms / 1000;
        let mut inner = self.inner.lock().unwrap();
        let views = self.expire_locked(&mut inner, now_ms, now);
        let count = views.len();
        drop(inner);
        self.finish_expired(&views, now);
        count
    }

    fn finish_expired(&self, views: &[LeaseView], now: u64) {
        for view in views {
            self.tokens.revoke_challenge(&view.challenge_id);
            self.emit(view, now);
            let event = if view.outcome.as_deref() == Some("human_disconnected") { "handoff.disconnected" } else { "handoff.expired" };
            self.fire(event, view, now);
        }
    }

    fn expire_due_locked(&self, inner: &mut Inner, now: u64) -> Vec<LeaseView> {
        self.expire_locked(inner, now.saturating_mul(1000), now)
    }

    /// Pause-deadline and disconnect-grace expiry in one pass. A disconnected human lease that
    /// exhausted its grace fails with outcome `human_disconnected` (fallback signal); any other
    /// overdue lease expires.
    fn expire_locked(&self, inner: &mut Inner, now_ms: u64, now: u64) -> Vec<LeaseView> {
        let grace_ms = self.disconnect_grace.as_millis() as u64;
        let disconnected = |l: &Lease| l.state == LeaseState::HumanActive && l.disconnected_at_ms.is_some_and(|at| now_ms >= at.saturating_add(grace_ms));
        let due: Vec<String> = inner
            .leases
            .values()
            .filter(|l| !l.state.is_terminal() && (disconnected(l) || (l.expires_unix > 0 && now >= l.expires_unix)))
            .map(|l| l.scope.challenge_id.clone())
            .collect();
        let mut views = Vec::new();
        for id in due {
            if let Some(lease) = inner.leases.get_mut(&id) {
                let human_disconnected = disconnected(lease);
                if human_disconnected {
                    lease.state = LeaseState::Failed;
                    lease.outcome = Some("human_disconnected".into());
                } else {
                    lease.state = LeaseState::Expired;
                    lease.outcome = Some("expired".into());
                }
                lease.controller = None;
                lease.disconnected_at_ms = None;
                if let Some(flow) = lease.flow.as_mut() {
                    if human_disconnected {
                        flow.state = FlowState::Failed;
                        if let Some(step) = flow.active_mut() {
                            step.state = StepState::Failed;
                        }
                    } else {
                        flow.state = FlowState::Expired;
                        if let Some(step) = flow.active_mut() {
                            step.state = StepState::Expired;
                        }
                    }
                }
                let view = lease.view();
                let scope = lease.scope.clone();
                // Audit after the mutable lease borrow ends, via the cloned scope.
                views.push((scope, view, human_disconnected));
            }
        }
        views
            .into_iter()
            .map(|(scope, view, human_disconnected)| {
                if human_disconnected {
                    push_audit(inner, &scope, now, "disconnect", "human_disconnected");
                } else {
                    push_audit(inner, &scope, now, "expire", "expired");
                }
                view
            })
            .collect()
    }

    /// Record that the controller connection dropped without release: the lease stays
    /// `human_active` for `disconnect_grace`, then fails `human_disconnected` unless a resume
    /// ticket reconnects. Returns the lease snapshot when the grace started (idempotent).
    pub fn note_disconnected(&self, challenge_id: &str, conn_id: &str) -> Option<LeaseView> {
        self.note_disconnected_at_ms(challenge_id, conn_id, unix_now_ms())
    }

    /// [`Self::note_disconnected`] with an injected millisecond clock (tests).
    pub fn note_disconnected_at_ms(&self, challenge_id: &str, conn_id: &str, now_ms: u64) -> Option<LeaseView> {
        let view = {
            let mut inner = self.inner.lock().unwrap();
            let lease = inner.leases.get_mut(challenge_id)?;
            if lease.state != LeaseState::HumanActive || lease.controller.as_deref() != Some(conn_id) || lease.disconnected_at_ms.is_some() {
                return None;
            }
            lease.disconnected_at_ms = Some(now_ms);
            let scope = lease.scope.clone();
            let view = lease.view();
            push_audit(&mut inner, &scope, now_ms / 1000, "disconnect", "grace_started");
            view
        };
        self.fire("handoff.reconnecting", &view, now_ms / 1000);
        Some(view)
    }

    /// Is `conn_id` the connection allowed to drive this lease right now?
    pub fn is_controller(&self, challenge_id: &str, conn_id: &str) -> bool {
        self.inner.lock().unwrap().leases.get(challenge_id).is_some_and(|l| !l.state.is_terminal() && l.controller.as_deref() == Some(conn_id))
    }

    pub fn is_human_active(&self, challenge_id: &str) -> bool {
        self.inner.lock().unwrap().leases.get(challenge_id).is_some_and(|l| l.state == LeaseState::HumanActive)
    }

    pub fn state(&self, challenge_id: &str) -> Result<LeaseView> {
        self.state_at(challenge_id, unix_now())
    }

    /// [`Self::state`] on an injected clock (virtual time in tests).
    pub fn state_at(&self, challenge_id: &str, now: u64) -> Result<LeaseView> {
        let mut inner = self.inner.lock().unwrap();
        self.expire_due_locked(&mut inner, now);
        inner.leases.get(challenge_id).map(|l| l.view()).ok_or(StreamError::NotFound)
    }

    pub fn scope_of(&self, challenge_id: &str) -> Option<LeaseScope> {
        self.inner.lock().unwrap().leases.get(challenge_id).map(|l| l.scope.clone())
    }

    /// Is the agent paused in this session (by challenge, or by raptor/tab/origin)?
    pub fn is_agent_paused_challenge(&self, challenge_id: &str) -> bool {
        self.inner.lock().unwrap().leases.get(challenge_id).is_some_and(|l| l.state.agent_paused())
    }

    pub fn is_agent_paused(&self, raptor_id: &str, tab_id: &str, origin: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .leases
            .values()
            .any(|l| l.state.agent_paused() && l.scope.raptor_id == raptor_id && l.scope.tab_id == tab_id && l.scope.origin == origin)
    }

    /// Gate for agent writes: `Err(PausedForHuman)` while a human holds this session.
    pub fn ensure_agent_allowed(&self, challenge_id: &str) -> Result<()> {
        if self.is_agent_paused_challenge(challenge_id) { Err(StreamError::PausedForHuman) } else { Ok(()) }
    }

    fn emit(&self, view: &LeaseView, now: u64) {
        let _ = self.events.send(StatusEvent {
            protocol: PROTOCOL_VERSION,
            kind: "status".into(),
            challenge_id: view.challenge_id.clone(),
            raptor_id: view.raptor_id.clone(),
            tab_id: view.tab_id.clone(),
            origin: view.origin.clone(),
            state: view.state,
            at_unix: now,
            outcome: view.outcome.clone(),
        });
    }

    /// Fire-and-forget notification: spawned on the current runtime, never awaited by the lease.
    fn fire(&self, event: &str, view: &LeaseView, now: u64) {
        let notifier = self.notifier.lock().unwrap().clone();
        let Some(notifier) = notifier else {
            return;
        };
        let payload = HandoffEvent::new(event, view, now);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = notifier.notify(&payload).await;
            });
        }
    }
}

impl fmt::Debug for HumanControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HumanControl").field("leases", &self.inner.lock().unwrap().leases.len()).finish()
    }
}

fn push_audit(inner: &mut Inner, scope: &LeaseScope, now: u64, event: &str, outcome: &str) {
    if inner.audit.len() >= MAX_AUDIT {
        inner.audit.pop_front();
    }
    inner.audit.push_back(AuditRecord {
        at_unix: now,
        challenge_id: scope.challenge_id.clone(),
        raptor_id: scope.raptor_id.clone(),
        tab_id: scope.tab_id.clone(),
        origin: scope.origin.clone(),
        event: event.to_string(),
        outcome: outcome.to_string(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_ring_evicts_oldest_at_cap_and_preserves_order() {
        let control = HumanControl::new(Arc::new(TokenService::new(Arc::new(crate::token::StreamKey::from_bytes([11u8; 32])))));
        let scope = LeaseScope::new("raptor-test", "tab-test", "https://example.test", "challenge-test");
        {
            let mut inner = control.inner.lock().unwrap();
            for i in 0..(MAX_AUDIT as u64 + 2) {
                push_audit(&mut inner, &scope, i, "step", "ok");
            }
        }
        let audit = control.audit();
        assert_eq!(audit.len(), MAX_AUDIT);
        assert_eq!(audit.first().map(|record| record.at_unix), Some(2));
        assert_eq!(audit.last().map(|record| record.at_unix), Some(MAX_AUDIT as u64 + 1));
        assert_eq!(audit[0].event, "step");
        assert_eq!(audit[0].outcome, "ok");
    }
}
