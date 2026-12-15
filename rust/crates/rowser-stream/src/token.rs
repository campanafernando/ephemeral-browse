//! Capability tokens for human control: HMAC-SHA256, single-use, short TTL, scope-bound.
//!
//! Wire format: `rstr1.<payload-base64url>.<mac-base64url>`. The payload binds
//! `(raptor_id, tab_id, origin, challenge_id, kind, exp_unix, jti)`; the MAC is HMAC-SHA256 over
//! `b"rowser-stream-token-v1" || payload` (domain-separated from `rowser-flare`, whose bind has no
//! challenge id). Verification checks signature, kind, scope, expiry, revocation and the replay/spent
//! cache before spending the `jti`; a wrong-scope attempt does not spend it. Tokens and the key are
//! never logged: `Debug` is redacted and buffers are zeroized on drop.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::StreamError;

pub const TOKEN_PREFIX: &str = "rstr1";
pub const DEFAULT_TOKEN_TTL: Duration = Duration::from_secs(60);
pub const MAX_TOKEN_TTL: Duration = Duration::from_secs(300);
/// Failed-auth budget per challenge (or peer) inside the window.
pub const RATE_MAX_ATTEMPTS: usize = 5;
pub const RATE_WINDOW: Duration = Duration::from_secs(10);

const MAC_CONTEXT: &[u8] = b"rowser-stream-token-v1";
const KEY_LEN: usize = 32;
const MAC_LEN: usize = 32;
const JTI_LEN: usize = 16;
const MAX_TOKEN_LEN: usize = 4096;
const MAX_PAYLOAD_LEN: usize = 2048;
const MAX_FIELD_LEN: usize = 256;
const DEFAULT_MAX_SPENT: usize = 10_000;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    /// First WebSocket authentication for a lease. Single-use.
    Auth,
    /// Reconnection ticket. Single-use and rotated on every successful use.
    Resume,
}

impl TokenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Resume => "resume",
        }
    }
}

/// What a token is bound to. Every field is compared on verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenBind {
    pub kind: TokenKind,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub challenge_id: String,
    pub exp_unix: u64,
    pub jti: String,
}

/// The scope a verifier expects. A token minted for another Raptor, tab, origin or challenge is rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenExpect {
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub challenge_id: String,
}

impl TokenExpect {
    pub fn new(raptor_id: &str, tab_id: &str, origin: &str, challenge_id: &str) -> Self {
        Self { raptor_id: raptor_id.to_string(), tab_id: tab_id.to_string(), origin: origin.to_string(), challenge_id: challenge_id.to_string() }
    }
}

/// 32-byte HMAC key. `Debug` never prints the bytes; zeroized on drop.
pub struct StreamKey([u8; KEY_LEN]);

impl Zeroize for StreamKey {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}
impl Drop for StreamKey {
    fn drop(&mut self) {
        self.zeroize();
    }
}
impl StreamKey {
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        getrandom::fill(&mut bytes).expect("the system random source failed");
        Self(bytes)
    }
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    /// Keyed MAC for auxiliary protocols (webhook signatures). Key bytes never leave this type;
    /// `context` domain-separates the use.
    pub fn sign(&self, context: &[u8], payload: &[u8]) -> [u8; MAC_LEN] {
        let mut hmac = HmacSha256::new_from_slice(&self.0).expect("HMAC takes any key length");
        hmac.update(context);
        hmac.update(payload);
        hmac.finalize().into_bytes().into()
    }
}
impl fmt::Debug for StreamKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StreamKey([redacted])")
    }
}

/// A minted token plus its bind. Never log it: the token is the credential.
pub struct IssuedToken {
    token: Zeroizing<String>,
    bind: TokenBind,
}

impl IssuedToken {
    /// The caller hands this to the human client over the control channel exactly once. It must
    /// never be put in an audit record, event, error or log line.
    pub fn token(&self) -> &str {
        self.token.as_str()
    }
    pub fn bind(&self) -> &TokenBind {
        &self.bind
    }
}
impl fmt::Debug for IssuedToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedToken").field("token", &"[redacted]").field("bind", &self.bind).finish()
    }
}

