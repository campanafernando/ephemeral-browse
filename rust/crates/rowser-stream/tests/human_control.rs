//! P0/P1 tests: state machine, token security, input fidelity, fake-transport
//! backpressure/reconnect, pointer pump coalescing, disconnect grace, operator arbitration.
//! No Chrome here; the real-browser slider/crop proofs live in `e2e_slider.rs`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{KeyEvent, PointerEvent};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::inject::TouchPoint;
use rowser_stream::protocol::decode_frame;
use rowser_stream::server::{FrameHub, RegisteredSession, StreamServer};
use rowser_stream::state::{HumanControl, HumanControlConfig, LeaseState};
use rowser_stream::token::{StreamKey, TokenExpect, TokenKind, TokenService};
use rowser_stream::{InputInjector, StreamError};
use serde_json::{Value, json};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn control(pause_secs: u64) -> Arc<HumanControl> {
    control_with_grace(pause_secs, None)
}

fn control_with_grace(pause_secs: u64, grace: Option<Duration>) -> Arc<HumanControl> {
    let control = HumanControl::with_config(
        Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes(
            [11u8; 32],
        )))),
        HumanControlConfig {
            pause_timeout: Duration::from_secs(pause_secs),
            resume_ttl: Duration::from_secs(120),
        },
    );
    Arc::new(match grace {
        Some(grace) => control.with_disconnect_grace(grace),
        None => control,
    })
}

#[derive(Debug, Clone, PartialEq)]
enum FakeEvent {
    Pointer {
        phase: String,
        x: f64,
        y: f64,
        button: String,
        modifiers: u8,
    },
    Wheel {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
    },
    Key {
        down: bool,
        key: String,
        code: String,
        text: String,
        modifiers: u8,
    },
    Text(String),
    Ime(String, i64, i64),
    Touch(String, Vec<TouchPoint>),
    Focus,
}

#[derive(Default)]
struct FakeInjector {
    events: Mutex<Vec<FakeEvent>>,
    /// Simulated CDP dispatch cost per pointer event (0 = instant).
    pointer_delay_ms: u64,
}

impl FakeInjector {
    fn snapshot(&self) -> Vec<FakeEvent> {
        self.events.lock().unwrap().clone()
    }

    fn pointer_count(&self) -> usize {
        self.snapshot()
            .iter()
            .filter(|event| matches!(event, FakeEvent::Pointer { .. }))
            .count()
    }
}

#[async_trait]
impl InputInjector for FakeInjector {
    async fn pointer(&self, event: PointerEvent) -> rowser_stream::Result<()> {
        if self.pointer_delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(self.pointer_delay_ms)).await;
        }
        let fake = match event {
            PointerEvent::Move { x, y, modifiers } => FakeEvent::Pointer {
                phase: "move".into(),
                x,
                y,
                button: "none".into(),
                modifiers: modifiers.bits(),
            },
            PointerEvent::Down {
                x,
                y,
                button,
                modifiers,
                ..
            } => FakeEvent::Pointer {
                phase: "down".into(),
                x,
                y,
                button: button.as_str().into(),
                modifiers: modifiers.bits(),
            },
            PointerEvent::Up {
                x,
                y,
                button,
                modifiers,
                ..
            } => FakeEvent::Pointer {
                phase: "up".into(),
                x,
                y,
                button: button.as_str().into(),
                modifiers: modifiers.bits(),
            },
            PointerEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
                ..
            } => FakeEvent::Wheel {
                x,
                y,
                dx: delta_x,
                dy: delta_y,
            },
        };
        self.events.lock().unwrap().push(fake);
        Ok(())
    }
    async fn key(&self, event: KeyEvent) -> rowser_stream::Result<()> {
        self.events.lock().unwrap().push(FakeEvent::Key {
            down: event.down,
            key: event.key,
            code: event.code,
            text: event.text,
            modifiers: event.modifiers.bits(),
        });
        Ok(())
    }
    async fn insert_text(&self, text: &str) -> rowser_stream::Result<()> {
        self.events
            .lock()
            .unwrap()
            .push(FakeEvent::Text(text.to_string()));
        Ok(())
    }
    async fn ime_composition(&self, text: &str, start: i64, end: i64) -> rowser_stream::Result<()> {
        self.events
            .lock()
            .unwrap()
            .push(FakeEvent::Ime(text.to_string(), start, end));
        Ok(())
    }
    async fn touch(&self, phase: &str, points: &[TouchPoint]) -> rowser_stream::Result<()> {
        self.events
            .lock()
            .unwrap()
            .push(FakeEvent::Touch(phase.into(), points.to_vec()));
        Ok(())
    }
    async fn focus(&self) -> rowser_stream::Result<()> {
        self.events.lock().unwrap().push(FakeEvent::Focus);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 1) State machine
