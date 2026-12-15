//! RA-STREAM-07: frame drops on the human-stream WS path are counted in `StreamServer::metrics`
//! (and forwarded status metadata), never silent — and a flooding/slow consumer never blocks input.
//! No Chrome here: a manual `FrameHub` publishes large frames while the client (a) never acks/reads
//! (ack-window + latest-only coalescing), then (b) acks ahead but still never reads (the bounded outbound
//! queue fills behind the stalled socket: queue-full `dropped_frames`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
use tokio::time::Instant;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
struct CountingInjector {
    keys: AtomicU64,
}

#[async_trait]
impl InputInjector for CountingInjector {
    async fn pointer(&self, _event: PointerEvent) -> rowser_stream::Result<()> {
        Ok(())
    }
    async fn key(&self, _event: KeyEvent) -> rowser_stream::Result<()> {
        self.keys.fetch_add(1, Ordering::Relaxed);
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

#[tokio::test]
async fn slow_consumer_drops_are_counted_and_input_keeps_flowing() {
    let control = Arc::new(HumanControl::new(Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([41u8; 32]))))));
    let server = Arc::new(StreamServer::new(control.clone()));
    let injector = Arc::new(CountingInjector::default());
    let hub = FrameHub::manual();
    let mapping = ViewMapping::new(Crop::viewport(1280.0, 720.0), 1280.0, 720.0);
    let take = control.take_over_for("r-drop", "t1", "http://o1", "captcha", Duration::from_secs(120)).expect("takeover");
    let challenge_id = take.lease.challenge_id.clone();
    server.register(&challenge_id, RegisteredSession::new(injector.clone(), hub.clone(), mapping));
    let addr = server.bind().await.expect("server binds loopback");

    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    ws.send(Message::Text(json!({ "protocol": 1, "type": "auth", "token": take.token.token() }).to_string().into())).await.expect("send auth");
    let auth_ok = loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => break serde_json::from_str::<serde_json::Value>(&text).expect("auth_ok JSON"),
            Ok(Some(Ok(_))) => continue,
            other => panic!("waiting for auth_ok: {other:?}"),
        }
    };
    assert_eq!(auth_ok["type"], "auth_ok", "{auth_ok}");
    let (mut ws_tx, _ws_rx) = ws.split();

    // Publisher: a tight loop of large frames into the latest-only hub. The hub itself never blocks.
    let stop = Arc::new(AtomicBool::new(false));
    let jpeg = {
        let mut bytes = vec![0xFF, 0xD8];
        bytes.resize(256 * 1024, 0xAB);
        bytes.extend_from_slice(&[0xFF, 0xD9]);
        Arc::new(bytes)
    };
    let publisher = {
        let hub = hub.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            while !stop.load(Ordering::Relaxed) {
                hub.publish(jpeg.clone(), Some(1280.0), Some(720.0), false);
                tokio::task::yield_now().await;
            }
        })
    };

    // Phase 1: the client never acks and never reads. Frames past the ack window of 8 (and any the hub
    // superseded) are coalesced — counted, observable in the server metrics.
    let deadline = Instant::now() + Duration::from_secs(15);
    while server.metrics().coalesced_frames == 0 {
        assert!(Instant::now() < deadline, "coalescing was never counted: {:?}", server.metrics());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Phase 2: acks run far ahead (the ack window stays open) but the client still never reads, so the
    // bounded outbound queue backs up behind the stalled socket and queue-full drops are counted.
    let deadline = Instant::now() + Duration::from_secs(15);
    while server.metrics().dropped_frames == 0 {
        ws_tx.send(Message::Text(json!({ "protocol": 1, "type": "ack", "seq": 1_000_000_000u64 }).to_string().into())).await.expect("send ack");
        assert!(Instant::now() < deadline, "queue-full frame drops were never counted: {:?}", server.metrics());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Input still flows while frames flood and drop: a key reaches the injector promptly.
    ws_tx
        .send(Message::Text(json!({ "protocol": 1, "type": "key", "down": true, "key": "a", "code": "KeyA", "text": "a" }).to_string().into()))
        .await
        .expect("send key");
    let deadline = Instant::now() + Duration::from_secs(10);
    while injector.keys.load(Ordering::Relaxed) == 0 {
        assert!(Instant::now() < deadline, "input was blocked behind the frame flood");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    stop.store(true, Ordering::Relaxed);
    let _ = tokio::time::timeout(Duration::from_secs(2), publisher).await;

    let metrics = server.metrics();
    assert!(metrics.frames_sent > 0, "frames flowed: {metrics:?}");
    assert!(metrics.coalesced_frames > 0, "the no-ack slow consumer coalesced frames: {metrics:?}");
    assert!(metrics.dropped_frames > 0, "the stalled socket dropped frames, counted: {metrics:?}");

    drop(ws_tx);
    drop(_ws_rx);
    server.shutdown().await;
}
