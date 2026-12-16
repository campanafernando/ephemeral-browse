//! CDP screencast (`Page.startScreencast` + ack + screenshot fallback when Chrome stops painting).
//!
//! Backpressure policy (P0): the event loop never blocks on the consumer and never grows memory behind it.
//! Decoded frames land in a one-slot `watch` (latest only: publishing replaces the slot), a single forwarder task
//! moves them into the subscription's bounded queue ([`SCREENCAST_QUEUE_CAPACITY`]) and counts every frame it
//! skipped as coalesced. At most four frames are ever in flight (slot, forwarder, two queued) however long the
//! consumer pauses. Frame acks go to one dedicated ack task over a bounded queue — no `tokio::spawn` per frame —
//! and base64 payloads over [`BASE64_BLOCKING_THRESHOLD`] decode on the blocking pool instead of a Tokio worker.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use browse_core::{DriverResult, ScreencastFrame, ScreencastOptions, Subscription};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::wire::{Cdp, StreamStats, map_cdp_error};

const FALLBACK_GRACE: Duration = Duration::from_millis(1_500);
const QUIET_GRACE: Duration = Duration::from_millis(400);
const MAX_FALLBACK_WAIT: Duration = Duration::from_secs(3);
const MAX_FALLBACK_BACKOFF: Duration = Duration::from_secs(1);
const MAX_FALLBACK_FRAME_RATE: u32 = 10;
/// Frames the subscription queue holds for a slow consumer, on top of the latest-only slot and the forwarder's
/// in-hand frame. Two is enough to absorb scheduling jitter without retaining a visible backlog of stale frames.
pub const SCREENCAST_QUEUE_CAPACITY: usize = 2;
/// Acks queued for the single ack task. Chrome answers an ack in well under a millisecond locally; 64 absorbs a
/// burst of >1 s at 60 fps before an ack is dropped (and counted) instead of growing memory.
const ACK_QUEUE_CAPACITY: usize = 64;
/// How long one ack may take before the ack task counts it failed and moves on (the socket timeout alone is 30 s).
const ACK_SEND_TIMEOUT: Duration = Duration::from_secs(2);
/// Base64 text longer than this decodes on the blocking pool (~96 KiB of payload). Measured with the ignored
/// `measure_base64_decode` test: at 64 KiB of payload an inline decode beats the spawn round-trip, while a
/// 512 KiB payload takes milliseconds inline — time the shared Tokio workers should not spend when a
/// multi-megabyte screenshot or frame arrives. Typical small screencast frames stay inline.
pub const BASE64_BLOCKING_THRESHOLD: usize = 128 * 1024;

/// Decodes one base64 CDP payload, on the blocking pool when it is large (see [`BASE64_BLOCKING_THRESHOLD`]).
/// The error is display text: callers map it into their own error type.
pub(crate) async fn decode_base64_payload(data: String, stats: &StreamStats) -> Result<Vec<u8>, String> {
    if data.len() > BASE64_BLOCKING_THRESHOLD {
        stats.decode_blocking.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match tokio::task::spawn_blocking(move || base64::engine::general_purpose::STANDARD.decode(&data)).await {
            Ok(Ok(bytes)) => Ok(bytes),
            Ok(Err(error)) => {
                stats.decode_failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Err(error.to_string())
            }
            Err(error) => {
                stats.decode_failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Err(format!("decode task failed: {error}"))
            }
        }
    } else {
        stats.decode_inline.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match base64::engine::general_purpose::STANDARD.decode(&data) {
            Ok(bytes) => Ok(bytes),
            Err(error) => {
                stats.decode_failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Err(error.to_string())
            }
        }
    }
}

/// The latest-only slot: `(sequence, frame)`, `None` until the first frame. The sequence lets the forwarder count
/// exactly how many frames a slow consumer coalesced away.
type Slot = Option<(u64, Arc<ScreencastFrame>)>;

