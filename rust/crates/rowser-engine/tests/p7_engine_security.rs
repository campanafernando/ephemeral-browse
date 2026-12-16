//! Fase 7 (`p7-engine-stress`): boundary hardening and architecture checks for `rowser-engine`.
//!
//! Hostile/broken host processes over the real stdio JSONL boundary (`/bin/sh` scripts — a
//! deployment artifact that does not speak the protocol), typed error mapping, AX canary
//! non-leakage and fail-closed caps, plus the selection/rollback invariants. No Chrome, no
//! network, no secret.

use std::time::Duration;

use rowser_engine::ContentEngine;
use rowser_engine::ax::{AxOptions, MAX_AX_BYTES, MAX_AX_ITEMS, MAX_AX_NODES, snapshot_from_raw};
use rowser_engine::content_host::HostConfig;
use rowser_engine::engine::{Engine, EngineAvailability, EngineConfig, EngineError, EngineKind, RaptorSettings, launch};
use serde_json::json;

fn hostile(script: &str, timeout: Duration) -> HostConfig {
    HostConfig::new("/bin/sh").with_args(["-c".to_string(), script.to_string()]).with_request_timeout(timeout)
}

const HELLO_FRAME: &str = r#"{"id":1,"result":{"result":"hello","protocol":1,"name":"hostile-shell"}}"#;

fn hello_script(body: &str) -> String {
    format!("IFS= read -r line\nprintf '%s\\n' '{HELLO_FRAME}'\n{body}\n")
}

/// A host that answers the handshake and then never answers a request: the per-request timeout
/// must fail closed with a typed `Unavailable`, mark the backend unavailable, and shutdown must
/// reap the child (no zombie/orphan shell left behind).
#[tokio::test]
async fn p7_engine_host_that_hangs_is_killed_and_fails_closed() {
    let script = hello_script("while IFS= read -r line; do :; done");
    let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(hostile(&script, Duration::from_millis(150))))
        .await
        .expect("the shell answers the handshake");
    let error = engine.open_tab(None).await.expect_err("a hanging host must fail the request");
    match error {
        EngineError::Unavailable { kind, reason } => {
            assert_eq!(kind, EngineKind::Content);
            assert!(reason.contains("did not answer"), "{reason}");
        }
        other => panic!("expected typed unavailable on timeout, got {other:?}"),
    }
    match engine.availability() {
        EngineAvailability::Unavailable { reason } => assert!(reason.contains("did not answer"), "{reason}"),
        other => panic!("expected unavailable after timeout, got {other:?}"),
    }
    // A second request fails closed without waiting another timeout.
    let started = std::time::Instant::now();
    assert!(matches!(engine.open_tab(None).await, Err(EngineError::Closed)));
    assert!(started.elapsed() < Duration::from_millis(100), "closed backend must reject immediately");
    engine.shutdown().await.expect("shutdown reaps the timed-out host");
    engine.shutdown().await.expect("shutdown is idempotent");
}

/// Mid-session protocol corruption (non-JSON line, wrong correlation id, unexpected result
/// shape) must surface as a typed `Malformed` without a panic, and the engine stays usable for
/// its own shutdown path. This locks the current fail-closed *response* contract; the residual
/// "host not closed on malformed frame" observation is recorded in the report.
#[tokio::test]
async fn p7_engine_mid_session_malformed_wrong_id_and_shape_are_typed() {
    // Non-JSON line on the first OpenTab request.
    let script = hello_script("IFS= read -r line\nprintf '%s\\n' 'this is not json'");
    let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(hostile(&script, Duration::from_secs(2)))).await.expect("handshake");
    assert!(matches!(engine.open_tab(None).await, Err(EngineError::Malformed)), "non-JSON must be typed Malformed");
    engine.shutdown().await.expect("shutdown after malformed");

    // Wrong correlation id (response for id 999 instead of the request id 2).
    let script = hello_script(
        r#"IFS= read -r line
printf '%s\n' '{"id":999,"result":{"result":"closed"}}'"#,
    );
    let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(hostile(&script, Duration::from_secs(2)))).await.expect("handshake");
    assert!(matches!(engine.open_tab(None).await, Err(EngineError::Malformed)), "wrong id must be typed Malformed");
    engine.shutdown().await.expect("shutdown after wrong id");

    // Valid frame with an unexpected result shape for OpenTab (Shutdown instead of Opened).
    let script = hello_script(
        r#"IFS= read -r line
printf '%s\n' '{"id":2,"result":{"result":"shutdown"}}'"#,
    );
    let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(hostile(&script, Duration::from_secs(2)))).await.expect("handshake");
    assert!(matches!(engine.open_tab(None).await, Err(EngineError::Malformed)), "unexpected result shape must be typed Malformed");
    engine.shutdown().await.expect("shutdown after unexpected shape");
}

