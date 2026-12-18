//! Loopback WebSocket transport (internal detail behind `take_over`/`release`).
//!
//! One WS connection per human session: the first frame is the capability `auth` (or rotating
//! `resume`), then binary JPEG frames (`[u32 len][header JSON][jpeg]`, monotonic seq, latest-only
//! hub with an ack window for drop-not-block backpressure) flow server→client and faithful input
//! JSON flows client→server into CDP. Reconnection is a new WS with the resume ticket; the frame
//! hub and its sequence survive disconnects.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use browse_core::{Modifiers, MouseButton, PointerEvent, ScreencastOptions, TabDriver};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::{AbortHandle, JoinSet};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::{WebSocketStream, accept_async_with_config};

use crate::coords::{AckWindow, Crop, ViewMapping, interpolate_points, step_point};
use crate::crop::{CropSource, CropState, CropTracker, RectCss, capture_clip};
use crate::inject::{InputInjector, TabInjector, TouchPoint, button_from_bit, modifiers_from_bits};
use crate::protocol::{ClientMsg, FrameHeader, FrameView, PROTOCOL_VERSION, encode_frame};
use crate::state::HumanControl;
use crate::token::{TokenKind, TokenService, random_id};
use crate::{KeyEvent, Result, StreamError};

/// Capture-time policy for the stream. It is consulted before a frame is captured (screenshot
/// poll) or published (native screencast), and a refusal publishes nothing.
///
/// The stream crate defines the hook but not the policy: the owner of the page semantics
/// implements it (the relay wires its revealed-password capture guard, B10). A refusal carries
/// no field value, page text or element detail, so it can never leak through logs or errors.
#[async_trait::async_trait]
pub trait FrameGate: Send + Sync {
    /// `Ok(())` lets this frame through; `Err` refuses it with a generic error.
    async fn allow_frame(&self) -> Result<()>;
}

/// A gate that always allows (the default when a caller wires none).
pub struct AllowAllFrames;

#[async_trait::async_trait]
impl FrameGate for AllowAllFrames {
    async fn allow_frame(&self) -> Result<()> {
        Ok(())
    }
}

/// Whether the optional gate allows one frame right now.
async fn gate_allows(gate: &Option<Arc<dyn FrameGate>>) -> bool {
    match gate {
        Some(gate) => gate.allow_frame().await.is_ok(),
        None => true,
    }
}

const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
/// Largest inbound WebSocket message/frame accepted from a human-stream client, before and after
/// auth. A `ClientMsg` is small JSON: an auth/resume token (~tens of bytes), ids, coordinates,
/// pointer/key/modifier fields, touch points and optional typed `text` (a paste). 1 MiB leaves
/// room for a large paste/touch list while staying far below tungstenite's 64 MiB message and
/// 16 MiB frame defaults, so a local peer cannot force a multi-megabyte parse before auth.
pub const MAX_CLIENT_MESSAGE_BYTES: usize = 1024 * 1024;

fn client_ws_config() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(MAX_CLIENT_MESSAGE_BYTES)).max_frame_size(Some(MAX_CLIENT_MESSAGE_BYTES))
}
/// How long [`StreamServer::shutdown`] waits for connections to close themselves before it
/// aborts whatever is left. Connections close cooperatively (close 1001) well inside this bound;
/// the abort is only the last resort that guarantees shutdown never hangs.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
const OUT_QUEUE: usize = 32;
const ACK_WINDOW: u64 = 8;
/// Pointer step cadence. The CDP round-trip (~16ms) usually exceeds it, so the pump is
/// dispatch-bound and the sleep is a deadline, not a fixed delay per step.
const MOVE_CADENCE_MS: u64 = 8;
const DRAG_STEP_PX: f64 = 16.0;
/// When the client runs ahead, the pump enlarges its step so it needs at most this many
/// dispatches to reach the latest target: the backlog (and therefore the `pointerup` flush)
/// stays bounded without ever skipping the path.
const MAX_CATCH_UP_STEPS: usize = 6;
/// Hard cap of the `pointerup` flush (sleep-free, at drag resolution), so `up` can never sit
/// behind a long queue: 12 dispatches bound the flush even from a worst-case client.
const UP_FLUSH_MAX_STEPS: usize = 12;
/// Dispatches per pipelined flush batch: the CDP session sends them in path order and the batch
/// costs one round-trip instead of one per step (the renderer may coalesce them into one frame).
const UP_FLUSH_BATCH: usize = 4;

/// Geometry/timing metadata for a configured crop capture hub.
#[derive(Debug, Clone, Copy)]
pub struct CropCaptureConfig {
    pub crop: Crop,
    pub viewport: (f64, f64),
    /// Viewport scroll origin in page CSS pixels.
    pub viewport_origin: (f64, f64),
    pub dpr: f64,
    pub page_zoom: f64,
    pub quality: u32,
    pub fps: u32,
}

/// One published frame (in memory only; never persisted or logged).
#[derive(Debug, Clone)]
pub struct FrameData {
    pub seq: u64,
    pub jpeg: Arc<Vec<u8>>,
    pub device_width: Option<f64>,
    pub device_height: Option<f64>,
    pub fallback: bool,
    pub at_unix_ms: u64,
    /// View/crop metadata of the capture that produced this frame.
    pub view: FrameView,
    pub generation: u64,
    pub capture_ms: u64,
    /// Capture start time (unix ms) so headers can report age at send.
    pub captured_at_ms: u64,
    /// Image pixels per CSS pixel targeted by the capture (`min(dpr, 2)` for crops).
    pub image_scale: f64,
    pub stale: bool,
    pub crop_source: Option<CropSource>,
    /// Mapping used to capture this frame (crop of the last frame displayed/acked wins input).
    pub mapping: Option<ViewMapping>,
}

/// Input to [`FrameHub::publish_with`] (metadata + JPEG bytes in memory only).
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub jpeg: Arc<Vec<u8>>,
    pub device_width: Option<f64>,
    pub device_height: Option<f64>,
    pub fallback: bool,
    pub view: FrameView,
    pub mapping: Option<ViewMapping>,
    pub generation: u64,
    pub capture_ms: u64,
    pub captured_at_ms: u64,
    pub image_scale: f64,
    pub stale: bool,
    pub crop_source: Option<CropSource>,
}

/// Latest-only frame hub for one session. Publishing never blocks senders; slow consumers skip
/// intermediate frames (their `watch` receiver sees the newest value). Frames live only here and
/// in the bounded outbound socket queue: nothing is written to disk or logs.
pub struct FrameHub {
    tx: watch::Sender<Option<Arc<FrameData>>>,
    stop_tx: watch::Sender<bool>,
    seq: AtomicU64,
    stopped: AtomicBool,
    /// Optional element-bound crop tracker (regional/tracked capture). Shared with the relay so
    /// follow/freeze/stale updates come from the page probe without a new tool.
    tracker: Option<Arc<Mutex<CropTracker>>>,
}

impl FrameHub {
    pub fn manual() -> Arc<Self> {
        let (tx, _) = watch::channel(None);
        let (stop_tx, _) = watch::channel(false);
        Arc::new(Self { tx, stop_tx, seq: AtomicU64::new(0), stopped: AtomicBool::new(false), tracker: None })
    }

    fn new_with_tracker(tracker: Option<Arc<Mutex<CropTracker>>>) -> Arc<Self> {
        let (tx, _) = watch::channel(None);
        let (stop_tx, _) = watch::channel(false);
        Arc::new(Self { tx, stop_tx, seq: AtomicU64::new(0), stopped: AtomicBool::new(false), tracker })
    }

    /// Pump frames from the tab's native screencast (CDP `Page.startScreencast` + ack, with the
    /// driver-side screenshot fallback), or poll JPEG screenshots when no screencast exists.
    pub fn spawn_for_tab(tab: Arc<dyn TabDriver>, frame_rate: u32, quality: u32) -> Arc<Self> {
        Self::spawn_for_tab_gated(tab, frame_rate, quality, None)
    }

