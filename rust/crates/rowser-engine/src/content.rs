//! [`ContentEngine`]: Rowser's own embedded content engine behind the [`Engine`] boundary.
//!
//! The engine itself is a separate host program (the `cxx`/CEF scaffold in `engine/` today): this
//! crate talks to it over the closed host protocol in [`crate::content_host`], so no C++/CEF type
//! reaches phases 1-5 and the workspace links no `cxx`. When no host is configured or it cannot
//! start, [`ContentEngine::launch`] fails closed with [`EngineError::Unavailable`]; it never falls
//! back to the CDP engine.

use std::sync::Arc;

use async_trait::async_trait;
use browse_core::TabId;

use crate::content_host::{CONTENT_HOST_NOT_CONFIGURED, HostBackend, HostConfig};
use crate::engine::{Engine, EngineAvailability, EngineError, EngineKind, EngineResult, RaptorSettings, Tab, TabSummary};

/// What [`ContentEngine`] needs from the embedded bridge.
///
/// The production backend is [`HostBackend`] (one host process, JSON protocol); the trait is the
/// only thing the control-plane side sees, so tests can also run the boundary over an in-memory
/// double.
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
    /// Builds the engine over an installed bridge (a host backend or a test double).
    pub fn with_backend(backend: Arc<dyn ContentBackend>) -> Self {
        Self { backend }
    }

    /// Launches the content engine with no host configured: always fails closed. Kept so the
    /// p6-05 seam has one meaning, while a real host goes through
    /// [`ContentEngine::launch_with_host`] or [`crate::engine::EngineConfig::content_with_host`].
    pub async fn launch(settings: &RaptorSettings) -> EngineResult<Self> {
        Self::launch_with_host(settings, None).await
    }

    /// Spawns the host and serves the boundary over it.
    ///
    /// Fails closed (`EngineError::Unavailable`) when no host is configured, when its program
    /// cannot start, or when the handshake is refused: no half-engine is returned and nothing of
    /// the content path runs. `RaptorSettings` are the CDP launch settings (executable, viewport)
    /// and have no host equivalent yet; the host owns its own context.
    pub async fn launch_with_host(_settings: &RaptorSettings, host: Option<HostConfig>) -> EngineResult<Self> {
        let Some(host) = host else {
            return Err(EngineError::Unavailable { kind: EngineKind::Content, reason: CONTENT_HOST_NOT_CONFIGURED.to_string() });
        };
        let backend = HostBackend::spawn(&host).await?;
        Ok(Self::with_backend(Arc::new(backend)))
    }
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
