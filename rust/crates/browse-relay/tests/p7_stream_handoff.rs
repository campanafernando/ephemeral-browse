//! Fase 7 (`p7-engine-stress`): streaming transport and handoff-state stress without Chrome.
//!
//! Covers: loopback WS binary frames with latest-only hub + ack window + coalesced/dropped metrics,
//! crop/client mapping and input coalescing into a fake injector, handoff state machine across many
//! sibling leases (token single-use/rotation/renewal/timeout/audit without token), and the
//! `vault_totp` flag rollback OFF→ON→OFF via child processes (the env flag cannot be mutated safely
//! after threads start in edition 2024).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use browse_core::{KeyEvent, PointerEvent};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::coords::{Crop, ViewMapping, interpolate_points, step_point};
use rowser_stream::inject::{InputInjector, TouchPoint};
use rowser_stream::protocol::{FrameHeader, decode_frame, looks_like_jpeg};
use rowser_stream::server::{FrameHub, RegisteredSession, StreamServer};
use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState, StatusEvent};
use rowser_stream::token::{StreamKey, TokenExpect, TokenKind, TokenService};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn control(pause_timeout: Duration) -> Arc<HumanControl> {
    let tokens = Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([17u8; 32]))));
    Arc::new(HumanControl::with_config(tokens, HumanControlConfig { pause_timeout, resume_ttl: Duration::from_secs(120) }))
}

#[derive(Default)]
struct RecordingInjector {
    events: Mutex<Vec<String>>,
}

impl RecordingInjector {
    fn push(&self, event: String) {
        self.events.lock().expect("injector lock").push(event);
    }
    fn snapshot(&self) -> Vec<String> {
        self.events.lock().expect("injector lock").clone()
    }
}

#[async_trait]
impl InputInjector for RecordingInjector {
    async fn pointer(&self, event: PointerEvent) -> rowser_stream::Result<()> {
        let text = match event {
            PointerEvent::Move { x, y, .. } => format!("move:{x:.1},{y:.1}"),
            PointerEvent::Down { x, y, .. } => format!("down:{x:.1},{y:.1}"),
            PointerEvent::Up { x, y, .. } => format!("up:{x:.1},{y:.1}"),
            PointerEvent::Wheel { delta_x, delta_y, .. } => format!("wheel:{delta_x:.1},{delta_y:.1}"),
        };
        self.push(text);
        Ok(())
    }
    async fn key(&self, event: KeyEvent) -> rowser_stream::Result<()> {
        self.push(format!("key:{}:{}", event.key, event.down));
        Ok(())
    }
    async fn insert_text(&self, text: &str) -> rowser_stream::Result<()> {
        self.push(format!("text:{text}"));
        Ok(())
    }
    async fn ime_composition(&self, text: &str, _selection_start: i64, _selection_end: i64) -> rowser_stream::Result<()> {
        self.push(format!("ime:{text}"));
        Ok(())
    }
    async fn touch(&self, phase: &str, points: &[TouchPoint]) -> rowser_stream::Result<()> {
        self.push(format!("touch:{phase}:{}", points.len()));
        Ok(())
    }
    async fn focus(&self) -> rowser_stream::Result<()> {
        self.push("focus".into());
        Ok(())
    }
}

async fn ws_send(ws: &mut Ws, value: Value) {
    ws.send(Message::Text(value.to_string().into())).await.expect("ws send");
}

async fn recv_text(ws: &mut Ws, what: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match tokio::time::timeout(Duration::from_secs(3), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => return serde_json::from_str(&text).expect("json text"),
            Ok(Some(Ok(Message::Binary(_)))) => continue,
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
            Ok(Some(Ok(Message::Close(_)))) => panic!("closed while waiting for {what}"),
            Ok(other) => panic!("waiting for {what}: {other:?}"),
            Err(_) => assert!(Instant::now() < deadline, "timed out waiting for {what}"),
        }
    }
}

