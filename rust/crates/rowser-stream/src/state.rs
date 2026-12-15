//! `HumanControl` / `SessionLease`: the native takeover state machine of the Rowser engine.
//!
//! One lease per `(raptor_id, tab_id, origin, challenge_id)`. The agent pauses only in its own lease;
//! sibling Raptors keep running. Status is observable as versioned JSON events (`protocol: 1`) on a
//! broadcast channel and as an append-only audit trail of metadata only (ids, timestamps, outcome —
//! never a token, typed text, cookie, secret or frame).

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::token::{IssuedToken, TokenExpect, TokenKind, TokenService, random_id, unix_now};
use crate::{Result, StreamError};

pub const PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_PAUSE_TIMEOUT: Duration = Duration::from_secs(600);
pub const DEFAULT_RESUME_TTL: Duration = Duration::from_secs(120);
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
        matches!(
            self,
            Self::HandoffRequested | Self::Paused | Self::HumanActive | Self::Verifying
        )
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
        Self {
            raptor_id: raptor_id.to_string(),
            tab_id: tab_id.to_string(),
            origin: origin.to_string(),
            challenge_id: challenge_id.to_string(),
        }
    }
    fn expect(&self) -> TokenExpect {
        TokenExpect::new(
            &self.raptor_id,
            &self.tab_id,
            &self.origin,
            &self.challenge_id,
        )
    }
    /// Same session, different challenge (a new challenge after a terminal one).
    fn session_key(&self) -> (&str, &str, &str) {
        (&self.raptor_id, &self.tab_id, &self.origin)
    }
}

/// Public snapshot of a lease: ids and timestamps only.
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
    /// `start|take_over|auth|resume_auth|release|revoke|fail|expire|auth_failed`
    pub event: String,
    pub outcome: String,
}

/// What `take_over` hands to the caller: the single-use capability for the human client
/// (delivered out of band, never logged) plus the lease snapshot.
pub struct TakeOver {
    pub token: IssuedToken,
    pub lease: LeaseView,
}

impl fmt::Debug for TakeOver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TakeOver")
            .field("token", &"[redacted]")
            .field("lease", &self.lease)
            .finish()
    }
}

struct Lease {
    scope: LeaseScope,
    challenge_kind: String,
    state: LeaseState,
    created_unix: u64,
    expires_unix: u64,
    outcome: Option<String>,
}

impl Lease {
    fn view(&self) -> LeaseView {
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
        }
    }
}

struct Inner {
    leases: HashMap<String, Lease>,
    audit: Vec<AuditRecord>,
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
    inner: Mutex<Inner>,
    events: broadcast::Sender<StatusEvent>,
}

impl HumanControl {
    pub fn new(tokens: Arc<TokenService>) -> Self {
        Self::with_config(
            tokens,
            HumanControlConfig {
                pause_timeout: DEFAULT_PAUSE_TIMEOUT,
                resume_ttl: DEFAULT_RESUME_TTL,
            },
        )
    }

