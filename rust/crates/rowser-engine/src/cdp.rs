//! [`CdpEngine`]: the current path, one isolated headless Chromium Raptor over CDP.
//!
//! This is an adapter, not a new browser stack: it composes `browse-cdp`'s
//! [`browse_cdp::browser::launch_raptor`] (a `BrowserDriver`) with the protocol-agnostic
//! `browse-core` [`TabDriver`] contract, and answers the [`Engine`] boundary from them.
//! Nothing here is CDP-specific outside this module.
//!
//! Semantic policy (read-only tabs, origin allowlists, human leases) stays where it is today:
//! the control plane's `GuardedTabDriver`. This adapter drives the per-tab session it is handed,
//! so an engine swap never moves a policy check.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::{
    BrowserDriver, CallOptions, ConsoleEvent, Evaluated, Frame, NetworkEvent, NetworkOptions, Realm, ScreencastFrame, ScreencastOptions, Subscription,
    TabDriver, TabId, TabOptions, TargetId, World,
};
use serde_json::{Value, json};

use crate::ax::{AxOptions, AxSnapshot, snapshot_from_raw};
use crate::engine::{
    Action, ActionOutcome, CaptureSeam, Engine, EngineAvailability, EngineError, EngineKind, EngineResult, Navigation, RaptorSettings, ReadOutcome, ReadQuery,
    Tab, TabSession, TabSummary,
};

/// How long a navigation may take to commit and finish loading.
const NAVIGATION_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a navigation polls the frame tree and `document.readyState`.
const NAVIGATION_POLL: Duration = Duration::from_millis(25);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct CdpEntry {
    target: TargetId,
    driver: Arc<dyn TabDriver>,
    url: Arc<Mutex<String>>,
    /// Shared with the tab handles: closing the tab closes them too.
    tab_closed: Arc<AtomicBool>,
}

/// One Raptor's CDP engine: a browser-level driver plus the tabs opened in it.
pub struct CdpEngine {
    browser: Arc<dyn BrowserDriver>,
    tabs: Mutex<BTreeMap<TabId, CdpEntry>>,
    next_tab: AtomicI64,
    closed: Arc<AtomicBool>,
}

impl CdpEngine {
    /// Spawns one isolated headless Chromium Raptor over CDP (the current path).
    pub async fn launch(settings: &RaptorSettings) -> EngineResult<Self> {
        let flank = FlankConfig { executable: settings.executable.clone(), viewport: settings.viewport, ..FlankConfig::default() };
        let browser = launch_raptor(flank).await.map_err(|error| EngineError::Unavailable { kind: EngineKind::Cdp, reason: error.to_string() })?;
        Ok(Self::attach(browser))
    }

    /// Attaches to an existing browser-level CDP driver (a relay-owned Raptor, a supervisor, tests).
    pub fn attach(browser: Arc<dyn BrowserDriver>) -> Self {
        Self { browser, tabs: Mutex::new(BTreeMap::new()), next_tab: AtomicI64::new(0), closed: Arc::new(AtomicBool::new(false)) }
    }

    fn check_open(&self) -> EngineResult<()> {
        if self.closed.load(Ordering::SeqCst) { Err(EngineError::Closed) } else { Ok(()) }
    }
}