async fn recv_frame(ws: &mut Ws, what: &str) -> (FrameHeader, Vec<u8>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match tokio::time::timeout(Duration::from_secs(3), ws.next()).await {
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                let (header, body) = decode_frame(&bytes).expect("frame framing");
                return (header, body.to_vec());
            }
            Ok(Some(Ok(Message::Text(_)))) => continue,
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
            Ok(Some(Ok(Message::Close(_)))) => panic!("closed while waiting for {what}"),
            Ok(other) => panic!("waiting for {what}: {other:?}"),
            Err(_) => assert!(Instant::now() < deadline, "timed out waiting for {what}"),
        }
    }
}

async fn expect_no_frame(ws: &mut Ws, window: Duration) -> Option<(FrameHeader, Vec<u8>)> {
    let deadline = Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                let (header, body) = decode_frame(&bytes).expect("frame framing");
                return Some((header, body.to_vec()));
            }
            Ok(Some(Ok(_))) => continue,
            Ok(other) => panic!("unexpected ws item: {other:?}"),
            Err(_) => return None,
        }
    }
}

fn synthetic_jpeg(tag: u8) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, tag, tag.wrapping_add(1)];
    bytes.extend_from_slice(&[0u8; 32]);
    bytes.extend_from_slice(&[0xFF, 0xD9]);
    bytes
}

fn drain_status(receiver: &mut tokio::sync::broadcast::Receiver<StatusEvent>) -> Vec<StatusEvent> {
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    events
}