    /// [`Self::spawn_for_tab`] with a capture gate: a refused frame is never published, and the
    /// screenshot fallback never even captures it. The native screencast is composited inside
    /// Chrome before the relay sees it, so there the gate bounds publication, not capture.
    pub fn spawn_for_tab_gated(tab: Arc<dyn TabDriver>, frame_rate: u32, quality: u32, gate: Option<Arc<dyn FrameGate>>) -> Arc<Self> {
        let hub = Self::manual();
        let pump_hub = hub.clone();
        let mut stop_rx = hub.stop_tx.subscribe();
        tokio::spawn(async move {
            if let Some(screencast) = tab.capture().screencast() {
                match screencast.start(ScreencastOptions { frame_rate: frame_rate.clamp(1, 60), quality: quality.clamp(1, 100) }).await {
                    Ok(mut sub) => {
                        loop {
                            tokio::select! {
                                _ = stop_rx.changed() => break,
                                frame = sub.recv() => match frame {
                                    Some(frame) => {
                                        if gate_allows(&gate).await {
                                            let now = now_ms();
                                            pump_hub.publish_with(CapturedFrame {
                                                jpeg: frame.jpeg.clone(),
                                                device_width: frame.device_width,
                                                device_height: frame.device_height,
                                                fallback: frame.fallback,
                                                view: FrameView::Full,
                                                mapping: None,
                                                generation: 0,
                                                capture_ms: 0,
                                                captured_at_ms: now,
                                                image_scale: 1.0,
                                                stale: false,
                                                crop_source: None,
                                            });
                                        }
                                    }
                                    None => break,
                                },
                            }
                        }
                        sub.stop().await;
                        return;
                    }
                    Err(_) => { /* fall through to screenshot polling */ }
                }
            }
            // Screenshot fallback poll (also the path when the tab has no native screencast).
            loop {
                if *stop_rx.borrow() || pump_hub.is_stopped() {
                    break;
                }
                // The gate runs before the capture: a refused frame is never taken.
                if gate_allows(&gate).await {
                    let started = Instant::now();
                    let started_ms = now_ms();
                    let shot = tab
                        .screenshot(browse_core::Screenshot {
                            format: browse_core::ImageFormat::Jpeg,
                            quality: Some(quality.clamp(1, 100) as i64),
                            area: browse_core::ScreenshotArea::Viewport,
                            scale: 1.0,
                        })
                        .await;
                    if let Ok(image) = shot {
                        pump_hub.publish_with(CapturedFrame {
                            jpeg: Arc::new(image.bytes),
                            device_width: None,
                            device_height: None,
                            fallback: true,
                            view: FrameView::Full,
                            mapping: None,
                            generation: 0,
                            capture_ms: started.elapsed().as_millis() as u64,
                            captured_at_ms: started_ms,
                            image_scale: 1.0,
                            stale: false,
                            crop_source: None,
                        });
                    }
                }
                tokio::select! {
                    _ = stop_rx.changed() => break,
                    _ = tokio::time::sleep(Duration::from_millis(200)) => {}
                }
            }
        });
        hub
    }

    /// Regional capture: poll `Page.captureScreenshot` with a `clip` so only the crop's pixels
    /// leave the browser (privacy boundary). `viewport` clamps the crop; `dpr` is metadata for the
    /// frame header. There is a measured floor of ~46ms per capture (compositor pass), so `fps`
    /// is a best-effort interval, not a guarantee. Full-viewport screencast stays in
    /// [`Self::spawn_for_tab`] for `view=full`.
    pub fn spawn_for_tab_cropped(tab: Arc<dyn TabDriver>, crop: Crop, viewport: (f64, f64), dpr: f64, quality: u32, fps: u32) -> Arc<Self> {
        Self::spawn_for_tab_cropped_gated(tab, crop, viewport, dpr, quality, fps, None)
    }

    /// [`Self::spawn_for_tab_cropped`] with a capture gate checked before each `Page.captureScreenshot`:
    /// a refused poll sends no CDP capture and publishes no frame.
    pub fn spawn_for_tab_cropped_gated(
        tab: Arc<dyn TabDriver>,
        crop: Crop,
        viewport: (f64, f64),
        dpr: f64,
        quality: u32,
        fps: u32,
        gate: Option<Arc<dyn FrameGate>>,
    ) -> Arc<Self> {
        Self::spawn_for_tab_cropped_configured_gated(
            tab,
            CropCaptureConfig { crop, viewport, viewport_origin: (0.0, 0.0), dpr, page_zoom: 1.0, quality, fps },
            gate,
        )
    }

    /// Regional capture configured with the tab's page scroll origin and page zoom: the CDP clip
    /// folds zoom into DIP coordinates and asks `min(dpr, 2)` image pixels per CSS pixel. The
    /// hub carries an element-bound [`CropTracker`] so follow/freeze/stale can be updated by the
    /// relay and the header `generation` matches the committed crop.
    pub fn spawn_for_tab_cropped_configured_gated(tab: Arc<dyn TabDriver>, config: CropCaptureConfig, gate: Option<Arc<dyn FrameGate>>) -> Arc<Self> {
        let CropCaptureConfig { crop: initial_crop, viewport, viewport_origin, dpr, page_zoom, quality, fps } = config;
        let viewport = (viewport.0.max(1.0), viewport.1.max(1.0));
        let initial_crop = clamp_crop(initial_crop, viewport);
        let tracker = Arc::new(Mutex::new(CropTracker::with_initial_in(viewport, 12.0, initial_crop, CropSource::Detector)));
        let hub = Self::new_with_tracker(Some(tracker.clone()));
        let pump_hub = hub.clone();
        let mut stop_rx = hub.stop_tx.subscribe();
        let dpr = if dpr.is_finite() && dpr > 0.0 { dpr } else { 1.0 };
        let page_zoom = if page_zoom.is_finite() && page_zoom > 0.0 { page_zoom } else { 1.0 };
        let quality = quality.clamp(1, 100);
        let interval = Duration::from_millis(u64::from(1000 / fps.clamp(1, 30)).max(50));
        tokio::spawn(async move {
            loop {
                if *stop_rx.borrow() || pump_hub.is_stopped() {
                    break;
                }
                let loop_started = Instant::now();
                let state = tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).state();
                if let Some(state) = state {
                    let started = Instant::now();
                    let started_ms = now_ms();
                    if gate_allows(&gate).await {
                        // Snapshot state again after the gate (freeze may have moved during B10 checks).
                        let current = tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).state().unwrap_or(state);
                        let clip = capture_clip(current.rect, viewport_origin, dpr, page_zoom);
                        let params = clip.to_json(quality);
                        if let Ok(value) = tab.protocol_send("Page.captureScreenshot", params).await
                            && let Some(data) = value.get("data").and_then(serde_json::Value::as_str)
                            && let Ok(bytes) = BASE64.decode(data)
                        {
                            let mapping = ViewMapping::new(current.rect, viewport.0, viewport.1)
                                .with_dpr(dpr)
                                .with_page_zoom(page_zoom)
                                .with_page_offset(viewport_origin.0, viewport_origin.1);
                            pump_hub.publish_with(CapturedFrame {
                                jpeg: Arc::new(bytes),
                                device_width: Some(current.rect.width * clip.image_scale),
                                device_height: Some(current.rect.height * clip.image_scale),
                                fallback: false,
                                view: FrameView::Crop,
                                mapping: Some(mapping),
                                generation: current.generation,
                                capture_ms: started.elapsed().as_millis() as u64,
                                captured_at_ms: started_ms,
                                image_scale: clip.image_scale,
                                stale: current.stale,
                                crop_source: Some(current.source),
                            });
                        }
                    }
                }
                let elapsed = loop_started.elapsed();
                if let Some(remaining) = interval.checked_sub(elapsed) {
                    tokio::select! {
                        _ = stop_rx.changed() => break,
                        _ = tokio::time::sleep(remaining) => {}
                    }
                }
            }
            tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).end_stream();
        });
        hub
    }

    pub fn publish(&self, jpeg: Arc<Vec<u8>>, device_width: Option<f64>, device_height: Option<f64>, fallback: bool) {
        let now = now_ms();
        self.publish_with(CapturedFrame {
            jpeg,
            device_width,
            device_height,
            fallback,
            view: FrameView::Full,
            mapping: None,
            generation: 0,
            capture_ms: 0,
            captured_at_ms: now,
            image_scale: 1.0,
            stale: false,
            crop_source: None,
        });
    }

    pub fn publish_with(&self, frame: CapturedFrame) {
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let data = Arc::new(FrameData {
            seq,
            jpeg: frame.jpeg,
            device_width: frame.device_width,
            device_height: frame.device_height,
            fallback: frame.fallback,
            at_unix_ms: now_ms(),
            view: frame.view,
            generation: frame.generation,
            capture_ms: frame.capture_ms,
            captured_at_ms: frame.captured_at_ms,
            image_scale: frame.image_scale,
            stale: frame.stale,
            crop_source: frame.crop_source,
            mapping: frame.mapping,
        });
        self.tx.send_replace(Some(data));
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<Arc<FrameData>>> {
        self.tx.subscribe()
    }

    pub fn latest_seq(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Update the element-bound crop target from a follow sample (hysteresis/freeze handled by
    /// the tracker). Returns the committed state; `None` before the first target/after terminal.
    pub fn update_crop_target(&self, rect: RectCss, source: CropSource, now_ms: u64) -> Option<CropState> {
        self.tracker.as_ref().and_then(|tracker| tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).update_target(rect, source, now_ms))
    }

    pub fn mark_crop_missing(&self, now_ms: u64) -> Option<CropState> {
        self.tracker.as_ref().and_then(|tracker| tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).mark_missing(now_ms))
    }

    pub fn crop_state(&self) -> Option<CropState> {
        self.tracker.as_ref().and_then(|tracker| tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).state())
    }

    pub fn begin_crop_pointer(&self) -> Option<CropState> {
        self.tracker.as_ref().and_then(|tracker| tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).begin_pointer())
    }

    pub fn end_crop_pointer(&self) -> Option<CropState> {
        self.tracker.as_ref().and_then(|tracker| tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).end_pointer())
    }

    pub fn cancel_crop_pointer(&self) -> Option<CropState> {
        self.tracker.as_ref().and_then(|tracker| tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).cancel_pointer())
    }

    pub fn confirm_crop_generation(&self, generation: u64) {
        if let Some(tracker) = &self.tracker {
            tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).confirm_frame(generation);
        }
    }

    pub fn set_crop_padding(&self, padding: f64) {
        if let Some(tracker) = &self.tracker {
            tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).set_padding(padding);
        }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(tracker) = &self.tracker {
            tracker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).end_stream();
        }
        let _ = self.stop_tx.send(true);
    }
}

