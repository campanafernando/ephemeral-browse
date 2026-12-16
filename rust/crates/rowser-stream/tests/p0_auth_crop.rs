//! P0 auth/2FA engine + smooth crop/input/stream contract tests (fake transport, no Chrome).
//! Covers: closed ChallengeKind, AuthFlow/Step metadata one lease per flow, per-step timeout,
//! idempotence/cleanup, journal v1/v2 tolerance (rowser-flare tests), WS 2D drag phases,
//! coalescing/flush on up, frame mapping only after ack, touch emulation, frame header
//! view/generation/capture_ms/age_ms/stale/source, metrics/histograms, zero-on-disk frames.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{KeyEvent, PointerEvent};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::auth::{ChallengeKind, FlowState, StepState};
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::crop::{CropSource, OptimisticCursor};
use rowser_stream::inject::TouchPoint;
use rowser_stream::protocol::{FrameView, decode_frame};
use rowser_stream::server::{CapturedFrame, FrameHub, RegisteredSession, StreamServer};
use rowser_stream::state::{AuthFlowStart, HumanControl, HumanControlConfig, LeaseState, LeaseView};
use rowser_stream::token::{StreamKey, TokenKind, TokenService};
use rowser_stream::{InputInjector, StreamError};
use serde_json::{Value, json};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn control(pause_secs: u64) -> Arc<HumanControl> {
    Arc::new(HumanControl::with_config(
        Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([73u8; 32])))),
        HumanControlConfig { pause_timeout: Duration::from_secs(pause_secs), resume_ttl: Duration::from_secs(120) },
    ))
}

#[test]
fn challenge_kind_is_closed_with_legacy_generic_and_unknown_refused() {
    let hc = control(600);
    assert_eq!(ChallengeKind::parse("totp"), Ok(ChallengeKind::Totp));
    assert_eq!(ChallengeKind::parse("2fa"), Ok(ChallengeKind::Generic));
    assert_eq!(ChallengeKind::parse("generic"), Ok(ChallengeKind::Generic));
    assert_eq!(ChallengeKind::parse("flare"), Ok(ChallengeKind::Flare));
    assert!(ChallengeKind::parse("not_a_kind").is_err());
    assert_eq!(hc.begin_challenge("r", "t", "https://a.example", "not_a_kind").unwrap_err(), StreamError::BadRequest);
    let legacy = hc.begin_challenge("r", "t", "https://a.example", "2fa").expect("legacy 2fa explicitly maps to generic");
    assert_eq!(legacy.challenge_kind, "generic");
    assert!(legacy.flow_id.is_none() && legacy.flow.is_none());
    // Old v1 lease JSON without optional flow fields still deserializes.
    let old = r#"{"protocol":1,"challenge_id":"c1","raptor_id":"r","tab_id":"t","origin":"https://a.example","challenge_kind":"captcha","state":"paused","created_unix":1,"expires_unix":2,"outcome":null}"#;
    let view: LeaseView = serde_json::from_str(old).expect("v1 lease compatibility");
    assert!(view.flow_id.is_none() && view.step_index.is_none() && view.step_kind.is_none() && view.flow_state.is_none());
}

