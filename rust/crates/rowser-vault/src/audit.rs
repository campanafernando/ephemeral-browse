//! Closed, metadata-only audit records for vault/fill operations (P5-10).
//!
//! A [`VaultAuditRecord`] has a fixed field set — event, the Swarm ids
//! (`raptor_id`, `session_id`, `hunt_id`, `imprint_id`), a truncated hash of
//! the tab ref, a truncated hash of the capability `jti`, and a closed reason
//! code. There is deliberately no field (and no free-text field) for a secret
//! value, a TOTP code, page text, a cookie or a token, so those values cannot
//! reach an audit line through this API. Ids are validated log-safe tokens;
//! the raw `jti`/tab ref are hashed on the way in and never stored.
//!
//! The relay-facing line helpers live in `browse-relay/src/log.rs`
//! (`relay_audit`, plus the outcome helper the serve dispatch uses to emit a
//! record for every `fill_secret`/`vault_fill`/`vault_totp` call; see
//! `docs/rowser/VAULT-AUDIT.md`).

use std::fmt;

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::openbao::OpenBaoError;

/// Hex characters kept from a SHA-256 digest (8 bytes).
pub const AUDIT_HASH_HEX_LEN: usize = 16;
/// Largest Swarm id accepted, in bytes. This matches `browse_core::valid_session_id`
/// (session ids are valid up to 256 bytes); the Raptor/hunt/imprint producers bound
/// their own ids far below it (`validate_raptor_id` is a slug of at most 64 bytes),
/// so raising the shared ceiling only widens the session field.
pub const MAX_AUDIT_ID_LEN: usize = 256;
/// Largest raw `jti`/tab ref accepted for hashing, in bytes.
pub const MAX_HASH_INPUT_LEN: usize = 512;

/// First [`AUDIT_HASH_HEX_LEN`] hex chars of `sha256(domain || material)`.
/// Identification only, not authentication; the material is not stored.
fn hash_truncated(domain: &[u8], material: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(material.as_bytes());
    let digest = hasher.finalize();
    digest[..AUDIT_HASH_HEX_LEN / 2].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Truncated SHA-256 of a capability `jti`. The raw `jti` is never stored in
/// an audit record; equal `jti`s audit equal, distinct `jti`s do not collide
/// at this truncation in practice, and the hash does not reveal the `jti`.
pub fn jti_hash(jti: &str) -> String {
    hash_truncated(b"rowser-vault-audit-jti-v1|", jti)
}

/// Truncated SHA-256 of a tab ref/id, so audit lines carry a correlation
/// handle instead of the raw tab identifier.
pub fn tab_ref_hash(tab_ref: &str) -> String {
    hash_truncated(b"rowser-vault-audit-tab-v1|", tab_ref)
}

/// The audited vault/fill event. Closed set: no free-text event names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultAuditEvent {
    /// A capability was minted for a fill.
    Mint,
    /// A blind fill succeeded.
    FillSucceeded,
    /// A fill was refused (closed reason code in `reason`).
    FillRefused,
    /// The vault could not be read (backoff exhausted or unreachable).
    VaultUnavailable,
    /// Registry entries were wiped (tab/Raptor close or eviction).
    RegistryCleared,
}

impl VaultAuditEvent {
    /// Stable audit label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Mint => "vault.mint",
            Self::FillSucceeded => "vault.fill_succeeded",
            Self::FillRefused => "vault.fill_refused",
            Self::VaultUnavailable => "vault.unavailable",
            Self::RegistryCleared => "vault.registry_cleared",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        Some(match label {
            "vault.mint" => Self::Mint,
            "vault.fill_succeeded" => Self::FillSucceeded,
            "vault.fill_refused" => Self::FillRefused,
            "vault.unavailable" => Self::VaultUnavailable,
            "vault.registry_cleared" => Self::RegistryCleared,
            _ => return None,
        })
    }
}

/// Closed refusal/unavailability reason codes. No variant carries a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultAuditReason {
    /// The vault stayed unreachable after the retry backoff.
    VaultUnavailable,
    /// The vault refused the request (403 / not allowlisted).
    Forbidden,
    /// The vault has no such secret (404).
    NotFound,
    /// The capability was refused or missing.
    CapabilityRefused,
    /// The target/tab/origin did not match the request.
    TargetMismatch,
    /// The secret registry could not be updated.
    RegistryUnavailable,
    /// The request itself was invalid.
    InvalidRequest,
}