/// A registered human session: where input goes, where frames come from, how coordinates map.
pub struct RegisteredSession {
    pub injector: Arc<dyn InputInjector>,
    pub hub: Arc<FrameHub>,
    pub mapping: ViewMapping,
}

impl RegisteredSession {
    pub fn new(injector: Arc<dyn InputInjector>, hub: Arc<FrameHub>, mapping: ViewMapping) -> Self {
        Self { injector, hub, mapping }
    }
}

enum OutMsg {
    Text(String),
    Binary(Vec<u8>),
}

/// Metadata-only frame-path counters for one [`StreamServer`] (RA-STREAM-07, across all its connections):
/// a dropped frame must be observable, never silent. No payload, token or text ever reaches a counter.
///
/// Semantics: `frames_sent` counts frames accepted into the bounded outbound queue. `dropped_frames` counts frames
/// the queue refused (`try_send` on a full queue or a closed writer): drop-not-block, so the frame hub and the
/// input path never wait on a slow socket. The common slow-client path is instead `coalesced_frames` — frames
/// superseded in the latest-only hub before this connection forwarded them, plus frames dropped by the ack window
/// (more than [`ACK_WINDOW`] sequences past the last ack). The ack is audit/latency plus that soft window, not
/// flow-control credit (ADR-12): with a slow socket but acks running ahead, queue-full drops are the backpressure
/// signal; with a client that stops acking, coalescing is. `status_dropped` counts status texts the full queue
/// refused. The same three frame counters ride each forwarded status event (`dropped_frames`, `frames_sent`,
/// `coalesced_frames` fields) — see `protocol::contract_json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamMetrics {
    /// Frames accepted into the bounded WS outbound queue.
    pub frames_sent: u64,
    /// Frames dropped because the outbound queue was full (or its writer was gone): drop-not-block, counted.
    pub dropped_frames: u64,
    /// Frames coalesced away on this server: superseded latest-only in the hub, or beyond the ack window.
    pub coalesced_frames: u64,
    /// Status text messages dropped because the outbound queue was full.
    pub status_dropped: u64,
    /// p95 age of delivered frames (capture start to enqueue), milliseconds (histogram, 1 ms buckets).
    pub frame_age_p95_ms: u64,
    /// p95 capture cost (CDP round-trip + decode), milliseconds.
    pub capture_p95_ms: u64,
    /// p95 input receive to injector dispatch latency, milliseconds.
    pub input_dispatch_p95_ms: u64,
    /// Average JPEG bytes per delivered frame.
    pub frame_bytes_avg: u64,
    /// Delivered frames per second × 10 since this server started (average; metadata only).
    pub fps_x10: u64,
    /// Coalesced pointer samples reported by clients (or server-only moves count is in coalesced_frames).
    pub input_coalesced: u64,
}

const HIST_BUCKETS: usize = 1024;

#[derive(Debug, Clone)]
struct Histogram {
    buckets: [u64; HIST_BUCKETS],
    count: u64,
    sum: u64,
}

impl Default for Histogram {
    fn default() -> Self {
        Self { buckets: [0; HIST_BUCKETS], count: 0, sum: 0 }
    }
}

impl Histogram {
    fn record(&mut self, ms: u64) {
        let bucket = ms.min((HIST_BUCKETS - 1) as u64) as usize;
        self.buckets[bucket] = self.buckets[bucket].saturating_add(1);
        self.count = self.count.saturating_add(1);
        self.sum = self.sum.saturating_add(ms);
    }

    fn p95(&self) -> u64 {
        if self.count == 0 {
            return 0;
        }
        let rank = self.count.saturating_mul(95).div_ceil(100).max(1);
        let mut seen = 0u64;
        for (bucket, count) in self.buckets.iter().enumerate() {
            seen = seen.saturating_add(*count);
            if seen >= rank {
                return bucket as u64;
            }
        }
        (HIST_BUCKETS - 1) as u64
    }
}

#[derive(Debug, Default)]
struct History {
    frame_age: Histogram,
    capture: Histogram,
    input_dispatch: Histogram,
    frame_bytes_sum: u64,
    frame_bytes_count: u64,
    input_coalesced: u64,
}

struct MetricsInner {
    frames_sent: AtomicU64,
    dropped_frames: AtomicU64,
    coalesced_frames: AtomicU64,
    status_dropped: AtomicU64,
    history: Mutex<History>,
    started: Instant,
}

impl Default for MetricsInner {
    fn default() -> Self {
        Self {
            frames_sent: AtomicU64::new(0),
            dropped_frames: AtomicU64::new(0),
            coalesced_frames: AtomicU64::new(0),
            status_dropped: AtomicU64::new(0),
            history: Mutex::new(History::default()),
            started: Instant::now(),
        }
    }
}

impl MetricsInner {
    fn snapshot(&self) -> StreamMetrics {
        let get = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let history = self.history.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let elapsed_ms = self.started.elapsed().as_millis().max(1) as u64;
        let frames_sent = get(&self.frames_sent);
        StreamMetrics {
            frames_sent,
            dropped_frames: get(&self.dropped_frames),
            coalesced_frames: get(&self.coalesced_frames),
            status_dropped: get(&self.status_dropped),
            frame_age_p95_ms: history.frame_age.p95(),
            capture_p95_ms: history.capture.p95(),
            input_dispatch_p95_ms: history.input_dispatch.p95(),
            frame_bytes_avg: history.frame_bytes_sum.checked_div(history.frame_bytes_count).unwrap_or(0),
            fps_x10: frames_sent.saturating_mul(10_000) / elapsed_ms.max(1),
            input_coalesced: history.input_coalesced,
        }
    }

    fn note_coalesced(&self, count: u64) {
        if count > 0 {
            self.coalesced_frames.fetch_add(count, Ordering::Relaxed);
        }
    }