#[async_trait]
impl Engine for CdpEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::Cdp
    }

    fn availability(&self) -> EngineAvailability {
        if self.closed.load(Ordering::SeqCst) {
            EngineAvailability::Unavailable { reason: "the engine was shut down".to_string() }
        } else {
            EngineAvailability::Ready
        }
    }

    async fn open_tab(&self, url: Option<&str>) -> EngineResult<Tab> {
        self.check_open()?;
        let target = self.browser.open(url, &TabOptions::default()).await?;
        let driver = match self.browser.attach(&target).await {
            Ok(driver) => driver,
            Err(error) => {
                // Never leave a half-open target behind in this Raptor.
                let _ = self.browser.close(&target).await;
                return Err(EngineError::Driver(error));
            }
        };
        let id = self.next_tab.fetch_add(1, Ordering::Relaxed) + 1;
        let url = Arc::new(Mutex::new(url.unwrap_or("about:blank").to_string()));
        let tab_closed = Arc::new(AtomicBool::new(false));
        lock(&self.tabs).insert(id, CdpEntry { target, driver: driver.clone(), url: url.clone(), tab_closed: tab_closed.clone() });
        Ok(Tab::new(Arc::new(CdpTab { id, driver, url, engine_closed: self.closed.clone(), tab_closed })))
    }

    async fn attach_tab(&self, tab: TabId) -> EngineResult<Tab> {
        self.check_open()?;
        let entry = {
            let tabs = lock(&self.tabs);
            tabs.get(&tab).map(|entry| (entry.driver.clone(), entry.url.clone(), entry.tab_closed.clone()))
        };
        let (driver, url, tab_closed) = entry.ok_or(EngineError::UnknownTab(tab))?;
        Ok(Tab::new(Arc::new(CdpTab { id: tab, driver, url, engine_closed: self.closed.clone(), tab_closed })))
    }

    async fn tabs(&self) -> EngineResult<Vec<TabSummary>> {
        self.check_open()?;
        let tabs = lock(&self.tabs);
        Ok(tabs.iter().map(|(id, entry)| TabSummary { tab: *id, url: lock(&entry.url).clone() }).collect())
    }

    async fn close_tab(&self, tab: TabId) -> EngineResult<()> {
        let entry = { lock(&self.tabs).remove(&tab) }.ok_or(EngineError::UnknownTab(tab))?;
        // Closing forgets the tab and closes its handles first: a later op fails typed even if
        // the protocol detach below races.
        entry.tab_closed.store(true, Ordering::SeqCst);
        self.browser.close(&entry.target).await?;
        Ok(())
    }

    async fn shutdown(&self) -> EngineResult<()> {
        if self.closed.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        lock(&self.tabs).clear();
        self.browser.quit().await?;
        Ok(())
    }
}

/// One tab in a [`CdpEngine`], answering [`TabSession`] over its `browse-core` driver.
pub struct CdpTab {
    id: TabId,
    driver: Arc<dyn TabDriver>,
    url: Arc<Mutex<String>>,
    engine_closed: Arc<AtomicBool>,
    tab_closed: Arc<AtomicBool>,
}

impl CdpTab {
    fn check_open(&self) -> EngineResult<()> {
        if self.engine_closed.load(Ordering::SeqCst) || self.tab_closed.load(Ordering::SeqCst) { Err(EngineError::Closed) } else { Ok(()) }
    }

    fn remember_url(&self, url: &str) {
        *lock(&self.url) = url.to_string();
    }

    async fn main_frame(&self) -> EngineResult<Frame> {
        self.driver.frames().await?.into_iter().next().ok_or(EngineError::Malformed)
    }

    /// Evaluates a JSON-returning expression in browse's isolated world of the main frame.
    async fn eval_json(&self, expression: &str) -> EngineResult<Value> {
        let frame = self.main_frame().await?;
        let realm = Realm { frame: frame.id, world: World::Isolated };
        match self.driver.evaluate(&realm, expression, CallOptions::default()).await {
            Ok(Ok(Evaluated::Json(value))) => Ok(value),
            Ok(Ok(_)) => Err(EngineError::Malformed),
            Ok(Err(error)) => Err(EngineError::Script { message: error.message }),
            Err(error) => Err(EngineError::Driver(error)),
        }
    }
}

/// A JSON string literal usable inside a JS expression (never built by string concatenation).
fn js_string(value: &str) -> EngineResult<String> {
    serde_json::to_string(value).map_err(|_| EngineError::InvalidInput)
}

#[async_trait]
impl TabSession for CdpTab {
    fn id(&self) -> TabId {
        self.id
    }

    async fn navigate(&self, url: &str) -> EngineResult<Navigation> {
        self.check_open()?;
        let before = self.main_frame().await.ok().map(|frame| frame.document);
        let started = self.driver.navigate(url, None).await?;
        if started.is_none() {
            // Same-document navigation (a fragment, pushState): the document id does not change.
            let main = self.main_frame().await?;
            self.remember_url(&main.url);
            return Ok(Navigation { url: main.url, document: main.document });
        }
        let deadline = Instant::now() + NAVIGATION_TIMEOUT;
        loop {
            if let Ok(frames) = self.driver.frames().await
                && let Some(main) = frames.first()
                && Some(main.document) != before
                && self.eval_json("document.readyState").await.ok().and_then(|value| value.as_str().map(str::to_string)).as_deref() == Some("complete")
            {
                self.remember_url(&main.url);
                return Ok(Navigation { url: main.url.clone(), document: main.document });
            }
            if Instant::now() >= deadline {
                return Err(EngineError::NavigationTimeout(NAVIGATION_TIMEOUT));
            }
            tokio::time::sleep(NAVIGATION_POLL).await;
        }
    }