    pub fn with_config(tokens: Arc<TokenService>, config: HumanControlConfig) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self {
            tokens,
            pause_timeout: config
                .pause_timeout
                .clamp(Duration::from_secs(1), Duration::from_secs(3600)),
            resume_ttl: config.resume_ttl,
            inner: Mutex::new(Inner {
                leases: HashMap::new(),
                audit: Vec::new(),
            }),
            events,
        }
    }

    pub fn tokens(&self) -> &Arc<TokenService> {
        &self.tokens
    }

    pub fn subscribe(&self) -> broadcast::Receiver<StatusEvent> {
        self.events.subscribe()
    }

    pub fn audit(&self) -> Vec<AuditRecord> {
        self.inner.lock().unwrap().audit.clone()
    }

    /// Register a detected challenge: `running → challenge_detected`. Fails `busy` when the same
    /// session already has a non-terminal lease.
    pub fn begin_challenge(
        &self,
        raptor_id: &str,
        tab_id: &str,
        origin: &str,
        challenge_kind: &str,
    ) -> Result<LeaseView> {
        self.begin_challenge_at(raptor_id, tab_id, origin, challenge_kind, unix_now())
    }

    pub fn begin_challenge_at(
        &self,
        raptor_id: &str,
        tab_id: &str,
        origin: &str,
        challenge_kind: &str,
        now: u64,
    ) -> Result<LeaseView> {
        if raptor_id.is_empty()
            || tab_id.is_empty()
            || origin.is_empty()
            || challenge_kind.is_empty()
        {
            return Err(StreamError::BadRequest);
        }
        let mut inner = self.inner.lock().unwrap();
        self.expire_due_locked(&mut inner, now);
        let session = (raptor_id, tab_id, origin);
        if inner
            .leases
            .values()
            .any(|l| !l.state.is_terminal() && l.scope.session_key() == session)
        {
            return Err(StreamError::Busy);
        }
        let scope = LeaseScope::new(raptor_id, tab_id, origin, &random_id(12));
        let lease = Lease {
            scope: scope.clone(),
            challenge_kind: challenge_kind.to_string(),
            state: LeaseState::ChallengeDetected,
            created_unix: now,
            expires_unix: now.saturating_add(self.pause_timeout.as_secs()),
            outcome: None,
        };
        let view = lease.view();
        inner.leases.insert(scope.challenge_id.clone(), lease);
        push_audit(&mut inner, &scope, now, "start", "challenge_detected");
        drop(inner);
        self.emit(&view, now);
        Ok(view)
    }

    /// `challenge_detected → handoff_requested → paused`: mint the human's single-use capability.
    pub fn take_over(&self, challenge_id: &str, token_ttl: Duration) -> Result<TakeOver> {
        self.take_over_at(challenge_id, token_ttl, unix_now())
    }

    pub fn take_over_at(
        &self,
        challenge_id: &str,
        token_ttl: Duration,
        now: u64,
    ) -> Result<TakeOver> {
        let (scope, view) = {
            let mut inner = self.inner.lock().unwrap();
            self.expire_due_locked(&mut inner, now);
            let (scope, requested) = {
                let lease = inner
                    .leases
                    .get_mut(challenge_id)
                    .ok_or(StreamError::NotFound)?;
                if lease.state == LeaseState::Expired {
                    return Err(StreamError::Expired);
                }
                if lease.state != LeaseState::ChallengeDetected
                    && lease.state != LeaseState::Running
                {
                    return Err(StreamError::Busy);
                }
                lease.state = LeaseState::HandoffRequested;
                lease.expires_unix = now.saturating_add(self.pause_timeout.as_secs());
                (lease.scope.clone(), lease.view())
            };
            push_audit(&mut inner, &scope, now, "take_over", "handoff_requested");
            let view = {
                let lease = inner
                    .leases
                    .get_mut(challenge_id)
                    .ok_or(StreamError::NotFound)?;
                lease.state = LeaseState::Paused;
                lease.view()
            };
            push_audit(&mut inner, &scope, now, "take_over", "paused");
            (scope, (requested, view))
        };
        self.emit(&view.0, now);
        self.emit(&view.1, now);
        let token = self
            .tokens
            .issue(TokenKind::Auth, &scope.expect(), token_ttl, now)
            .map_err(|_| StreamError::Internal)?;
        Ok(TakeOver {
            token,
            lease: view.1,
        })
    }

    /// Convenience: begin + take over in one call.
    pub fn take_over_for(
        &self,
        raptor_id: &str,
        tab_id: &str,
        origin: &str,
        challenge_kind: &str,
        token_ttl: Duration,
    ) -> Result<TakeOver> {
        let view = self.begin_challenge(raptor_id, tab_id, origin, challenge_kind)?;
        self.take_over(&view.challenge_id, token_ttl)
    }

    /// Verify a client credential (auth or rotating resume) against the lease scope, mark the human
    /// active and mint the next resume ticket. On failure the attempt is rate-limited and audited
    /// without the token. Returns `(lease, resume_token)`.
    pub fn authenticate(
        &self,
        presented: &str,
        kind: TokenKind,
    ) -> Result<(LeaseView, IssuedToken)> {
        self.authenticate_at(presented, kind, unix_now())
    }

    pub fn authenticate_at(
        &self,
        presented: &str,
        kind: TokenKind,
        now: u64,
    ) -> Result<(LeaseView, IssuedToken)> {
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
        let resume = self
            .tokens
            .issue(TokenKind::Resume, &scope.expect(), self.resume_ttl, now)
            .map_err(|_| StreamError::Internal)?;
        let view = {
            let mut inner = self.inner.lock().unwrap();
            let view = {
                let lease = inner
                    .leases
                    .get_mut(&scope.challenge_id)
                    .ok_or(StreamError::NotFound)?;
                if lease.state.is_terminal() {
                    return Err(StreamError::Revoked);
                }
                lease.state = LeaseState::HumanActive;
                lease.view()
            };
            push_audit(
                &mut inner,
                &scope,
                now,
                if kind == TokenKind::Auth {
                    "auth"
                } else {
                    "resume_auth"
                },
                "human_active",
            );
            view
        };
        self.emit(&view, now);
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
                let lease = inner
                    .leases
                    .get_mut(challenge_id)
                    .ok_or(StreamError::NotFound)?;
                if lease.state.is_terminal() {
                    return Err(StreamError::InvalidTransition);
                }
                lease.state = LeaseState::Verifying;
                (lease.scope.clone(), lease.view())
            };
            push_audit(&mut inner, &scope, now, "release", "verifying");
            let resumed = {
                let lease = inner
                    .leases
                    .get_mut(challenge_id)
                    .ok_or(StreamError::NotFound)?;
                lease.state = LeaseState::Resumed;
                lease.outcome = Some("resumed".into());
                lease.view()
            };
            push_audit(&mut inner, &scope, now, "release", "resumed");
            (verifying, resumed)
        };
        self.tokens.revoke_challenge(challenge_id);
        self.emit(&verifying, now);
        self.emit(&resumed, now);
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
                let lease = inner
                    .leases
                    .get_mut(challenge_id)
                    .ok_or(StreamError::NotFound)?;
                if lease.state.is_terminal() {
                    return Err(StreamError::InvalidTransition);
                }
                lease.state = LeaseState::Failed;
                lease.outcome = Some(outcome.to_string());
                (lease.scope.clone(), lease.view())
            };
            push_audit(&mut inner, &scope, now, "revoke", outcome);
            view
        };
        self.tokens.revoke_challenge(challenge_id);
        self.emit(&view, now);
        Ok(view)
    }

    /// Expire every lease past its pause deadline.
    pub fn expire_due(&self) -> usize {
        self.expire_due_at(unix_now())
    }

    pub fn expire_due_at(&self, now: u64) -> usize {
        let mut inner = self.inner.lock().unwrap();
        let views = self.expire_due_locked(&mut inner, now);
        let count = views.len();
        drop(inner);
        for view in views {
            self.tokens.revoke_challenge(&view.challenge_id);
            self.emit(&view, now);
        }
        count
    }

    fn expire_due_locked(&self, inner: &mut Inner, now: u64) -> Vec<LeaseView> {
        let due: Vec<String> = inner
            .leases
            .values()
            .filter(|l| !l.state.is_terminal() && l.expires_unix > 0 && now >= l.expires_unix)
            .map(|l| l.scope.challenge_id.clone())
            .collect();
        let mut views = Vec::new();
        for id in due {
            if let Some(lease) = inner.leases.get_mut(&id) {
                lease.state = LeaseState::Expired;
                lease.outcome = Some("expired".into());
                let view = lease.view();
                let scope = lease.scope.clone();
                // Audit after the mutable lease borrow ends, via the cloned scope.
                views.push((scope, view));
            }
        }
        views
            .into_iter()
            .map(|(scope, view)| {
                push_audit(inner, &scope, now, "expire", "expired");
                view
            })
            .collect()
    }

    pub fn state(&self, challenge_id: &str) -> Result<LeaseView> {
        let mut inner = self.inner.lock().unwrap();
        self.expire_due_locked(&mut inner, unix_now());
        inner
            .leases
            .get(challenge_id)
            .map(|l| l.view())
            .ok_or(StreamError::NotFound)
    }

    pub fn scope_of(&self, challenge_id: &str) -> Option<LeaseScope> {
        self.inner
            .lock()
            .unwrap()
            .leases
            .get(challenge_id)
            .map(|l| l.scope.clone())
    }

    /// Is the agent paused in this session (by challenge, or by raptor/tab/origin)?
    pub fn is_agent_paused_challenge(&self, challenge_id: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .leases
            .get(challenge_id)
            .is_some_and(|l| l.state.agent_paused())
    }

    pub fn is_agent_paused(&self, raptor_id: &str, tab_id: &str, origin: &str) -> bool {
        self.inner.lock().unwrap().leases.values().any(|l| {
            l.state.agent_paused()
                && l.scope.raptor_id == raptor_id
                && l.scope.tab_id == tab_id
                && l.scope.origin == origin
        })
    }

    /// Gate for agent writes: `Err(PausedForHuman)` while a human holds this session.
    pub fn ensure_agent_allowed(&self, challenge_id: &str) -> Result<()> {
        if self.is_agent_paused_challenge(challenge_id) {
            Err(StreamError::PausedForHuman)
        } else {
            Ok(())
        }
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
}

impl fmt::Debug for HumanControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HumanControl")
            .field("leases", &self.inner.lock().unwrap().leases.len())
            .finish()
    }
}

fn push_audit(inner: &mut Inner, scope: &LeaseScope, now: u64, event: &str, outcome: &str) {
    if inner.audit.len() >= MAX_AUDIT {
        inner.audit.remove(0);
    }
    inner.audit.push(AuditRecord {
        at_unix: now,
        challenge_id: scope.challenge_id.clone(),
        raptor_id: scope.raptor_id.clone(),
        tab_id: scope.tab_id.clone(),
        origin: scope.origin.clone(),
        event: event.to_string(),
        outcome: outcome.to_string(),
    });
}
