//! Capture coverage (P2-04): what an imprint captured, with IndexedDB as an explicit partial.
//!
//! IndexedDB is out of scope (CDP `IndexedDB.requestData` did not return entries on the pinned
//! Chrome and a naive JS dump loses Blob/ArrayBuffer/Date values — see the relay `IMPRINT.md`
//! note), so every capture declares itself an explicit partial for IndexedDB instead of silently
//! omitting it. `included:false` travels inside the ciphertext (snapshot) and as envelope
//! metadata; a mismatch between the two fails closed at clone time.

use anyhow::bail;
use serde::{Deserialize, Serialize};

/// IndexedDB capture verdict. `included == explicit_partial` is inconsistent and refused:
/// an excluded IndexedDB must be flagged partial, an included one must not claim partial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedDbCapture {
    pub included: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub explicit_partial: bool,
}

impl Default for IndexedDbCapture {
    fn default() -> Self {
        Self::excluded_not_implemented()
    }
}

impl IndexedDbCapture {
    /// The current verdict: IndexedDB is not captured, explicitly.
    pub fn excluded_not_implemented() -> Self {
        Self { included: false, reason: Some("not_implemented".into()), explicit_partial: true }
    }

    /// A capture that did include IndexedDB (not produced today; kept so the verdict can flip
    /// without a schema change).
    pub fn included() -> Self {
        Self { included: true, reason: None, explicit_partial: false }
    }

    /// Consistency: `included` and `explicit_partial` must disagree.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.included == self.explicit_partial {
            bail!("imprint capture metadata is inconsistent (indexedDB included/explicit_partial disagree); refusing a possibly silent partial capture");
        }
        Ok(())
    }
}

/// Coverage of one capture: which stores were captured, and the IndexedDB verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureInfo {
    pub cookies: bool,
    #[serde(rename = "localStorage")]
    pub local_storage: bool,
    #[serde(rename = "sessionStorage")]
    pub session_storage: bool,
    #[serde(rename = "indexedDB")]
    pub indexed_db: IndexedDbCapture,
}

impl Default for CaptureInfo {
    fn default() -> Self {
        Self::partial_without_indexed_db()
    }
}

impl CaptureInfo {
    /// The capture performed today: cookies + web storage, IndexedDB explicitly excluded.
    pub fn partial_without_indexed_db() -> Self {
        Self { cookies: true, local_storage: true, session_storage: true, indexed_db: IndexedDbCapture::default() }
    }

    /// A (future) capture covering every store, IndexedDB included.
    pub fn complete() -> Self {
        Self { cookies: true, local_storage: true, session_storage: true, indexed_db: IndexedDbCapture::included() }
    }

    /// Whether this capture is knowingly incomplete (some covered store excluded).
    pub fn is_partial(&self) -> bool {
        !(self.cookies && self.local_storage && self.session_storage && self.indexed_db.included)
    }

    /// Consistency: an excluded IndexedDB must be flagged partial; an included one must not
    /// claim partial.
    pub fn validate(&self) -> anyhow::Result<()> {
        self.indexed_db.validate()
    }
}

/// Alias naming the explicit-partial form of [`CaptureInfo`] (the only form produced today).
pub type PartialCapture = CaptureInfo;