impl VaultAuditReason {
    /// Stable audit label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::VaultUnavailable => "vault_unavailable",
            Self::Forbidden => "forbidden",
            Self::NotFound => "not_found",
            Self::CapabilityRefused => "capability_refused",
            Self::TargetMismatch => "target_mismatch",
            Self::RegistryUnavailable => "registry_unavailable",
            Self::InvalidRequest => "invalid_request",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        Some(match label {
            "vault_unavailable" => Self::VaultUnavailable,
            "forbidden" => Self::Forbidden,
            "not_found" => Self::NotFound,
            "capability_refused" => Self::CapabilityRefused,
            "target_mismatch" => Self::TargetMismatch,
            "registry_unavailable" => Self::RegistryUnavailable,
            "invalid_request" => Self::InvalidRequest,
            _ => return None,
        })
    }

    /// Maps a typed OpenBao failure onto its closed audit reason. Error text
    /// is never copied into the record.
    pub fn from_openbao(error: OpenBaoError) -> Self {
        match error {
            OpenBaoError::VaultUnavailable => Self::VaultUnavailable,
            OpenBaoError::Forbidden => Self::Forbidden,
            OpenBaoError::NotFound => Self::NotFound,
            OpenBaoError::BadResponse(_) => Self::InvalidRequest,
        }
    }
}

/// Audit construction failures. Static field labels only: the offending
/// value is never echoed, so an error is safe to log next to the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AuditError {
    /// A field value is empty, too long or off-charset.
    #[error("the audit field is invalid: {0}")]
    InvalidField(&'static str),
    /// [`VaultAuditRecord::from_field_pairs`] saw a key outside the closed set.
    #[error("the audit field is not in the closed field set")]
    UnknownField,
    /// [`VaultAuditRecord::from_field_pairs`] saw a key twice.
    #[error("the audit field is duplicated")]
    DuplicateField,
}

/// One closed-field vault audit record. Build via the `with_*` setters (each
/// validates and returns `Err` without echoing the value) or via
/// [`VaultAuditRecord::from_field_pairs`] for already-rendered pairs.
#[derive(Clone, PartialEq, Eq)]
pub struct VaultAuditRecord {
    event: VaultAuditEvent,
    raptor_id: Option<String>,
    session_id: Option<String>,
    hunt_id: Option<String>,
    imprint_id: Option<String>,
    tab_hash: Option<String>,
    jti_hash: Option<String>,
    reason: Option<VaultAuditReason>,
}

impl VaultAuditRecord {
    /// A record for `event` with every optional field unset.
    pub fn new(event: VaultAuditEvent) -> Self {
        Self { event, raptor_id: None, session_id: None, hunt_id: None, imprint_id: None, tab_hash: None, jti_hash: None, reason: None }
    }

    /// Sets the Swarm `raptor_id` (validated log-safe token).
    pub fn with_raptor_id(mut self, raptor_id: &str) -> Result<Self, AuditError> {
        self.raptor_id = Some(validated_id(raptor_id, "raptor_id")?);
        Ok(self)
    }

    /// Sets the Swarm `session_id` (validated log-safe token).
    pub fn with_session_id(mut self, session_id: &str) -> Result<Self, AuditError> {
        self.session_id = Some(validated_id(session_id, "session_id")?);
        Ok(self)
    }

    /// Sets the Swarm `hunt_id` (validated log-safe token).
    pub fn with_hunt_id(mut self, hunt_id: &str) -> Result<Self, AuditError> {
        self.hunt_id = Some(validated_id(hunt_id, "hunt_id")?);
        Ok(self)
    }

    /// Sets the Swarm `imprint_id` (validated log-safe token).
    pub fn with_imprint_id(mut self, imprint_id: &str) -> Result<Self, AuditError> {
        self.imprint_id = Some(validated_id(imprint_id, "imprint_id")?);
        Ok(self)
    }

    /// Sets `tab_hash` from a raw tab ref/id. Only the truncated hash is
    /// stored; the raw ref is dropped.
    pub fn with_tab_ref(mut self, tab_ref: &str) -> Result<Self, AuditError> {
        validate_hash_input(tab_ref, "tab_ref")?;
        self.tab_hash = Some(tab_ref_hash(tab_ref));
        Ok(self)
    }

    /// Sets `tab_hash` from an already-computed [`tab_ref_hash`] (16 hex).
    pub fn with_tab_hash(mut self, hash: &str) -> Result<Self, AuditError> {
        self.tab_hash = Some(validated_hash(hash, "tab_hash")?);
        Ok(self)
    }