    async fn act(&self, action: Action) -> EngineResult<ActionOutcome> {
        self.check_open()?;
        match action {
            Action::Fill { selector, text } => {
                let selector_literal = js_string(&selector)?;
                let text_literal = js_string(&text)?;
                let expression = format!(
                    "(() => {{ const el = document.querySelector({selector_literal}); if (!el) return false; \
                     el.focus(); if ('value' in el) {{ el.value = {text_literal}; }} else {{ el.textContent = {text_literal}; }} \
                     el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); return true; }})()"
                );
                if self.eval_json(&expression).await?.as_bool() == Some(true) {
                    Ok(ActionOutcome::Filled { selector })
                } else {
                    Ok(ActionOutcome::Missing { selector })
                }
            }
            Action::Click { selector } => {
                let selector_literal = js_string(&selector)?;
                let expression =
                    format!("(() => {{ const el = document.querySelector({selector_literal}); if (!el) return false; el.click(); return true; }})()");
                if self.eval_json(&expression).await?.as_bool() == Some(true) {
                    Ok(ActionOutcome::Clicked { selector })
                } else {
                    Ok(ActionOutcome::Missing { selector })
                }
            }
        }
    }

    async fn read(&self, query: ReadQuery) -> EngineResult<ReadOutcome> {
        self.check_open()?;
        match query {
            ReadQuery::Url => Ok(ReadOutcome::Url(self.eval_json("location.href").await?.as_str().unwrap_or_default().to_string())),
            ReadQuery::Title => Ok(ReadOutcome::Title(self.eval_json("document.title").await?.as_str().unwrap_or_default().to_string())),
            ReadQuery::Text { selector } => {
                let selector_literal = js_string(&selector)?;
                let expression = format!("(() => {{ const el = document.querySelector({selector_literal}); return el ? el.textContent : null; }})()");
                match self.eval_json(&expression).await? {
                    Value::String(text) => Ok(ReadOutcome::Text(text)),
                    Value::Null => Ok(ReadOutcome::Missing),
                    _ => Err(EngineError::Malformed),
                }
            }
        }
    }

    async fn ax_snapshot(&self, options: &AxOptions) -> EngineResult<AxSnapshot> {
        self.check_open()?;
        let tree: Value = self.driver.protocol_send("Accessibility.getFullAXTree", json!({})).await?;
        let nodes = tree.get("nodes").and_then(Value::as_array).ok_or(EngineError::Malformed)?;
        snapshot_from_raw(nodes, options)
    }

    fn capture(&self) -> Option<Arc<dyn CaptureSeam>> {
        if self.check_open().is_err() {
            return None;
        }
        Some(Arc::new(CdpCapture { driver: self.driver.clone() }))
    }
}

/// The CDP tab's capture seam: console/network subscriptions and the native screencast, when the
/// driver has one.
struct CdpCapture {
    driver: Arc<dyn TabDriver>,
}

#[async_trait]
impl CaptureSeam for CdpCapture {
    fn screencast_available(&self) -> bool {
        self.driver.capture().screencast().is_some()
    }

    async fn console(&self) -> EngineResult<Subscription<ConsoleEvent>> {
        Ok(self.driver.capture().console().await?)
    }

    async fn network(&self, options: NetworkOptions) -> EngineResult<Subscription<NetworkEvent>> {
        Ok(self.driver.capture().network(options).await?)
    }

    async fn screencast(&self, options: ScreencastOptions) -> EngineResult<Option<Subscription<ScreencastFrame>>> {
        match self.driver.capture().screencast() {
            Some(screencast) => Ok(Some(screencast.start(options).await?)),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_string_quotes_selectors_and_text_safely() {
        assert_eq!(js_string("#a").ok().as_deref(), Some("\"#a\""));
        assert_eq!(js_string("x\"); alert(1); //").ok().as_deref(), Some("\"x\\\"); alert(1); //\""));
        assert_eq!(js_string("line\nbreak").ok().as_deref(), Some("\"line\\nbreak\""));
    }
}