    fn record_frame(&self, capture_ms: u64, age_ms: u64, jpeg_bytes: usize) {
        let mut history = self.history.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        history.capture.record(capture_ms);
        history.frame_age.record(age_ms);
        history.frame_bytes_sum = history.frame_bytes_sum.saturating_add(jpeg_bytes as u64);
        history.frame_bytes_count = history.frame_bytes_count.saturating_add(1);
    }

    fn record_input(&self, latency: Duration) {
        let ms = latency.as_millis().min(u64::MAX as u128) as u64;
        self.history.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).input_dispatch.record(ms);
    }

    fn note_input_coalesced(&self, count: u64) {
        let mut history = self.history.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        history.input_coalesced = history.input_coalesced.saturating_add(count);
    }
}

/// Offers one binary frame to the bounded outbound queue without blocking the hub/forwarder. Returns `false` when
/// the frame was dropped (queue full or writer gone) — and counts it either way: sent or dropped, never silent.
fn enqueue_frame(frame_tx: &mpsc::Sender<OutMsg>, metrics: &MetricsInner, bytes: Vec<u8>) -> bool {
    match frame_tx.try_send(OutMsg::Binary(bytes)) {
        Ok(()) => {
            metrics.frames_sent.fetch_add(1, Ordering::Relaxed);
            true
        }
        Err(_) => {
            metrics.dropped_frames.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

/// The status text forwarded to a client, with this server's frame counters added as metadata fields. The lease
/// status payload itself is unchanged (ids/state/timestamps only); a non-object payload passes through untouched.
fn status_text_with_metrics(text: &str, metrics: &MetricsInner) -> String {
    let mut value: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return text.to_string(),
    };
    if let Some(object) = value.as_object_mut() {
        let snapshot = metrics.snapshot();
        object.insert("frames_sent".into(), json!(snapshot.frames_sent));
        object.insert("dropped_frames".into(), json!(snapshot.dropped_frames));
        object.insert("coalesced_frames".into(), json!(snapshot.coalesced_frames));
    }
    value.to_string()
}

/// Loopback WS server hosting any number of human sessions, keyed by challenge id.
pub struct StreamServer {
    control: Arc<HumanControl>,
    sessions: Arc<Mutex<HashMap<String, Arc<RegisteredSession>>>>,
    accept_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Every accepted WS connection task. `shutdown` drains it, so no connection outlives the server.
    connections: Arc<Mutex<JoinSet<()>>>,
    /// Flipped once by `shutdown`: the accept loop and every connection select on it.
    shutdown_tx: watch::Sender<bool>,
    metrics: Arc<MetricsInner>,
}

impl StreamServer {
    pub fn new(control: Arc<HumanControl>) -> Self {
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            control,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            accept_task: Mutex::new(None),
            connections: Arc::new(Mutex::new(JoinSet::new())),
            shutdown_tx,
            metrics: Arc::new(MetricsInner::default()),
        }
    }

    /// A point-in-time copy of this server's frame-path counters (see [`StreamMetrics`]): cheap enough for
    /// status/telemetry polling, free of any payload. Aggregate across connections; survives reconnects.
    #[must_use]
    pub fn metrics(&self) -> StreamMetrics {
        self.metrics.snapshot()
    }

    pub fn register(&self, challenge_id: &str, session: RegisteredSession) {
        self.sessions.lock().unwrap().insert(challenge_id.to_string(), Arc::new(session));
    }

    /// Register a real tab: CDP screencast frames + faithful CDP input injection.
    pub fn register_tab(&self, challenge_id: &str, tab: Arc<dyn TabDriver>, mapping: ViewMapping) {
        self.register_tab_gated(challenge_id, tab, mapping, None);
    }

    /// [`Self::register_tab`] with the frame capture gate (see [`FrameGate`]).
    pub fn register_tab_gated(&self, challenge_id: &str, tab: Arc<dyn TabDriver>, mapping: ViewMapping, gate: Option<Arc<dyn FrameGate>>) {
        let hub = FrameHub::spawn_for_tab_gated(tab.clone(), 20, 70, gate);
        self.register(challenge_id, RegisteredSession::new(Arc::new(TabInjector::new(tab)), hub, mapping));
    }

    /// Register a real tab with server-side regional capture: frames contain only the lease crop
    /// (`Page.captureScreenshot` + `clip`), input mapping is the same as [`Self::register_tab`].
    pub fn register_tab_cropped(&self, challenge_id: &str, tab: Arc<dyn TabDriver>, mapping: ViewMapping, quality: u32, fps: u32) {
        self.register_tab_cropped_gated(challenge_id, tab, mapping, quality, fps, None);
    }

    /// [`Self::register_tab_cropped`] with the frame capture gate (see [`FrameGate`]).
    pub fn register_tab_cropped_gated(
        &self,
        challenge_id: &str,
        tab: Arc<dyn TabDriver>,
        mapping: ViewMapping,
        quality: u32,
        fps: u32,
        gate: Option<Arc<dyn FrameGate>>,
    ) {
        let hub = FrameHub::spawn_for_tab_cropped_configured_gated(
            tab.clone(),
            CropCaptureConfig {
                crop: mapping.crop,
                viewport: (mapping.viewport_width, mapping.viewport_height),
                viewport_origin: (mapping.page_x, mapping.page_y),
                dpr: mapping.device_pixel_ratio,
                page_zoom: mapping.page_zoom,
                quality,
                fps,
            },
            gate,
        );
        self.register(challenge_id, RegisteredSession::new(Arc::new(TabInjector::new(tab)), hub, mapping));
    }

    pub fn unregister(&self, challenge_id: &str) {
        if let Some(session) = self.sessions.lock().unwrap().remove(challenge_id) {
            session.hub.stop();
        }
    }

    pub fn session_count(&self) -> usize {
        self.sessions.lock().unwrap().len()
    }

    /// The frame hub of one registered session (for crop follow/probe wiring), metadata only.
    pub fn hub(&self, challenge_id: &str) -> Option<Arc<FrameHub>> {
        self.sessions.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(challenge_id).map(|session| session.hub.clone())
    }

    /// Bind loopback on an ephemeral port and serve until `shutdown`.
    pub async fn bind(&self) -> Result<std::net::SocketAddr> {
        let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|_| StreamError::Internal)?;
        let addr = listener.local_addr().map_err(|_| StreamError::Internal)?;
        self.serve_on(listener);
        Ok(addr)
    }

    pub fn serve_on(&self, listener: TcpListener) {
        let server = ServerHandle {
            control: self.control.clone(),
            sessions: self.sessions.clone(),
            metrics: self.metrics.clone(),
            shutdown: self.shutdown_tx.subscribe(),
        };
        let connections = self.connections.clone();
        let mut shutdown = self.shutdown_tx.subscribe();
        let task = tokio::spawn(async move {
            loop {
                if *shutdown.borrow() {
                    break;
                }
                let accepted = tokio::select! {
                    biased;
                    () = shutdown_requested(&mut shutdown) => None,
                    accepted = listener.accept() => accepted.ok(),
                };
                let Some((stream, _peer)) = accepted else { break };
                let handle = server.clone();
                let mut set = connections.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                // Checked under the lock `shutdown` drains the set with: a connection can never be
                // spawned into a set that shutdown already took.
                if *shutdown.borrow() {
                    break;
                }
                while set.try_join_next().is_some() {}
                set.spawn(async move {
                    handle.handle(stream).await;
                });
            }
        });
        *self.accept_task.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(task);
    }

    /// Stop accepting, close every accepted connection (`1001 going away`), stop the session hubs
    /// and wait for the connection tasks. A connection that does not close cooperatively within
    /// [`SHUTDOWN_GRACE`] is aborted, so shutdown always returns and leaves no task behind.
    pub async fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
        let accept_task = self.accept_task.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(task) = accept_task {
            task.abort();
            let _ = task.await;
        }
        let sessions: Vec<Arc<RegisteredSession>> = self.sessions.lock().unwrap().values().cloned().collect();
        for session in sessions {
            session.hub.stop();
        }
        let mut connections = {
            let mut set = self.connections.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *set)
        };
        let drained = tokio::time::timeout(SHUTDOWN_GRACE, async { while connections.join_next().await.is_some() {} }).await;
        if drained.is_err() {
            connections.shutdown().await;
        }
    }
}