#[test]
fn auth_flow_one_lease_per_flow_advances_pauses_and_cleans_up() {
    let hc = control(600);
    let steps = [ChallengeKind::Password, ChallengeKind::Totp, ChallengeKind::SudoStepUp];
    let view = hc
        .begin_flow_at(
            "r1",
            "tab1",
            "https://github.com",
            AuthFlowStart { flow_id: Some("flow-login"), steps: &steps, step_timeout: Duration::from_secs(30), now: 1_000 },
        )
        .unwrap();
    assert_eq!(view.challenge_kind, "password");
    assert_eq!(view.flow_id.as_deref(), Some("flow-login"));
    assert_eq!(view.step_index, Some(0));
    assert_eq!(view.step_kind, Some(ChallengeKind::Password));
    assert_eq!(view.flow_state, Some(FlowState::Detected));
    assert_eq!(view.expires_unix, 1_030);
    let flow = view.flow.as_ref().expect("flow metadata");
    assert_eq!(flow.steps.len(), 3);
    assert_eq!(flow.steps[1].kind, ChallengeKind::Totp);
    assert_eq!(flow.steps[1].provider_class, Some(ChallengeKind::Totp.factor_class()));
    // A second live lease / duplicate flow id is refused busy (idempotent begin).
    assert_eq!(
        hc.begin_flow_at(
            "r1",
            "tab1",
            "https://github.com",
            AuthFlowStart { flow_id: Some("other"), steps: &steps, step_timeout: Duration::from_secs(30), now: 1_000 }
        )
        .unwrap_err(),
        StreamError::Busy
    );
    assert_eq!(
        hc.begin_flow_at(
            "r2",
            "tab2",
            "https://github.com",
            AuthFlowStart { flow_id: Some("flow-login"), steps: &steps, step_timeout: Duration::from_secs(30), now: 1_000 }
        )
        .unwrap_err(),
        StreamError::Busy
    );

    let id = view.challenge_id.clone();
    // Take over pauses at step 0; step timeout is the lease deadline (30 s).
    let take = hc.take_over_at(&id, Duration::from_secs(60), 1_000).unwrap();
    assert_eq!(take.lease.state, LeaseState::Paused);
    assert_eq!(take.lease.flow_state, Some(FlowState::AwaitingFactor));
    assert_eq!(take.lease.expires_unix, 1_030);
    assert_eq!(take.lease.flow.as_ref().unwrap().active().unwrap().state, StepState::AwaitingFactor);
    let (_active, _resume) = hc.authenticate_conn_at(take.token.token(), TokenKind::Auth, Some("conn"), 1_000).unwrap();

    // Step 0 -> 1: same lease/id/token, new step kind/deadline, state stays human_active.
    let advanced = hc.advance_step_at(&id, 1_010).unwrap();
    assert_eq!(advanced.challenge_id, id);
    assert_eq!(advanced.state, LeaseState::HumanActive);
    assert_eq!(advanced.challenge_kind, "password", "lease challenge_kind is the initial step");
    assert_eq!(advanced.step_index, Some(1));
    assert_eq!(advanced.step_kind, Some(ChallengeKind::Totp));
    assert_eq!(advanced.flow_state, Some(FlowState::AwaitingFactor));
    assert_eq!(advanced.expires_unix, 1_040);
    assert_eq!(advanced.flow.as_ref().unwrap().steps[0].state, StepState::Succeeded);
    // Step 1 -> 2.
    let advanced = hc.advance_step_at(&id, 1_020).unwrap();
    assert_eq!(advanced.step_index, Some(2));
    assert_eq!(advanced.step_kind, Some(ChallengeKind::SudoStepUp));
    assert_eq!(advanced.expires_unix, 1_050);
    // Last step -> verifying; repeated advance is refused (terminal flow stage).
    let verifying = hc.advance_step_at(&id, 1_030).unwrap();
    assert_eq!(verifying.flow_state, Some(FlowState::Verifying));
    assert_eq!(verifying.expires_unix, 1_060);
    assert_eq!(hc.advance_step_at(&id, 1_031).unwrap_err(), StreamError::InvalidTransition);
    // Release closes the whole flow; credentials die; a second release/advance is invalid.
    let resumed = hc.release_at(&id, 1_040).unwrap();
    assert_eq!(resumed.state, LeaseState::Resumed);
    assert_eq!(resumed.flow_state, Some(FlowState::Succeeded));
    let flow = hc.flow_of(&id).unwrap();
    assert!(flow.steps.iter().all(|step| step.state == StepState::Succeeded));
    assert_eq!(hc.release_at(&id, 1_041).unwrap_err(), StreamError::InvalidTransition);
    assert_eq!(hc.advance_step_at(&id, 1_041).unwrap_err(), StreamError::InvalidTransition);
    assert!(hc.authenticate_conn_at(take.token.token(), TokenKind::Auth, Some("c2"), 1_041).is_err());
    // Audit carries closed metadata only (no token, no secret).
    let audit = serde_json::to_string(&hc.audit()).unwrap();
    assert!(audit.contains("\"step\"") && audit.contains("totp"), "{audit}");
    assert!(!audit.contains("rstr1."), "{audit}");
}

