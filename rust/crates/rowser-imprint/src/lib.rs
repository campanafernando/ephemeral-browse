//! Encrypted session imprints, extracted from `browse-relay`'s Rowser tools so the relay (and
//! tests) can consume them without the driver/relay coupling.
//!
//! - [`envelope`]: versioned [`ImprintEnvelope`] / [`ImprintSnapshot`] schemas, caps (ciphertext
//!   [`MAX_IMPRINT_BYTES`], plaintext [`MAX_IMPRINT_PLAINTEXT_BYTES`] = cap minus the AEAD tag),
//!   fail-closed validation (old JSON without `capture` defaults to the explicit partial).
//! - [`cookies`]: CHIPS-aware cookie normalization with expiration and origin filtering.
//! - [`web_storage`]: storage-result parsing, origin scope checks, byte caps, and the
//!   JSON-injected restore expression.
//! - [`idb`]: [`CaptureInfo`] / [`IndexedDbCapture`] coverage verdicts (IndexedDB explicitly
//!   excluded today).
//! - [`crypto`]: ChaCha20-Poly1305 encrypt/decrypt, AAD `{imprint_id}|{origin}|1` plus the
//!   metadata digest (`name`/`created_at`/`origins`/`entries`), sha256 over ciphertext, plaintext
//!   zeroed on decrypt; the snapshot's origins/entries/capture are compared with the envelope.
//! - [`store`]: [`ImprintFileStore`] (atomic 0600 files in a 0700 dir) and the persistence
//!   decision (env key ⇒ disk, otherwise memory-only).
//! - [`profile_copy`]: stopped-browser profile-directory copy (P2-10 fallback for sessions the
//!   partial imprint cannot cover: IndexedDB / Cache Storage / service workers).
//!
//! Cap failures are fail-closed and carry a stable `ResourceExhausted:` prefix plus the
//! historical `MAX_IMPRINT_BYTES` / `MAX_IMPRINT_ENTRIES` substrings, so the relay tool layer
//! can map them to a resource-exhausted result without parsing prose.
//!
//! Driver-bound capture/restore (`capture_imprint`, cookie/storage application to a live tab)
//! stays in the relay lane; this crate is the pure snapshot/envelope/store core.

#![deny(unsafe_code)]

pub mod cookies;
pub mod crypto;
pub mod envelope;
pub mod idb;
pub mod profile_copy;
pub mod store;
pub mod web_storage;

pub use cookies::{cookie_matches_origin, drop_expired_cookies, host_of_origin, is_cookie_expired, normalize_cookie, normalize_cookies, origin_of};
pub use crypto::{
    ImprintKeySource, decrypt_imprint, decrypt_snapshot, encrypt_imprint, encrypt_imprint_with_capture, imprint_key, imprint_key_from_base64,
    imprint_key_source,
};
pub use envelope::{
    IMPRINT_AEAD_TAG_BYTES, ImprintEnvelope, ImprintSnapshot, MAX_IMPRINT_BYTES, MAX_IMPRINT_ENTRIES, MAX_IMPRINT_PLAINTEXT_BYTES, MAX_STORED_IMPRINTS,
};
pub use idb::{CaptureInfo, IndexedDbCapture, PartialCapture};
pub use profile_copy::{DEFAULT_MAX_PROFILE_BYTES, PROFILE_LOCK_NAMES, ProfileCopyReport, copy_profile_dir, copy_profile_dir_limited, profile_has_lock};
pub use store::{
    ImprintFileStore, default_imprint_dir, imprint_dir_from_env, imprint_persistence_enabled, max_imprint_file_bytes, persistent_imprint_store,
    persistent_store_decision, resolve_imprint_dir, validate_imprint_id,
};
pub use web_storage::{
    MAX_STORAGE_BYTES, StoragePairs, origin_in_scope, parse_storage_result, storage_payload_bytes, storage_restore_expression, validate_storage_caps,
    validate_storage_caps_for, validate_storage_scope, validate_storage_scope_for,
};
