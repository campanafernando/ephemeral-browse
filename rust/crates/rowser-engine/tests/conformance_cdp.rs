//! Live CDP conformance: real headless Chromium through [`CdpEngine`].
//!
//! Every test launches its own Raptor with the pinned Chrome and is serialized by
//! [`common::chrome_lock`], so the binary is safe even without `--test-threads=1`. With no
//! Chrome anywhere the tests skip; a configured Chrome that fails to launch panics.

mod common;

use common::{chrome_lock, raptor_settings, serve_fixture};
use rowser_engine::CdpEngine;
use rowser_engine::HostConfig;
use rowser_engine::conformance::{run_essential_operations, run_raptor_isolation};
use rowser_engine::engine::{Engine, EngineAvailability, EngineConfig, EngineKind, launch};

#[tokio::test]
async fn cdp_engine_matches_the_conformance_scenario() {
    let _lock = chrome_lock().await;
    let Some(settings) = raptor_settings() else {
        eprintln!("skipping: no Chromium/Chrome found");
        return;
    };
    let site = serve_fixture().await;
    let engine = CdpEngine::launch(&settings).await.expect("a Raptor launches");
    assert_eq!(engine.kind(), EngineKind::Cdp);
    assert_eq!(engine.availability(), EngineAvailability::Ready);
    let report = run_essential_operations(&engine, &site).await.expect("the CDP engine conforms");
    for check in ["navigate", "read_title", "read_text", "ax_snapshot", "fill", "click", "close_tab", "shutdown"] {
        assert!(report.checks.contains(&check), "{check} missing from {:?}", report.checks);
    }
}

#[tokio::test]
async fn two_cdp_raptors_keep_storage_isolated() {
    let _lock = chrome_lock().await;
    let Some(settings) = raptor_settings() else {
        eprintln!("skipping: no Chromium/Chrome found");
        return;
    };
    let site = serve_fixture().await;
    let first = CdpEngine::launch(&settings).await.expect("Raptor A launches");
    let second = CdpEngine::launch(&settings).await.expect("Raptor B launches");
    let report = run_raptor_isolation(&first, &second, &site).await.expect("two Raptors do not share storage");
    assert!(report.checks.contains(&"storage_isolation"));
}

#[tokio::test]
async fn rollback_selects_cdp_and_runs_without_content_residue() {
    let _lock = chrome_lock().await;
    let Some(settings) = raptor_settings() else {
        eprintln!("skipping: no Chromium/Chrome found");
        return;
    };
    let site = serve_fixture().await;

    // A content host that would leave a marker if anything of the content path ran.
    let marker = std::env::temp_dir().join(format!("rowser-p6-05b-host-{}", std::process::id()));
    let _ = std::fs::remove_file(&marker);
    let tripwire =
        HostConfig::new("/bin/sh").with_args(["-c".to_string(), format!("touch {}", marker.display())]).with_request_timeout(std::time::Duration::from_secs(5));

    // Asking for the content engine fails closed: no half-engine is handed out.
    let content = EngineConfig { kind: EngineKind::Content, raptor: settings, content_host: Some(tripwire) };
    assert!(launch(&content).await.is_err(), "the content engine is fail-closed before rollback");
    assert!(marker.exists(), "the tripwire host really runs for a content selection");

    std::fs::remove_file(&marker).expect("the tripwire marker is removed");

    // Rolling the selection back lands on the current path and nothing of the content engine runs.
    let rolled_back = content.rollback();
    assert_eq!(rolled_back.kind, EngineKind::Cdp);
    assert!(rolled_back.content_host.is_none(), "rollback drops the content host");
    let engine = launch(&rolled_back).await.expect("the rolled-back selection launches the CDP engine");
    assert_eq!(engine.kind(), EngineKind::Cdp);
    assert_eq!(engine.availability(), EngineAvailability::Ready);
    run_essential_operations(engine.as_ref(), &site).await.expect("the rolled-back CDP path conforms");
    assert!(!marker.exists(), "no ContentEngine residue: the host was never spawned");
}

#[tokio::test]
async fn cdp_capture_seam_exposes_console_and_native_screencast() {
    let _lock = chrome_lock().await;
    let Some(settings) = raptor_settings() else {
        eprintln!("skipping: no Chromium/Chrome found");
        return;
    };
    let engine = CdpEngine::launch(&settings).await.expect("a Raptor launches");
    let tab = engine.open_tab(None).await.expect("a tab opens");
    let capture = tab.capture().expect("the CDP engine has a capture seam");
    assert!(capture.screencast_available(), "headless Chrome streams frames natively");
    // Starting the stream is left to the stream lane; the subscription itself is the seam.
    let _console = capture.console().await.expect("a console subscription");
    engine.close_tab(tab.id()).await.expect("the tab closes");
    engine.shutdown().await.expect("the Raptor shuts down");
}