pub(crate) async fn start(cdp: Arc<dyn Cdp>, stats: Arc<StreamStats>, options: ScreencastOptions) -> DriverResult<Subscription<ScreencastFrame>> {
    let mut events = cdp.events();
    cdp.send("Page.startScreencast", json!({ "format": "jpeg", "quality": options.quality, "everyNthFrame": 1 }), None).await.map_err(map_cdp_error)?;
    let (stop_tx, mut stopped) = oneshot::channel::<()>();
    let frame_rate = options.frame_rate;
    let quality = options.quality;

    let (slot_tx, slot_rx) = watch::channel::<Slot>(None);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let (out_tx, out_rx) = mpsc::channel::<ScreencastFrame>(SCREENCAST_QUEUE_CAPACITY);
    let (ack_tx, ack_rx) = mpsc::channel::<Value>(ACK_QUEUE_CAPACITY);

    // The one ack task: drains the bounded ack queue in order, each ack bounded by ACK_SEND_TIMEOUT.
    let ack_task = {
        let ack_cdp = cdp.clone();
        let ack_stats = stats.clone();
        tokio::spawn(async move {
            let mut ack_rx = ack_rx;
            while let Some(session_id) = ack_rx.recv().await {
                let acked = tokio::time::timeout(ACK_SEND_TIMEOUT, ack_cdp.send("Page.screencastFrameAck", json!({ "sessionId": session_id }), None)).await;
                match acked {
                    Ok(Ok(_)) => ack_stats.screencast_ack_sent.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    Ok(Err(_)) | Err(_) => ack_stats.screencast_ack_failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                };
            }
        })
    };

    // The one forwarder: latest slot -> bounded subscription queue. It blocks here (never the event loop) while
    // the consumer is slow; meanwhile the slot keeps only the newest frame, so what it eventually sends is fresh.
    let forward_task = {
        let fwd_stats = stats.clone();
        tokio::spawn(async move {
            let mut slot_rx = slot_rx;
            let mut shutdown_rx = shutdown_rx;
            let mut last_seq = 0u64;
            loop {
                // Wait until the slot holds a frame newer than the last one delivered (or shutdown).
                let (seq, frame) = loop {
                    {
                        let current = slot_rx.borrow_and_update().clone();
                        if let Some((seq, frame)) = current
                            && seq > last_seq
                        {
                            break (seq, frame);
                        }
                    }
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                return;
                            }
                        }
                        changed = slot_rx.changed() => {
                            if changed.is_err() {
                                return;
                            }
                        }
                    }
                };
                let skipped = seq.saturating_sub(last_seq + 1);
                if skipped > 0 {
                    fwd_stats.screencast_coalesced.fetch_add(skipped, std::sync::atomic::Ordering::Relaxed);
                }
                tokio::select! {
                    _ = shutdown_rx.wait_for(|done| *done) => {
                        fwd_stats.screencast_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        return;
                    }
                    sent = out_tx.send((*frame).clone()) => match sent {
                        Ok(()) => {
                            last_seq = seq;
                            fwd_stats.screencast_delivered.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        Err(_) => {
                            fwd_stats.screencast_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            return;
                        }
                    },
                }
            }
        })
    };

    let task_cdp = cdp.clone();
    let task = tokio::spawn(async move {
        let interval = Duration::from_millis(1_000 / frame_rate.clamp(1, MAX_FALLBACK_FRAME_RATE) as u64);
        let mut next_fallback = tokio::time::Instant::now() + FALLBACK_GRACE;
        let mut backoff = interval;
        let mut previous: Option<Arc<Vec<u8>>> = None;
        let mut seq = 0u64;
        loop {
            tokio::select! {
                _ = &mut stopped => break,
                event = events.recv() => match event {
                    Ok(event) if event.method == "Page.screencastFrame" && event.session_id.is_none() => {
                        next_fallback = tokio::time::Instant::now() + QUIET_GRACE;
                        backoff = interval;
                        // Ack first, without spawning: the ack task sends it while this loop decodes below.
                        if let Some(id) = event.params.get("sessionId").cloned()
                            && ack_tx.try_send(id).is_err()
                        {
                            stats.screencast_ack_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        if let Some(frame) = decode_frame(event.params, false, &stats).await {
                            previous = Some(frame.jpeg.clone());
                            publish(&slot_tx, &mut seq, &stats, frame);
                        }
                    }
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(missed)) => {
                        stats.note_lagged(missed);
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                _ = tokio::time::sleep_until(next_fallback) => {
                    let started = tokio::time::Instant::now();
                    let shot = tokio::time::timeout(
                        MAX_FALLBACK_WAIT,
                        task_cdp.send(
                            "Page.captureScreenshot",
                            json!({ "format": "jpeg", "quality": quality, "fromSurface": true, "captureBeyondViewport": false }),
                            None,
                        ),
                    )
                    .await;
                    if let Ok(Ok(shot)) = shot
                        && let Some(frame) = decode_frame(shot, true, &stats).await
                    {
                        let unchanged = previous.as_ref().is_some_and(|prev| **prev == *frame.jpeg);
                        backoff = if unchanged { (backoff * 2).min(MAX_FALLBACK_BACKOFF) } else { interval };
                        previous = Some(frame.jpeg.clone());
                        publish(&slot_tx, &mut seq, &stats, frame);
                    }
                    next_fallback = started + backoff;
                }
            }
        }
        // Shutdown, in order: stop the forwarder first (it may be blocked sending to a paused consumer), stop
        // Chrome's screencast under a short timeout so a dead socket cannot wedge this task, then close the ack
        // queue and join both owned tasks (aborting whichever outlives its grace period).
        let _ = shutdown_tx.send_replace(true);
        let _ = tokio::time::timeout(Duration::from_secs(2), task_cdp.send("Page.stopScreencast", json!({}), None)).await;
        drop(ack_tx);
        drop(slot_tx);
        join_owned(forward_task).await;
        join_owned(ack_task).await;
    });
    let cleanup = Box::new(move || {
        Box::pin(async move {
            let _ = stop_tx.send(());
            let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
        }) as std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
    });
    Ok(Subscription::bounded(out_rx, None, Some(cleanup)))
}

/// Publishes a decoded frame into the latest-only slot, replacing whatever a slow consumer had not taken yet.
fn publish(slot: &watch::Sender<Slot>, seq: &mut u64, stats: &StreamStats, frame: ScreencastFrame) {
    *seq += 1;
    stats.screencast_produced.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    stats.screencast_bytes_produced.fetch_add(frame.jpeg.len() as u64, std::sync::atomic::Ordering::Relaxed);
    let _ = slot.send_replace(Some((*seq, Arc::new(frame))));
}

/// Awaits an owned task briefly, then aborts it: shutdown never waits on a task blocked on a paused consumer.
async fn join_owned(mut task: tokio::task::JoinHandle<()>) {
    if tokio::time::timeout(Duration::from_millis(500), &mut task).await.is_err() {
        task.abort();
    }
}

async fn decode_frame(params: Value, fallback: bool, stats: &StreamStats) -> Option<ScreencastFrame> {
    let device_width = params.pointer("/metadata/deviceWidth").and_then(Value::as_f64);
    let device_height = params.pointer("/metadata/deviceHeight").and_then(Value::as_f64);
    let data_len = params.get("data")?.as_str()?.len();
    // Large payloads move their String into the blocking decode; small ones decode in place from a short clone.
    let data = if data_len > BASE64_BLOCKING_THRESHOLD {
        match params {
            Value::Object(mut map) => match map.remove("data") {
                Some(Value::String(text)) => text,
                _ => return None,
            },
            _ => return None,
        }
    } else {
        params.get("data")?.as_str()?.to_string()
    };
    let jpeg = decode_base64_payload(data, stats).await.ok()?;
    Some(ScreencastFrame { jpeg: Arc::new(jpeg), device_width, device_height, at: Instant::now(), fallback })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::Ordering;

    use async_trait::async_trait;

    use super::*;
    use crate::wire::{CdpError, CdpEvent};

    /// A CDP double that records every command and answers screencast commands instantly.
    struct FakeCdp {
        events: broadcast::Sender<CdpEvent>,
        sent: StdMutex<Vec<String>>,
    }

    impl FakeCdp {
        fn new(capacity: usize) -> Arc<Self> {
            Arc::new(Self { events: broadcast::channel(capacity).0, sent: StdMutex::new(Vec::new()) })
        }

        fn sent(&self) -> Vec<String> {
            self.sent.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl Cdp for FakeCdp {
        async fn send(&self, method: &str, params: Value, _session: Option<&str>) -> Result<Value, CdpError> {
            self.sent.lock().unwrap().push(method.to_string());
            match method {
                "Page.captureScreenshot" => {
                    let jpeg = base64::engine::general_purpose::STANDARD.encode(b"fallback-jpeg-bytes");
                    Ok(json!({ "data": jpeg }))
                }
                _ => Ok(params),
            }
        }

        fn events(&self) -> broadcast::Receiver<CdpEvent> {
            self.events.subscribe()
        }
    }

    fn frame_event(index: u64, payload_len: usize) -> CdpEvent {
        let mut payload = format!("frame-{index}-").into_bytes();
        payload.resize(payload_len.max(payload.len()), b'x');
        let data = base64::engine::general_purpose::STANDARD.encode(&payload);
        CdpEvent { method: "Page.screencastFrame".into(), params: json!({ "data": data, "sessionId": index, "metadata": {} }), session_id: None }
    }

    async fn until<F: FnMut() -> bool>(mut condition: F, what: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while !condition() {
            assert!(tokio::time::Instant::now() < deadline, "timed out waiting for {what}");
            tokio::task::yield_now().await;
        }
    }

    fn stats() -> Arc<StreamStats> {
        Arc::new(StreamStats::default())
    }

    #[tokio::test]
    async fn a_prompt_consumer_gets_every_frame_in_order_and_every_ack() {
        let cdp = FakeCdp::new(64);
        let stats = stats();
        let mut sub = start(cdp.clone(), stats.clone(), ScreencastOptions { frame_rate: 30, quality: 80 }).await.unwrap();
        for index in 0..5u64 {
            cdp.events.send(frame_event(index, 64)).unwrap();
            let frame = tokio::time::timeout(Duration::from_secs(5), sub.recv()).await.unwrap().expect("a frame");
            assert!(String::from_utf8_lossy(&frame.jpeg).starts_with(&format!("frame-{index}-")), "frame {index} in order");
            assert!(!frame.fallback);
        }
        until(|| stats.snapshot().screencast_ack_sent == 5, "all five acks").await;
        let snapshot = stats.snapshot();
        assert_eq!(snapshot.screencast_produced, 5);
        assert_eq!(snapshot.screencast_delivered, 5);
        assert_eq!(snapshot.screencast_coalesced, 0);
        assert_eq!(snapshot.screencast_ack_dropped, 0);
        sub.stop().await;
        assert!(cdp.sent().iter().filter(|m| m.as_str() == "Page.stopScreencast").count() == 1, "stop reaches Chrome once: {:?}", cdp.sent());
    }

    #[tokio::test]
    async fn a_slow_consumer_coalesces_to_the_latest_frame_within_the_bound() {
        let cdp = FakeCdp::new(128);
        let stats = stats();
        let mut sub = start(cdp.clone(), stats.clone(), ScreencastOptions { frame_rate: 60, quality: 80 }).await.unwrap();
        for index in 0..20u64 {
            cdp.events.send(frame_event(index, 64)).unwrap();
        }
        // Nobody reads: the worker publishes all 20 into the slot; the forwarder fills the 2-frame queue, blocks
        // holding one frame, and the slot holds the newest. Memory is bounded by construction, acks still flow.
        until(|| stats.snapshot().screencast_produced == 20, "all 20 frames to be produced").await;
        until(|| stats.snapshot().screencast_ack_sent == 20, "all 20 acks despite the paused consumer").await;
        let mut received: Vec<Vec<u8>> = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while !received.last().is_some_and(|jpeg| String::from_utf8_lossy(jpeg).starts_with("frame-19-")) {
            let frame = tokio::time::timeout(Duration::from_secs(1), sub.recv()).await;
            match frame {
                Ok(Some(frame)) => received.push(frame.jpeg.to_vec()),
                _other => panic!("the latest frame must eventually be delivered after {received:?}"),
            }
            assert!(tokio::time::Instant::now() < deadline, "the latest frame never arrived: {received:?}");
        }
        assert!(received.len() <= 4, "at most queue(2) + forwarder(1) + latest(1) frames are retained: {}", received.len());
        let snapshot = stats.snapshot();
        assert!(snapshot.screencast_coalesced > 0, "skipped frames are counted: {snapshot:?}");
        assert_eq!(snapshot.screencast_dropped, 0, "nothing was dropped on shutdown here: {snapshot:?}");
        sub.stop().await;
    }

    #[tokio::test]
    async fn large_base64_decodes_on_the_blocking_pool_and_small_ones_inline() {
        let cdp = FakeCdp::new(64);
        let stats = stats();
        let mut sub = start(cdp.clone(), stats.clone(), ScreencastOptions { frame_rate: 30, quality: 80 }).await.unwrap();
        cdp.events.send(frame_event(0, 32)).unwrap();
        let small = tokio::time::timeout(Duration::from_secs(5), sub.recv()).await.unwrap().expect("the small frame");
        assert_eq!(small.jpeg.len(), 32);
        cdp.events.send(frame_event(1, 100_000)).unwrap();
        let large = tokio::time::timeout(Duration::from_secs(5), sub.recv()).await.unwrap().expect("the large frame");
        assert_eq!(large.jpeg.len(), 100_000);
        let snapshot = stats.snapshot();
        assert!(snapshot.decode_inline >= 1, "small payload inline: {snapshot:?}");
        assert!(snapshot.decode_blocking >= 1, "large payload on the blocking pool: {snapshot:?}");
        sub.stop().await;
    }

    #[tokio::test]
    async fn stop_ends_the_worker_forwarder_and_ack_tasks() {
        let cdp = FakeCdp::new(64);
        let stats = stats();
        let mut sub = start(cdp.clone(), stats.clone(), ScreencastOptions { frame_rate: 30, quality: 80 }).await.unwrap();
        cdp.events.send(frame_event(0, 64)).unwrap();
        tokio::time::timeout(Duration::from_secs(5), sub.recv()).await.unwrap().expect("one frame before stop");
        tokio::time::timeout(Duration::from_secs(5), sub.stop()).await.expect("stop does not hang");
        assert!(cdp.sent().contains(&"Page.stopScreencast".to_string()), "Chrome was told to stop: {:?}", cdp.sent());
        let produced = stats.snapshot().screencast_produced;
        let _ = cdp.events.send(frame_event(1, 64));
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        assert_eq!(stats.snapshot().screencast_produced, produced, "no zombie worker keeps producing after stop");
    }

    #[tokio::test]
    async fn a_lagged_broadcast_is_counted_and_frames_still_flow() {
        let cdp = FakeCdp::new(4);
        let stats = stats();
        let mut sub = start(cdp.clone(), stats.clone(), ScreencastOptions { frame_rate: 30, quality: 80 }).await.unwrap();
        for index in 0..20u64 {
            cdp.events.send(frame_event(index, 64)).unwrap();
        }
        let frame = tokio::time::timeout(Duration::from_secs(5), sub.recv()).await.unwrap().expect("a frame after the lag");
        assert!(!frame.jpeg.is_empty());
        until(|| stats.snapshot().events_lagged >= 1, "the lag to be counted").await;
        assert!(stats.snapshot().events_lagged_missed >= 16, "missed frames counted: {:?}", stats.snapshot());
        sub.stop().await;
    }

    #[tokio::test]
    async fn the_screencast_queue_capacity_constant_is_small() {
        assert_eq!(SCREENCAST_QUEUE_CAPACITY, 2);
        assert_eq!(BASE64_BLOCKING_THRESHOLD, 128 * 1024);
        assert_eq!(stats().snapshot().screencast_produced, 0);
    }

    /// Manual measurement, not a gate: `cargo test -p browse-cdp --lib measure_base64_decode -- --ignored --nocapture`
    /// Prints inline decode times by payload size, the evidence for `BASE64_BLOCKING_THRESHOLD`.
    #[tokio::test]
    #[ignore = "manual measurement of base64 decode cost"]
    async fn measure_base64_decode() {
        let stats = StreamStats::default();
        for size in [1_000usize, 16 * 1024, 64 * 1024, 512 * 1024, 2 * 1024 * 1024] {
            let data = base64::engine::general_purpose::STANDARD.encode(vec![7u8; size]);
            let started = Instant::now();
            let mut total = 0usize;
            for _ in 0..20 {
                total += base64::engine::general_purpose::STANDARD.decode(&data).unwrap().len();
            }
            let inline = started.elapsed();
            let started = Instant::now();
            for _ in 0..20 {
                total += decode_base64_payload(data.clone(), &stats).await.unwrap().len();
            }
            let routed = started.elapsed();
            eprintln!(
                "payload {size:>8} B (base64 {} B): inline 20x {:?}, routed 20x {:?} (avg {:.1} us vs {:.1} us)",
                data.len(),
                inline,
                routed,
                inline.as_micros() as f64 / 20.0,
                routed.as_micros() as f64 / 20.0
            );
            assert!(total > 0);
        }
        assert_eq!(stats.decode_inline.load(Ordering::Relaxed) + stats.decode_blocking.load(Ordering::Relaxed), 100);
    }
}