    /// Sets `jti_hash` from a raw capability `jti` (the mint path). Only the
    /// truncated hash is stored; the raw `jti` is dropped.
    pub fn with_jti(mut self, jti: &str) -> Result<Self, AuditError> {
        validate_hash_input(jti, "jti")?;
        self.jti_hash = Some(jti_hash(jti));
        Ok(self)
    }

    /// Sets `jti_hash` from an already-computed [`jti_hash`] (16 hex).
    pub fn with_jti_hash(mut self, hash: &str) -> Result<Self, AuditError> {
        self.jti_hash = Some(validated_hash(hash, "jti_hash")?);
        Ok(self)
    }

    /// Sets the closed reason code.
    pub fn with_reason(mut self, reason: VaultAuditReason) -> Self {
        self.reason = Some(reason);
        self
    }

    /// The audited event.
    pub fn event(&self) -> VaultAuditEvent {
        self.event
    }

    /// The stored `jti_hash`, when the record carries one (mint/fill).
    pub fn jti_hash(&self) -> Option<&str> {
        self.jti_hash.as_deref()
    }

    /// The closed field set in audit-line order, omitting unset fields.
    /// Keys are `event`, `raptor_id`, `session_id`, `hunt_id`, `imprint_id`,
    /// `tab_hash`, `jti_hash`, `reason` — nothing else can appear.
    pub fn field_pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = vec![("event", self.event.label().to_string())];
        for (key, value) in [
            ("raptor_id", &self.raptor_id),
            ("session_id", &self.session_id),
            ("hunt_id", &self.hunt_id),
            ("imprint_id", &self.imprint_id),
            ("tab_hash", &self.tab_hash),
            ("jti_hash", &self.jti_hash),
        ] {
            if let Some(value) = value {
                pairs.push((key, value.clone()));
            }
        }
        if let Some(reason) = self.reason {
            pairs.push(("reason", reason.label().to_string()));
        }
        pairs
    }

    /// The audit line: `vault_audit event=… raptor_id=… …`. Every value is a
    /// validated token, a static label or a hex hash, so the line never
    /// contains whitespace-bearing or secret material and stays far under
    /// the relay log's 64k cap.
    pub fn render(&self) -> String {
        let detail = self.field_pairs().iter().map(|(key, value)| format!("{key}={value}")).collect::<Vec<_>>().join(" ");
        format!("vault_audit {detail}")
    }

    /// Rebuilds a record from rendered `key=value` pairs. Only the closed
    /// field set is accepted: an unknown key (a would-be `secret`, `value`,
    /// `token`, `cookie`, …) is rejected as [`AuditError::UnknownField`]
    /// without echoing it, and a repeated key as
    /// [`AuditError::DuplicateField`]. `event` must be present and known.
    pub fn from_field_pairs(pairs: &[(&str, &str)]) -> Result<Self, AuditError> {
        let mut event: Option<VaultAuditEvent> = None;
        let mut record = placeholder();
        let mut seen: Vec<&'static str> = Vec::new();
        for (key, value) in pairs {
            let known = match *key {
                "event" => "event",
                "raptor_id" => "raptor_id",
                "session_id" => "session_id",
                "hunt_id" => "hunt_id",
                "imprint_id" => "imprint_id",
                "tab_hash" => "tab_hash",
                "jti_hash" => "jti_hash",
                "reason" => "reason",
                _ => return Err(AuditError::UnknownField),
            };
            if seen.contains(&known) {
                return Err(AuditError::DuplicateField);
            }
            seen.push(known);
            match known {
                "event" => {
                    event = Some(VaultAuditEvent::from_label(value).ok_or(AuditError::InvalidField("event"))?);
                }
                "reason" => {
                    record.reason = Some(VaultAuditReason::from_label(value).ok_or(AuditError::InvalidField("reason"))?);
                }
                _ => {
                    record = match known {
                        "raptor_id" => record.with_raptor_id(value)?,
                        "session_id" => record.with_session_id(value)?,
                        "hunt_id" => record.with_hunt_id(value)?,
                        "imprint_id" => record.with_imprint_id(value)?,
                        "tab_hash" => record.with_tab_hash(value)?,
                        "jti_hash" => record.with_jti_hash(value)?,
                        _ => return Err(AuditError::UnknownField),
                    };
                }
            }
        }
        let event = event.ok_or(AuditError::InvalidField("event"))?;
        record.event = event;
        Ok(record)
    }
}

fn placeholder() -> VaultAuditRecord {
    // Event is overwritten from the parsed `event` pair before returning.
    VaultAuditRecord::new(VaultAuditEvent::FillRefused)
}

