//! Versioned imprint envelope + snapshot schemas (P2-01).
//!
//! The envelope is the encrypted, persisted form: ciphertext + sha256 + metadata, never
//! plaintext. The snapshot is the plaintext form (cookies + storage pairs), kept only in memory
//! between capture/decryption and the cipher. Both are version 1; parsers fail closed on
//! missing required fields, wrong sizes or unsupported versions. Legacy JSON written before
//! `capture` existed deserializes with the default explicit-partial coverage
//! ([`CaptureInfo::default`]).

use anyhow::bail;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::crypto::decode_b64_any;
use crate::idb::CaptureInfo;
use crate::store::validate_imprint_id;

/// Plaintext/ciphertext cap for one imprint (bytes). Exceeding it is refused before encryption
/// and before any disk write; the on-disk file additionally carries base64 expansion plus JSON
/// metadata (see `crate::store::max_imprint_file_bytes`).
pub const MAX_IMPRINT_BYTES: usize = 8 * 1024 * 1024;
/// Entry cap for one imprint (cookies + local/session pairs).
pub const MAX_IMPRINT_ENTRIES: usize = 10_000;
/// How many envelopes one on-disk store may hold.
pub const MAX_STORED_IMPRINTS: usize = 256;

/// The encrypted envelope stored in process memory and, when persistence is enabled, on disk.
/// No plaintext, ever.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Coverage metadata (no values). Old envelopes without it deserialize as the IndexedDB
    /// exclusion.
    #[serde(default)]
    pub capture: CaptureInfo,
}

impl ImprintEnvelope {
    /// Fail-closed structural validation: version, id whitelist, caps, AAD binding
    /// (`{imprint_id}|{origin}|1`), nonce/ciphertext decoding and lengths, sha256 over the
    /// ciphertext, and capture consistency. Error messages carry only the cap names and the
    /// imprint id — never envelope contents.
    pub fn validate(&self) -> anyhow::Result<()> {
        let id = validate_imprint_id(&self.imprint_id)?;
        if self.version != 1 {
            bail!("imprint {id} has unsupported version {}; only version 1 is understood", self.version);
        }
        if self.bytes > MAX_IMPRINT_BYTES {
            bail!("ResourceExhausted: imprint {id} exceeds MAX_IMPRINT_BYTES ({MAX_IMPRINT_BYTES} ciphertext bytes)");
        }
        if self.entries > MAX_IMPRINT_ENTRIES {
            bail!("ResourceExhausted: imprint {id} exceeds MAX_IMPRINT_ENTRIES ({MAX_IMPRINT_ENTRIES} entries)");
        }
        if self.created_at.trim().is_empty() {
            bail!("imprint {id} has an empty created_at; refusing a corrupted envelope");
        }
        if self.origins.iter().any(|origin| origin.trim().is_empty()) {
            bail!("imprint {id} carries an empty origin; refusing a corrupted envelope");
        }
        // AAD shape binds the id and version (`{imprint_id}|{origin}|1`); the AEAD tag binds the rest.
        let aad_bound = self.aad.strip_prefix(&format!("{id}|")).and_then(|rest| rest.strip_suffix("|1")).is_some_and(|origin| !origin.is_empty());
        if !aad_bound {
            bail!("imprint {id} has an AAD that doesn't bind its id/version; the stored envelope was altered or corrupted");
        }
        self.capture.validate()?;
        let ciphertext = decode_b64_any(&self.ciphertext)
            .map_err(|_| anyhow::anyhow!("imprint {id} failed its ciphertext decoding; the stored envelope was altered or corrupted"))?;
        if ciphertext.len() != self.bytes {
            bail!("imprint {id} failed its size check; the stored envelope was altered or corrupted");
        }
        let sha_ok = self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        if !sha_ok {
            bail!("imprint {id} failed its sha256 check; the stored envelope was altered or corrupted");
        }
        if browse_core::sha256_hex(&ciphertext) != self.sha256 {
            bail!("imprint {id} failed its sha256 check; the stored envelope was altered or corrupted");
        }
        let nonce =
            decode_b64_any(&self.nonce).map_err(|_| anyhow::anyhow!("imprint {id} failed its nonce decoding; the stored envelope was altered or corrupted"))?;
        if nonce.len() != 12 {
            bail!("imprint {id} has a nonce of the wrong length; the stored envelope was altered or corrupted");
        }
        Ok(())
    }
}

/// A captured session: cookies (normalized CDP objects) and storage pairs. Plaintext lives only
/// in memory between capture and encryption (or decryption and restore).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImprintSnapshot {
    pub version: u32,
    pub origins: Vec<String>,
    pub cookies: Vec<Value>,
    pub local_storage: Vec<[String; 2]>,
    pub session_storage: Vec<[String; 2]>,
    /// Coverage, inside the ciphertext. Old snapshot JSON without it deserializes as the
    /// IndexedDB exclusion.
    #[serde(default)]
    pub capture: CaptureInfo,
}

impl Default for ImprintSnapshot {
    fn default() -> Self {
        Self { version: 1, origins: Vec::new(), cookies: Vec::new(), local_storage: Vec::new(), session_storage: Vec::new(), capture: CaptureInfo::default() }
    }
}

impl ImprintSnapshot {
    /// Cookies + local/session pairs.
    pub fn entries(&self) -> usize {
        self.cookies.len() + self.local_storage.len() + self.session_storage.len()
    }

    /// Fail-closed structural validation: version, entry cap, origins, cookie shape (each cookie
    /// is an object with a non-empty string `name`), and capture consistency. The storage byte
    /// cap lives in `crate::web_storage::validate_storage_caps`.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.version != 1 {
            bail!("imprint snapshot has unsupported version {}; only version 1 is understood", self.version);
        }
        if self.entries() > MAX_IMPRINT_ENTRIES {
            bail!("ResourceExhausted: imprint snapshot exceeds MAX_IMPRINT_ENTRIES ({MAX_IMPRINT_ENTRIES} entries)");
        }
        if self.origins.iter().any(|origin| origin.trim().is_empty()) {
            bail!("imprint snapshot carries an empty origin; refusing a corrupted snapshot");
        }
        for cookie in &self.cookies {
            let name = cookie.get("name").and_then(Value::as_str).unwrap_or_default();
            if !cookie.is_object() || name.is_empty() {
                bail!("imprint snapshot carries a malformed cookie (missing name); refusing a corrupted snapshot");
            }
        }
        self.capture.validate()?;
        Ok(())
    }
}