// ---------------------------------------------------------------------------

#[tokio::test]
async fn state_machine_takeover_release_and_sibling_isolation() {
    let hc = control(600);
    let mut events = hc.subscribe();

    let a = hc
        .begin_challenge("raptor-a", "tab-1", "http://127.0.0.1:1", "captcha")
        .unwrap();
    assert_eq!(a.state, LeaseState::ChallengeDetected);
    assert!(
        hc.begin_challenge("raptor-a", "tab-1", "http://127.0.0.1:1", "captcha")
            .is_err(),
        "second live lease is busy"
    );

    let take_a = hc
        .take_over(&a.challenge_id, Duration::from_secs(60))
        .unwrap();
    assert_eq!(take_a.lease.state, LeaseState::Paused);
    assert!(hc.is_agent_paused_challenge(&a.challenge_id));
    assert!(hc.ensure_agent_allowed(&a.challenge_id).is_err());

    // Sibling B is untouched by A's pause.
    let b = hc
        .begin_challenge("raptor-b", "tab-9", "http://127.0.0.1:2", "2fa")
        .unwrap();
    assert!(!hc.is_agent_paused("raptor-b", "tab-9", "http://127.0.0.1:2"));
    hc.ensure_agent_allowed(&b.challenge_id).unwrap();

    let (_view, _resume) = hc
        .authenticate(take_a.token.token(), TokenKind::Auth)
        .unwrap();
    assert_eq!(
        hc.state(&a.challenge_id).unwrap().state,
        LeaseState::HumanActive
    );

    // Releasing B (never taken over) must not disturb A; releasing A resumes only A.
    assert_eq!(
        hc.release(&b.challenge_id).unwrap().state,
        LeaseState::Resumed
    );
    assert_eq!(
        hc.state(&a.challenge_id).unwrap().state,
        LeaseState::HumanActive
    );
    assert_eq!(
        hc.release(&a.challenge_id).unwrap().state,
        LeaseState::Resumed
    );
    assert!(!hc.is_agent_paused_challenge(&a.challenge_id));
    hc.ensure_agent_allowed(&a.challenge_id).unwrap();
    assert_eq!(
        hc.release(&a.challenge_id).unwrap_err(),
        StreamError::InvalidTransition
    );

    // Observed event stream for A, in order.
    let mut seen_a: Vec<LeaseState> = Vec::new();
    while let Ok(event) = events.try_recv() {
        if event.challenge_id == a.challenge_id {
            seen_a.push(event.state);
        }
    }
    assert_eq!(
        seen_a,
        vec![
            LeaseState::ChallengeDetected,
            LeaseState::HandoffRequested,
            LeaseState::Paused,
            LeaseState::HumanActive,
            LeaseState::Verifying,
            LeaseState::Resumed,
        ]
    );
    // A new challenge on the same session is allowed after the terminal one.
    assert!(
        hc.begin_challenge("raptor-a", "tab-1", "http://127.0.0.1:1", "captcha")
            .is_ok()
    );
}

#[tokio::test]
async fn timeout_expires_and_revoke_kills_credentials() {
    let hc = control(10);
    // Expiry via the injected clock (no sleeping).
    let a = hc
        .begin_challenge_at("r1", "t1", "http://o1", "captcha", 1000)
        .unwrap();
    let take = hc
        .take_over_at(&a.challenge_id, Duration::from_secs(300), 1000)
        .unwrap();
    assert_eq!(hc.expire_due_at(1011), 1);
    assert_eq!(
        hc.state(&a.challenge_id).unwrap().state,
        LeaseState::Expired
    );
    assert_eq!(
        hc.authenticate_at(take.token.token(), TokenKind::Auth, 1011)
            .unwrap_err(),
        StreamError::Expired
    );
    let audit = serde_json::to_string(&hc.audit()).unwrap();
    assert!(audit.contains("expire"), "{audit}");

    // Revocation: resume ticket dies with the challenge.
    let hc2 = control(600);
    let take2 = hc2
        .take_over_for("r2", "t2", "http://o2", "captcha", Duration::from_secs(60))
        .unwrap();
    let (_v, resume) = hc2
        .authenticate(take2.token.token(), TokenKind::Auth)
        .unwrap();
    hc2.revoke(&take2.lease.challenge_id).unwrap();
    assert_eq!(
        hc2.state(&take2.lease.challenge_id).unwrap().state,
        LeaseState::Failed
    );
    assert!(hc2.authenticate(resume.token(), TokenKind::Resume).is_err());
}

// ---------------------------------------------------------------------------
// 2) Token security through the control boundary
// ---------------------------------------------------------------------------