impl fmt::Debug for VaultAuditRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultAuditRecord")
            .field("event", &self.event.label())
            .field("raptor_id", &self.raptor_id)
            .field("session_id", &self.session_id)
            .field("hunt_id", &self.hunt_id)
            .field("imprint_id", &self.imprint_id)
            .field("tab_hash", &self.tab_hash)
            .field("jti_hash", &self.jti_hash)
            .field("reason", &self.reason.map(|reason| reason.label()))
            .finish()
    }
}

/// Swarm ids are log-safe tokens: 1..=MAX_AUDIT_ID_LEN bytes of `[A-Za-z0-9._:-]`.
fn validated_id(id: &str, field: &'static str) -> Result<String, AuditError> {
    let valid =
        !id.is_empty() && id.len() <= MAX_AUDIT_ID_LEN && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b':'));
    if valid { Ok(id.to_string()) } else { Err(AuditError::InvalidField(field)) }
}

fn validate_hash_input(material: &str, field: &'static str) -> Result<(), AuditError> {
    let valid = !material.is_empty() && material.len() <= MAX_HASH_INPUT_LEN && !material.chars().any(|ch| ch.is_control() || ch.is_whitespace());
    if valid { Ok(()) } else { Err(AuditError::InvalidField(field)) }
}

fn validated_hash(hash: &str, field: &'static str) -> Result<String, AuditError> {
    let valid = hash.len() == AUDIT_HASH_HEX_LEN && hash.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase());
    if valid { Ok(hash.to_string()) } else { Err(AuditError::InvalidField(field)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANARY: &str = "CANARY-audit-secret-value";
    const JTI: &str = "s3cr3t-jti-canary-value";

    #[test]
    fn audit_record_renders_closed_fields_with_jti_hash_only() {
        let record = VaultAuditRecord::new(VaultAuditEvent::Mint)
            .with_raptor_id("raptor-1")
            .unwrap()
            .with_session_id("session-1")
            .unwrap()
            .with_hunt_id("hunt-1")
            .unwrap()
            .with_imprint_id("imprint-1")
            .unwrap()
            .with_tab_ref("tab-42")
            .unwrap()
            .with_jti(JTI)
            .unwrap();
        let line = record.render();
        for fragment in ["vault_audit event=vault.mint", "raptor_id=raptor-1", "session_id=session-1", "hunt_id=hunt-1", "imprint_id=imprint-1", "jti_hash="] {
            assert!(line.contains(fragment), "{line}");
        }
        assert!(!line.contains(JTI), "{line}");
        assert!(!line.contains(CANARY), "{line}");
        let hash = record.jti_hash().unwrap();
        assert_eq!(hash.len(), AUDIT_HASH_HEX_LEN);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()), "{hash}");
        assert_ne!(hash, JTI);
    }

    #[test]
    fn audit_from_field_pairs_rejects_unknown_and_duplicate_fields() {
        for extra in ["secret", "value", "token", "password", "totp", "cookie", "text"] {
            let error = VaultAuditRecord::from_field_pairs(&[("event", "vault.mint"), (extra, CANARY)]).unwrap_err();
            assert_eq!(error, AuditError::UnknownField);
            assert!(!format!("{error} {error:?}").contains(CANARY));
        }
        let duplicate = VaultAuditRecord::from_field_pairs(&[("event", "vault.mint"), ("raptor_id", "r1"), ("raptor_id", "r2")]).unwrap_err();
        assert_eq!(duplicate, AuditError::DuplicateField);
    }

    #[test]
    fn audit_invalid_id_never_echoes_the_value() {
        let error = VaultAuditRecord::new(VaultAuditEvent::FillSucceeded).with_raptor_id(&format!("bad id {CANARY}")).unwrap_err();
        assert_eq!(error, AuditError::InvalidField("raptor_id"));
        assert!(!format!("{error} {error:?}").contains(CANARY));
    }

    #[test]
    fn audit_session_id_accepts_the_core_limit_of_256() {
        // browse_core::valid_session_id accepts 1..=256 bytes; the audit must not drop a valid claim.
        let long = "s".repeat(MAX_AUDIT_ID_LEN);
        let record = VaultAuditRecord::new(VaultAuditEvent::FillSucceeded).with_session_id(&long).unwrap();
        assert!(record.field_pairs().iter().any(|(key, value)| *key == "session_id" && value == &long));
        let error = VaultAuditRecord::new(VaultAuditEvent::FillSucceeded).with_session_id(&"s".repeat(MAX_AUDIT_ID_LEN + 1)).unwrap_err();
        assert_eq!(error, AuditError::InvalidField("session_id"));
    }
}