#[derive(Clone)]
struct ServerHandle {
    control: Arc<HumanControl>,
    // Shared with StreamServer (same Mutex map under Arc via clone of the Arc<Mutex<..>>? see below).
    sessions: Arc<Mutex<HashMap<String, Arc<RegisteredSession>>>>,
    // Shared with StreamServer: per-server frame counters (see `StreamServer::metrics`).
    metrics: Arc<MetricsInner>,
    // Shutdown signal: connections close (1001) when the server goes away.
    shutdown: watch::Receiver<bool>,
}

/// Resolves once shutdown is requested (or the sender is gone): a connection that is already
/// authenticated or still waiting for its first frame never outlives the server.
async fn shutdown_requested(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    let _ = rx.changed().await;
}

/// Abort handles owned by one connection. Dropping the guard aborts whatever is still running,
/// so even an aborted connection task cannot leave its writer, pointer pump or forwarders detached.
#[derive(Default)]
struct ConnTasks {
    aborts: Vec<AbortHandle>,
}

impl ConnTasks {
    fn track(&mut self, handle: AbortHandle) {
        self.aborts.push(handle);
    }

    fn abort_all(&mut self) {
        for handle in self.aborts.drain(..) {
            handle.abort();
        }
    }
}

impl Drop for ConnTasks {
    fn drop(&mut self) {
        self.abort_all();
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Latest-only pointer target: a new client move overwrites the previous one, so the pump
/// never replays an obsolete path.
#[derive(Default)]
struct MoveSlot {
    latest: Mutex<Option<MovePoint>>,
    notify: Notify,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct MovePoint {
    css: (f64, f64),
    modifiers: Modifiers,
    /// When the server received the client move (input→dispatch metric).
    received: Instant,
}

impl MoveSlot {
    /// Latest-only: returns true when a queued move was replaced (coalesced).
    fn push(&self, point: MovePoint) -> bool {
        let replaced = self.latest.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).replace(point).is_some();
        self.notify.notify_one();
        replaced
    }
    fn peek(&self) -> Option<MovePoint> {
        *self.latest.lock().unwrap()
    }
    fn take(&self) -> Option<MovePoint> {
        self.latest.lock().unwrap().take()
    }
    async fn changed(&self) {
        self.notify.notified().await;
    }
}

/// Non-move pointer commands: these are ordered and never coalesced.
enum PointerCmd {
    Down { css: (f64, f64), button: MouseButton, click_count: u32, modifiers: Modifiers, received: Instant },
    Up { css: (f64, f64), button: MouseButton, click_count: u32, modifiers: Modifiers, received: Instant },
    Cancel { modifiers: Modifiers, received: Instant },
}

/// Pointer pump: owns the drag path and drives it toward the latest target at ~8ms cadence
/// (dispatch-bound in practice). `down`/`up`/`cancel` are handled between steps, so they never
/// wait behind a queue of stale moves; `up` flushes the remaining path with a bounded, sleep-free
/// burst before releasing the button. Moves are 2D (both axes interpolated) and latest-only;
/// only the explicit `down`/`move`/`up`/`cancel` phases are injected (no fabricated trajectory).
async fn run_pointer_pump(injector: Arc<dyn InputInjector>, mut commands: mpsc::Receiver<PointerCmd>, slot: Arc<MoveSlot>, metrics: Arc<MetricsInner>) {
    let cadence = Duration::from_millis(MOVE_CADENCE_MS);
    let mut last: Option<(f64, f64)> = None;
    let mut dragging = false;
    // Deadline, not a blind delay: once the CDP round-trip exceeds the cadence the next step
    // is due immediately.
    let mut step_deadline = Instant::now();
    loop {
        let target = slot.peek().map(|point| point.css);
        let needs_step = target.is_some_and(|to| Some(to) != last);
        tokio::select! {
            biased;
            command = commands.recv() => {
                let Some(command) = command else { break };
                match command {
                    PointerCmd::Down { css, button, click_count, modifiers, received } => {
                        let _ = injector.pointer(PointerEvent::Move { x: css.0, y: css.1, modifiers }).await;
                        let _ = injector.pointer(PointerEvent::Down { x: css.0, y: css.1, button, click_count, modifiers }).await;
                        metrics.record_input(received.elapsed());
                        last = Some(css);
                        dragging = true;
                    }
                    PointerCmd::Up { css, button, click_count, modifiers, received } => {
                        // One shared budget: the pending target and the up point together can
                        // never cost more than UP_FLUSH_MAX_STEPS dispatches.
                        let mut budget = UP_FLUSH_MAX_STEPS;
                        if let Some(pending) = slot.take() {
                            flush_toward(&*injector, &mut last, pending.css, pending.modifiers, &mut budget, &metrics, pending.received).await;
                        }
                        flush_toward(&*injector, &mut last, css, modifiers, &mut budget, &metrics, received).await;
                        let _ = injector.pointer(PointerEvent::Up { x: css.0, y: css.1, button, click_count, modifiers }).await;
                        metrics.record_input(received.elapsed());
                        last = Some(css);
                        dragging = false;
                    }
                    PointerCmd::Cancel { modifiers, received } => {
                        slot.take();
                        if dragging && let Some(point) = last {
                            let _ = injector.pointer(PointerEvent::Up {
                                x: point.0,
                                y: point.1,
                                button: MouseButton::Left,
                                click_count: 1,
                                modifiers,
                            }).await;
                        }
                        metrics.record_input(received.elapsed());
                        dragging = false;
                    }
                }
            }
            _ = slot.changed() => {}
            _ = tokio::time::sleep(step_deadline.saturating_duration_since(Instant::now())), if needs_step => {
                let Some(point) = slot.peek() else { continue };
                let started = Instant::now();
                let from = last.unwrap_or(point.css);
                let to = if dragging { step_point(from, point.css, catch_up_step(from, point.css)) } else { point.css };
                let _ = injector.pointer(PointerEvent::Move { x: to.0, y: to.1, modifiers: point.modifiers }).await;
                metrics.record_input(point.received.elapsed());
                last = Some(to);
                step_deadline = started + cadence;
            }
        }
    }
}

/// Step size for the current gap: never below the drag resolution, and large enough that the
/// gap is covered in at most `MAX_CATCH_UP_STEPS` dispatches.
fn catch_up_step(from: (f64, f64), to: (f64, f64)) -> f64 {
    let dist = (to.0 - from.0).hypot(to.1 - from.1);
    (dist / MAX_CATCH_UP_STEPS as f64).max(DRAG_STEP_PX)
}

/// Bounded flush toward `to`: sequential dispatches (each is a real pointermove, no coalesced
/// batch), no cadence sleeps, spending from a shared `budget` and always ending exactly on `to`.
async fn flush_toward(
    injector: &dyn InputInjector,
    last: &mut Option<(f64, f64)>,
    to: (f64, f64),
    modifiers: Modifiers,
    budget: &mut usize,
    metrics: &MetricsInner,
    received: Instant,
) {
    let from = last.unwrap_or(to);
    if from == to {
        return;
    }
    if *budget == 0 {
        // Out of budget: the following `up` event carries the exact final point.
        *last = Some(to);
        return;
    }
    let mut points = interpolate_points(from, to, DRAG_STEP_PX);
    if points.len() > *budget {
        points.truncate(*budget);
        points.push(to);
    }
    *budget = budget.saturating_sub(points.len());
    for batch in points.chunks(UP_FLUSH_BATCH) {
        // Requests are sent in path order; awaiting the batch costs one round-trip.
        let dispatches = batch.iter().map(|point| injector.pointer(PointerEvent::Move { x: point.0, y: point.1, modifiers }));
        futures_util::future::join_all(dispatches).await;
        metrics.record_input(received.elapsed());
        *last = batch.last().copied();
    }
}

#[derive(Debug, Clone, Copy)]
struct SentMapping {
    seq: u64,
    mapping: ViewMapping,
    generation: u64,
}

/// Per-connection mapping state: input uses the crop of the last frame the client confirmed
/// (acked); newer frames only become active when acked, so a crop change or freeze never remaps
/// an in-flight gesture until the new frame is confirmed.
#[derive(Debug)]
struct MappingTracker {
    active: ViewMapping,
    sent: VecDeque<SentMapping>,
    last_acked: u64,
}

impl MappingTracker {
    fn new(initial: ViewMapping) -> Self {
        Self { active: initial, sent: VecDeque::new(), last_acked: 0 }
    }

    fn active(&self) -> ViewMapping {
        self.active
    }

    fn note_sent(&mut self, seq: u64, mapping: ViewMapping, generation: u64) {
        if self.sent.back().is_some_and(|sent| sent.seq == seq) {
            if let Some(back) = self.sent.back_mut() {
                *back = SentMapping { seq, mapping, generation };
            }
            return;
        }
        self.sent.push_back(SentMapping { seq, mapping, generation });
        const MAX_SENT: usize = (ACK_WINDOW as usize) * 2 + 8;
        while self.sent.len() > MAX_SENT {
            self.sent.pop_front();
        }
    }

    /// Ack `seq`: active mapping becomes the newest sent mapping at or before `seq`; returns the
    /// confirmed crop generation (if any) for the tracker.
    fn on_ack(&mut self, seq: u64) -> Option<u64> {
        if seq <= self.last_acked {
            return None;
        }
        self.last_acked = seq;
        let mut confirmed = None;
        for sent in &self.sent {
            if sent.seq <= seq {
                self.active = sent.mapping;
                confirmed = Some(sent.generation);
            }
        }
        while self.sent.front().is_some_and(|sent| sent.seq <= seq) {
            self.sent.pop_front();
        }
        confirmed
    }
}

impl ServerHandle {
    async fn handle(&self, stream: TcpStream) {
        let mut shutdown = self.shutdown.clone();
        let ws_config = client_ws_config();
        // A half-open handshake is bounded by the server's lifetime too, not only by the client.
        let socket: WebSocketStream<TcpStream> = tokio::select! {
            biased;
            () = shutdown_requested(&mut shutdown) => return,
            socket = accept_async_with_config(stream, Some(ws_config)) => match socket {
                Ok(socket) => socket,
                Err(_) => return,
            },
        };
        // One id per connection: the lease records who is driving, so a second operator is
        // refused while this one is attached and a replaced connection stops being accepted.
        let conn_id = random_id(8);
        let (mut ws_tx, mut ws_rx) = socket.split();
        let (out_tx, mut out_rx) = mpsc::channel::<OutMsg>(OUT_QUEUE);
        let mut writer_shutdown = self.shutdown.clone();
        let writer = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    () = shutdown_requested(&mut writer_shutdown) => break,
                    msg = out_rx.recv() => {
                        let Some(msg) = msg else { break };
                        let wire = match msg {
                            OutMsg::Text(text) => Message::Text(text.into()),
                            OutMsg::Binary(bytes) => Message::Binary(bytes.into()),
                        };
                        if ws_tx.send(wire).await.is_err() {
                            return;
                        }
                    }
                }
            }
            if *writer_shutdown.borrow() {
                let frame = CloseFrame { code: CloseCode::Away, reason: "server shutdown".into() };
                let _ = ws_tx.send(Message::Close(Some(frame))).await;
            } else {
                let _ = ws_tx.send(Message::Close(None)).await;
            }
        });
        let mut extras = ConnTasks::default();
        extras.track(writer.abort_handle());

        // First frame: auth / resume (or shutdown while a client is still connecting).
        let first = tokio::select! {
            biased;
            () = shutdown_requested(&mut shutdown) => {
                drop(out_tx);
                let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
                return;
            }
            first = tokio::time::timeout(AUTH_TIMEOUT, ws_rx.next()) => first,
        };
        let first = match first {
            Ok(Some(Ok(message))) => message,
            Ok(Some(Err(_))) => {
                // A read/WS error before auth (including an inbound frame over MAX_CLIENT_MESSAGE_BYTES):
                // report the failure and close cleanly instead of parsing a partial/oversize frame.
                let _ = out_tx.try_send(OutMsg::Text(error_json("auth_failed")));
                drop(out_tx);
                let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
                return;
            }
            _ => {
                drop(out_tx);
                let _ = tokio::time::timeout(Duration::from_millis(200), writer).await;
                return;
            }
        };
        let Message::Text(text) = first else {
            let _ = out_tx.try_send(OutMsg::Text(error_json("auth_failed")));
            drop(out_tx);
            let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
            return;
        };
        let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) else {
            let _ = out_tx.try_send(OutMsg::Text(error_json("auth_failed")));
            drop(out_tx);
            let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
            return;
        };
        let (session, challenge_id) = match self.authenticate(&msg, &out_tx, &conn_id).await {
            Some(authed) => authed,
            None => {
                // Drain the queued error via the writer, then close.
                drop(out_tx);
                let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
                return;
            }
        };
        let _ = session.injector.focus().await;

        // Pointer pump: moves are coalesced latest-only and dispatched toward the newest
        // target; down/up/cancel go through the ordered command channel.
        let (pointer_tx, pointer_rx) = mpsc::channel::<PointerCmd>(8);
        let move_slot = Arc::new(MoveSlot::default());
        let pump = tokio::spawn(run_pointer_pump(session.injector.clone(), pointer_rx, move_slot.clone(), self.metrics.clone()));
        extras.track(pump.abort_handle());
        let mappings = Arc::new(Mutex::new(MappingTracker::new(session.mapping)));

        // Frame + status forwarders, aborted when this connection ends.
        let ack_window = Arc::new(Mutex::new(AckWindow::new(ACK_WINDOW)));
        let mut forwarders = ConnTasks::default();
        {
            let mut frames_rx = session.hub.subscribe();
            let frame_tx = out_tx.clone();
            let ack = ack_window.clone();
            let mapping = session.mapping;
            let sent_mappings = mappings.clone();
            let metrics = self.metrics.clone();
            forwarders.track(
                tokio::spawn(async move {
                    let mut last_seen = 0u64;
                    loop {
                        if frames_rx.changed().await.is_err() {
                            break;
                        }
                        let Some(frame) = frames_rx.borrow().clone() else {
                            continue;
                        };
                        // Frames between the last one this connection saw and this one were superseded in the
                        // latest-only hub before forwarding: coalesced, counted (the hub never blocks on us).
                        if frame.seq > last_seen + 1 {
                            metrics.note_coalesced(frame.seq - last_seen - 1);
                        }
                        last_seen = frame.seq;
                        if !ack.lock().unwrap().should_forward(frame.seq) {
                            // Ack window (8 past the last ack): drop-not-block, counted as coalesced. The ack is
                            // audit/latency plus this soft window, not flow-control credit (ADR-12).
                            metrics.note_coalesced(1);
                            continue;
                        }
                        let frame_mapping = frame.mapping.unwrap_or(mapping);
                        let age_ms = now_ms().saturating_sub(frame.captured_at_ms);
                        let header = FrameHeader {
                            protocol: PROTOCOL_VERSION,
                            kind: "frame".into(),
                            seq: frame.seq,
                            at_unix_ms: frame.at_unix_ms,
                            viewport_width: frame_mapping.viewport_width,
                            viewport_height: frame_mapping.viewport_height,
                            device_width: frame.device_width,
                            device_height: frame.device_height,
                            device_pixel_ratio: frame_mapping.device_pixel_ratio,
                            crop: frame_mapping.crop,
                            fallback: frame.fallback,
                            view: frame.view,
                            generation: frame.generation,
                            capture_ms: frame.capture_ms,
                            age_ms,
                            image_scale: frame.image_scale,
                            stale: frame.stale,
                            crop_source: frame.crop_source,
                        };
                        let bytes = encode_frame(&header, &frame.jpeg);
                        // Slow consumer: enqueue_frame drops (and counts) rather than blocking the hub.
                        if enqueue_frame(&frame_tx, &metrics, bytes) {
                            metrics.record_frame(frame.capture_ms, age_ms, frame.jpeg.len());
                            sent_mappings.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).note_sent(frame.seq, frame_mapping, frame.generation);
                        }
                    }
                })
                .abort_handle(),
            );
        }
        {
            let mut events = self.control.subscribe();
            let status_tx = out_tx.clone();
            let wanted = challenge_id.clone();
            let metrics = self.metrics.clone();
            forwarders.track(
                tokio::spawn(async move {
                    loop {
                        match events.recv().await {
                            Ok(event) if event.challenge_id == wanted => {
                                let text = serde_json::to_string(&event).unwrap_or_default();
                                let text = status_text_with_metrics(&text, &metrics);
                                if status_tx.try_send(OutMsg::Text(text)).is_err() {
                                    metrics.status_dropped.fetch_add(1, Ordering::Relaxed);
                                    continue;
                                }
                            }
                            Ok(_) => continue,
                            Err(_) => break,
                        }
                    }
                })
                .abort_handle(),
            );
        }

        let mut touch_emulated = false;
        loop {
            let next = tokio::select! {
                biased;
                () = shutdown_requested(&mut shutdown) => break,
                next = ws_rx.next() => next,
            };
            let Some(next) = next else { break };
            let message = match next {
                Ok(message) => message,
                Err(_) => {
                    // Oversize inbound frame/message (over MAX_CLIENT_MESSAGE_BYTES) or another WS read
                    // error: refuse it, count nothing as input, and close instead of continuing on a
                    // desynchronized stream.
                    let _ = out_tx.try_send(OutMsg::Text(error_json("bad_request")));
                    break;
                }
            };
            match message {
                Message::Text(text) => {
                    let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) else {
                        continue;
                    };
                    // A connection superseded by a resume (or whose lease ended) can no
                    // longer drive this session.
                    if !self.control.is_controller(&challenge_id, &conn_id) {
                        let _ = out_tx.try_send(OutMsg::Text(error_json("substituted")));
                        break;
                    }
                    match msg.kind.as_str() {
                        "ack" => {
                            if let Some(seq) = msg.seq {
                                ack_window.lock().unwrap().on_ack(seq);
                                if let Some(generation) = mappings.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).on_ack(seq) {
                                    session.hub.confirm_crop_generation(generation);
                                }
                            }
                        }
                        "ping" => {
                            let _ = out_tx.try_send(OutMsg::Text(json!({ "protocol": PROTOCOL_VERSION, "type": "pong" }).to_string()));
                        }
                        "pointer" => {
                            if msg.pointer_type.as_deref() == Some("touch") && !touch_emulated {
                                let _ = session.injector.touch_emulation(true).await;
                                touch_emulated = true;
                            }
                            if let Some(coalesced) = msg.coalesced {
                                self.metrics.note_input_coalesced(u64::from(coalesced.saturating_sub(1)));
                            }
                            let _ = self.handle_pointer(&session, &msg, &pointer_tx, &move_slot, &mappings).await;
                        }
                        "key" => {
                            let event = KeyEvent {
                                down: msg.down.unwrap_or(false),
                                key: msg.key.clone().unwrap_or_default(),
                                code: msg.code.clone().unwrap_or_default(),
                                text: msg.text.clone().unwrap_or_default(),
                                modifiers: modifiers_from_bits(msg.modifiers.unwrap_or(0)),
                                mac: false,
                            };
                            let started = Instant::now();
                            let _ = session.injector.key(event).await;
                            self.metrics.record_input(started.elapsed());
                        }
                        "text" => {
                            if let Some(text) = &msg.text {
                                let started = Instant::now();
                                let _ = session.injector.insert_text(text).await;
                                self.metrics.record_input(started.elapsed());
                            }
                        }
                        "ime" => {
                            let text = msg.text.clone().unwrap_or_default();
                            let started = Instant::now();
                            let _ = session.injector.ime_composition(&text, msg.selection_start.unwrap_or(0), msg.selection_end.unwrap_or(0)).await;
                            self.metrics.record_input(started.elapsed());
                        }
                        "touch" => {
                            if !touch_emulated {
                                let _ = session.injector.touch_emulation(true).await;
                                touch_emulated = true;
                            }
                            let started = Instant::now();
                            let _ = self.handle_touch(&session, &msg, &mappings).await;
                            self.metrics.record_input(started.elapsed());
                        }
                        "focus" => {
                            let started = Instant::now();
                            let _ = session.injector.focus().await;
                            self.metrics.record_input(started.elapsed());
                        }
                        "release" => {
                            let _ = self.control.release(&challenge_id);
                            break;
                        }
                        _ => {}
                    }
                }
                Message::Close(_) => break,
                Message::Binary(_) => {}
                _ => {}
            }
        }
        forwarders.abort_all();
        // Dropped without release while controlling: start the reconnect grace now. A resume
        // within it keeps `human_active`; otherwise the lease fails `human_disconnected`,
        // credentials are revoked and the fallback is signalled.
        if self.control.note_disconnected(&challenge_id, &conn_id).is_some() {
            let control = self.control.clone();
            let grace = control.disconnect_grace();
            tokio::spawn(async move {
                tokio::time::sleep(grace).await;
                control.expire_disconnected_now();
            });
        }
        // Ask the pump to cancel any held button, then let it drain.
        let _ = pointer_tx.try_send(PointerCmd::Cancel { modifiers: Modifiers::NONE, received: Instant::now() });
        drop(pointer_tx);
        let _ = tokio::time::timeout(Duration::from_millis(250), pump).await;
        // Drain queued replies (e.g. `substituted`) before closing instead of aborting them.
        drop(out_tx);
        let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
    }

    /// Returns `((), session, challenge_id)` on success after sending `auth_ok`; on failure sends a
    /// generic error and returns `None`. The resume ticket travels only in this reply.
    async fn authenticate(&self, msg: &ClientMsg, out_tx: &mpsc::Sender<OutMsg>, conn_id: &str) -> Option<(Arc<RegisteredSession>, String)> {
        let fail = |code: &str| OutMsg::Text(error_json(code));
        let kind = match msg.kind.as_str() {
            "auth" => TokenKind::Auth,
            "resume" => TokenKind::Resume,
            _ => {
                let _ = out_tx.try_send(fail("auth_failed"));
                return None;
            }
        };
        let token = msg.token.clone().unwrap_or_default();
        if token.is_empty() || msg.protocol == Some(0) || (msg.protocol.is_some() && msg.protocol != Some(PROTOCOL_VERSION)) {
            let _ = out_tx.try_send(fail("auth_failed"));
            return None;
        }
        // Scope claims, when present, must match the token bind; a mismatch spends nothing.
        let peeked = TokenService::peek(&token);
        if let Some(bind) = &peeked {
            let claimed = [
                (msg.raptor_id.as_deref(), &bind.raptor_id),
                (msg.tab_id.as_deref(), &bind.tab_id),
                (msg.origin.as_deref(), &bind.origin),
                (msg.challenge_id.as_deref(), &bind.challenge_id),
            ];
            if claimed.iter().any(|(claim, bound)| claim.is_some_and(|c| c != bound.as_str())) {
                let _ = out_tx.try_send(fail("auth_failed"));
                return None;
            }
        }
        let Some(bind) = peeked else {
            let _ = out_tx.try_send(fail("auth_failed"));
            return None;
        };
        // This server must host the claimed session (cross-server scope rejection).
        let session = {
            let sessions = self.sessions.lock().unwrap();
            sessions.get(&bind.challenge_id).cloned()
        };
        let Some(session) = session else {
            let _ = out_tx.try_send(fail("auth_failed"));
            return None;
        };
        match self.control.authenticate_conn(&token, kind, conn_id) {
            Ok((view, resume)) => {
                let reply = json!({
                    "protocol": PROTOCOL_VERSION,
                    "type": "auth_ok",
                    "challenge_id": view.challenge_id,
                    "raptor_id": view.raptor_id,
                    "tab_id": view.tab_id,
                    "origin": view.origin,
                    "state": view.state.as_str(),
                    "resume_token": resume.token(),
                    "resume_expires_unix": resume.bind().exp_unix,
                })
                .to_string();
                let challenge_id = view.challenge_id.clone();
                if out_tx.try_send(OutMsg::Text(reply)).is_err() {
                    return None;
                }
                Some((session, challenge_id))
            }
            Err(error) => {
                let _ = out_tx.try_send(OutMsg::Text(error_json(error.code())));
                None
            }
        }
    }

    async fn handle_touch(&self, session: &RegisteredSession, msg: &ClientMsg, mappings: &Arc<Mutex<MappingTracker>>) -> Result<()> {
        let mapping = mappings.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).active();
        let (cw, ch) = client_size(msg, mapping);
        let points: Vec<TouchPoint> = msg
            .points
            .iter()
            .map(|p| {
                let (x, y) = mapping.client_to_css(p.x, p.y, cw, ch);
                TouchPoint { x, y, id: p.id }
            })
            .collect();
        if points.is_empty() {
            return Err(StreamError::BadRequest);
        }
        let phase = msg.phase.as_deref().unwrap_or("move");
        match phase {
            "down" => {
                session.hub.begin_crop_pointer();
            }
            "up" => {
                session.hub.end_crop_pointer();
            }
            "cancel" => {
                session.hub.cancel_crop_pointer();
            }
            _ => {}
        }
        session.injector.touch(phase, &points).await
    }

    async fn handle_pointer(
        &self,
        session: &RegisteredSession,
        msg: &ClientMsg,
        pump: &mpsc::Sender<PointerCmd>,
        slot: &MoveSlot,
        mappings: &Arc<Mutex<MappingTracker>>,
    ) -> Result<()> {
        let received = Instant::now();
        let mapping = mappings.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).active();
        let (x, y) = (msg.x.ok_or(StreamError::BadRequest)?, msg.y.ok_or(StreamError::BadRequest)?);
        let (cw, ch) = client_size(msg, mapping);
        let css = mapping.client_to_css(x, y, cw, ch);
        let modifiers = modifiers_from_bits(msg.modifiers.unwrap_or(0));
        let phase = msg.phase.as_deref().unwrap_or("move");
        let click_count = msg.click_count.unwrap_or(1);
        let button = pointer_button(msg);

        if msg.pointer_type.as_deref() == Some("touch") {
            let touch_phase = match phase {
                "down" => "touchStart",
                "up" => "touchEnd",
                "cancel" => "touchCancel",
                _ => "touchMove",
            };
            match phase {
                "down" => {
                    session.hub.begin_crop_pointer();
                }
                "up" => {
                    session.hub.end_crop_pointer();
                }
                "cancel" => {
                    session.hub.cancel_crop_pointer();
                }
                _ => {}
            }
            session.injector.touch(touch_phase, &[TouchPoint { x: css.0, y: css.1, id: 0 }]).await?;
            self.metrics.record_input(received.elapsed());
            return Ok(());
        }

        match phase {
            "down" => {
                // A hover pending before the press is obsolete; moves sent after it are not.
                slot.take();
                session.hub.begin_crop_pointer();
                pump.send(PointerCmd::Down { css, button, click_count, modifiers, received }).await.map_err(|_| StreamError::Internal)?;
            }
            "move" => {
                if slot.push(MovePoint { css, modifiers, received }) {
                    self.metrics.note_input_coalesced(1);
                }
            }
            "up" => {
                session.hub.end_crop_pointer();
                pump.send(PointerCmd::Up { css, button, click_count, modifiers, received }).await.map_err(|_| StreamError::Internal)?;
            }
            "wheel" => {
                session
                    .injector
                    .pointer(PointerEvent::Wheel { x: css.0, y: css.1, delta_x: msg.delta_x.unwrap_or(0.0), delta_y: msg.delta_y.unwrap_or(0.0), modifiers })
                    .await?;
                self.metrics.record_input(received.elapsed());
            }
            "cancel" => {
                session.hub.cancel_crop_pointer();
                pump.send(PointerCmd::Cancel { modifiers, received }).await.map_err(|_| StreamError::Internal)?;
            }
            _ => return Err(StreamError::BadRequest),
        }
        Ok(())
    }
}

