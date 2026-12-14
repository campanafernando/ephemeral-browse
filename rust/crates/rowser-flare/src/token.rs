//! Single-use Flare tokens.
//!
//! Wire format: `flr1.<payload-base64url>.<mac-base64url>`, where the payload is the canonical JSON of
//! [`FlareBind`] (`raptor_id`, `tab_id`, `origin`, `exp_unix`, `jti`) and the MAC is HMAC-SHA256 over
//! `b"rowser-flare-token-v1" || payload`. Verification checks the signature, the bind fields, the expiry and the
//! replay cache, in that order, and only then spends the `jti`.
//!
//! Tokens are bearer credentials: never log them. [`IssuedFlare`]'s `Debug` is redacted, the token buffer is
//! zeroized on drop, and [`FlareKey`] zeroizes itself when the last owner goes away.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

/// Version prefix on every token.
pub const TOKEN_PREFIX: &str = "flr1";

/// Default token lifetime: short on purpose, the human prompt has its own (longer) pause timeout.
pub const DEFAULT_TOKEN_TTL: Duration = Duration::from_secs(60);

/// Tokens are never valid for longer than this, even if a caller asks.
pub const MAX_TOKEN_TTL: Duration = Duration::from_secs(300);

/// Domain separation: the same key must never MAC another protocol's payload.
const MAC_CONTEXT: &[u8] = b"rowser-flare-token-v1";
const KEY_LEN: usize = 32;
const MAC_LEN: usize = 32;
const JTI_LEN: usize = 16;
const MAX_TOKEN_LEN: usize = 2048;
const MAX_PAYLOAD_LEN: usize = 1024;
const MAX_FIELD_LEN: usize = 256;
const DEFAULT_MAX_REPLAY_ENTRIES: usize = 10_000;

type HmacSha256 = Hmac<Sha256>;

/// What a token is bound to. Every field is compared on verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlareBind {
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub exp_unix: u64,
    pub jti: String,
}

/// The binding the verifier expects. A token minted for another Raptor, tab or origin is rejected. Origins are
/// compared byte-for-byte; normalize them before calling.
#[derive(Debug, Clone, Copy)]
pub struct FlareExpect<'a> {
    pub raptor_id: &'a str,
    pub tab_id: &'a str,
    pub origin: &'a str,
}

impl<'a> FlareExpect<'a> {
    pub fn new(raptor_id: &'a str, tab_id: &'a str, origin: &'a str) -> Self {
        Self {
            raptor_id,
            tab_id,
            origin,
        }
    }
}

/// 32-byte HMAC key. `Debug` never prints the bytes; the buffer is zeroized on drop.
pub struct FlareKey([u8; KEY_LEN]);

impl Zeroize for FlareKey {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for FlareKey {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl FlareKey {
    /// A fresh key from the system random source.
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        getrandom::fill(&mut bytes).expect("the system random source failed");
        Self(bytes)
    }

    /// Build a key from fixed bytes (tests, or a key loaded by the future `rowser-vault`).
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for FlareKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FlareKey([redacted])")
    }
}

/// Mints short-lived tokens for one key. `ttl` is validated once, at construction.
pub struct FlareIssuer {
    key: Arc<FlareKey>,
    ttl: Duration,
}

impl FlareIssuer {
    pub fn new(key: Arc<FlareKey>, ttl: Duration) -> Result<Self, FlareError> {
        if ttl < Duration::from_secs(1) || ttl > MAX_TOKEN_TTL {
            return Err(FlareError::TtlOutOfRange {
                max_seconds: MAX_TOKEN_TTL.as_secs(),
            });
        }
        Ok(Self { key, ttl })
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// A verifier that shares this issuer's key. Keep one verifier per issuer for the process lifetime: the replay
    /// cache lives in the verifier, so a fresh verifier has no memory of spent tokens.
    pub fn verifier(&self) -> FlareVerifier {
        FlareVerifier::new(Arc::clone(&self.key))
    }

    /// Mint a token bound to the current wall clock.
    pub fn issue_now(
        &self,
        raptor_id: &str,
        tab_id: &str,
        origin: &str,
    ) -> Result<IssuedFlare, FlareError> {
        self.issue_at(raptor_id, tab_id, origin, unix_now())
    }

    /// Mint a token as of `now_unix`; tests use this to avoid sleeping.
    pub fn issue_at(
        &self,
        raptor_id: &str,
        tab_id: &str,
        origin: &str,
        now_unix: u64,
    ) -> Result<IssuedFlare, FlareError> {
        let bind = FlareBind {
            raptor_id: raptor_id.to_owned(),
            tab_id: tab_id.to_owned(),
            origin: origin.to_owned(),
            exp_unix: now_unix.saturating_add(self.ttl.as_secs()),
            jti: random_jti(),
        };
        if let Some(field) = bind_problem(&bind) {
            return Err(FlareError::InvalidBind(field));
        }
        let payload = serde_json::to_vec(&bind).expect("a FlareBind always serializes");
        if payload.len() > MAX_PAYLOAD_LEN {
            return Err(FlareError::InvalidBind("payload"));
        }
        let mac = sign(self.key.as_bytes(), &payload);
        let token = format!(
            "{TOKEN_PREFIX}.{}.{}",
            URL_SAFE_NO_PAD.encode(&payload),
            URL_SAFE_NO_PAD.encode(mac)
        );
        Ok(IssuedFlare {
            token: Zeroizing::new(token),
            bind,
        })
    }
}

/// A minted token plus the bind it carries. Never log it: the token is the credential.
pub struct IssuedFlare {
    token: Zeroizing<String>,
    bind: FlareBind,
}

impl IssuedFlare {
    pub fn token(&self) -> &str {
        self.token.as_str()
    }

