//! R6-03: the loopback human-stream WS rejects inbound frames/messages over the bounded cap
//! (`MAX_CLIENT_MESSAGE_BYTES`) before auth and after auth, while normal auth/control messages work.
//! No Chrome, no relay; isolated ephemeral loopback port.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{KeyEvent, PointerEvent};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::InputInjector;
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::inject::TouchPoint;
use rowser_stream::server::{FrameHub, MAX_CLIENT_MESSAGE_BYTES, RegisteredSession, StreamServer};
use rowser_stream::state::HumanControl;
use rowser_stream::token::{StreamKey, TokenService};
use serde_json::{Value, json};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

struct RecordingInjector {
    typed: Mutex<Vec<String>>,
    keys: AtomicUsize,
}

impl RecordingInjector {
    fn new() -> Arc<Self> {
        Arc::new(Self { typed: Mutex::new(Vec::new()), keys: AtomicUsize::new(0) })
    }
}

#[async_trait]
impl InputInjector for RecordingInjector {
    async fn pointer(&self, _event: PointerEvent) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn key(&self, _event: KeyEvent) -> rowser_stream::Result<()> {
        self.keys.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    async fn insert_text(&self, text: &str) -> rowser_stream::Result<()> {
        self.typed.lock().unwrap().push(text.to_string());
        Ok(())
    }
    async fn ime_composition(&self, _text: &str, _start: i64, _end: i64) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn touch(&self, _phase: &str, _points: &[TouchPoint]) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn focus(&self) -> rowser_stream::Result<()> {
        Ok(())
    }
}

async fn start_server() -> (Arc<StreamServer>, std::net::SocketAddr, String, Arc<RecordingInjector>) {
    let control = Arc::new(HumanControl::new(Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([31u8; 32]))))));
    let server = Arc::new(StreamServer::new(control.clone()));
    let injector = RecordingInjector::new();
    let mapping = ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0);
    let take = control.take_over_for("r-cap", "t1", "http://origin", "captcha", Duration::from_secs(120)).expect("takeover");
    let challenge_id = take.lease.challenge_id.clone();
    server.register(&challenge_id, RegisteredSession::new(injector.clone(), FrameHub::manual(), mapping));
    let addr = server.bind().await.expect("server binds loopback");
    (server, addr, take.token.token().to_string(), injector)
}

async fn next_text_json<S>(ws: &mut S, until: impl Fn(&Value) -> bool) -> Value
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for expected server text");
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let value: Value = serde_json::from_str(&text).expect("server text JSON");
                if until(&value) {
                    return value;
                }
            }
            Ok(Some(Ok(_))) => continue,
            other => panic!("unexpected server frame while waiting: {other:?}"),
        }
    }
}

/// Reads until the connection is closed/refused, failing if the server accepts the oversized frame.
async fn refusal_code<S>(ws: &mut S) -> Option<String>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut code = None;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for the server to refuse the oversized frame");
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let value: Value = serde_json::from_str(&text).expect("server text JSON");
                match value["type"].as_str() {
                    Some("error") => code = value["code"].as_str().map(str::to_string),
                    Some("auth_ok") | Some("pong") => panic!("oversized client message was accepted: {text}"),
                    _ => {}
                }
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => return code,
            Ok(Some(Ok(_))) => {}
            Err(_) => panic!("timed out waiting for the server to refuse the oversized frame"),
        }
    }
}

async fn send_ignore_result(ws: &mut (impl futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin), message: Message) {
    let _ = tokio::time::timeout(Duration::from_secs(5), ws.send(message)).await;
}

#[tokio::test]
async fn normal_auth_and_control_messages_work_under_the_cap() {
    let (server, addr, token, injector) = start_server().await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    ws.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": token }).to_string().into())).await.expect("send auth");
    let auth_ok = next_text_json(&mut ws, |value| value["type"] == "auth_ok").await;
    assert_eq!(auth_ok["protocol"], 1);

    ws.send(Message::Text(json!({ "protocol": 1, "type": "ping" }).to_string().into())).await.expect("send ping");
    let pong = next_text_json(&mut ws, |value| value["type"] == "pong").await;
    assert_eq!(pong["protocol"], 1);

    ws.send(Message::Text(json!({ "protocol": 1, "type": "key", "down": true, "key": "a", "code": "KeyA", "text": "a" }).to_string().into()))
        .await
        .expect("send key");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while injector.keys.load(Ordering::SeqCst) == 0 {
        assert!(tokio::time::Instant::now() < deadline, "normal key input never reached the injector");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // A large but legitimate paste (64 KiB) stays below the 1 MiB cap and reaches the injector.
    let paste = "y".repeat(64 * 1024);
    ws.send(Message::Text(json!({ "protocol": 1, "type": "text", "text": paste }).to_string().into())).await.expect("send text");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(typed) = injector.typed.lock().unwrap().first() {
            assert_eq!(typed.len(), 64 * 1024);
            assert_eq!(typed, &paste);
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "legitimate under-cap text never reached the injector");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    server.shutdown().await;
}

#[tokio::test]
async fn oversized_auth_frame_is_refused_before_auth_and_server_stays_usable() {
    let (server, addr, token, injector) = start_server().await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    // A valid token plus an unknown pad over the cap would authenticate if parsed (ClientMsg ignores
    // unknown fields), so refusal proves the inbound cap fires before JSON parsing/auth.
    let oversized = json!({
        "protocol": 1,
        "type": "auth",
        "token": token,
        "pad": "x".repeat(MAX_CLIENT_MESSAGE_BYTES + 1024),
    })
    .to_string();
    send_ignore_result(&mut ws, Message::Text(oversized.into())).await;
    let code = refusal_code(&mut ws).await;
    if let Some(code) = code {
        assert_eq!(code, "auth_failed", "unexpected refusal code: {code}");
    }
    assert!(injector.typed.lock().unwrap().is_empty());

    // The refused connection did not consume/auth the lease; a fresh connection with the token still works.
    let (mut ws2, _) = connect_async(format!("ws://{addr}/")).await.expect("second ws connect");
    ws2.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": token }).to_string().into())).await.expect("send auth");
    let auth_ok = next_text_json(&mut ws2, |value| value["type"] == "auth_ok").await;
    assert_eq!(auth_ok["protocol"], 1);
    server.shutdown().await;
}

#[tokio::test]
async fn oversized_control_message_is_refused_and_not_injected() {
    let (server, addr, token, injector) = start_server().await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    ws.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": token }).to_string().into())).await.expect("send auth");
    let _ = next_text_json(&mut ws, |value| value["type"] == "auth_ok").await;

    let oversized = json!({
        "protocol": 1,
        "type": "text",
        "text": "x".repeat(MAX_CLIENT_MESSAGE_BYTES + 1024),
    })
    .to_string();
    send_ignore_result(&mut ws, Message::Text(oversized.into())).await;
    let code = refusal_code(&mut ws).await;
    if let Some(code) = code {
        assert_eq!(code, "bad_request", "unexpected refusal code: {code}");
    }
    assert!(injector.typed.lock().unwrap().is_empty(), "oversized text must never reach the injector");
    server.shutdown().await;
}