/// Loopback WS end-to-end without Chrome: auth_ok with rotating resume ticket, binary frame
/// framing/crop metadata, latest-only + ack-window coalescing/drop metrics, input coalescing into
/// the fake injector, wheel/text/key/ime/touch/focus/ping/release, and zero token/text-canary in
/// audit or status events.
#[tokio::test]
async fn p7_stream_ws_binary_latest_only_ack_coalesce_and_input_coalescing() {
    const TEXT_CANARY: &str = "CANARY-P7-STREAM-TEXT-0d7e";
    let control = control(Duration::from_secs(120));
    let mut status_rx = control.subscribe();
    let begin = control.begin_challenge("raptor-s", "tab-s", "https://app.example", "captcha").expect("begin");
    let injector = Arc::new(RecordingInjector::default());
    let hub = FrameHub::manual();
    let crop = Crop { x: 100.0, y: 50.0, width: 400.0, height: 200.0 };
    let mapping = rowser_stream::coords::ViewMapping::new(crop, 1280.0, 720.0).with_dpr(2.0);
    let server = Arc::new(StreamServer::new(control.clone()));
    server.register(&begin.challenge_id, RegisteredSession::new(injector.clone(), hub.clone(), mapping));
    let take = control.take_over_at(&begin.challenge_id, Duration::from_secs(120), rowser_stream::token::unix_now()).expect("takeover");
    let token = take.token.token().to_string();
    let addr = server.bind().await.expect("server binds loopback");
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    ws_send(&mut ws, json!({"protocol": 1, "type": "auth", "token": token.clone()})).await;
    let auth = recv_text(&mut ws, "auth_ok").await;
    assert_eq!(auth["type"], "auth_ok", "{auth}");
    assert_eq!(auth["state"], "human_active", "{auth}");
    let resume_token = auth["resume_token"].as_str().expect("resume ticket").to_string();
    assert!(resume_token.starts_with("rstr1."), "resume ticket format");
    assert_ne!(resume_token, token, "resume ticket is a fresh credential");
    // Focus is called on auth.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !injector.snapshot().iter().any(|event| event == "focus") {
        assert!(Instant::now() < deadline, "focus was not called");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // First frame: header/mapping/JPEG body; ack it.
    let jpeg1 = synthetic_jpeg(1);
    hub.publish(Arc::new(jpeg1.clone()), Some(800.0), Some(400.0), false);
    let (header, body) = recv_frame(&mut ws, "frame 1").await;
    assert_eq!(header.seq, 1);
    assert_eq!(header.crop, crop);
    assert_eq!(header.viewport_width, 1280.0);
    assert_eq!(header.viewport_height, 720.0);
    assert_eq!(header.device_pixel_ratio, 2.0);
    assert_eq!(header.device_width, Some(800.0));
    assert_eq!(header.device_height, Some(400.0));
    assert!(!header.fallback);
    assert!(looks_like_jpeg(&body));
    assert_eq!(body, jpeg1);
    ws_send(&mut ws, json!({"protocol": 1, "type": "ack", "seq": 1})).await;

    // Burst 2..=20 synchronously (no await lets the forwarder task run between publishes): the
    // latest-only watch delivers only seq 20, which is > 8 past ack 1 and so is dropped by the
    // ack window. Nothing arrives; coalescing/drop counters record the burst.
    for seq in 2..=20u8 {
        hub.publish(Arc::new(synthetic_jpeg(seq)), None, None, true);
    }
    tokio::time::sleep(Duration::from_millis(80)).await;
    let none = expect_no_frame(&mut ws, Duration::from_millis(120)).await;
    assert!(none.is_none(), "frames beyond the ack window must not be forwarded, got {none:?}");
    let metrics = server.metrics();
    assert_eq!(metrics.frames_sent, 1, "only acked frame 1 was accepted into the outbound queue: {metrics:?}");
    assert!(metrics.coalesced_frames >= 18, "burst coalescing/ack window must be counted: {metrics:?}");
    // Ack 20 unblocks the window; a ping/pong round-trip confirms the server processed the ack
    // before the next frame is published, and frame 21 is delivered.
    ws_send(&mut ws, json!({"protocol": 1, "type": "ack", "seq": 20})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "ping"})).await;
    loop {
        let message = recv_text(&mut ws, "pong after ack").await;
        if message["type"] == "pong" {
            break;
        }
    }
    hub.publish(Arc::new(synthetic_jpeg(21)), None, None, true);
    let (header, _body) = recv_frame(&mut ws, "frame 21").await;
    assert_eq!(header.seq, 21);
    assert!(header.fallback);
    ws_send(&mut ws, json!({"protocol": 1, "type": "ack", "seq": 21})).await;

    // Input coalescing: one down, 40 rapid moves, one up. Client coords map into the crop
    // (CSS = 100 + x, 50 + y for a 400x200 display).
    ws_send(&mut ws, json!({"protocol": 1, "type": "pointer", "phase": "down", "x": 20.0, "y": 100.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 1, "modifiers": 0, "click_count": 1, "pointer_type": "mouse"})).await;
    for step in 1..=40u8 {
        let x = 20.0 + f64::from(step) * 9.0;
        ws_send(&mut ws, json!({"protocol": 1, "type": "pointer", "phase": "move", "x": x, "y": 100.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 1, "modifiers": 0, "pointer_type": "mouse"})).await;
    }
    ws_send(&mut ws, json!({"protocol": 1, "type": "pointer", "phase": "up", "x": 390.0, "y": 100.0, "client_width": 400.0, "client_height": 200.0, "button": "left", "buttons": 0, "modifiers": 0, "click_count": 1, "pointer_type": "mouse"})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "pointer", "phase": "wheel", "x": 200.0, "y": 100.0, "delta_x": 3.0, "delta_y": -4.0})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "text", "text": TEXT_CANARY})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "key", "down": true, "key": "Enter", "code": "Enter", "modifiers": 0})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "ime", "text": "compose", "selection_start": 1, "selection_end": 2})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "touch", "phase": "down", "points": [{"x": 10.0, "y": 20.0, "id": 3}]})).await;
    ws_send(&mut ws, json!({"protocol": 1, "type": "ping"})).await;
    let pong = recv_text(&mut ws, "pong").await;
    assert_eq!(pong["type"], "pong", "{pong}");

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let events = injector.snapshot();
        let has_text = events.iter().any(|event| event == &format!("text:{TEXT_CANARY}"));
        let has_touch = events.iter().any(|event| event.starts_with("touch:down:1"));
        let has_ime = events.iter().any(|event| event == "ime:compose");
        let has_key = events.iter().any(|event| event == "key:Enter:true");
        let has_wheel = events.iter().any(|event| event.starts_with("wheel:3.0,-4.0"));
        let has_up = events.iter().any(|event| event.starts_with("up:"));
        if has_text && has_touch && has_ime && has_key && has_wheel && has_up {
            break;
        }
        assert!(Instant::now() < deadline, "missing injector events: {events:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let events = injector.snapshot();
    let down_index = events.iter().position(|event| event.starts_with("down:120.0,150.0")).expect("down mapped into crop CSS");
    let up_index = events.iter().position(|event| event.starts_with("up:490.0,150.0")).expect("up mapped into crop CSS");
    assert!(down_index < up_index, "down before up: {events:?}");
    let drag_moves: Vec<&String> = events[down_index..up_index].iter().filter(|event| event.starts_with("move:")).collect();
    assert!(drag_moves.len() < 40, "rapid moves must be coalesced: {} moves recorded", drag_moves.len());
    assert!(!drag_moves.is_empty(), "the drag path must still advance: {events:?}");
    for event in &events {
        if let Some(rest) = event.strip_prefix("move:").or_else(|| event.strip_prefix("down:")).or_else(|| event.strip_prefix("up:")) {
            let (x, y) = rest.split_once(',').expect("x,y");
            let x: f64 = x.parse().expect("x number");
            let y: f64 = y.parse().expect("y number");
            assert!((100.0..=500.0).contains(&x) && (50.0..=250.0).contains(&y), "pointer escaped the crop: {event}");
        }
    }

    // Release returns the lease to resumed and the agent is allowed again.
    ws_send(&mut ws, json!({"protocol": 1, "type": "release"})).await;
    let deadline = Instant::now() + Duration::from_secs(5);
    while control.state(&begin.challenge_id).expect("state").state != LeaseState::Resumed {
        assert!(Instant::now() < deadline, "release did not resume the lease");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(control.ensure_agent_allowed(&begin.challenge_id).is_ok());

    // Token and typed-text canary never reach audit or status events; token is not in Debug.
    let audit_json = serde_json::to_string(&control.audit()).expect("audit serializes");
    let statuses = drain_status(&mut status_rx);
    let status_json = serde_json::to_string(&statuses).expect("status serializes");
    let token_debug = format!("{take:?}");
    for shown in [&audit_json, &status_json, &token_debug] {
        assert!(!shown.contains("rstr1."), "token leaked: {shown}");
        assert!(!shown.contains(&token), "token leaked: {shown}");
        assert!(!shown.contains(TEXT_CANARY), "typed text leaked: {shown}");
    }
    assert!(statuses.iter().any(|event| event.kind == "status" && event.state == LeaseState::HumanActive));
    assert!(statuses.iter().any(|event| event.state == LeaseState::Resumed));

    drop(ws);
    server.shutdown().await;
}

/// Many sibling leases in one `HumanControl`: 32 siblings pause/resume independently; a token
/// cannot cross scopes and the failed attempt does not spend it; resume tickets rotate; an
/// expired capability is renewed out-of-band without moving the pause deadline (old token
/// superseded); timeout expires exactly once; replay/rate-limit/revoke are typed and audited;
/// no token or key appears in any audit line.
#[tokio::test]
async fn p7_handoff_siblings_lease_token_oob_renewal_timeout_and_audit() {
    let control = control(Duration::from_secs(30));
    let now = 10_000u64;
    let scopes: Vec<_> = (0..32)
        .map(|index| {
            let view =
                control.begin_challenge_at(&format!("raptor-{index}"), &format!("{index:02}"), "https://app.example", "captcha", now).expect("begin sibling");
            (view.challenge_id, format!("raptor-{index}"), format!("{index:02}"))
        })
        .collect();
    let takeovers: Vec<_> =
        scopes.iter().map(|(challenge_id, _, _)| control.take_over_at(challenge_id, Duration::from_secs(10), now).expect("takeover sibling")).collect();
    let token_a = takeovers[0].token.token().to_string();
    let token_b = takeovers[1].token.token().to_string();
    assert!(format!("{:?}", takeovers[0].token).contains("[redacted]"));
    assert!(!format!("{:?}", takeovers[0].token).contains(&token_a));
    // All 32 are paused for the agent; a sibling cannot be used to authorize another.
    for (challenge_id, _, _) in &scopes {
        assert!(control.ensure_agent_allowed(challenge_id).is_err());
        assert_eq!(control.state_at(challenge_id, now).expect("state").state, LeaseState::Paused);
    }
    // Cross-scope token (A's token under B's lease expected scope) is rejected without spending A's jti.
    let mistaken = TokenExpect::new("raptor-1", "01", "https://app.example", &scopes[1].0);
    assert_eq!(control.tokens().verify(&token_a, TokenKind::Auth, &mistaken, now + 1).unwrap_err(), rowser_stream::StreamError::AuthFailed);
    // A authenticates once, receives a rotating resume ticket; replay of the auth token fails.
    let (view_a, resume_a) = control.authenticate_conn_at(&token_a, TokenKind::Auth, Some("conn-a"), now + 1).expect("auth A");
    assert_eq!(view_a.state, LeaseState::HumanActive);
    let resume_a_token = resume_a.token().to_string();
    assert_ne!(resume_a_token, token_a);
    assert!(control.authenticate_conn_at(&token_a, TokenKind::Auth, Some("conn-a"), now + 2).is_err(), "auth token is single-use");
    // A resume ticket replaces the controller and rotates; the old ticket dies on use.
    let (view_a2, resume_a2) = control.authenticate_conn_at(&resume_a_token, TokenKind::Resume, Some("conn-a2"), now + 3).expect("resume A");
    assert_eq!(view_a2.state, LeaseState::HumanActive);
    assert!(!control.is_controller(&scopes[0].0, "conn-a"), "old controller is superseded");
    assert!(control.is_controller(&scopes[0].0, "conn-a2"));
    assert!(control.authenticate_conn_at(&resume_a_token, TokenKind::Resume, Some("conn-x"), now + 4).is_err(), "resume ticket is single-use");
    assert!(resume_a2.token().starts_with("rstr1."));
    // A second auth while another connection controls is refused busy before spending the token —
    // here B's token is untouched while its lease is paused; B still authenticates after A's activity.
    let (view_b, _resume_b) = control.authenticate_conn_at(&token_b, TokenKind::Auth, Some("conn-b"), now + 5).expect("auth B");
    assert_eq!(view_b.state, LeaseState::HumanActive);
    assert_eq!(control.state_at(&scopes[0].0, now + 6).expect("A state").state, LeaseState::HumanActive, "sibling A unaffected by B");
    assert_eq!(control.state_at(&scopes[2].0, now + 6).expect("C state").state, LeaseState::Paused, "sibling C still paused");

    // C: auth capability expires (TTL 10 s at now=10000 -> 10010); renew out-of-band at now+11.
    let c_id = scopes[2].0.clone();
    let old_c = takeovers[2].token.token().to_string();
    assert_eq!(
        control.renew_auth_at(&c_id, Duration::from_secs(10), now + 5).unwrap_err(),
        rowser_stream::StreamError::Busy,
        "unexpired capability cannot be renewed"
    );
    let renewed = control.renew_auth_at(&c_id, Duration::from_secs(10), now + 11).expect("renew C after expiry");
    assert!(renewed.token().starts_with("rstr1."));
    assert_ne!(renewed.token(), old_c);
    assert!(control.authenticate_conn_at(&old_c, TokenKind::Auth, Some("conn-c"), now + 11).is_err(), "superseded capability never authenticates");
    let (view_c, _) = control.authenticate_conn_at(renewed.token(), TokenKind::Auth, Some("conn-c"), now + 12).expect("renewed capability authenticates");
    assert_eq!(view_c.state, LeaseState::HumanActive);

    // Release A and B: siblings C/D remain human-active/paused; agent only allowed on released.
    control.release_at(&scopes[0].0, now + 20).expect("release A");
    control.release_at(&scopes[1].0, now + 20).expect("release B");
    assert!(control.ensure_agent_allowed(&scopes[0].0).is_ok());
    assert!(control.ensure_agent_allowed(&scopes[1].0).is_ok());
    assert_eq!(control.state_at(&scopes[2].0, now + 20).expect("C state").state, LeaseState::HumanActive);
    assert!(control.is_agent_paused(&scopes[3].1, &scopes[3].2, "https://app.example"));

    // D: revoke/fail transitions and rate-limit on failed auth attempts (before the pause deadline).
    let d_id = scopes[3].0.clone();
    let d_token = takeovers[3].token.token().to_string();
    // Mint a wrong-scope token that peeks D's challenge id; six failed verifies fill D's budget
    // (RATE_MAX_ATTEMPTS 5, over-budget on the 6th failure), so even D's good token is rate-limited.
    let wrong_scope = control
        .tokens()
        .issue(TokenKind::Auth, &TokenExpect::new("raptor-3", "03", "https://evil.example", &d_id), Duration::from_secs(60), now)
        .expect("wrong scope token");
    for _ in 0..6 {
        let result = control.authenticate_conn_at(wrong_scope.token(), TokenKind::Auth, Some("conn-bad"), now + 5);
        assert!(result.is_err(), "wrong-scope token must fail");
    }
    let limited = control.authenticate_conn_at(&d_token, TokenKind::Auth, Some("conn-d"), now + 5);
    assert_eq!(limited.unwrap_err(), rowser_stream::StreamError::RateLimited, "over-budget failures are rate-limited");
    control.revoke(&d_id).expect("revoke D");
    assert_eq!(control.state_at(&d_id, now + 5).expect("D state").state, LeaseState::Failed);

    // Pause deadline for C was set at take_over now=10000 + pause_timeout 30 = 10030. Renewal at
    // now+11 did not move it: state still human_active at 10029, expires at 10030 exactly once.
    assert_eq!(control.state_at(&c_id, now + 29).expect("C before deadline").state, LeaseState::HumanActive);
    let expired = control.expire_due_at(now + 30);
    assert!(expired >= 1, "due leases expire on their deadline");
    assert_eq!(control.state_at(&c_id, now + 30).expect("C after deadline").state, LeaseState::Expired);
    assert_eq!(control.expire_due_at(now + 30), 0, "expiry is idempotent once due leases are terminal");

    // Audit lines carry closed metadata only: no tokens, no key material, no text.
    let audit = control.audit();
    let serialized = serde_json::to_string(&audit).expect("audit serializes");
    for token in [token_a.as_str(), token_b.as_str(), old_c.as_str(), renewed.token(), d_token.as_str(), resume_a_token.as_str()] {
        assert!(!serialized.contains(token), "token leaked in audit");
    }
    assert!(!serialized.contains("rstr1."), "token prefix leaked in audit");
    assert!(audit.iter().any(|record| record.event == "resume_auth"));
    assert!(audit.iter().any(|record| record.event == "auth_renewed"));
    assert!(audit.iter().any(|record| record.event == "auth_failed"));
    assert!(audit.iter().any(|record| record.event == "revoke" && record.outcome == "revoked"));
    assert!(audit.iter().all(|record| record.challenge_id.len() < 64 && record.origin == "https://app.example"));
}

/// Synthetic puzzle fixture (drag-slider geometry only, no real captcha image or service): a
/// 2D free drag from the knob to the target, client fraction -> crop CSS mapping under crop +
/// DPR + page zoom, bounded interpolation steps (no teleport) and clamped strays. This is the
/// geometry half of the puzzle matrix; the crop follow/freeze/DPR capture itself is implemented
/// and tested by the `p7-auth-captcha-handoff` lane in its owned files.
#[test]
fn p7_puzzle_geometry_drag_mapping_fixture() {
    // Geometry fixture: viewport 1280x720 SPA-ish; slider track at (100,50,400,200), knob near
    // the left edge and target near the right edge (a 2D drag, not a straight horizontal line).
    let track = Crop { x: 100.0, y: 50.0, width: 400.0, height: 200.0 };
    let display = (track.width, track.height);
    let mapping =
        ViewMapping { crop: track, viewport_width: 1280.0, viewport_height: 720.0, device_pixel_ratio: 2.0, page_zoom: 1.5, page_x: 0.0, page_y: 0.0 };
    let knob_client = (24.0, 100.0);
    let target_client = (376.0, 100.0);
    let path = [knob_client, (90.0, 135.0), (210.0, 80.0), (330.0, 120.0), target_client];

    // Interpolated path: no segment exceeds 16 CSS px; final point is exactly the target.
    let mut sampled: Vec<(f64, f64)> = vec![path[0]];
    for window in path.windows(2) {
        let points = interpolate_points(window[0], window[1], 16.0);
        assert!(!points.is_empty());
        sampled.extend(points);
    }
    for window in sampled.windows(2) {
        let (dx, dy) = (window[1].0 - window[0].0, window[1].1 - window[0].1);
        assert!(dx.hypot(dy) <= 16.0 + 1e-6, "drag teleport {window:?}");
    }
    assert_eq!(*sampled.last().expect("path end"), target_client);

    // Client (crop-display) -> page CSS mapping stays inside the crop and lands within 2 CSS px of
    // the target origin.
    let target_css = mapping.client_to_css(target_client.0, target_client.1, display.0, display.1);
    assert!((target_css.0 - (track.x + track.width - 24.0)).abs() <= 2.0, "{target_css:?}");
    assert!((target_css.1 - (track.y + track.height / 2.0)).abs() <= 2.0, "{target_css:?}");
    for point in &sampled {
        let css = mapping.client_to_css(point.0, point.1, display.0, display.1);
        assert!((track.x..=track.x + track.width).contains(&css.0) && (track.y..=track.y + track.height).contains(&css.1), "outside crop: {css:?}");
    }
    // A stray pointer is clamped to the crop (never drives outside the lease crop).
    assert_eq!(mapping.client_to_css(-500.0, 10_000.0, display.0, display.1), (track.x, track.y + track.height));
    // Inverse mapping is coherent for the synthetic display sizes (mobile 200x100 / desktop 400x200).
    for (client_w, client_h) in [(400.0, 200.0), (200.0, 100.0)] {
        let (cx, cy) = mapping.css_to_client(target_css.0, target_css.1, client_w, client_h);
        let (back_x, back_y) = mapping.client_to_css(cx, cy, client_w, client_h);
        assert!((back_x - target_css.0).abs() < 0.01 && (back_y - target_css.1).abs() < 0.01, "roundtrip {back_x},{back_y}");
    }
    // DPR and page zoom are metadata scale only: device = css * dpr * zoom, and back.
    let scale = mapping.device_pixel_ratio * mapping.page_zoom;
    let device = mapping.css_to_device(100.0, 50.0);
    assert!((device.0 - 100.0 * scale).abs() < 1e-9 && (device.1 - 50.0 * scale).abs() < 1e-9, "{device:?}");
    let back = mapping.device_to_css(device.0, device.1);
    assert!((back.0 - 100.0).abs() < 1e-9 && (back.1 - 50.0).abs() < 1e-9);
    // Single step never overshoots and always converges.
    let mut point = knob_client;
    for _ in 0..64 {
        let next = step_point(point, target_client, 16.0);
        assert!((next.0 - point.0).hypot(next.1 - point.1) <= 16.0 + 1e-9);
        point = next;
        if point == target_client {
            break;
        }
    }
    assert_eq!(point, target_client);
}

// --- vault_totp flag rollback OFF → ON → OFF (child processes) --------------------------------

const PROBE_ENV: &str = "P7_FLAG_PROBE";

fn child_probe(mode: &str) {
    let relay_names: Vec<String> = browse_relay::tools().iter().map(|tool| tool.spec().name).collect();
    let rowse_relay: Vec<String> = browse_relay::rowse_tools().iter().map(|tool| tool.spec().name).collect();
    let page_default: Vec<String> = browse_page::tools().iter().map(|tool| tool.spec().name).collect();
    let page_rowse: Vec<String> = browse_page::rowse_tools().iter().map(|tool| tool.spec().name).collect();
    assert_eq!(rowse_relay.len(), 10, "relay Rowser tool count is stable");
    assert_eq!(page_rowse, vec!["vault_totp".to_string()], "page Rowser surface stays vault_totp only");
    assert!(!page_default.iter().any(|name| name == "vault_totp"), "vault_totp is never in the default page tools");
    assert!(!relay_names.iter().any(|name| name == "vault_totp"), "vault_totp is not a relay tool");
    if mode == "on" {
        assert!(browse_relay::rowse_enabled(), "flag ON enables Rowser tools");
        assert_eq!(relay_names.len(), 16, "6 default + 10 Rowser relay tools");
        for name in
            ["spawn_raptor", "destroy_raptor", "ax_snapshot", "act", "imprint_save", "imprint_clone", "request_flare", "vault_fill", "hunt", "human_control"]
        {
            assert!(relay_names.iter().any(|listed| listed == name), "missing {name}");
        }
    } else {
        assert!(!browse_relay::rowse_enabled(), "flag OFF keeps Rowser tools off");
        assert_eq!(relay_names.len(), 6, "default relay surface is exactly six tools");
        assert!(!relay_names.iter().any(|name| name.starts_with("spawn_") || name == "hunt" || name == "human_control"));
    }
    println!("P7_FLAG_PROBE mode={mode} relay_default={} relay_rowse={} page_rowse={}", relay_names.len(), rowse_relay.len(), page_rowse.len());
}

fn run_probe(envs: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().expect("test binary path");
    let mut command = std::process::Command::new(exe);
    command
        .arg("--exact")
        .arg("p7_vault_totp_flag_off_on_off_rollback")
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(PROBE_ENV, "1")
        .env_remove("OPENCODE_BROWSER_ROWSER_TOOLS")
        .env_remove("ROWSER_TOOLS");
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().expect("re-running test binary");
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "flag probe failed:\n{combined}");
    combined
}

