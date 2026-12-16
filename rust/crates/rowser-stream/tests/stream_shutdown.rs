//! B2: `StreamServer::shutdown` no longer leaves accepted WS connections detached. An open
//! connection (authenticated or still waiting for its first frame) is closed with `1001 going
//! away`, shutdown returns instead of hanging, and the listener stops accepting.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{KeyEvent, PointerEvent};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::InputInjector;
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::inject::TouchPoint;
use rowser_stream::server::{FrameHub, RegisteredSession, StreamServer};
use rowser_stream::state::HumanControl;
use rowser_stream::token::{StreamKey, TokenService};
use serde_json::json;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

struct NullInjector;

#[async_trait]
impl InputInjector for NullInjector {
    async fn pointer(&self, _event: PointerEvent) -> rowser_stream::Result<()> {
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
    async fn touch(&self, _phase: &str, _points: &[TouchPoint]) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn focus(&self) -> rowser_stream::Result<()> {
        Ok(())
    }
}

/// Reads the next meaningful WS message, bounded by `secs`.
async fn next_message<S>(ws: &mut S, secs: u64) -> Option<Message>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    tokio::time::timeout(Duration::from_secs(secs), ws.next()).await.ok().flatten().and_then(Result::ok)
}

#[tokio::test]
async fn shutdown_closes_open_connections_and_returns() {
    let control = Arc::new(HumanControl::new(Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([23u8; 32]))))));
    let server = Arc::new(StreamServer::new(control.clone()));
    let take = control.take_over_for("r-shutdown", "t1", "http://o1", "captcha", Duration::from_secs(120)).expect("takeover");
    let challenge_id = take.lease.challenge_id.clone();
    let mapping = ViewMapping::new(Crop::viewport(800.0, 600.0), 800.0, 600.0);
    server.register(&challenge_id, RegisteredSession::new(Arc::new(NullInjector), FrameHub::manual(), mapping));
    let addr = server.bind().await.expect("server binds loopback");

    // Connection 1: authenticated and idle (the human is attached, doing nothing).
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    ws.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": take.token.token() }).to_string().into())).await.expect("send auth");
    loop {
        match next_message(&mut ws, 5).await {
            Some(Message::Text(text)) if text.contains("auth_ok") => break,
            Some(_) => continue,
            None => panic!("no auth_ok"),
        }
    }

    // Connection 2: accepted, still waiting for its first (auth) frame.
    let (mut ws_raw, _) = connect_async(format!("ws://{addr}/")).await.expect("raw ws connect");

    // Both are open: shutdown must still finish, and it must not wait for a client close.
    tokio::time::timeout(Duration::from_secs(10), server.shutdown()).await.expect("shutdown returns with open WS connections");

    // Clients observe the server's going-away close (1001), not a silent drop.
    for ws in [&mut ws, &mut ws_raw] {
        match next_message(ws, 5).await {
            Some(Message::Close(Some(frame))) => assert_eq!(frame.code, CloseCode::Away, "{frame}"),
            other => panic!("expected close 1001, got {other:?}"),
        }
    }

    // The listener is gone: nothing new is accepted after shutdown.
    let refused = tokio::time::timeout(Duration::from_secs(5), connect_async(format!("ws://{addr}/"))).await;
    assert!(matches!(refused, Ok(Err(_))), "connect after shutdown must fail: {refused:?}");
}
