//! A reusable conformance scenario for any [`Engine`].
//!
//! The scenario only uses the boundary's own operations, so it runs against the CDP engine,
//! the content engine once `p6-05b` links it, and in-memory doubles. The site it navigates is
//! expected to serve:
//!
//! - `/`: title `Engine Fixture`, `<h1 id="title">hello engine</h1>`, `<input id="name">` whose
//!   `input` handler mirrors the value into `#echo`, `<button id="btn">` writing `clicked` into
//!   `#out`, and `<input id="pw" value="ENGINE-AX-CANARY">` (a value the AX snapshot must never
//!   carry).
//! - `/storage`: a page that increments a per-origin counter and shows it in `#count`.
//!
//! [`run_essential_operations`] covers open, navigate, title/text reads, the value-free AX
//! snapshot, fill, click, a missing selector, close and shutdown. [`run_raptor_isolation`]
//! proves two engines do not share storage.

use std::fmt;

use browse_core::DriverError;

use crate::ax::{AxOptions, MAX_AX_NAME_CHARS};
use crate::engine::{Action, ActionOutcome, Engine, EngineError, ReadOutcome, ReadQuery};

/// The value the fixture page puts in a password field; a conformance run fails if any read or AX
/// snapshot ever carries it.
pub const AX_VALUE_CANARY: &str = "ENGINE-AX-CANARY";

/// Named checks a run completed, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConformanceReport {
    pub checks: Vec<&'static str>,
}

impl ConformanceReport {
    fn passed(&mut self, check: &'static str) {
        self.checks.push(check);
    }
}

/// Why a conformance run failed.
#[derive(Debug)]
pub enum ConformanceError {
    Engine(EngineError),
    Mismatch { check: &'static str, expected: String, actual: String },
}

impl From<EngineError> for ConformanceError {
    fn from(error: EngineError) -> Self {
        ConformanceError::Engine(error)
    }
}

impl fmt::Display for ConformanceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConformanceError::Engine(error) => write!(formatter, "engine error: {error}"),
            ConformanceError::Mismatch { check, expected, actual } => write!(formatter, "{check}: expected {expected}, got {actual}"),
        }
    }
}

impl std::error::Error for ConformanceError {}

fn expect_eq(check: &'static str, expected: &str, actual: &str) -> Result<(), ConformanceError> {
    if expected == actual { Ok(()) } else { Err(ConformanceError::Mismatch { check, expected: expected.to_string(), actual: actual.to_string() }) }
}

fn expect_true(check: &'static str, condition: bool, actual: impl Into<String>) -> Result<(), ConformanceError> {
    if condition { Ok(()) } else { Err(ConformanceError::Mismatch { check, expected: "true".to_string(), actual: actual.into() }) }
}