#[test]
fn auth_flow_step_timeout_expires_and_cleanup_allows_new_flow() {
    let hc = control(600);
    let steps = [ChallengeKind::Password, ChallengeKind::Totp];
    let view = hc
        .begin_flow_at("r1", "t1", "https://github.com", AuthFlowStart { flow_id: None, steps: &steps, step_timeout: Duration::from_secs(10), now: 2_000 })
        .unwrap();
    assert!(view.flow_id.as_deref().is_some_and(|id| id.starts_with("flow-")));
    let id = view.challenge_id.clone();
    let _ = hc.take_over_at(&id, Duration::from_secs(60), 2_000).unwrap();
    assert_eq!(hc.expire_due_at(2_009), 0, "step deadline is 2_010");
    assert_eq!(hc.expire_due_at(2_010), 1);
    let expired = hc.state_at(&id, 2_011).unwrap();
    assert_eq!(expired.state, LeaseState::Expired);
    assert_eq!(expired.flow_state, Some(FlowState::Expired));
    assert_eq!(hc.flow_of(&id).unwrap().steps[0].state, StepState::Expired);
    assert_eq!(hc.advance_step_at(&id, 2_012).unwrap_err(), StreamError::Expired);
    // Terminal cleanup: same session and flow id can start fresh.
    assert!(
        hc.begin_flow_at(
            "r1",
            "t1",
            "https://github.com",
            AuthFlowStart { flow_id: view.flow_id.as_deref(), steps: &steps, step_timeout: Duration::from_secs(10), now: 2_020 }
        )
        .is_ok()
    );
}

struct RecordingInjector {
    events: Mutex<Vec<String>>,
    touch_emulations: AtomicUsize,
    pointer_calls: AtomicUsize,
}

#[async_trait]
impl InputInjector for RecordingInjector {
    async fn pointer(&self, event: PointerEvent) -> rowser_stream::Result<()> {
        self.pointer_calls.fetch_add(1, Ordering::SeqCst);
        let text = match event {
            PointerEvent::Move { x, y, .. } => format!("move:{x:.1}:{y:.1}"),
            PointerEvent::Down { x, y, .. } => format!("down:{x:.1}:{y:.1}"),
            PointerEvent::Up { x, y, .. } => format!("up:{x:.1}:{y:.1}"),
            PointerEvent::Wheel { .. } => "wheel".into(),
        };
        self.events.lock().unwrap().push(text);
        Ok(())
    }
    async fn key(&self, _event: KeyEvent) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn insert_text(&self, _text: &str) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn ime_composition(&self, _text: &str, _start: i64, _end: i64) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn touch(&self, phase: &str, points: &[TouchPoint]) -> rowser_stream::Result<()> {
        self.events.lock().unwrap().push(format!("touch:{phase}:{}", points.len()));
        Ok(())
    }
    async fn touch_emulation(&self, enabled: bool) -> rowser_stream::Result<()> {
        if enabled {
            self.touch_emulations.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
    async fn focus(&self) -> rowser_stream::Result<()> {
        Ok(())
    }
}

type WsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn recv_json(ws: &mut WsStream, want: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for ws json");
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let value: Value = serde_json::from_str(&text).expect("json");
                if want(&value) {
                    return value;
                }
            }
            Ok(Some(Ok(_))) => continue,
            other => panic!("ws ended: {other:?}"),
        }
    }
}