/// Mints, verifies (single-use), revokes and rate-limits tokens for one key.
/// One instance per process: the spent/revoked caches live here.
pub struct TokenService {
    key: Arc<StreamKey>,
    spent: Mutex<HashMap<String, u64>>,
    revoked_challenges: Mutex<HashSet<String>>,
    /// The newest `Auth` capability per challenge `(jti, exp_unix)`: a renewal replaces the entry,
    /// so the previous capability can never authenticate again even if it is still unexpired.
    auth_current: Mutex<HashMap<String, (String, u64)>>,
    failures: Mutex<HashMap<String, VecDeque<u64>>>,
    max_spent: usize,
}

impl TokenService {
    pub fn new(key: Arc<StreamKey>) -> Self {
        Self {
            key,
            spent: Mutex::new(HashMap::new()),
            revoked_challenges: Mutex::new(HashSet::new()),
            auth_current: Mutex::new(HashMap::new()),
            failures: Mutex::new(HashMap::new()),
            max_spent: DEFAULT_MAX_SPENT,
        }
    }

    pub fn with_max_spent(mut self, max_spent: usize) -> Self {
        self.max_spent = max_spent.max(1);
        self
    }

    /// Mint a token of `kind` bound to the scope, expiring `ttl` after `now_unix` (clamped to 1..=300s).
    pub fn issue(&self, kind: TokenKind, expect: &TokenExpect, ttl: Duration, now_unix: u64) -> Result<IssuedToken, StreamError> {
        let ttl_secs = ttl.as_secs().clamp(1, MAX_TOKEN_TTL.as_secs());
        let bind = TokenBind {
            kind,
            raptor_id: expect.raptor_id.clone(),
            tab_id: expect.tab_id.clone(),
            origin: expect.origin.clone(),
            challenge_id: expect.challenge_id.clone(),
            exp_unix: now_unix.saturating_add(ttl_secs),
            jti: random_id(JTI_LEN),
        };
        if bind_problem(&bind).is_some() {
            return Err(StreamError::BadRequest);
        }
        let payload = serde_json::to_vec(&bind).map_err(|_| StreamError::Internal)?;
        if payload.len() > MAX_PAYLOAD_LEN {
            return Err(StreamError::BadRequest);
        }
        let mac = sign(self.key.as_bytes(), &payload);
        let token = format!("{TOKEN_PREFIX}.{}.{}", URL_SAFE_NO_PAD.encode(&payload), URL_SAFE_NO_PAD.encode(mac));
        if kind == TokenKind::Auth {
            // A renewal supersedes the previous capability of the challenge (single active auth).
            self.auth_current.lock().unwrap().insert(bind.challenge_id.clone(), (bind.jti.clone(), bind.exp_unix));
        }
        Ok(IssuedToken { token: Zeroizing::new(token), bind })
    }

    /// When the current `Auth` capability of `challenge_id` expires (`None` when none is live).
    /// Metadata only: the `jti` never leaves this type.
    pub fn auth_expiry(&self, challenge_id: &str) -> Option<u64> {
        self.auth_current.lock().unwrap().get(challenge_id).map(|(_, exp)| *exp)
    }

    /// Peek at the (unauthenticated) bind, to find which lease a presented token claims. Callers must
    /// still `verify` against that lease's expected scope; the peek alone grants nothing.
    pub fn peek(token: &str) -> Option<TokenBind> {
        let (payload, mac) = split_token(token).ok()?;
        if mac.len() != MAC_LEN {
            return None;
        }
        serde_json::from_slice(&payload).ok()
    }

    /// Verify signature, kind, scope, expiry, revocation and single-use; on success the `jti` is spent.
    /// A wrong-scope or expired attempt does not spend the `jti`.
    pub fn verify(&self, token: &str, kind: TokenKind, expected: &TokenExpect, now_unix: u64) -> Result<TokenBind, StreamError> {
        let (payload, mac) = split_token(token).map_err(|_| StreamError::AuthFailed)?;
        let mut hmac = HmacSha256::new_from_slice(self.key.as_bytes()).expect("HMAC takes any key length");
        hmac.update(MAC_CONTEXT);
        hmac.update(&payload);
        hmac.verify_slice(&mac).map_err(|_| StreamError::AuthFailed)?;

        let bind: TokenBind = serde_json::from_slice(&payload).map_err(|_| StreamError::AuthFailed)?;
        if bind_problem(&bind).is_some() || bind.kind != kind {
            return Err(StreamError::AuthFailed);
        }
        if bind.exp_unix <= now_unix {
            return Err(StreamError::Expired);
        }
        if bind.raptor_id != expected.raptor_id
            || bind.tab_id != expected.tab_id
            || bind.origin != expected.origin
            || bind.challenge_id != expected.challenge_id
        {
            return Err(StreamError::AuthFailed);
        }
        if self.revoked_challenges.lock().unwrap().contains(&bind.challenge_id) {
            return Err(StreamError::Revoked);
        }
        if kind == TokenKind::Auth {
            // Only the newest capability of a challenge authenticates; a renewed-out one is dead
            // even while unexpired (its jti is not spent, it is superseded).
            let current = self.auth_current.lock().unwrap();
            if current.get(&bind.challenge_id).is_none_or(|(jti, _)| *jti != bind.jti) {
                return Err(StreamError::AuthFailed);
            }
        }
        let mut spent = self.spent.lock().unwrap();
        spent.retain(|_, exp| *exp > now_unix);
        if spent.contains_key(&bind.jti) {
            return Err(StreamError::AuthFailed);
        }
        if spent.len() >= self.max_spent {
            return Err(StreamError::AuthFailed);
        }
        spent.insert(bind.jti.clone(), bind.exp_unix);
        Ok(bind)
    }