#[tokio::test]
async fn tokens_single_use_ttl_scope_and_rate_limit() {
    let hc = control(600);
    let take = hc
        .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(60))
        .unwrap();
    let token = take.token.token().to_string();

    // Wrong kind does not spend the jti.
    assert_eq!(
        hc.authenticate(&token, TokenKind::Resume).unwrap_err(),
        StreamError::AuthFailed
    );
    let (_v, resume) = hc.authenticate(&token, TokenKind::Auth).unwrap();
    // Replay of the spent auth token fails.
    assert!(hc.authenticate(&token, TokenKind::Auth).is_err());

    // Resume rotates: use it once, replay fails, the new ticket works.
    let (_v2, resume2) = hc.authenticate(resume.token(), TokenKind::Resume).unwrap();
    assert_ne!(resume.token(), resume2.token());
    assert!(hc.authenticate(resume.token(), TokenKind::Resume).is_err());
    assert!(hc.authenticate(resume2.token(), TokenKind::Resume).is_ok());

    // Scope enforced at verification: a token for scope A never verifies as scope B, and the
    // failed attempt does not spend it.
    let expect_b = TokenExpect::new("rX", "t1", "http://o1", &take.lease.challenge_id);
    let fresh = hc
        .tokens()
        .issue(
            TokenKind::Auth,
            &TokenExpect::new("r1", "t1", "http://o1", &take.lease.challenge_id),
            Duration::from_secs(60),
            5000,
        )
        .unwrap();
    assert!(
        hc.tokens()
            .verify(fresh.token(), TokenKind::Auth, &expect_b, 5000)
            .is_err()
    );
    assert!(
        hc.tokens()
            .verify(
                fresh.token(),
                TokenKind::Auth,
                &TokenExpect::new("r1", "t1", "http://o1", &take.lease.challenge_id),
                5000
            )
            .is_ok()
    );

    // TTL: an auth token presented after its TTL is expired.
    let hc2 = control(600);
    let view = hc2
        .begin_challenge_at("r9", "t9", "http://o9", "captcha", 2000)
        .unwrap();
    let short = hc2
        .take_over_at(&view.challenge_id, Duration::from_secs(5), 2000)
        .unwrap();
    assert_eq!(
        hc2.authenticate_at(short.token.token(), TokenKind::Auth, 2006)
            .unwrap_err(),
        StreamError::Expired
    );

    // Rate limit: repeated failures trip the budget for that challenge.
    let hc3 = control(600);
    let take3 = hc3
        .take_over_for("r3", "t3", "http://o3", "captcha", Duration::from_secs(60))
        .unwrap();
    let mut saw_rate_limited = false;
    for _ in 0..10 {
        if hc3
            .authenticate(take3.token.token(), TokenKind::Resume)
            .unwrap_err()
            == StreamError::RateLimited
        {
            saw_rate_limited = true;
            break;
        }
    }
    assert!(
        saw_rate_limited,
        "repeated failures must trip the rate limiter"
    );
}

// ---------------------------------------------------------------------------
// 4) Fake transport: frames + ack/backpressure + reconnect rotation + input
//    (also covers 3: mapping/interpolation/IME/touch/keyboard/wheel)
// ---------------------------------------------------------------------------

type WsStream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn recv_json(ws: &mut WsStream, what: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let next = tokio::time::timeout_at(deadline, ws.next()).await;
        match next {
            Ok(Some(Ok(Message::Text(text)))) => {
                let value: Value = serde_json::from_str(&text).expect("json text");
                if value["type"] != "frame" {
                    return value;
                }
            }
            Ok(Some(Ok(Message::Binary(_)))) => continue,
            Ok(Some(Ok(_))) => continue,
            other => panic!("waiting for {what}: {other:?}"),
        }
    }
}

async fn recv_any_json(ws: &mut WsStream, what: &str) -> Value {
    recv_json(ws, what).await
}

async fn connect_auth(addr: std::net::SocketAddr, msg: Value) -> (WsStream, Value) {
    let (mut ws, _) = connect_async(format!("ws://{addr}/"))
        .await
        .expect("ws connect");
    ws.send(Message::Text(msg.to_string().into()))
        .await
        .expect("send auth");
    let reply = recv_any_json(&mut ws, "auth reply").await;
    (ws, reply)
}

async fn send_text(ws: &mut WsStream, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

/// Next text JSON message matching `wanted`, skipping frames and status events.
async fn recv_until(ws: &mut WsStream, what: &str, wanted: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for {what}");
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let value: Value = serde_json::from_str(&text).expect("json text");
                if wanted(&value) {
                    return value;
                }
            }
            Ok(Some(Ok(_))) => continue,
            other => panic!("waiting for {what}: {other:?}"),
        }
    }
}

