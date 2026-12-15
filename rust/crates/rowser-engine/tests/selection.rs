//! Selection and rollback: the default is the current CDP path, the content engine fails closed
//! without a linked bridge, and once a bridge exists it serves the same boundary.

mod common;

use std::sync::Arc;

use common::{MemoryBackend, MemoryEngine};
use rowser_engine::ContentEngine;
use rowser_engine::HostConfig;
use rowser_engine::conformance::run_essential_operations;
use rowser_engine::content::ContentBackend;
use rowser_engine::engine::{Engine, EngineAvailability, EngineConfig, EngineError, EngineKind, launch};

const SITE: &str = "memory://fixture";

#[test]
fn the_default_selection_is_the_current_cdp_path() {
    let config = EngineConfig::default();
    assert_eq!(config.kind, EngineKind::Cdp);
    assert_eq!(EngineConfig::cdp(), config);
    assert_eq!(EngineKind::default(), EngineKind::Cdp);
    assert!(config.content_host.is_none());
}

#[test]
fn rollback_from_content_selection_restores_the_cdp_path() {
    let content = EngineConfig::content_with_host(HostConfig::new("/nonexistent/content-host"));
    assert_eq!(content.kind, EngineKind::Content);
    let rolled_back = content.rollback();
    assert_eq!(rolled_back.kind, EngineKind::Cdp);
    assert_eq!(rolled_back.raptor, content.raptor, "rollback keeps the Raptor settings");
    assert!(rolled_back.content_host.is_none(), "rollback drops the content host");
}

#[tokio::test]
async fn content_selection_fails_closed_without_a_bridge() {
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
async fn content_engine_serves_the_boundary_through_its_backend() {
    let backend: Arc<dyn ContentBackend> = Arc::new(MemoryBackend::new(MemoryEngine::new()));
    let engine = ContentEngine::with_backend(backend);
    assert_eq!(engine.kind(), EngineKind::Content);
    assert_eq!(engine.availability(), EngineAvailability::Ready);
    run_essential_operations(&engine, SITE).await.expect("the content trait path conforms once a backend exists");
}

#[tokio::test]
async fn content_engine_reports_a_degraded_backend_without_hiding_it() {
    let backend: Arc<dyn ContentBackend> = Arc::new(MemoryBackend {
        inner: MemoryEngine::new(),
        availability: EngineAvailability::Degraded { reason: "the bridge has no AX support yet".to_string() },
    });
    let engine = ContentEngine::with_backend(backend);
    match engine.availability() {
        EngineAvailability::Degraded { reason } => assert!(reason.contains("AX")),
        other => panic!("a degraded backend must be reported as degraded, got {other:?}"),
    }
}
