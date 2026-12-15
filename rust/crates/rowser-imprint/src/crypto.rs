//! ChaCha20-Poly1305 encryption for imprints (P2-05) and the imprint key source.
//!
//! AAD binds `{imprint_id}|{origin}|1`; the envelope carries sha256 over the ciphertext and
//! never plaintext. Wrong key, or tampering with ciphertext/sha/AAD/nonce/id/capture, fails
//! closed. [`decrypt_snapshot`] zeroes its plaintext buffer on every path.

use std::sync::OnceLock;

use anyhow::{anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

use crate::envelope::{ImprintEnvelope, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES};
use crate::idb::CaptureInfo;
use crate::store::validate_imprint_id;

pub(crate) fn decode_b64_any(text: &str) -> anyhow::Result<Vec<u8>> {
    let text = text.trim();
    STANDARD
        .decode(text)
        .or_else(|_| URL_SAFE.decode(text))
        .or_else(|_| URL_SAFE_NO_PAD.decode(text))
        .or_else(|_| STANDARD_NO_PAD.decode(text))
        .map_err(|_| anyhow!("value is not valid base64"))
}

/// The 32-byte imprint key from a base64 value (env `OPENCODE_BROWSER_IMPRINT_KEY`). Errors
/// never carry the value.
pub fn imprint_key_from_base64(value: &str) -> anyhow::Result<[u8; 32]> {
    let bytes = decode_b64_any(value)?;
    if bytes.len() != 32 {
        bail!("OPENCODE_BROWSER_IMPRINT_KEY must base64-decode to exactly 32 bytes (got {} bytes); generate one and set it again", bytes.len());
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

/// Where the imprint key came from. Only an env key is stable across restarts, so only it
/// enables the on-disk store (a process-local key would leave ciphertext on disk that no
/// restart can ever read).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImprintKeySource {
    /// `OPENCODE_BROWSER_IMPRINT_KEY` (base64, 32 bytes).
    Env,
    /// Random per-process key, lost on restart.
    ProcessLocal,
}

/// The imprint key source implied by the current environment (an invalid env key still counts
/// as `Env` here; [`imprint_key`] is what rejects it).
pub fn imprint_key_source() -> ImprintKeySource {
    match std::env::var("OPENCODE_BROWSER_IMPRINT_KEY") {
        Ok(value) if !value.trim().is_empty() => ImprintKeySource::Env,
        _ => ImprintKeySource::ProcessLocal,
    }
}

static IMPRINT_PROCESS_KEY: OnceLock<[u8; 32]> = OnceLock::new();

/// The imprint key: the env key when set, else a process-local random key. The process-local
/// key is lost on restart (so are the in-memory envelopes kept under it); set the env key to
/// keep imprints across restarts.
pub fn imprint_key() -> anyhow::Result<[u8; 32]> {
    if let Ok(value) = std::env::var("OPENCODE_BROWSER_IMPRINT_KEY")
        && !value.trim().is_empty()
    {
        return imprint_key_from_base64(&value);
    }
    Ok(*IMPRINT_PROCESS_KEY.get_or_init(browse_core::rand::random_bytes::<32>))
}

/// Encrypts an imprint plaintext under `key` with ChaCha20-Poly1305; AAD binds
/// `{imprint_id}|{origin}|1`. The envelope declares the default capture coverage (IndexedDB
/// explicitly excluded — see [`CaptureInfo`]).
pub fn encrypt_imprint(
    plaintext: &[u8],
    key: &[u8; 32],
    imprint_id: &str,
    origin: &str,
    name: Option<String>,
    origins: Vec<String>,
    entries: usize,
) -> anyhow::Result<ImprintEnvelope> {
    encrypt_imprint_with_capture(plaintext, key, imprint_id, origin, name, origins, entries, CaptureInfo::default())
}

/// [`encrypt_imprint`] with explicit capture coverage (the snapshot's own, so envelope metadata
/// and the ciphertext-bound coverage cannot silently diverge). Plaintext over
/// [`MAX_IMPRINT_BYTES`] is refused before encryption.
#[expect(clippy::too_many_arguments, reason = "mirrors encrypt_imprint plus the explicit capture coverage")]
pub fn encrypt_imprint_with_capture(
    plaintext: &[u8],
    key: &[u8; 32],
    imprint_id: &str,
    origin: &str,
    name: Option<String>,
    origins: Vec<String>,
    entries: usize,
    capture: CaptureInfo,
) -> anyhow::Result<ImprintEnvelope> {
    let imprint_id = validate_imprint_id(imprint_id)?;
    if origin.trim().is_empty() {
        bail!("imprint origin is empty; refusing to encrypt an imprint whose AAD cannot bind an origin");
    }
    if plaintext.len() > MAX_IMPRINT_BYTES {
        bail!("ResourceExhausted: imprint plaintext exceeds MAX_IMPRINT_BYTES ({MAX_IMPRINT_BYTES} bytes); refusing to encrypt it");
    }
    if entries > MAX_IMPRINT_ENTRIES {
        bail!("ResourceExhausted: imprint exceeds MAX_IMPRINT_ENTRIES ({MAX_IMPRINT_ENTRIES} entries); refusing to encrypt it");
    }
    capture.validate()?;
    let aad = format!("{imprint_id}|{origin}|1");
    let nonce_bytes = browse_core::rand::random_bytes::<12>();
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let ciphertext =
        cipher.encrypt(&Nonce::from(nonce_bytes), Payload { msg: plaintext, aad: aad.as_bytes() }).map_err(|_| anyhow!("imprint encryption failed"))?;
    Ok(ImprintEnvelope {
        version: 1,
        imprint_id,
        name,
        created_at: browse_core::time::now_iso(),
        origins,
        entries,
        bytes: ciphertext.len(),
        sha256: browse_core::sha256_hex(&ciphertext),
        aad,
        ciphertext: STANDARD.encode(&ciphertext),
        nonce: STANDARD.encode(nonce_bytes),
        capture,
    })
}

/// Decrypts an envelope, verifying its sha256 first and its AAD through the cipher. A wrong
/// key or any tampering (ciphertext, nonce, sha256, aad, id or inconsistent capture metadata)
/// fails closed. The returned plaintext is the caller's to zero after use.
pub fn decrypt_imprint(envelope: &ImprintEnvelope, key: &[u8; 32]) -> anyhow::Result<Vec<u8>> {
    envelope.validate()?;
    let ciphertext = decode_b64_any(&envelope.ciphertext)?;
    let nonce_bytes = decode_b64_any(&envelope.nonce)?;
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_bytes);
    cipher
        .decrypt(&Nonce::from(nonce), Payload { msg: &ciphertext, aad: envelope.aad.as_bytes() })
        .map_err(|_| anyhow!("imprint {} couldn't be decrypted (wrong key or a tampered envelope)", envelope.imprint_id))
}

/// Decrypts an envelope into its snapshot, fail-closed: the plaintext must parse as a snapshot
/// and the coverage inside the ciphertext must match the envelope metadata exactly (coverage
/// lives outside the AEAD, so a tampered envelope claiming e.g. IndexedDB coverage would
/// otherwise lie). The plaintext buffer is zeroed on every path.
pub fn decrypt_snapshot(envelope: &ImprintEnvelope, key: &[u8; 32]) -> anyhow::Result<ImprintSnapshot> {
    let mut plaintext = decrypt_imprint(envelope, key)?;
    let snapshot: ImprintSnapshot = match serde_json::from_slice(&plaintext) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            plaintext.fill(0);
            return Err(anyhow!("the decrypted imprint {} isn't a readable snapshot: {error}", envelope.imprint_id));
        }
    };
    plaintext.fill(0);
    snapshot.validate()?;
    if snapshot.capture != envelope.capture {
        bail!("imprint {} capture metadata diverges between envelope and ciphertext; refusing a possibly tampered partial capture", envelope.imprint_id);
    }
    Ok(snapshot)
}