async fn wait_for<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = probe() {
            return value;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn fake_transport_frames_input_reconnect_and_no_secret_in_audit() {
    let hc = control(600);
    let server = Arc::new(StreamServer::new(hc.clone()));
    let injector = Arc::new(FakeInjector::default());
    let hub = FrameHub::manual();
    let mapping = ViewMapping::new(
        Crop {
            x: 100.0,
            y: 50.0,
            width: 800.0,
            height: 600.0,
        },
        1280.0,
        720.0,
    );
    let take = hc
        .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(120))
        .unwrap();
    let challenge_id = take.lease.challenge_id.clone();
    server.register(
        &challenge_id,
        RegisteredSession::new(injector.clone(), hub.clone(), mapping),
    );
    let addr = server.bind().await.unwrap();
    let auth_token = take.token.token().to_string();

    // Cross-scope claim: token A presented with B's claims is rejected and spends nothing.
    let (_ws_bad, bad_reply) = connect_auth(
        addr,
        json!({
            "protocol": 1, "type": "auth", "token": auth_token,
            "raptor_id": "other-raptor", "tab_id": "t1", "origin": "http://o1", "challenge_id": challenge_id,
        }),
    )
    .await;
    assert_eq!(bad_reply["type"], "error", "{bad_reply}");

    let (mut ws, auth_ok) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "auth", "token": auth_token }),
    )
    .await;
    assert_eq!(auth_ok["type"], "auth_ok", "{auth_ok}");
    let resume_token = auth_ok["resume_token"].as_str().unwrap().to_string();
    assert_eq!(
        hc.state(&challenge_id).unwrap().state,
        LeaseState::HumanActive
    );

    // Frames: publish three, client must see monotonic seqs and valid framing; ack each.
    let jpeg = Arc::new(vec![0xFF, 0xD8, 0x10, 0x20, 0xFF, 0xD9]);
    let mut last_seq = 0u64;
    for _ in 0..3 {
        hub.publish(jpeg.clone(), Some(1280.0), Some(720.0), false);
        let frame = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match ws.next().await {
                    Some(Ok(Message::Binary(bytes))) => break bytes.to_vec(),
                    Some(Ok(_)) => continue,
                    other => panic!("no frame: {other:?}"),
                }
            }
        })
        .await
        .expect("frame within timeout");
        let (header, body) = decode_frame(&frame).unwrap();
        assert!(
            header.seq > last_seq,
            "seq monotonic: {} > {last_seq}",
            header.seq
        );
        assert_eq!(header.crop.x, 100.0);
        assert_eq!(body, &jpeg[..]);
        last_seq = header.seq;
        ws.send(Message::Text(
            json!({ "protocol": 1, "type": "ack", "seq": header.seq })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    }

    // Input: pointer drag across the crop-relative display. Server maps client (0..800,0..600)
    // onto crop (100,50,800x600), interpolates the coarse jump, carries button+shift.
    send_text(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "down", "x": 0.0, "y": 0.0,
                 "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 1,
                 "modifiers": 8, "click_count": 1, "pointer_type": "mouse" }),
    )
    .await;
    send_text(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 600.0, "y": 300.0,
                 "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 1,
                 "modifiers": 8, "pointer_type": "mouse" }),
    )
    .await;
    send_text(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "up", "x": 600.0, "y": 300.0,
                 "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 0,
                 "modifiers": 8, "click_count": 1, "pointer_type": "mouse" }),
    )
    .await;
    send_text(&mut ws, json!({ "protocol": 1, "type": "pointer", "phase": "wheel", "x": 10.0, "y": 10.0,
                 "client_width": 800.0, "client_height": 600.0, "delta_x": 0.0, "delta_y": -240.0 }))
    .await;
    send_text(&mut ws, json!({ "protocol": 1, "type": "key", "down": true, "key": "a", "code": "KeyA", "text": "a", "modifiers": 0 })).await;
    send_text(&mut ws, json!({ "protocol": 1, "type": "key", "down": false, "key": "a", "code": "KeyA", "text": "", "modifiers": 0 })).await;
    send_text(
        &mut ws,
        json!({ "protocol": 1, "type": "text", "text": "SENTINEL-TYPED-SECRET" }),
    )
    .await;
    send_text(&mut ws, json!({ "protocol": 1, "type": "ime", "text": "かな", "selection_start": 2, "selection_end": 2 })).await;
    send_text(&mut ws, json!({ "protocol": 1, "type": "touch", "phase": "move", "client_width": 800.0, "client_height": 600.0,
                 "points": [{ "x": 100.0, "y": 100.0, "id": 0 }, { "x": 200.0, "y": 100.0, "id": 1 }] }))
    .await;
    send_text(&mut ws, json!({ "protocol": 1, "type": "focus" })).await;

    // Wait until the server has injected the drag tail (interpolated moves take ~10ms each).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let events = injector.snapshot();
        let has_up = events
            .iter()
            .any(|e| matches!(e, FakeEvent::Pointer { phase, .. } if phase == "up"));
        let has_focus = events.iter().any(|e| matches!(e, FakeEvent::Focus));
        if has_up && has_focus {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "input injection stalled: {events:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let events = injector.snapshot();
    let down = events
        .iter()
        .find(|e| matches!(e, FakeEvent::Pointer { phase, .. } if phase == "down"))
        .expect("pointer down");
    assert_eq!(
        *down,
        FakeEvent::Pointer {
            phase: "down".into(),
            x: 100.0,
            y: 50.0,
            button: "left".into(),
            modifiers: 8
        },
        "crop-mapped down with button+shift: {down:?}"
    );
    let moves: Vec<&FakeEvent> = events
        .iter()
        .filter(|e| matches!(e, FakeEvent::Pointer { phase, .. } if phase == "move"))
        .collect();
    assert!(
        moves.len() >= 12,
        "one coarse client move interpolates to many: {}",
        moves.len()
    );
    let up = events
        .iter()
        .rev()
        .find(|e| matches!(e, FakeEvent::Pointer { phase, .. } if phase == "up"))
        .unwrap();
    assert!(
        matches!(
            up,
            FakeEvent::Pointer {
                x: 700.0,
                y: 350.0,
                ..
            }
        ),
        "crop-mapped up: {up:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, FakeEvent::Wheel { dy: -240.0, .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, FakeEvent::Key { down: true, key, .. } if key == "a"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, FakeEvent::Text(t) if t == "SENTINEL-TYPED-SECRET"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, FakeEvent::Ime(t, 2, 2) if t == "かな"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, FakeEvent::Touch(p, pts) if p == "move" && pts.len() == 2)),
        "pinch touch with two points"
    );

    // Audit/events/errors contain neither the typed sentinel nor any credential.
    let audit_json = serde_json::to_string(&hc.audit()).unwrap();
    assert!(!audit_json.contains("SENTINEL"), "{audit_json}");
    assert!(!audit_json.contains(&auth_token), "{audit_json}");
    assert!(!audit_json.contains(&resume_token), "{audit_json}");
    assert!(!format!("{:?}", StreamError::AuthFailed).contains("SENTINEL"));
    assert_eq!(
        format!("{}", StreamError::AuthFailed),
        "human control request refused"
    );

    // Reconnect with the rotating resume ticket; the old ticket is spent.
    drop(ws);
    let (ws2, auth2) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "resume", "token": resume_token }),
    )
    .await;
    assert_eq!(auth2["type"], "auth_ok", "{auth2}");
    let resume2 = auth2["resume_token"].as_str().unwrap().to_string();
    assert_ne!(resume2, resume_token);
    let (_ws3, replay) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "resume", "token": resume_token }),
    )
    .await;
    assert_eq!(replay["type"], "error", "{replay}");

    // Release over the control plane: this connection sees the status, credentials die.
    let mut events_rx = hc.subscribe();
    hc.release(&challenge_id).unwrap();
    let saw_resumed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match events_rx.recv().await {
                Ok(ev) if ev.challenge_id == challenge_id && ev.state == LeaseState::Resumed => {
                    break true;
                }
                Ok(_) => continue,
                Err(_) => break false,
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(saw_resumed);
    let (_ws4, after_release) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "resume", "token": resume2 }),
    )
    .await;
    assert_eq!(after_release["type"], "error", "{after_release}");

    drop(ws2);
    server.shutdown().await;
}

