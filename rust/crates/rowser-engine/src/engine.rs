//! The engine boundary: one Raptor, its tabs and the typed operations the control plane needs.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{ConsoleEvent, DocumentId, DriverError, NetworkEvent, NetworkOptions, ScreencastFrame, ScreencastOptions, Subscription, TabId};
use serde::{Deserialize, Serialize};

use crate::ax::{AxOptions, AxSnapshot};
use crate::content_host::HostConfig;

/// Which engine answers a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum EngineKind {
    /// Headless Chromium over CDP (`browse-cdp`): the current path and the default.
    #[default]
    Cdp,
    /// Rowser's own embedded content engine. The seam exists here; the bridge lands in
    /// `p6-05b-content-engine` on top of `p6-04`'s scaffold.
    Content,
}

impl EngineKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            EngineKind::Cdp => "cdp",
            EngineKind::Content => "content",
        }
    }
}

impl fmt::Display for EngineKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Whether an engine can do work now, and if not, the static reason a human reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineAvailability {
    Ready,
    /// Some operations work; the reason names what does not.
    Degraded {
        reason: String,
    },
    /// Nothing can run; the caller must not pretend a Raptor exists.
    Unavailable {
        reason: String,
    },
}

impl EngineAvailability {
    pub fn is_ready(&self) -> bool {
        matches!(self, EngineAvailability::Ready)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            EngineAvailability::Ready => None,
            EngineAvailability::Degraded { reason } | EngineAvailability::Unavailable { reason } => Some(reason),
        }
    }
}

/// What one Raptor is launched with. Everything is optional and defaults to the driver's choice,
/// so [`RaptorSettings::default`] keeps today's behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RaptorSettings {
    /// Explicit Chromium/Chrome executable for the CDP engine; None resolves like the driver does.
    pub executable: Option<PathBuf>,
    /// Browser viewport; None is the driver default.
    pub viewport: Option<(u32, u32)>,
}

/// Selection of the engine and the Raptor it launches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineConfig {
    pub kind: EngineKind,
    pub raptor: RaptorSettings,
    /// The host program a content selection spawns. `None` means the content engine has no
    /// bridge configured and fails closed; the CDP path never reads it.
    pub content_host: Option<HostConfig>,
}

impl EngineConfig {
    /// The current path: the CDP engine with the driver's defaults.
    pub fn cdp() -> Self {
        Self::default()
    }

    /// The embedded content engine without a host (fails closed).
    pub fn content() -> Self {
        Self { kind: EngineKind::Content, ..Self::default() }
    }

    /// The embedded content engine over an explicit host program.
    pub fn content_with_host(host: HostConfig) -> Self {
        Self { kind: EngineKind::Content, content_host: Some(host), ..Self::default() }
    }

    /// Selection rollback: the same Raptor settings on the current CDP path, with the content
    /// host dropped. Nothing of the content engine is constructed when this config is launched.
    pub fn rollback(&self) -> Self {
        Self { kind: EngineKind::Cdp, raptor: self.raptor.clone(), content_host: None }
    }
}

/// The one typed error of the boundary. No variant carries a secret, a raw protocol payload or an
/// unbounded page string; driver errors are the protocol-agnostic [`DriverError`].
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("the {kind} engine is unavailable: {reason}")]
    Unavailable { kind: EngineKind, reason: String },
    #[error("the {kind} engine is degraded: {reason}")]
    Degraded { kind: EngineKind, reason: String },
    #[error("tab {0} is not open in this engine")]
    UnknownTab(TabId),
    #[error("the engine was shut down")]
    Closed,
    #[error(transparent)]
    Driver(#[from] DriverError),
    #[error("the engine answered with an unexpected shape")]
    Malformed,
    #[error("the engine does not support {0}")]
    Unsupported(&'static str),
    #[error("the engine could not encode the request")]
    InvalidInput,
    #[error("the page did not finish loading within {0:?}")]
    NavigationTimeout(Duration),
    #[error("the engine hit its {what} limit ({limit})")]
    ResourceExhausted { what: &'static str, limit: usize },
    #[error("a page script failed: {message}")]
    Script { message: String },
}

pub type EngineResult<T> = std::result::Result<T, EngineError>;

/// What a navigation settled on: the committed document and its URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Navigation {
    pub url: String,
    pub document: DocumentId,
}

/// One tab the engine holds, with the URL it last committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabSummary {
    pub tab: TabId,
    pub url: String,
}

/// A write the control plane asks a tab to perform. Closed on purpose: new actions are an API
/// decision, not a JSON passthrough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Set a field's value and fire `input`/`change`, like a user typing it.
    Fill { selector: String, text: String },
    /// Click an element.
    Click { selector: String },
}

/// What an [`Action`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionOutcome {
    Filled {
        selector: String,
    },
    Clicked {
        selector: String,
    },
    /// The selector matched nothing; nothing was written.
    Missing {
        selector: String,
    },
}

