//! Shared doubles and fixtures for the `rowser-engine` integration tests.
//!
//! - [`MemoryEngine`]: an in-memory [`Engine`] (no browser) used by the conformance and
//!   selection tests.
//! - [`serve_fixture`]: a one-page loopback HTTP server serving
//!   [`rowser_engine::conformance::fixture_page`].
//! - [`chrome`]/[`raptor_settings`]/[`chrome_lock`]: the pinned headless Chromium for the CDP
//!   tests, serialized so no two tests drive Chrome at once.

#![allow(dead_code)] // each test binary includes this module and uses a subset

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use async_trait::async_trait;
use browse_core::{DocumentId, TabId};
use rowser_engine::ax::{AxNode, AxOptions, AxSnapshot};
use rowser_engine::content::ContentBackend;
use rowser_engine::content_host::HostConfig;
use rowser_engine::engine::{
    Action, ActionOutcome, CaptureSeam, Engine, EngineAvailability, EngineError, EngineKind, EngineResult, Navigation, RaptorSettings, ReadOutcome, ReadQuery,
    Tab, TabSession, TabSummary,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One in-memory page: URL, title, element text, and a per-engine storage map.
#[derive(Debug, Default)]
struct MemoryPage {
    url: String,
    title: String,
    elements: HashMap<String, String>,
}

/// An in-memory [`Engine`]: enough DOM semantics for the conformance scenario, no browser.
pub struct MemoryEngine {
    kind: EngineKind,
    availability: EngineAvailability,
    tabs: Mutex<BTreeMap<TabId, Arc<MemoryTab>>>,
    next: AtomicI64,
    storage: Arc<Mutex<HashMap<String, i64>>>,
    closed: Arc<AtomicBool>,
}

impl MemoryEngine {
    pub fn new() -> Self {
        Self {
            kind: EngineKind::Cdp,
            availability: EngineAvailability::Ready,
            tabs: Mutex::new(BTreeMap::new()),
            next: AtomicI64::new(0),
            storage: Arc::new(Mutex::new(HashMap::new())),
            closed: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn with_kind(mut self, kind: EngineKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_availability(mut self, availability: EngineAvailability) -> Self {
        self.availability = availability;
        self
    }

    fn check_open(&self) -> EngineResult<()> {
        if self.closed.load(Ordering::SeqCst) { Err(EngineError::Closed) } else { Ok(()) }
    }
}

impl Default for MemoryEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Engine for MemoryEngine {
    fn kind(&self) -> EngineKind {
        self.kind
    }

    fn availability(&self) -> EngineAvailability {
        self.availability.clone()
    }

    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab> {
        self.check_open()?;
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let tab = Arc::new(MemoryTab {
            id,
            page: Mutex::new(MemoryPage::default()),
            storage: self.storage.clone(),
            closed: AtomicBool::new(false),
            engine_closed: self.closed.clone(),
        });
        lock(&self.tabs).insert(id, tab.clone());
        if let Some(url) = url {
            tab.navigate(url).await?;
        }
        Ok(Tab::new(tab))
    }

    async fn attach_tab(&self, tab: TabId) -> EngineResult<Tab> {
        self.check_open()?;
        let tab = lock(&self.tabs).get(&tab).cloned().ok_or(EngineError::UnknownTab(tab))?;
        Ok(Tab::new(tab))
    }

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>> {
        self.check_open()?;
        let tabs = lock(&self.tabs);
        Ok(tabs.iter().map(|(id, tab)| TabSummary { tab: *id, url: lock(&tab.page).url.clone() }).collect())
    }

    async fn close_tab(&self, tab: TabId) -> EngineResult<()> {
        let tab = lock(&self.tabs).remove(&tab).ok_or(EngineError::UnknownTab(tab))?;
        tab.closed.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn shutdown(&self) -> EngineResult<()> {
        self.closed.store(true, Ordering::SeqCst);
        lock(&self.tabs).clear();
        Ok(())
    }
}

struct MemoryTab {
    id: TabId,
    page: Mutex<MemoryPage>,
    storage: Arc<Mutex<HashMap<String, i64>>>,
    closed: AtomicBool,
    engine_closed: Arc<AtomicBool>,
}

impl MemoryTab {
    fn check_open(&self) -> EngineResult<()> {
        if self.closed.load(Ordering::SeqCst) || self.engine_closed.load(Ordering::SeqCst) { Err(EngineError::Closed) } else { Ok(()) }
    }

    fn key(selector: &str) -> &str {
        selector.trim_start_matches('#')
    }
}

#[async_trait]
impl TabSession for MemoryTab {
    fn id(&self) -> TabId {
        self.id
    }

    async fn navigate(&self, url: &str) -> EngineResult<Navigation> {
        self.check_open()?;
        let mut page = lock(&self.page);
        page.url = url.to_string();
        if url.trim_end_matches('/').ends_with("storage") {
            let count = {
                let mut storage = lock(&self.storage);
                let count = storage.entry("count".to_string()).or_insert(0);
                *count += 1;
                *count
            };
            page.title = "Storage Fixture".to_string();
            page.elements.insert("count".to_string(), count.to_string());
        } else {
            page.title = "Engine Fixture".to_string();
            page.elements.insert("title".to_string(), "hello engine".to_string());
            page.elements.insert("name".to_string(), String::new());
            page.elements.insert("echo".to_string(), String::new());
            page.elements.insert("btn".to_string(), "press".to_string());
            page.elements.insert("out".to_string(), String::new());
        }
        Ok(Navigation { url: url.to_string(), document: DocumentId::next() })
    }

    async fn act(&self, action: Action) -> EngineResult<ActionOutcome> {
        self.check_open()?;
        let mut page = lock(&self.page);
        match action {
            Action::Fill { selector, text } => {
                let key = MemoryTab::key(&selector);
                if !page.elements.contains_key(key) {
                    return Ok(ActionOutcome::Missing { selector });
                }
                page.elements.insert(key.to_string(), text.clone());
                if key == "name" {
                    page.elements.insert("echo".to_string(), text);
                }
                Ok(ActionOutcome::Filled { selector })
            }
            Action::Click { selector } => {
                let key = MemoryTab::key(&selector);
                if !page.elements.contains_key(key) {
                    return Ok(ActionOutcome::Missing { selector });
                }
                if key == "btn" {
                    page.elements.insert("out".to_string(), "clicked".to_string());
                }
                Ok(ActionOutcome::Clicked { selector })
            }
        }
    }

    async fn read(&self, query: ReadQuery) -> EngineResult<ReadOutcome> {
        self.check_open()?;
        let page = lock(&self.page);
        match query {
            ReadQuery::Url => Ok(ReadOutcome::Url(page.url.clone())),
            ReadQuery::Title => Ok(ReadOutcome::Title(page.title.clone())),
            ReadQuery::Text { selector } => match page.elements.get(MemoryTab::key(&selector)) {
                Some(text) => Ok(ReadOutcome::Text(text.clone())),
                None => Ok(ReadOutcome::Missing),
            },
        }
    }

    async fn ax_snapshot(&self, _options: &AxOptions) -> EngineResult<AxSnapshot> {
        self.check_open()?;
        let page = lock(&self.page);
        let nodes = vec![
            AxNode { reference: "e1".to_string(), backend_node_id: Some(1), role: "RootWebArea".to_string(), name: page.title.clone(), state: vec![] },
            AxNode {
                reference: "e2".to_string(),
                backend_node_id: Some(2),
                role: "heading".to_string(),
                name: page.elements.get("title").cloned().unwrap_or_default(),
                state: vec![],
            },
            AxNode { reference: "e3".to_string(), backend_node_id: Some(3), role: "textbox".to_string(), name: "name".to_string(), state: vec![] },
        ];
        Ok(AxSnapshot { nodes, truncated: false })
    }

    fn capture(&self) -> Option<Arc<dyn CaptureSeam>> {
        None
    }
}

/// A [`ContentBackend`] over a [`MemoryEngine`]: proves the content trait path without FFI.
pub struct MemoryBackend {
    pub inner: MemoryEngine,
    pub availability: EngineAvailability,
}

impl MemoryBackend {
    pub fn new(inner: MemoryEngine) -> Self {
        let availability = inner.availability();
        Self { inner, availability }
    }
}

#[async_trait]
impl ContentBackend for MemoryBackend {
    fn availability(&self) -> EngineAvailability {
        self.availability.clone()
    }

    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab> {
        self.inner.open_tab(url).await
    }

    async fn attach_tab(&self, tab: TabId) -> EngineResult<Tab> {
        self.inner.attach_tab(tab).await
    }

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>> {
        self.inner.tabs().await
    }

    async fn close_tab(&self, tab: TabId) -> EngineResult<()> {
        self.inner.close_tab(tab).await
    }

    async fn shutdown(&self) -> EngineResult<()> {
        self.inner.shutdown().await
    }
}

/// A one-page loopback HTTP server serving the conformance fixture; returns its base URL.
pub async fn serve_fixture() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("the fixture server binds");
    let addr = listener.local_addr().expect("the fixture server has an address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let read = socket.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..read]);
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (_, page) = rowser_engine::conformance::fixture_page(&path);
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}

/// The container/test Chromium, or `OPENCODE_BROWSER_CHROME`, or a common install.
pub fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
        return Some(PathBuf::from(path));
    }
    let container = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    if container.is_file() {
        return Some(container);
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        for name in ["google-chrome", "chromium", "chromium-browser", "chrome"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Raptor settings for the pinned Chrome, or None when no Chrome exists (the test skips).
pub fn raptor_settings() -> Option<RaptorSettings> {
    chrome().map(|executable| RaptorSettings { executable: Some(executable), ..RaptorSettings::default() })
}

/// Serializes Chrome-driving tests inside one test binary, even without `--test-threads=1`.
pub async fn chrome_lock() -> tokio::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(())).lock().await
}

/// The `host_double` test target Cargo built next to this test binary.
///
/// Test binaries live in `target/<profile>/deps`, so the stand-in host is the sibling
/// `host_double-<hash>` there: `cargo test -p rowser-engine` builds every test target of the
/// package before running any of them. Running a single test target alone would not build it.
pub fn host_double_program() -> PathBuf {
    let exe = std::env::current_exe().expect("the test binary has a path");
    let deps = exe.parent().expect("the test binary lives in a directory");
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(deps)
        .expect("the deps directory is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?.to_string();
            if !name.starts_with("host_double-") || !path.is_file() {
                return None;
            }
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    candidates.sort();
    candidates.pop().expect("host_double is built next to this binary; run the whole rowser-engine test suite").1
}

/// A [`HostConfig`] that spawns the stand-in host.
pub fn host_config() -> HostConfig {
    HostConfig::new(host_double_program()).with_args(["--host-double".to_string()])
}

/// A [`HostConfig`] with one extra host-double mode (`--host-double-garbage`, `--host-double-crash`)
/// and a short timeout so a hung double fails the test instead of the suite.
pub fn host_config_with(extra: &[&str]) -> HostConfig {
    let mut args = vec!["--host-double".to_string()];
    args.extend(extra.iter().map(|arg| (*arg).to_string()));
    HostConfig::new(host_double_program()).with_args(args).with_request_timeout(std::time::Duration::from_secs(10))
}