/// Clamp a crop into the viewport (a stray lease rect can never capture outside the page).
fn clamp_crop(crop: Crop, viewport: (f64, f64)) -> Crop {
    let x = crop.x.clamp(0.0, viewport.0.max(0.0));
    let y = crop.y.clamp(0.0, viewport.1.max(0.0));
    Crop { x, y, width: crop.width.clamp(1.0, (viewport.0 - x).max(1.0)), height: crop.height.clamp(1.0, (viewport.1 - y).max(1.0)) }
}

fn error_json(code: &str) -> String {
    json!({ "protocol": PROTOCOL_VERSION, "type": "error", "code": code }).to_string()
}

fn client_size(msg: &ClientMsg, mapping: ViewMapping) -> (f64, f64) {
    let cw = msg.client_width.filter(|v| *v > 0.0).unwrap_or(mapping.crop.width.max(1.0));
    let ch = msg.client_height.filter(|v| *v > 0.0).unwrap_or(mapping.crop.height.max(1.0));
    (cw, ch)
}

fn pointer_button(msg: &ClientMsg) -> MouseButton {
    if let Some(name) = &msg.button
        && let Some(button) = MouseButton::from_name(name)
    {
        return button;
    }
    button_from_bit(msg.buttons.unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RA-STREAM-07: a frame the full outbound queue refuses is dropped-not-blocked and counted — never silent —
    /// and accepted frames count as sent. The counters are metadata only.
    #[test]
    fn enqueue_frame_counts_sent_and_dropped() {
        let metrics = MetricsInner::default();
        let (tx, mut rx) = mpsc::channel::<OutMsg>(2);
        assert!(enqueue_frame(&tx, &metrics, vec![1]));
        assert!(enqueue_frame(&tx, &metrics, vec![2]));
        assert!(!enqueue_frame(&tx, &metrics, vec![3]), "a full queue drops the frame");
        assert!(!enqueue_frame(&tx, &metrics, vec![4]), "still full, still counted");
        let snapshot = metrics.snapshot();
        assert_eq!(snapshot.frames_sent, 2);
        assert_eq!(snapshot.dropped_frames, 2);
        assert_eq!(snapshot.coalesced_frames, 0);
        assert_eq!(snapshot.status_dropped, 0);
        assert_eq!(snapshot.frame_age_p95_ms, 0);
        assert_eq!(snapshot.capture_p95_ms, 0);
        assert_eq!(snapshot.input_dispatch_p95_ms, 0);
        assert_eq!(snapshot.frame_bytes_avg, 0);
        assert_eq!(snapshot.input_coalesced, 0);
        assert!(snapshot.fps_x10 > 0, "delivered frames rate is populated: {snapshot:?}");
        // A slot freed by the consumer lets the next frame in again.
        assert!(matches!(rx.try_recv(), Ok(OutMsg::Binary(bytes)) if bytes == [1]));
        assert!(enqueue_frame(&tx, &metrics, vec![5]));
        assert_eq!(metrics.snapshot().frames_sent, 3);
        // A closed writer counts as dropped (the frame is lost either way), never a panic.
        drop(rx);
        assert!(!enqueue_frame(&tx, &metrics, vec![6]));
        assert_eq!(metrics.snapshot().dropped_frames, 3);
    }

    /// RA-STREAM-07: forwarded status events carry the frame counters as metadata, without touching the lease
    /// payload; a non-JSON payload passes through untouched.
    #[test]
    fn status_text_carries_frame_counters() {
        let metrics = MetricsInner::default();
        metrics.frames_sent.fetch_add(7, Ordering::Relaxed);
        metrics.dropped_frames.fetch_add(3, Ordering::Relaxed);
        metrics.note_coalesced(5);
        let text = status_text_with_metrics(r#"{"protocol":1,"type":"status","state":"human_active"}"#, &metrics);
        let value: serde_json::Value = serde_json::from_str(&text).expect("still JSON");
        assert_eq!(value["state"], "human_active");
        assert_eq!(value["frames_sent"], 7);
        assert_eq!(value["dropped_frames"], 3);
        assert_eq!(value["coalesced_frames"], 5);
        assert_eq!(status_text_with_metrics("not json", &metrics), "not json");
    }

    #[test]
    fn client_ws_inbound_cap_is_explicitly_bounded() {
        let config = client_ws_config();
        assert_eq!(MAX_CLIENT_MESSAGE_BYTES, 1024 * 1024);
        assert_eq!(config.max_message_size, Some(MAX_CLIENT_MESSAGE_BYTES));
        assert_eq!(config.max_frame_size, Some(MAX_CLIENT_MESSAGE_BYTES));
    }
}