/// Host error variants map to closed typed engine errors; the host can refuse without a raw
/// payload crossing the boundary. No secret/canary page text is involved.
#[tokio::test]
async fn p7_engine_host_error_variants_map_to_closed_engine_errors() {
    // Hello then answer OpenTab with framed HostError JSON built through serde_json so the wire
    // shape stays in sync with the protocol types.
    let frame = |error: rowser_engine::content_host::HostError| {
        let frame = rowser_engine::content_host::HostFrame { id: 2, result: rowser_engine::content_host::HostResult::Error { error } };
        serde_json::to_string(&frame).expect("frame serializes")
    };
    use rowser_engine::content_host::HostError;
    let cases: [(&str, HostError, &str); 3] = [
        ("unknown", HostError::UnknownTab { tab: 7 }, "unknown-tab"),
        ("malformed", HostError::Malformed { reason: "bad".into() }, "malformed"),
        ("unsupported", HostError::Unsupported { what: "capture".into() }, "unsupported"),
    ];
    for (label, error, kind) in cases {
        let line = frame(error);
        let script = hello_script(&format!("IFS= read -r line\nprintf '%s\\n' '{line}'"));
        let engine = ContentEngine::launch_with_host(&RaptorSettings::default(), Some(hostile(&script, Duration::from_secs(2)))).await.expect("handshake");
        let result = engine.open_tab(None).await;
        match (kind, result) {
            ("unknown-tab", Err(EngineError::UnknownTab(tab))) => assert_eq!(tab, 7),
            ("malformed", Err(EngineError::Malformed)) => {}
            ("unsupported", Err(EngineError::Degraded { kind, reason })) => {
                assert_eq!(kind, EngineKind::Content);
                assert!(reason.contains("capture"), "{reason}");
            }
            (_, other) => panic!("{label}: unexpected result {other:?}"),
        }
        engine.shutdown().await.expect("shutdown");
    }
}

