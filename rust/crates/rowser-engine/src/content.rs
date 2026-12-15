//! [`ContentEngine`]: the seam for Rowser's own embedded content engine.
//!
//! This lane links **no FFI**: no `cxx`, no bridge, no Chromium embedder. The engine is
//! therefore defined but not runnable: [`ContentEngine::launch`] fails closed with
//! [`EngineError::Unavailable`] until `p6-05b-content-engine` installs the FFI-backed
//! [`ContentBackend`] built on `p6-04`'s scaffold. Phases 1–5 stay on `browse-*`/`rowse*`
//! and are never coupled to `cxx` by this crate.

use std::sync::Arc;

use async_trait::async_trait;
use browse_core::TabId;

use crate::engine::{Engine, EngineAvailability, EngineError, EngineKind, EngineResult, RaptorSettings, Tab, TabSummary};

/// The static reason the content engine cannot run in this build.
pub const CONTENT_BRIDGE_NOT_LINKED: &str =
    "the content engine bridge is not linked in this build; p6-05b-content-engine installs it on top of p6-04's scaffold";

/// What [`ContentEngine`] needs from the embedded bridge.
///
/// `p6-05b` implements this over the `cxx` bridge from `p6-04`; the trait is the only thing the
/// control-plane side sees, so the FFI types never reach phases 1–5.
#[async_trait]
pub trait ContentBackend: Send + Sync {
    /// Whether the bridge loaded and can do work now.
    fn availability(&self) -> EngineAvailability;

    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab>;

    /// Attaches to a tab the backend already has open.
    async fn attach_tab(&self, _tab: TabId) -> EngineResult<Tab> {
        Err(EngineError::Unsupported("attaching to an existing content-engine tab"))
    }

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>>;

    async fn close_tab(&self, tab: TabId) -> EngineResult<()>;

    async fn shutdown(&self) -> EngineResult<()>;
}

/// The content engine behind [`Engine`]. With a backend it serves the boundary; without one the
/// selection fails closed before an engine exists.
pub struct ContentEngine {
    backend: Arc<dyn ContentBackend>,
}

impl ContentEngine {
    /// Builds the engine over an installed bridge (Wave 2, or a test double).
    pub fn with_backend(backend: Arc<dyn ContentBackend>) -> Self {
        Self { backend }
    }

    /// Launches the content engine the way a config selection asks for it.
    ///
    /// Fails closed (`EngineError::Unavailable`) when no bridge is linked: no half-engine is
    /// returned and nothing of the content path runs.
    pub async fn launch(_settings: &RaptorSettings) -> EngineResult<Self> {
        match linked_backend() {
            Some(backend) => Ok(Self::with_backend(backend)),
            None => Err(EngineError::Unavailable { kind: EngineKind::Content, reason: CONTENT_BRIDGE_NOT_LINKED.to_string() }),
        }
    }
}

/// The single seam `p6-05b-content-engine` replaces: return the FFI-backed backend once
/// `p6-04`'s scaffold and the bridge are linked. This build has none.
fn linked_backend() -> Option<Arc<dyn ContentBackend>> {
    None
}

#[async_trait]
impl Engine for ContentEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::Content
    }

    fn availability(&self) -> EngineAvailability {
        self.backend.availability()
    }

    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab> {
        self.backend.open_tab(url).await
    }

    async fn attach_tab(&self, tab: TabId) -> EngineResult<Tab> {
        self.backend.attach_tab(tab).await
    }

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>> {
        self.backend.tabs().await
    }

    async fn close_tab(&self, tab: TabId) -> EngineResult<()> {
        self.backend.close_tab(tab).await
    }

    async fn shutdown(&self) -> EngineResult<()> {
        self.backend.shutdown().await
    }
}