// ---------------------------------------------------------------------------
// P1: pointer pump (coalescing, up not stuck behind the queue)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn pointer_moves_coalesce_and_up_is_not_stuck_behind_queue() {
    let hc = control(600);
    let server = Arc::new(StreamServer::new(hc.clone()));
    let injector = Arc::new(FakeInjector {
        pointer_delay_ms: 5,
        ..Default::default()
    });
    let hub = FrameHub::manual();
    let mapping = ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0);
    let take = hc
        .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(120))
        .unwrap();
    server.register(
        &take.lease.challenge_id,
        RegisteredSession::new(injector.clone(), hub, mapping),
    );
    let addr = server.bind().await.unwrap();
    let (mut ws, ok) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "auth", "token": take.token.token() }),
    )
    .await;
    assert_eq!(ok["type"], "auth_ok", "{ok}");

    send_text(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "down", "x": 0.0, "y": 100.0,
                 "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 1,
                 "modifiers": 0, "click_count": 1 }),
    )
    .await;
    let started = tokio::time::Instant::now();
    for i in 1..=100 {
        send_text(
            &mut ws,
            json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": i as f64 * 4.0, "y": 100.0,
                     "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 1,
                     "modifiers": 0 }),
        )
        .await;
    }
    send_text(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "up", "x": 400.0, "y": 100.0,
                 "client_width": 800.0, "client_height": 600.0, "button": "left", "buttons": 0,
                 "modifiers": 0, "click_count": 1 }),
    )
    .await;
    wait_for("the injected pointerup", || {
        injector
            .snapshot()
            .iter()
            .rev()
            .find(|event| matches!(event, FakeEvent::Pointer { phase, .. } if phase == "up"))
            .cloned()
    })
    .await;
    let elapsed = started.elapsed();
    let moves = injector
        .snapshot()
        .iter()
        .filter(|event| matches!(event, FakeEvent::Pointer { phase, .. } if phase == "move"))
        .count();
    assert!(
        moves <= 40,
        "100 queued client moves must coalesce (got {moves})"
    );
    assert!(
        moves >= 8,
        "continuity survives coalescing: {moves} interpolated moves"
    );
    assert!(
        elapsed < Duration::from_millis(900),
        "pointerup waited for the whole queue: {elapsed:?}"
    );
    let last_up = injector
        .snapshot()
        .into_iter()
        .rev()
        .find(|event| matches!(event, FakeEvent::Pointer { phase, .. } if phase == "up"))
        .unwrap();
    assert!(
        matches!(
            last_up,
            FakeEvent::Pointer {
                x: 400.0,
                y: 100.0,
                ..
            }
        ),
        "up lands exactly on the final point: {last_up:?}"
    );

    drop(ws);
    server.shutdown().await;
}