    /// Revoke every token of a challenge immediately (release, revoke, expiry, failure).
    pub fn revoke_challenge(&self, challenge_id: &str) {
        self.revoked_challenges.lock().unwrap().insert(challenge_id.to_string());
        self.auth_current.lock().unwrap().remove(challenge_id);
    }

    pub fn is_revoked(&self, challenge_id: &str) -> bool {
        self.revoked_challenges.lock().unwrap().contains(challenge_id)
    }

    /// Record a failed authentication attempt for `id` (challenge id or peer key) and report whether
    /// the caller is now over the budget. Failures older than the window are pruned.
    pub fn note_failed_attempt(&self, id: &str, now_unix: u64) -> bool {
        let mut failures = self.failures.lock().unwrap();
        let entry = failures.entry(id.to_string()).or_default();
        let cutoff = now_unix.saturating_sub(RATE_WINDOW.as_secs());
        while entry.front().is_some_and(|t| *t <= cutoff) {
            entry.pop_front();
        }
        entry.push_back(now_unix);
        entry.len() > RATE_MAX_ATTEMPTS
    }

    pub fn rate_limited(&self, id: &str, now_unix: u64) -> bool {
        let mut failures = self.failures.lock().unwrap();
        let Some(entry) = failures.get_mut(id) else {
            return false;
        };
        let cutoff = now_unix.saturating_sub(RATE_WINDOW.as_secs());
        while entry.front().is_some_and(|t| *t <= cutoff) {
            entry.pop_front();
        }
        entry.len() > RATE_MAX_ATTEMPTS
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|e| e.as_secs()).unwrap_or(0)
}

/// Wall clock in milliseconds (disconnect grace, sub-second deadlines).
pub fn unix_now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|e| e.as_millis() as u64).unwrap_or(0)
}

/// Random url-safe id (challenge ids, jtis, connection ids).
pub fn random_id(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the system random source failed");
    URL_SAFE_NO_PAD.encode(&buf)
}

fn sign(key: &[u8], payload: &[u8]) -> [u8; MAC_LEN] {
    let mut hmac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    hmac.update(MAC_CONTEXT);
    hmac.update(payload);
    hmac.finalize().into_bytes().into()
}

fn bind_problem(bind: &TokenBind) -> Option<&'static str> {
    for (field, value) in
        [("raptor_id", &bind.raptor_id), ("tab_id", &bind.tab_id), ("origin", &bind.origin), ("challenge_id", &bind.challenge_id), ("jti", &bind.jti)]
    {
        if value.is_empty() || value.chars().count() > MAX_FIELD_LEN {
            return Some(field);
        }
    }
    None
}