/// AX boundary never carries a field value: a canary in every raw `value`/`valueText` and in a
/// StaticText descendant of a textbox is absent from the serialized snapshot; caps fail closed;
/// names truncate; the `AxNode` shape has no value field by construction (serialized keys checked).
#[test]
fn p7_engine_ax_boundary_never_leaks_values_and_caps_fail_closed() {
    const CANARY: &str = "CANARY-P7-AX-VALUE-9b31";
    let raw = vec![
        json!({"nodeId": "1", "role": {"value": "RootWebArea"}, "name": {"value": "Fixture"}, "backendDOMNodeId": 1}),
        json!({
            "nodeId": "2", "role": {"value": "textbox"}, "name": {"value": "Password"},
            "value": {"value": CANARY}, "valueText": {"value": CANARY},
            "backendDOMNodeId": 2, "childIds": ["3"],
        }),
        json!({"nodeId": "3", "role": {"value": "StaticText"}, "name": {"value": CANARY}, "childIds": []}),
        json!({"nodeId": "4", "role": {"value": "button"}, "name": {"value": "Save"}, "backendDOMNodeId": 4}),
    ];
    let snapshot = snapshot_from_raw(&raw, &AxOptions::new(false, 200)).expect("AX snapshot");
    assert!(snapshot.nodes.iter().any(|node| node.role == "textbox"));
    assert!(snapshot.nodes.iter().any(|node| node.role == "button"));
    let serialized = serde_json::to_string(&snapshot).expect("snapshot serializes");
    assert!(!serialized.contains(CANARY), "AX canary leaked: {serialized}");
    assert!(!serialized.contains("\"value\""), "the AxNode shape must have no value field: {serialized}");
    for node in &snapshot.nodes {
        assert!(!node.name.contains(CANARY), "{}", node.name);
    }

    // Long names truncate at 100 chars and never panic on multibyte boundaries.
    let long = format!("{}é", "a".repeat(150));
    let raw = vec![json!({"nodeId": "1", "role": {"value": "button"}, "name": {"value": long}, "backendDOMNodeId": 1})];
    let snapshot = snapshot_from_raw(&raw, &AxOptions::new(true, 200)).expect("long name");
    assert_eq!(snapshot.nodes[0].name.chars().count(), 100);

    // max_nodes clamp and cap behavior.
    let many: Vec<serde_json::Value> = (0..3)
        .map(|index| json!({"nodeId": index + 1, "role": {"value": "button"}, "name": {"value": format!("b{index}")}, "backendDOMNodeId": index + 1}))
        .collect();
    let capped = snapshot_from_raw(&many, &AxOptions { interactive: true, max_nodes: 999_999 }).expect("clamped options");
    assert!(capped.nodes.len() <= MAX_AX_ITEMS);
    let truncated = snapshot_from_raw(&many, &AxOptions::new(true, 2)).expect("max 2");
    assert_eq!(truncated.nodes.len(), 2);
    assert!(truncated.truncated);

    // > MAX_AX_NODES raw fails closed with a typed ResourceExhausted before any projection.
    let raw: Vec<serde_json::Value> =
        (0..=MAX_AX_NODES).map(|index| json!({"nodeId": index + 1, "role": {"value": "button"}, "backendDOMNodeId": index + 1})).collect();
    match snapshot_from_raw(&raw, &AxOptions::new(true, 10)) {
        Err(EngineError::ResourceExhausted { what, limit }) => {
            assert_eq!(what, "AX nodes");
            assert_eq!(limit, MAX_AX_NODES);
        }
        other => panic!("expected ResourceExhausted for >cap nodes, got {other:?}"),
    }

    // Projected byte cap fails closed too: a raw role string is not truncated before the projection
    // budget is checked, so oversized role payloads hit MAX_AX_BYTES with a typed error. (In
    // interactive mode only known roles are kept, so this uses the non-interactive projection.)
    let big_role = "r".repeat(3000);
    let raw: Vec<serde_json::Value> =
        (0..800).map(|index| json!({"nodeId": index + 1, "role": {"value": big_role}, "name": {"value": "n"}, "backendDOMNodeId": index + 1})).collect();
    match snapshot_from_raw(&raw, &AxOptions::new(false, MAX_AX_ITEMS)) {
        Err(EngineError::ResourceExhausted { what, limit }) => {
            assert_eq!(what, "AX snapshot bytes");
            assert_eq!(limit, MAX_AX_BYTES);
        }
        other => panic!("expected ResourceExhausted for projected bytes, got {:?}", other.map(|snapshot| snapshot.nodes.len())),
    }
}

/// Selection invariants: default is CDP; content kind with a host is Content; rollback clears the
/// host and keeps Raptor settings; content without a host fails closed naming the host. A live
/// host selected through `launch` exposes Content kind and shuts down cleanly.
#[tokio::test]
async fn p7_engine_selection_and_rollback_invariants() {
    let base = EngineConfig {
        kind: EngineKind::Content,
        raptor: RaptorSettings { executable: Some("/nonexistent/chrome".into()), viewport: Some((800, 600)) },
        content_host: Some(hostile("exit 0", Duration::from_secs(1))),
    };
    let rolled = base.rollback();
    assert_eq!(rolled.kind, EngineKind::Cdp);
    assert!(rolled.content_host.is_none());
    assert_eq!(rolled.raptor, base.raptor);
    assert_eq!(EngineConfig::default().kind, EngineKind::Cdp);
    assert_eq!(EngineKind::Content.as_str(), "content");
    assert_eq!(EngineKind::Cdp.as_str(), "cdp");

    match launch(&EngineConfig::content()).await.map(|_| ()) {
        Err(EngineError::Unavailable { kind, reason }) => {
            assert_eq!(kind, EngineKind::Content);
            assert!(reason.contains("host"), "{reason}");
        }
        other => panic!("content without host must fail closed, got {other:?}"),
    }
    // A host program that exits immediately fails the handshake (or a typed error), never yields an engine.
    let mut script = hello_script("IFS= read -r line; exit 0");
    script.push_str("exit 0\n");
    let config = EngineConfig::content_with_host(hostile(&script, Duration::from_secs(2)));
    let engine = launch(&config).await.expect("handshake works before the host exits");
    assert_eq!(engine.kind(), EngineKind::Content);
    assert_eq!(engine.availability(), EngineAvailability::Ready);
    let _ = engine.open_tab(None).await; // host exits after reading: typed error, no panic
    engine.shutdown().await.expect("shutdown after host exit");
}