// ---------------------------------------------------------------------------
// P1: disconnect grace (resume keeps the lease; no resume -> human_disconnected)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn disconnect_grace_resume_or_human_disconnected_fallback() {
    let hc = control_with_grace(600, Some(Duration::from_millis(200)));
    let sibling = hc
        .take_over_for(
            "raptor-b",
            "tab-b",
            "http://ob",
            "captcha",
            Duration::from_secs(60),
        )
        .unwrap();
    let sibling_id = sibling.lease.challenge_id.clone();
    let (_sibling_view, _sibling_resume) = hc
        .authenticate_conn(sibling.token.token(), TokenKind::Auth, "conn-b")
        .unwrap();
    let take = hc
        .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(60))
        .unwrap();
    let challenge_id = take.lease.challenge_id.clone();
    let (_view, resume) = hc
        .authenticate_conn(take.token.token(), TokenKind::Auth, "conn-1")
        .unwrap();

    // Controller drops without release: still human_active inside the grace.
    let now = rowser_stream::token::unix_now();
    assert!(
        hc.note_disconnected_at_ms(&challenge_id, "conn-1", rowser_stream::token::unix_now_ms())
            .is_some()
    );
    assert!(
        hc.note_disconnected_at_ms(&challenge_id, "conn-1", rowser_stream::token::unix_now_ms())
            .is_none(),
        "grace is idempotent"
    );
    assert_eq!(hc.expire_due_at(now), 0, "200ms grace not elapsed yet");
    assert_eq!(
        hc.state(&challenge_id).unwrap().state,
        LeaseState::HumanActive
    );

    // Resume inside the grace: same lease, no new auth token, ticket rotated.
    let (_view2, resume2) = hc
        .authenticate_conn_at(resume.token(), TokenKind::Resume, Some("conn-2"), now)
        .unwrap();
    assert_ne!(resume.token(), resume2.token());
    assert_eq!(
        hc.state(&challenge_id).unwrap().state,
        LeaseState::HumanActive
    );
    assert_eq!(
        hc.expire_due_at(now + 2),
        0,
        "resumed lease no longer expires"
    );

    // Disconnect again, no resume: after the grace the lease fails with the fallback outcome.
    let mut events = hc.subscribe();
    assert!(
        hc.note_disconnected_at_ms(&challenge_id, "conn-2", rowser_stream::token::unix_now_ms())
            .is_some()
    );
    assert_eq!(hc.expire_due_at(now + 2), 1);
    let view = hc.state(&challenge_id).unwrap();
    assert_eq!(view.state, LeaseState::Failed);
    assert_eq!(view.outcome.as_deref(), Some("human_disconnected"));
    let mut outcomes = Vec::new();
    while let Ok(event) = events.try_recv() {
        if event.challenge_id == challenge_id {
            outcomes.push((event.state, event.outcome));
        }
    }
    assert!(
        outcomes.contains(&(LeaseState::Failed, Some("human_disconnected".into()))),
        "{outcomes:?}"
    );

    // Credentials are dead and the sibling keeps running.
    assert_eq!(
        hc.authenticate_conn_at(resume2.token(), TokenKind::Resume, Some("conn-3"), now)
            .unwrap_err(),
        StreamError::Revoked
    );
    assert_eq!(
        hc.state(&sibling_id).unwrap().state,
        LeaseState::HumanActive
    );

    // Audit carries metadata only.
    let audit = serde_json::to_string(&hc.audit()).unwrap();
    assert!(audit.contains("human_disconnected"), "{audit}");
    assert!(!audit.contains(resume.token()), "{audit}");
    assert!(!audit.contains(resume2.token()), "{audit}");
    assert!(!audit.contains(take.token.token()), "{audit}");
}