/// Flag rollback OFF → ON → OFF at the real surface-composition code: fresh process sees OFF,
/// flag ON adds exactly the 10 relay Rowser tools plus the 1 page `vault_totp` tool while the
/// default page set stays unchanged, and OFF again restores the six-tool surface.
#[test]
fn p7_vault_totp_flag_off_on_off_rollback() {
    if std::env::var(PROBE_ENV).as_deref() == Ok("1") {
        let mode = if browse_relay::rowse_enabled() { "on" } else { "off" };
        child_probe(mode);
        return;
    }
    let off_before = run_probe(&[]);
    assert!(off_before.contains("P7_FLAG_PROBE mode=off relay_default=6 relay_rowse=10 page_rowse=1"), "{off_before}");
    let on = run_probe(&[("OPENCODE_BROWSER_ROWSER_TOOLS", "1")]);
    assert!(on.contains("P7_FLAG_PROBE mode=on relay_default=16 relay_rowse=10 page_rowse=1"), "{on}");
    // Alias env var also enables, matching rowse_enabled().
    let alias_on = run_probe(&[("ROWSER_TOOLS", "true")]);
    assert!(alias_on.contains("P7_FLAG_PROBE mode=on relay_default=16 relay_rowse=10 page_rowse=1"), "{alias_on}");
    // Rollback: fresh process with no flag is back to the default six tools and no Rowser surface.
    let off_after = run_probe(&[]);
    assert!(off_after.contains("P7_FLAG_PROBE mode=off relay_default=6 relay_rowse=10 page_rowse=1"), "{off_after}");
}