/// Errors here are mapped to a generic auth failure by callers; the detail is a static label only.
fn split_token(token: &str) -> Result<(Vec<u8>, Vec<u8>), &'static str> {
    if token.len() > MAX_TOKEN_LEN {
        return Err("token is too long");
    }
    let mut parts = token.split('.');
    let prefix = parts.next().unwrap_or_default();
    let payload_part = parts.next().ok_or("token needs three parts")?;
    let mac_part = parts.next().ok_or("token needs three parts")?;
    if parts.next().is_some() || prefix != TOKEN_PREFIX || payload_part.is_empty() || mac_part.is_empty() {
        return Err("token is malformed");
    }
    let payload = URL_SAFE_NO_PAD.decode(payload_part).map_err(|_| "payload is not base64url")?;
    let mac = URL_SAFE_NO_PAD.decode(mac_part).map_err(|_| "mac is not base64url")?;
    if payload.is_empty() || payload.len() > MAX_PAYLOAD_LEN || mac.len() != MAC_LEN {
        return Err("token parts have the wrong size");
    }
    Ok((payload, mac))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expect() -> TokenExpect {
        TokenExpect::new("r1", "t1", "http://127.0.0.1:9", "c1")
    }

    #[test]
    fn hmac_rfc4231_case2() {
        let mut h = HmacSha256::new_from_slice(b"Jefe").unwrap();
        h.update(b"what do ya want for nothing?");
        let mac: [u8; 32] = h.finalize().into_bytes().into();
        assert_eq!(
            mac,
            [
                0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e, 0x6a, 0x04, 0x24, 0x26, 0x08, 0x95, 0x75, 0xc7, 0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83,
                0x9d, 0xec, 0x58, 0xb9, 0x64, 0xec, 0x38, 0x43
            ]
        );
    }

    #[test]
    fn single_use_and_wrong_scope_does_not_spend() {
        let svc = TokenService::new(Arc::new(StreamKey::from_bytes([7u8; 32])));
        let issued = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(60), 100).unwrap();
        let token = issued.token().to_string();
        let wrong = TokenExpect::new("r2", "t1", "http://127.0.0.1:9", "c1");
        assert!(svc.verify(&token, TokenKind::Auth, &wrong, 100).is_err());
        assert!(svc.verify(&token, TokenKind::Resume, &expect(), 100).is_err(), "kind mismatch");
        svc.verify(&token, TokenKind::Auth, &expect(), 100).unwrap();
        assert!(svc.verify(&token, TokenKind::Auth, &expect(), 100).is_err(), "replay spent");
    }

    #[test]
    fn auth_renewal_supersedes_the_previous_capability() {
        let svc = TokenService::new(Arc::new(StreamKey::from_bytes([11u8; 32])));
        let first = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(60), 100).unwrap();
        let first_token = first.token().to_string();
        assert_eq!(svc.auth_expiry("c1"), Some(160), "metadata only: the expiry, never the token");
        // Still unexpired, but a renewal makes it the only valid capability.
        let second = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(60), 120).unwrap();
        assert_eq!(svc.verify(&first_token, TokenKind::Auth, &expect(), 120).unwrap_err(), StreamError::AuthFailed, "the renewed-out capability is dead");
        svc.verify(second.token(), TokenKind::Auth, &expect(), 120).unwrap();
        // Revocation drops the current capability too.
        svc.revoke_challenge("c1");
        assert_eq!(svc.auth_expiry("c1"), None);
        let third = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(60), 130).unwrap();
        assert_eq!(svc.verify(third.token(), TokenKind::Auth, &expect(), 130).unwrap_err(), StreamError::Revoked);
    }

    #[test]
    fn expiry_and_revocation() {
        let svc = TokenService::new(Arc::new(StreamKey::from_bytes([9u8; 32])));
        let a = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(10), 100).unwrap();
        assert_eq!(svc.verify(a.token(), TokenKind::Auth, &expect(), 111).unwrap_err(), StreamError::Expired);
        let b = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(60), 100).unwrap();
        svc.revoke_challenge("c1");
        assert_eq!(svc.verify(b.token(), TokenKind::Auth, &expect(), 100).unwrap_err(), StreamError::Revoked);
    }

    #[test]
    fn debug_redacts_token_and_errors_carry_no_token() {
        let svc = TokenService::new(Arc::new(StreamKey::from_bytes([3u8; 32])));
        let issued = svc.issue(TokenKind::Auth, &expect(), Duration::from_secs(60), 100).unwrap();
        let dbg = format!("{issued:?}");
        assert!(!dbg.contains(issued.token()), "{dbg}");
        let err = svc.verify("rstr1.bad.bad", TokenKind::Auth, &expect(), 100).unwrap_err();
        assert!(!format!("{err}").contains("bad.bad"));
    }

    #[test]
    fn rate_limit_window() {
        let svc = TokenService::new(Arc::new(StreamKey::from_bytes([5u8; 32])));
        for _ in 0..RATE_MAX_ATTEMPTS {
            assert!(!svc.note_failed_attempt("c1", 100));
        }
        assert!(svc.note_failed_attempt("c1", 100));
        assert!(svc.rate_limited("c1", 100));
        assert!(!svc.rate_limited("c1", 200), "window prunes old failures");
    }
}