// ---------------------------------------------------------------------------
// P1: multi-operator arbitration (busy, resume replaces, takeover after release)
// ---------------------------------------------------------------------------

struct OperatorSetup {
    hc: Arc<HumanControl>,
    server: Arc<StreamServer>,
    injector: Arc<FakeInjector>,
    addr: std::net::SocketAddr,
    challenge_id: String,
    auth_token: String,
}

async fn operator_setup() -> OperatorSetup {
    let hc = control(600);
    let server = Arc::new(StreamServer::new(hc.clone()));
    let injector = Arc::new(FakeInjector::default());
    let mapping = ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0);
    let take = hc
        .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(120))
        .unwrap();
    server.register(
        &take.lease.challenge_id,
        RegisteredSession::new(injector.clone(), FrameHub::manual(), mapping),
    );
    let addr = server.bind().await.unwrap();
    OperatorSetup {
        hc,
        server,
        injector,
        addr,
        challenge_id: take.lease.challenge_id,
        auth_token: take.token.token().to_string(),
    }
}

#[tokio::test]
async fn second_operator_is_busy_and_resume_replaces_controller() {
    let setup = operator_setup().await;
    let expect = TokenExpect::new("r1", "t1", "http://o1", &setup.challenge_id);

    let (mut ws_a, ok_a) = connect_auth(
        setup.addr,
        json!({ "protocol": 1, "type": "auth", "token": setup.auth_token }),
    )
    .await;
    assert_eq!(ok_a["type"], "auth_ok", "{ok_a}");
    let resume_a = ok_a["resume_token"].as_str().unwrap().to_string();

    // A second operator with a fresh, valid auth token: refused busy, token stays unspent.
    let second = setup
        .hc
        .tokens()
        .issue(
            TokenKind::Auth,
            &expect,
            Duration::from_secs(60),
            rowser_stream::token::unix_now(),
        )
        .expect("mint second auth token");
    let (_ws_b, busy) = connect_auth(
        setup.addr,
        json!({ "protocol": 1, "type": "auth", "token": second.token() }),
    )
    .await;
    assert_eq!(busy["type"], "error", "{busy}");
    assert_eq!(busy["code"], "busy");
    let (_ws_b2, busy_again) = connect_auth(
        setup.addr,
        json!({ "protocol": 1, "type": "auth", "token": second.token() }),
    )
    .await;
    assert_eq!(
        busy_again["code"], "busy",
        "refused before spending the jti: {busy_again}"
    );

    // A still drives.
    let before = setup.injector.pointer_count();
    send_text(
        &mut ws_a,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 100.0, "y": 100.0,
                 "client_width": 800.0, "client_height": 600.0, "modifiers": 0 }),
    )
    .await;
    wait_for("A's move", || {
        (setup.injector.pointer_count() > before).then_some(())
    })
    .await;

    // Resume replaces the controller explicitly; the old connection is told and stops.
    let (mut ws_e, ok_e) = connect_auth(
        setup.addr,
        json!({ "protocol": 1, "type": "resume", "token": resume_a }),
    )
    .await;
    assert_eq!(ok_e["type"], "auth_ok", "{ok_e}");
    send_text(
        &mut ws_a,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 200.0, "y": 100.0,
                 "client_width": 800.0, "client_height": 600.0, "modifiers": 0 }),
    )
    .await;
    let substituted = recv_until(&mut ws_a, "substituted", |value| value["type"] == "error").await;
    assert_eq!(substituted["code"], "substituted");
    let before = setup.injector.pointer_count();
    send_text(
        &mut ws_e,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 300.0, "y": 100.0,
                 "client_width": 800.0, "client_height": 600.0, "modifiers": 0 }),
    )
    .await;
    wait_for("the new controller's move", || {
        (setup.injector.pointer_count() > before).then_some(())
    })
    .await;

    // Release ends the controller; a new challenge/takeover/auth works afterwards.
    send_text(&mut ws_e, json!({ "protocol": 1, "type": "release" })).await;
    wait_for("resume after release", || {
        (setup.hc.state(&setup.challenge_id).ok()?.state == LeaseState::Resumed).then_some(())
    })
    .await;
    let next = setup
        .hc
        .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(60))
        .unwrap();
    setup.server.register(
        &next.lease.challenge_id,
        RegisteredSession::new(
            setup.injector.clone(),
            FrameHub::manual(),
            ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0),
        ),
    );
    let (mut ws_f, ok_f) = connect_auth(
        setup.addr,
        json!({ "protocol": 1, "type": "auth", "token": next.token.token() }),
    )
    .await;
    assert_eq!(ok_f["type"], "auth_ok", "{ok_f}");
    send_text(&mut ws_f, json!({ "protocol": 1, "type": "release" })).await;
    drop(ws_f);
    drop(ws_a);
    setup.server.shutdown().await;
}