    pub fn bind(&self) -> &FlareBind {
        &self.bind
    }
}

impl fmt::Debug for IssuedFlare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedFlare")
            .field("token", &"[redacted]")
            .field("bind", &self.bind)
            .finish()
    }
}

/// Verifies tokens once. The replay cache keeps used `jti`s until they expire; expired entries are purged on
/// every verification. A full cache fails closed instead of evicting a spent `jti`.
pub struct FlareVerifier {
    key: Arc<FlareKey>,
    seen: Mutex<HashMap<String, u64>>,
    max_entries: usize,
}

impl FlareVerifier {
    pub fn new(key: Arc<FlareKey>) -> Self {
        Self {
            key,
            seen: Mutex::new(HashMap::new()),
            max_entries: DEFAULT_MAX_REPLAY_ENTRIES,
        }
    }

    /// Cap the replay cache. A verification that would overflow it returns [`FlareError::ReplayCacheFull`].
    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = max_entries.max(1);
        self
    }

    /// Verify signature, bind, expiry and replay; on success the `jti` is spent and the bind is returned.
    pub fn verify(
        &self,
        token: &str,
        expected: &FlareExpect<'_>,
        now_unix: u64,
    ) -> Result<FlareBind, FlareError> {
        let (payload, mac) = split_token(token)?;
        let mut hmac =
            HmacSha256::new_from_slice(self.key.as_bytes()).expect("HMAC takes any key length");
        hmac.update(MAC_CONTEXT);
        hmac.update(&payload);
        hmac.verify_slice(&mac)
            .map_err(|_| FlareError::BadSignature)?;

        let bind: FlareBind = serde_json::from_slice(&payload)
            .map_err(|_| FlareError::Malformed("payload is not a flare bind"))?;
        if let Some(field) = bind_problem(&bind) {
            return Err(FlareError::Malformed(field));
        }
        if bind.exp_unix <= now_unix {
            return Err(FlareError::Expired);
        }
        if bind.raptor_id != expected.raptor_id {
            return Err(FlareError::WrongBind { field: "raptor_id" });
        }
        if bind.tab_id != expected.tab_id {
            return Err(FlareError::WrongBind { field: "tab_id" });
        }
        if bind.origin != expected.origin {
            return Err(FlareError::WrongBind { field: "origin" });
        }

        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        seen.retain(|_, exp| *exp > now_unix);
        if seen.contains_key(&bind.jti) {
            return Err(FlareError::Replayed);
        }
        if seen.len() >= self.max_entries {
            return Err(FlareError::ReplayCacheFull);
        }
        seen.insert(bind.jti.clone(), bind.exp_unix);
        Ok(bind)
    }

    /// Number of unexpired spent tokens currently tracked (diagnostics only; no secrets).
    pub fn replay_cache_len(&self) -> usize {
        self.seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// Drop spent tokens whose expiry is at or before `now_unix`.
    pub fn purge_expired(&self, now_unix: u64) {
        self.seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|_, exp| *exp > now_unix);
    }
}