/// Runs the essential-operation scenario against one engine and returns the checks that passed.
pub async fn run_essential_operations(engine: &dyn Engine, site: &str) -> Result<ConformanceReport, ConformanceError> {
    let mut report = ConformanceReport::default();
    let tab = engine.open_tab(None).await?;
    report.passed("open_tab");

    let tabs = engine.tabs().await?;
    expect_true("tabs lists the opened tab", tabs.iter().any(|summary| summary.tab == tab.id()), format!("{tabs:?}"))?;
    report.passed("tabs");

    let attached = engine.attach_tab(tab.id()).await?;
    expect_eq("attach_tab returns the same tab", &tab.id().to_string(), &attached.id().to_string())?;
    report.passed("attach_tab");

    let navigation = tab.navigate(site).await?;
    expect_true("navigate reports the site", navigation.url.starts_with(site.trim_end_matches('/')), navigation.url.clone())?;
    report.passed("navigate");

    match tab.read(ReadQuery::Title).await? {
        ReadOutcome::Title(title) => expect_eq("read title", "Engine Fixture", &title)?,
        other => return Err(ConformanceError::Mismatch { check: "read title", expected: "Title(Engine Fixture)".into(), actual: format!("{other:?}") }),
    }
    report.passed("read_title");

    match tab.read(ReadQuery::Text { selector: "#title".to_string() }).await? {
        ReadOutcome::Text(text) => expect_eq("read #title", "hello engine", &text)?,
        other => return Err(ConformanceError::Mismatch { check: "read #title", expected: "Text(hello engine)".into(), actual: format!("{other:?}") }),
    }
    report.passed("read_text");

    let snapshot = tab.ax_snapshot(&AxOptions::default()).await?;
    expect_true("ax_snapshot is not empty", !snapshot.nodes.is_empty(), format!("{} nodes", snapshot.nodes.len()))?;
    let rendered = serde_json::to_string(&snapshot.nodes).map_err(|_| ConformanceError::Mismatch {
        check: "ax_snapshot serializes",
        expected: "JSON".into(),
        actual: "unserializable".into(),
    })?;
    expect_true("ax_snapshot never carries a field value", !rendered.contains(AX_VALUE_CANARY), "the canary leaked".to_string())?;
    expect_true(
        "ax_snapshot names stay capped",
        snapshot.nodes.iter().all(|node| node.name.chars().count() <= MAX_AX_NAME_CHARS),
        "a name is over the cap".to_string(),
    )?;
    expect_true("ax_snapshot has no value field", !rendered.contains("\"value\""), "a node carries a value".to_string())?;
    report.passed("ax_snapshot");

    match tab.act(Action::Fill { selector: "#name".to_string(), text: "Ada".to_string() }).await? {
        ActionOutcome::Filled { selector } => expect_eq("fill #name", "#name", &selector)?,
        other => return Err(ConformanceError::Mismatch { check: "fill #name", expected: "Filled(#name)".into(), actual: format!("{other:?}") }),
    }
    match tab.read(ReadQuery::Text { selector: "#echo".to_string() }).await? {
        ReadOutcome::Text(text) => expect_eq("the fill reached the page", "Ada", &text)?,
        other => return Err(ConformanceError::Mismatch { check: "the fill reached the page", expected: "Text(Ada)".into(), actual: format!("{other:?}") }),
    }
    report.passed("fill");

    match tab.act(Action::Click { selector: "#btn".to_string() }).await? {
        ActionOutcome::Clicked { selector } => expect_eq("click #btn", "#btn", &selector)?,
        other => return Err(ConformanceError::Mismatch { check: "click #btn", expected: "Clicked(#btn)".into(), actual: format!("{other:?}") }),
    }
    match tab.read(ReadQuery::Text { selector: "#out".to_string() }).await? {
        ReadOutcome::Text(text) => expect_eq("the click reached the page", "clicked", &text)?,
        other => {
            return Err(ConformanceError::Mismatch { check: "the click reached the page", expected: "Text(clicked)".into(), actual: format!("{other:?}") });
        }
    }
    report.passed("click");

    match tab.act(Action::Fill { selector: "#nothing-here".to_string(), text: "x".to_string() }).await? {
        ActionOutcome::Missing { selector } => expect_eq("a missing selector is reported", "#nothing-here", &selector)?,
        other => return Err(ConformanceError::Mismatch { check: "a missing selector is reported", expected: "Missing".into(), actual: format!("{other:?}") }),
    }
    report.passed("missing_selector");

    engine.close_tab(tab.id()).await?;
    let tabs = engine.tabs().await?;
    expect_true("close_tab forgets the tab", tabs.is_empty(), format!("{tabs:?}"))?;
    match tab.read(ReadQuery::Title).await {
        Err(EngineError::UnknownTab(_) | EngineError::Closed | EngineError::Driver(DriverError::Closed(_))) => {}
        other => {
            return Err(ConformanceError::Mismatch { check: "a closed tab fails typed", expected: "UnknownTab/Closed".into(), actual: format!("{other:?}") });
        }
    }
    report.passed("close_tab");

    engine.shutdown().await?;
    match engine.open_tab(None).await {
        Err(EngineError::Closed) => {}
        other => {
            return Err(ConformanceError::Mismatch {
                check: "a shut-down engine fails closed",
                expected: "Closed".into(),
                actual: match other {
                    Ok(tab) => format!("OpenTab({})", tab.id()),
                    Err(error) => format!("{error:?}"),
                },
            });
        }
    }
    report.passed("shutdown");
    Ok(report)
}

/// Navigates the same storage page in two engines and proves each sees its own counter (`1`), not
/// a shared one (`2`).
pub async fn run_raptor_isolation(first: &dyn Engine, second: &dyn Engine, site: &str) -> Result<ConformanceReport, ConformanceError> {
    let mut report = ConformanceReport::default();
    let storage = format!("{}/storage", site.trim_end_matches('/'));
    let count = |outcome: ReadOutcome| -> String {
        match outcome {
            ReadOutcome::Text(text) => text,
            other => format!("{other:?}"),
        }
    };

    let tab_a = first.open_tab(None).await?;
    tab_a.navigate(&storage).await?;
    expect_eq("the first Raptor's storage counter", "1", &count(tab_a.read(ReadQuery::Text { selector: "#count".to_string() }).await?))?;

    let tab_b = second.open_tab(None).await?;
    tab_b.navigate(&storage).await?;
    expect_eq("the second Raptor starts its own counter", "1", &count(tab_b.read(ReadQuery::Text { selector: "#count".to_string() }).await?))?;
    report.passed("storage_isolation");

    let _ = first.close_tab(tab_a.id()).await;
    let _ = second.close_tab(tab_b.id()).await;
    first.shutdown().await?;
    second.shutdown().await?;
    report.passed("isolation_cleanup");
    Ok(report)
}

/// The fixture page as text, for tests and in-memory doubles. `path` selects the page.
pub fn fixture_page(path: &str) -> (&'static str, String) {
    if path.trim_end_matches('/').ends_with("storage") {
        (
            "Storage Fixture",
            "<!doctype html><html><head><title>Storage Fixture</title></head><body><div id=\"count\"></div>\
             <script>const n = Number(localStorage.getItem('count') || 0) + 1; localStorage.setItem('count', String(n)); \
             document.getElementById('count').textContent = String(n);</script></body></html>"
                .to_string(),
        )
    } else {
        let title = "Engine Fixture";
        let body = format!(
            "<!doctype html><html><head><title>{title}</title></head><body>\
             <h1 id=\"title\">hello engine</h1>\
             <input id=\"name\" oninput=\"document.getElementById('echo').textContent=this.value\">\
             <div id=\"echo\"></div>\
             <button id=\"btn\" onclick=\"document.getElementById('out').textContent='clicked'\">press</button>\
             <div id=\"out\"></div>\
             <input id=\"pw\" type=\"password\" value=\"{AX_VALUE_CANARY}\">\
             </body></html>"
        );
        (title, body)
    }
}