/// A read the control plane asks a tab to perform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadQuery {
    Url,
    Title,
    /// The element's `textContent`.
    Text {
        selector: String,
    },
}

/// What a [`ReadQuery`] answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadOutcome {
    Url(String),
    Title(String),
    Text(String),
    /// The selector matched nothing.
    Missing,
}

/// Capture and streaming for a tab, when its engine has them. Console and network events are the
/// protocol-agnostic contracts from `browse-core`; screencast frames are the native stream when the
/// driver has one, and `None` from [`CaptureSeam::screencast`] tells the caller to poll screenshots
/// through its own capture path instead.
#[async_trait]
pub trait CaptureSeam: Send + Sync {
    /// Whether a native screencast exists (starting it is still a separate call).
    fn screencast_available(&self) -> bool;

    async fn console(&self) -> EngineResult<Subscription<ConsoleEvent>>;

    async fn network(&self, options: NetworkOptions) -> EngineResult<Subscription<NetworkEvent>>;

    /// Starts the native screencast, or answers `None` when the engine only supports polling.
    async fn screencast(&self, options: ScreencastOptions) -> EngineResult<Option<Subscription<ScreencastFrame>>>;
}

/// One tab's typed operations. [`Tab`] is the handle; engines implement this behind it, so the
/// content engine in `p6-05b` only has to answer these methods.
#[async_trait]
pub trait TabSession: Send + Sync {
    fn id(&self) -> TabId;

    /// Navigates and waits for the new document to finish loading.
    async fn navigate(&self, url: &str) -> EngineResult<Navigation>;

    async fn act(&self, action: Action) -> EngineResult<ActionOutcome>;

    async fn read(&self, query: ReadQuery) -> EngineResult<ReadOutcome>;

    /// The accessibility tree, filtered and capped, never carrying a field's value.
    async fn ax_snapshot(&self, options: &AxOptions) -> EngineResult<AxSnapshot>;

    /// This tab's capture/stream seam, when the engine offers one.
    fn capture(&self) -> Option<Arc<dyn CaptureSeam>>;
}

/// A handle to one open tab. Cheap to clone: every clone drives the same session.
#[derive(Clone)]
pub struct Tab {
    session: Arc<dyn TabSession>,
}

impl Tab {
    pub fn new(session: Arc<dyn TabSession>) -> Self {
        Self { session }
    }

    pub fn id(&self) -> TabId {
        self.session.id()
    }

    pub async fn navigate(&self, url: &str) -> EngineResult<Navigation> {
        self.session.navigate(url).await
    }

    pub async fn act(&self, action: Action) -> EngineResult<ActionOutcome> {
        self.session.act(action).await
    }

    pub async fn read(&self, query: ReadQuery) -> EngineResult<ReadOutcome> {
        self.session.read(query).await
    }

    pub async fn ax_snapshot(&self, options: &AxOptions) -> EngineResult<AxSnapshot> {
        self.session.ax_snapshot(options).await
    }

    pub fn capture(&self) -> Option<Arc<dyn CaptureSeam>> {
        self.session.capture()
    }
}

impl fmt::Debug for Tab {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Tab").field("id", &self.id()).finish_non_exhaustive()
    }
}

/// One Raptor's engine: an isolated browser context and the tabs inside it.
///
/// `Engine` never mentions CDP, a process, or a browser binary: those are [`crate::cdp::CdpEngine`]'s
/// implementation. The content engine in `p6-05b` answers the same calls from the embedded
/// bridge, and the control plane selects between them with [`EngineConfig`].
#[async_trait]
pub trait Engine: Send + Sync {
    fn kind(&self) -> EngineKind;

    fn availability(&self) -> EngineAvailability;

    /// Opens a tab in this Raptor (a new target) and returns its handle.
    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab>;

    /// Returns a handle to a tab this Raptor already has open.
    async fn attach_tab(&self, tab: TabId) -> EngineResult<Tab>;

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>>;

    /// Closes the tab and forgets it; later operations on a handle to it fail typed.
    async fn close_tab(&self, tab: TabId) -> EngineResult<()>;

    /// Ends this Raptor (browser process or embedded context). Idempotent; later operations fail
    /// with [`EngineError::Closed`].
    async fn shutdown(&self) -> EngineResult<()>;
}

/// Launches the engine [`EngineConfig`] selects. The default config launches the current CDP path;
/// selecting the content engine without a configured host fails closed with a clear reason.
pub async fn launch(config: &EngineConfig) -> EngineResult<Box<dyn Engine>> {
    match config.kind {
        EngineKind::Cdp => Ok(Box::new(crate::cdp::CdpEngine::launch(&config.raptor).await?)),
        EngineKind::Content => Ok(Box::new(crate::content::ContentEngine::launch_with_host(&config.raptor, config.content_host.clone()).await?)),
    }
}