// ---------------------------------------------------------------------------
// P1: dropped controller -> grace -> human_disconnected, sibling unaffected
// ---------------------------------------------------------------------------

#[tokio::test]
async fn dropped_controller_gets_grace_then_human_disconnected_fallback() {
    let hc = control_with_grace(600, Some(Duration::from_millis(300)));
    let server = Arc::new(StreamServer::new(hc.clone()));
    let injector_a = Arc::new(FakeInjector::default());
    let injector_b = Arc::new(FakeInjector::default());
    let mapping = ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0);
    let take_a = hc
        .take_over_for(
            "raptor-a",
            "tab-a",
            "http://oa",
            "captcha",
            Duration::from_secs(120),
        )
        .unwrap();
    let take_b = hc
        .take_over_for(
            "raptor-b",
            "tab-b",
            "http://ob",
            "captcha",
            Duration::from_secs(120),
        )
        .unwrap();
    let id_a = take_a.lease.challenge_id.clone();
    let id_b = take_b.lease.challenge_id.clone();
    server.register(
        &id_a,
        RegisteredSession::new(injector_a, FrameHub::manual(), mapping),
    );
    server.register(
        &id_b,
        RegisteredSession::new(injector_b.clone(), FrameHub::manual(), mapping),
    );
    let addr = server.bind().await.unwrap();
    let (ws_a, ok_a) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "auth", "token": take_a.token.token() }),
    )
    .await;
    assert_eq!(ok_a["type"], "auth_ok", "{ok_a}");
    let resume_a = ok_a["resume_token"].as_str().unwrap().to_string();
    let (mut ws_b, ok_b) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "auth", "token": take_b.token.token() }),
    )
    .await;
    assert_eq!(ok_b["type"], "auth_ok", "{ok_b}");

    let mut events = hc.subscribe();
    drop(ws_a);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        hc.state(&id_a).unwrap().state,
        LeaseState::HumanActive,
        "still reconnectable inside the grace"
    );
    let failed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match events.recv().await {
                Ok(event) if event.challenge_id == id_a && event.state == LeaseState::Failed => {
                    break event;
                }
                Ok(_) => continue,
                Err(_) => panic!("event channel closed"),
            }
        }
    })
    .await
    .expect("grace expiry event");
    assert_eq!(failed.outcome.as_deref(), Some("human_disconnected"));
    let view = hc.state(&id_a).unwrap();
    assert_eq!(view.state, LeaseState::Failed);
    assert_eq!(view.outcome.as_deref(), Some("human_disconnected"));

    // Sibling keeps its lease and its input.
    assert_eq!(hc.state(&id_b).unwrap().state, LeaseState::HumanActive);
    let before = injector_b.pointer_count();
    send_text(
        &mut ws_b,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": 50.0, "y": 50.0,
                 "client_width": 800.0, "client_height": 600.0, "modifiers": 0 }),
    )
    .await;
    wait_for("sibling input", || {
        (injector_b.pointer_count() > before).then_some(())
    })
    .await;

    // The stale resume ticket cannot resurrect the failed lease, and the session is free
    // again for a new challenge after the fallback.
    let (_ws, reply) = connect_auth(
        addr,
        json!({ "protocol": 1, "type": "resume", "token": resume_a }),
    )
    .await;
    assert_eq!(reply["type"], "error", "{reply}");
    assert!(
        hc.begin_challenge("raptor-a", "tab-a", "http://oa", "captcha")
            .is_ok(),
        "a terminal lease does not block a new challenge"
    );

    // Audit metadata only.
    let audit = serde_json::to_string(&hc.audit()).unwrap();
    assert!(audit.contains("human_disconnected"), "{audit}");
    assert!(!audit.contains(&resume_a), "{audit}");

    drop(ws_b);
    server.shutdown().await;
}