/// Current Unix time in whole seconds.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Flare token failures. No variant carries the token or key bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlareError {
    #[error("flare token is malformed: {0}")]
    Malformed(&'static str),
    #[error("flare token signature is invalid")]
    BadSignature,
    #[error("flare token is bound to a different {field}")]
    WrongBind { field: &'static str },
    #[error("flare token has expired")]
    Expired,
    #[error("flare token was already used")]
    Replayed,
    #[error("flare replay cache is full")]
    ReplayCacheFull,
    #[error("flare token ttl must be between 1 and {max_seconds} seconds")]
    TtlOutOfRange { max_seconds: u64 },
    #[error("flare bind field {0} is invalid")]
    InvalidBind(&'static str),
    #[error("raptor is closed")]
    Closed,
    #[error("flare session is no longer waiting for a decision")]
    SessionGone,
}

fn sign(key: &[u8], payload: &[u8]) -> [u8; MAC_LEN] {
    hmac_sha256(key, &[MAC_CONTEXT, payload])
}

fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut hmac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    for part in parts {
        hmac.update(part);
    }
    hmac.finalize().into_bytes().into()
}

fn random_jti() -> String {
    let mut bytes = [0u8; JTI_LEN];
    getrandom::fill(&mut bytes).expect("the system random source failed");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// `Some(field)` when a bind field is empty or too long.
fn bind_problem(bind: &FlareBind) -> Option<&'static str> {
    for (field, value) in [
        ("raptor_id", &bind.raptor_id),
        ("tab_id", &bind.tab_id),
        ("origin", &bind.origin),
        ("jti", &bind.jti),
    ] {
        if value.is_empty() || value.chars().count() > MAX_FIELD_LEN {
            return Some(field);
        }
    }
    None
}

fn split_token(token: &str) -> Result<(Vec<u8>, Vec<u8>), FlareError> {
    if token.len() > MAX_TOKEN_LEN {
        return Err(FlareError::Malformed("token is too long"));
    }
    let mut parts = token.split('.');
    let prefix = parts.next().unwrap_or_default();
    let payload_part = parts.next().ok_or(FlareError::Malformed(
        "token needs three dot-separated parts",
    ))?;
    let mac_part = parts.next().ok_or(FlareError::Malformed(
        "token needs three dot-separated parts",
    ))?;
    if parts.next().is_some() {
        return Err(FlareError::Malformed(
            "token needs three dot-separated parts",
        ));
    }
    if prefix != TOKEN_PREFIX {
        return Err(FlareError::Malformed("unknown token version"));
    }
    if payload_part.is_empty() || mac_part.is_empty() {
        return Err(FlareError::Malformed("token parts must not be empty"));
    }
    let payload = URL_SAFE_NO_PAD
        .decode(payload_part)
        .map_err(|_| FlareError::Malformed("payload is not base64url"))?;
    let mac = URL_SAFE_NO_PAD
        .decode(mac_part)
        .map_err(|_| FlareError::Malformed("mac is not base64url"))?;
    if payload.is_empty() || payload.len() > MAX_PAYLOAD_LEN {
        return Err(FlareError::Malformed("payload has the wrong size"));
    }
    if mac.len() != MAC_LEN {
        return Err(FlareError::Malformed("mac has the wrong size"));
    }
    Ok((payload, mac))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 4231 test case 2.
    #[test]
    fn hmac_known_vector() {
        let mac = hmac_sha256(b"Jefe", &[b"what do ya want for nothing?"]);
        assert_eq!(
            mac,
            [
                0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e, 0x6a, 0x04, 0x24, 0x26, 0x08, 0x95,
                0x75, 0xc7, 0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83, 0x9d, 0xec, 0x58, 0xb9,
                0x64, 0xec, 0x38, 0x43,
            ]
        );
    }

    /// RFC 4231 test case 1.
    #[test]
    fn hmac_known_vector_short_key() {
        let key = [0x0bu8; 20];
        let mac = hmac_sha256(&key, &[b"Hi There"]);
        assert_eq!(
            mac,
            [
                0xb0, 0x34, 0x4c, 0x61, 0xd8, 0xdb, 0x38, 0x53, 0x5c, 0xa8, 0xaf, 0xce, 0xaf, 0x0b,
                0xf1, 0x2b, 0x88, 0x1d, 0xc2, 0x00, 0xc9, 0x83, 0x3d, 0xa7, 0x26, 0xe9, 0x37, 0x6c,
                0x2e, 0x32, 0xcf, 0xf7,
            ]
        );
    }

    #[test]
    fn signed_bind_with_empty_field_is_malformed() {
        let key = FlareKey::generate();
        let payload =
            br#"{"raptor_id":"","tab_id":"t","origin":"https://example.com","exp_unix":100,"jti":"j"}"#;
        let mac = sign(key.as_bytes(), payload);
        let token = format!(
            "{TOKEN_PREFIX}.{}.{}",
            URL_SAFE_NO_PAD.encode(payload),
            URL_SAFE_NO_PAD.encode(mac)
        );
        let verifier = FlareVerifier::new(Arc::new(key));
        let error = verifier
            .verify(
                &token,
                &FlareExpect::new("", "t", "https://example.com"),
                10,
            )
            .unwrap_err();
        assert_eq!(error, FlareError::Malformed("raptor_id"));
    }

    #[test]
    fn valid_mac_over_non_json_payload_is_malformed() {
        let key = FlareKey::generate();
        let payload = b"not a flare bind";
        let mac = sign(key.as_bytes(), payload);
        let token = format!(
            "{TOKEN_PREFIX}.{}.{}",
            URL_SAFE_NO_PAD.encode(payload),
            URL_SAFE_NO_PAD.encode(mac)
        );
        let verifier = FlareVerifier::new(Arc::new(key));
        let error = verifier
            .verify(
                &token,
                &FlareExpect::new("r", "t", "https://example.com"),
                10,
            )
            .unwrap_err();
        assert!(matches!(error, FlareError::Malformed(_)), "{error:?}");
    }
}