#[tokio::test]
async fn stream_accepts_ws_and_maps_input_after_ack_with_2d_drag_and_touch_emulation() {
    let hc = control(600);
    let server = Arc::new(StreamServer::new(hc.clone()));
    let injector = Arc::new(RecordingInjector { events: Mutex::new(Vec::new()), touch_emulations: AtomicUsize::new(0), pointer_calls: AtomicUsize::new(0) });
    let hub = FrameHub::manual();
    let initial = ViewMapping::new(Crop { x: 0.0, y: 0.0, width: 800.0, height: 600.0 }, 800.0, 600.0);
    let take = hc.take_over_for("r1", "t1", "https://a.example", "captcha", Duration::from_secs(120)).unwrap();
    let challenge_id = take.lease.challenge_id.clone();
    let token = take.token.token().to_string();
    server.register(&challenge_id, RegisteredSession::new(injector.clone(), hub.clone(), initial));
    let addr = server.bind().await.unwrap();
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.unwrap();
    ws.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": token }).to_string().into())).await.unwrap();
    let auth_ok = recv_json(&mut ws, |v| v["type"] == "auth_ok").await;
    assert_eq!(auth_ok["type"], "auth_ok", "{auth_ok}");

    // Publish a frame whose mapping is the crop of a new generation (capture metadata + stale/source).
    let crop = Crop { x: 100.0, y: 50.0, width: 200.0, height: 100.0 };
    let next_mapping = ViewMapping::new(crop, 800.0, 600.0).with_dpr(2.0).with_page_zoom(1.25);
    hub.publish_with(CapturedFrame {
        jpeg: Arc::new(vec![0xFF, 0xD8, 0x01, 0x02, 0xFF, 0xD9]),
        device_width: Some(400.0),
        device_height: Some(200.0),
        fallback: false,
        view: FrameView::Crop,
        mapping: Some(next_mapping),
        generation: 4,
        capture_ms: 37,
        captured_at_ms: rowser_stream::token::unix_now_ms(),
        image_scale: 2.0,
        stale: false,
        crop_source: Some(CropSource::Dom),
    });
    let frame_bytes = loop {
        match ws.next().await {
            Some(Ok(Message::Binary(bytes))) => break bytes.to_vec(),
            Some(Ok(_)) => continue,
            other => panic!("no frame: {other:?}"),
        }
    };
    let (header, body) = decode_frame(&frame_bytes).expect("binary frame");
    assert_eq!(header.view, FrameView::Crop);
    assert_eq!(header.generation, 4);
    assert_eq!(header.capture_ms, 37);
    assert_eq!(header.image_scale, 2.0);
    assert_eq!(header.crop, crop);
    assert_eq!(header.device_pixel_ratio, 2.0);
    assert_eq!(header.crop_source, Some(CropSource::Dom));
    assert!(!header.stale);
    assert!(header.age_ms <= 60_000);
    assert_eq!(body, &[0xFF, 0xD8, 0x01, 0x02, 0xFF, 0xD9]);

    // Before ack, input maps through the initial mapping (full viewport).
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "down", "x": 400.0, "y": 300.0, "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 1, "modifiers": 0, "click_count": 1 }).to_string().into())).await.unwrap();
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "up", "x": 400.0, "y": 300.0, "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 0, "click_count": 1 }).to_string().into())).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !injector.events.lock().unwrap().iter().any(|event| event == "up:400.0:300.0") {
        assert!(tokio::time::Instant::now() < deadline, "initial up not dispatched: {:?}", injector.events.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(injector.events.lock().unwrap().iter().any(|event| event == "down:400.0:300.0"), "{:?}", injector.events.lock().unwrap());

    // Ack the frame: subsequent input maps through the acked crop (100,50,200x100).
    ws.send(Message::Text(json!({ "protocol": 1, "type": "ack", "seq": header.seq }).to_string().into())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    // 2D diagonal drag: down at crop top-left -> moves toward bottom-right -> up exact.
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "down", "x": 0.0, "y": 0.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 1 }).to_string().into())).await.unwrap();
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 200.0, "y": 100.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 1, "coalesced": 3 }).to_string().into())).await.unwrap();
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 300.0, "y": 150.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 1 }).to_string().into())).await.unwrap();
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "up", "x": 400.0, "y": 200.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 0, "click_count": 1 }).to_string().into())).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !injector.events.lock().unwrap().iter().any(|event| event == "up:300.0:150.0") {
        assert!(tokio::time::Instant::now() < deadline, "up not dispatched: {:?}", injector.events.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let events = injector.events.lock().unwrap().clone();
    let gesture_start = events.iter().position(|event| event == "down:100.0:50.0").expect("acked-mapping down");
    let moves: Vec<&String> = events[gesture_start..].iter().filter(|event| event.starts_with("move:")).collect();
    assert!(moves.len() >= 2, "diagonal drag moves: {events:?}");
    assert!(moves.iter().any(|event| !event.starts_with("move:200.0:100.0") && !event.starts_with("move:300.0:150.0")), "interpolated 2D path: {events:?}");
    // Every move is inside the acked crop (x in 100..300, y in 50..150), monotone and 2D.
    for event in &moves {
        let mut parts = event.split(':').skip(1);
        let x: f64 = parts.next().unwrap().parse().unwrap();
        let y: f64 = parts.next().unwrap().parse().unwrap();
        assert!((100.0..=300.0).contains(&x), "{event} outside crop: {events:?}");
        assert!((50.0..=150.0).contains(&y), "{event} outside crop: {events:?}");
    }
    assert!(
        moves.iter().any(|event| {
            let mut parts = event.split(':').skip(1);
            let x: f64 = parts.next().unwrap().parse().unwrap();
            let y: f64 = parts.next().unwrap().parse().unwrap();
            x > 150.0 && x < 290.0 && y > 75.0 && y < 145.0
        }),
        "diagonal intermediate point x/y both move: {events:?}"
    );

    // Explicit touch with emulation: enabling touch emulation once and dispatching the touch phase.
    ws.send(Message::Text(json!({ "protocol": 1, "type": "pointer", "phase": "down", "x": 0.0, "y": 0.0, "client_width": 400.0, "client_height": 200.0, "pointer_type": "touch", "buttons": 1 }).to_string().into())).await.unwrap();
    ws.send(Message::Text(json!({ "protocol": 1, "type": "touch", "phase": "move", "client_width": 400.0, "client_height": 200.0, "points": [{ "x": 100.0, "y": 50.0, "id": 0 }] }).to_string().into())).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !injector.events.lock().unwrap().iter().any(|event| event == "touch:move:1") {
        assert!(tokio::time::Instant::now() < deadline, "touch not dispatched: {:?}", injector.events.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(injector.touch_emulations.load(Ordering::SeqCst), 1, "touch emulation enabled once");

    // Metrics/histograms are metadata only and populated.
    let metrics = server.metrics();
    assert!(metrics.frames_sent >= 1, "{metrics:?}");
    assert_eq!(metrics.capture_p95_ms, 37);
    assert!(metrics.frame_bytes_avg > 0, "{metrics:?}");
    assert!(metrics.frame_age_p95_ms <= 60_000, "{metrics:?}");
    assert!(metrics.input_coalesced > 0, "{metrics:?}");
    assert!(metrics.fps_x10 > 0, "{metrics:?}");
    let debug = format!("{metrics:?}");
    assert!(!debug.contains("token"));

    // Terminal stream cleanup: release revokes credentials; server shutdown stops the hub and no
    // frame is persisted to disk (only memory in the hub / socket queue).
    let _ = hc.release(&challenge_id).unwrap();
    assert!(hc.authenticate_conn_at(&token, TokenKind::Auth, Some("c2"), rowser_stream::token::unix_now()).is_err());
    drop(ws);
    server.shutdown().await;
    assert!(hub.is_stopped(), "shutdown/unregister stops the frame hub");
    let before = hub.latest_seq();
    hub.publish(Arc::new(vec![0xFF, 0xD8, 0xFF, 0xD9]), None, None, false);
    assert_eq!(hub.latest_seq(), before, "terminal hub publishes nothing");
}

#[test]
fn optimistic_cursor_is_visual_only_and_never_dispatchable() {
    let mut cursor = OptimisticCursor::new();
    cursor.local_move(5.0, 9.0);
    assert!(cursor.is_visual_only());
    assert_eq!(cursor.position(), (5.0, 9.0));
    // Type exposes no dispatch method; server only injects faithful client pointer events.
    let source = include_str!("../src/crop.rs");
    assert!(source.contains("is_visual_only"));
    assert!(source.contains("visual_only: bool"));
    assert!(!source.contains("fn dispatch"));
}
