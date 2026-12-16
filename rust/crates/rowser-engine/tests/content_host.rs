//! Content engine over the host protocol: a real process boundary, named tests.
//!
//! What is real here: the host is a separate process, requests are serialized JSON over its
//! stdin/stdout, tabs are handles into it, lifecycle and isolation are process-level. What is the
//! double's: the page semantics inside the stand-in host (`tests/host_double.rs`) mirror the
//! conformance fixture, so this suite proves the **boundary contract**, not browser parity. The
//! CDP side of the parity test is real headless Chrome.

mod common;

use common::{chrome_lock, host_config, host_config_with, raptor_settings, serve_fixture};
use rowser_engine::conformance::{run_essential_operations, run_raptor_isolation};
use rowser_engine::content_host::HostBackend;
use rowser_engine::engine::{Engine, EngineAvailability, EngineConfig, EngineError, EngineKind, RaptorSettings, launch};
use rowser_engine::{CdpEngine, ContentBackend, ContentEngine};

const SITE: &str = "host://fixture";

#[tokio::test]
async fn content_engine_conforms_over_a_real_host_process() {
    let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(host_config())).await.expect("the content host starts");
    assert_eq!(engine.kind(), EngineKind::Content);
    assert_eq!(engine.availability(), EngineAvailability::Ready);
    let report = run_essential_operations(&engine, SITE).await.expect("the content engine conforms over the host protocol");
    for check in
        ["open_tab", "tabs", "attach_tab", "navigate", "read_title", "read_text", "ax_snapshot", "fill", "click", "missing_selector", "close_tab", "shutdown"]
    {
        assert!(report.checks.contains(&check), "{check} missing from {:?}", report.checks);
    }
}

#[tokio::test]
async fn two_content_host_raptors_keep_storage_isolated() {
    let first = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(host_config())).await.expect("host A starts");
    let second = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(host_config())).await.expect("host B starts");
    let report = run_raptor_isolation(&first, &second, SITE).await.expect("two host processes do not share storage");
    assert!(report.checks.contains(&"storage_isolation"));
}

#[tokio::test]
async fn content_host_and_cdp_engines_pass_the_same_essential_operations() {
    let _lock = chrome_lock().await;
    let Some(settings) = raptor_settings() else {
        eprintln!("skipping: no Chromium/Chrome found");
        return;
    };
    let site = serve_fixture().await;
    let cdp = CdpEngine::launch(&settings).await.expect("a Raptor launches");
    let cdp_report = run_essential_operations(&cdp, &site).await.expect("the CDP engine conforms against real Chrome");
    let content = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(host_config())).await.expect("the content host starts");
    let content_report = run_essential_operations(&content, &site).await.expect("the content engine conforms over the host");
    assert_eq!(cdp_report.checks, content_report.checks, "the same boundary checks pass on both backends");
}

#[tokio::test]
async fn the_content_selection_launches_a_host_backed_engine() {
    let engine = launch(&EngineConfig::content_with_host(host_config())).await.expect("the host selection launches");
    assert_eq!(engine.kind(), EngineKind::Content);
    assert_eq!(engine.availability(), EngineAvailability::Ready);
    engine.shutdown().await.expect("the host shuts down");
}

#[tokio::test]
async fn a_content_selection_without_a_host_fails_closed() {
    match launch(&EngineConfig::content()).await {
        Err(EngineError::Unavailable { kind, reason }) => {
            assert_eq!(kind, EngineKind::Content);
            assert!(reason.contains("host"), "the reason names the missing host: {reason}");
        }
        Err(other) => panic!("expected a typed unavailable error, got {other:?}"),
        Ok(_) => panic!("the content engine must fail closed without a host"),
    }
}

#[tokio::test]
async fn a_missing_host_binary_fails_closed() {
    let host = rowser_engine::HostConfig::new("/nonexistent/rowser-content-host");
    match launch(&EngineConfig::content_with_host(host)).await {
        Err(EngineError::Unavailable { kind, reason }) => {
            assert_eq!(kind, EngineKind::Content);
            assert!(reason.contains("could not start"), "the reason names the spawn failure: {reason}");
        }
        Err(other) => panic!("expected a typed unavailable error, got {other:?}"),
        Ok(_) => panic!("a missing host must not yield an engine"),
    }
}

#[tokio::test]
async fn a_host_that_exits_is_a_typed_error() {
    let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(host_config_with(&["--host-double-crash"])))
        .await
        .expect("the handshake answers before the host exits");
    match engine.open_tab(None).await {
        Err(EngineError::Closed | EngineError::Unavailable { .. } | EngineError::Malformed) => {}
        other => panic!("expected a typed failure from the dead host, got {other:?}"),
    }
}

#[tokio::test]
async fn a_host_that_breaks_the_protocol_fails_the_handshake() {
    match ContentEngine::launch_with_host(&RaptorSettings::default(), Some(host_config_with(&["--host-double-garbage"]))).await {
        Err(EngineError::Malformed) => {}
        Err(other) => panic!("expected a malformed handshake, got {other:?}"),
        Ok(_) => panic!("a host that does not speak the protocol must not yield an engine"),
    }
}

#[tokio::test]
async fn shutdown_reaps_the_host_and_is_idempotent() {
    let backend = HostBackend::spawn(&host_config()).await.expect("the host starts");
    assert_eq!(backend.name(), "rowser-host-double");
    assert!(backend.is_running());
    backend.shutdown().await.expect("shutdown answers");
    assert!(!backend.is_running());
    backend.shutdown().await.expect("shutdown is idempotent");
    assert!(matches!(backend.open_tab(None).await, Err(EngineError::Closed)), "a shut-down host fails closed");
}

/// A host that breaks the protocol after a good handshake must fail the request typed, be closed
/// (not merely left running), and leave no responder behind: the next request is `Closed`.
async fn assert_breach_fails_closed(extra: &str) {
    let backend = HostBackend::spawn(&host_config_with(&[extra])).await.expect("the handshake answers before the breach");
    assert!(backend.is_running());
    assert!(matches!(backend.open_tab(None).await, Err(EngineError::Malformed)), "{extra} must be a typed malformed error");
    assert!(!backend.is_running(), "{extra} closes the host");
    assert!(matches!(backend.availability(), EngineAvailability::Unavailable { .. }), "{extra} reports unavailable once closed");
    assert!(matches!(backend.open_tab(None).await, Err(EngineError::Closed)), "{extra} leaves no responder dangling");
}

#[tokio::test]
async fn a_host_line_over_the_frame_cap_is_malformed_and_closes_the_host() {
    assert_breach_fails_closed("--host-double-giant-line").await;
}

#[tokio::test]
async fn a_host_answering_unparseable_json_is_malformed_and_closes() {
    assert_breach_fails_closed("--host-double-bad-json").await;
}

#[tokio::test]
async fn a_host_answering_a_wrong_id_is_malformed_and_closes() {
    assert_breach_fails_closed("--host-double-wrong-id").await;
}

#[tokio::test]
async fn a_host_answering_a_wrong_shape_is_malformed_and_closes() {
    assert_breach_fails_closed("--host-double-wrong-shape").await;
}
