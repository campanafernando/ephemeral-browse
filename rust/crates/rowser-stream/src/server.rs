//! Loopback WebSocket transport (internal detail behind `take_over`/`release`).
//!
//! One WS connection per human session: the first frame is the capability `auth` (or rotating
//! `resume`), then binary JPEG frames (`[u32 len][header JSON][jpeg]`, monotonic seq, latest-only
//! hub with an ack window for drop-not-block backpressure) flow server→client and faithful input
//! JSON flows client→server into CDP. Reconnection is a new WS with the resume ticket; the frame
//! hub and its sequence survive disconnects.

use std::collections::HashMap;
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
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};

use crate::coords::{AckWindow, Crop, ViewMapping, interpolate_points, step_point};
use crate::inject::{InputInjector, TabInjector, TouchPoint, button_from_bit, modifiers_from_bits};
use crate::protocol::{ClientMsg, FrameHeader, PROTOCOL_VERSION, encode_frame};
use crate::state::HumanControl;
use crate::token::{TokenKind, TokenService, random_id};
use crate::{KeyEvent, Result, StreamError};

const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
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

/// One published frame.
#[derive(Debug, Clone)]
pub struct FrameData {
    pub seq: u64,
    pub jpeg: Arc<Vec<u8>>,
    pub device_width: Option<f64>,
    pub device_height: Option<f64>,
    pub fallback: bool,
    pub at_unix_ms: u64,
}

/// Latest-only frame hub for one session. Publishing never blocks senders; slow consumers skip
/// intermediate frames (their `watch` receiver sees the newest value).
pub struct FrameHub {
    tx: watch::Sender<Option<Arc<FrameData>>>,
    stop_tx: watch::Sender<bool>,
    seq: AtomicU64,
    stopped: AtomicBool,
}

impl FrameHub {
    pub fn manual() -> Arc<Self> {
        let (tx, _) = watch::channel(None);
        let (stop_tx, _) = watch::channel(false);
        Arc::new(Self {
            tx,
            stop_tx,
            seq: AtomicU64::new(0),
            stopped: AtomicBool::new(false),
        })
    }

    /// Pump frames from the tab's native screencast (CDP `Page.startScreencast` + ack, with the
    /// driver-side screenshot fallback), or poll JPEG screenshots when no screencast exists.
    pub fn spawn_for_tab(tab: Arc<dyn TabDriver>, frame_rate: u32, quality: u32) -> Arc<Self> {
        let hub = Self::manual();
        let pump_hub = hub.clone();
        let mut stop_rx = hub.stop_tx.subscribe();
        tokio::spawn(async move {
            if let Some(screencast) = tab.capture().screencast() {
                match screencast
                    .start(ScreencastOptions {
                        frame_rate: frame_rate.clamp(1, 60),
                        quality: quality.clamp(1, 100),
                    })
                    .await
                {
                    Ok(mut sub) => {
                        loop {
                            tokio::select! {
                                _ = stop_rx.changed() => break,
                                frame = sub.recv() => match frame {
                                    Some(frame) => pump_hub.publish(frame.jpeg.clone(), frame.device_width, frame.device_height, frame.fallback),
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
                if *stop_rx.borrow() {
                    break;
                }
                let shot = tab
                    .screenshot(browse_core::Screenshot {
                        format: browse_core::ImageFormat::Jpeg,
                        quality: Some(quality.clamp(1, 100) as i64),
                        area: browse_core::ScreenshotArea::Viewport,
                        scale: 1.0,
                    })
                    .await;
                if let Ok(image) = shot {
                    pump_hub.publish(Arc::new(image.bytes), None, None, true);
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
    pub fn spawn_for_tab_cropped(
        tab: Arc<dyn TabDriver>,
        crop: Crop,
        viewport: (f64, f64),
        dpr: f64,
        quality: u32,
        fps: u32,
    ) -> Arc<Self> {
        let hub = Self::manual();
        let pump_hub = hub.clone();
        let mut stop_rx = hub.stop_tx.subscribe();
        let crop = clamp_crop(crop, viewport);
        let dpr = if dpr > 0.0 { dpr } else { 1.0 };
        let quality = quality.clamp(1, 100);
        let interval = Duration::from_millis(u64::from(1000 / fps.clamp(1, 30)).max(50));
        tokio::spawn(async move {
            loop {
                if *stop_rx.borrow() {
                    break;
                }
                let started = Instant::now();
                let params = json!({
                    "format": "jpeg",
                    "quality": quality,
                    "clip": { "x": crop.x, "y": crop.y, "width": crop.width, "height": crop.height, "scale": 1 },
                });
                if let Ok(value) = tab.protocol_send("Page.captureScreenshot", params).await
                    && let Some(data) = value.get("data").and_then(serde_json::Value::as_str)
                    && let Ok(bytes) = BASE64.decode(data)
                {
                    pump_hub.publish(
                        Arc::new(bytes),
                        Some(crop.width * dpr),
                        Some(crop.height * dpr),
                        false,
                    );
                }
                let elapsed = started.elapsed();
                if elapsed < interval {
                    tokio::select! {
                        _ = stop_rx.changed() => break,
                        _ = tokio::time::sleep(interval - elapsed) => {}
                    }
                }
            }
        });
        hub
    }

    pub fn publish(
        &self,
        jpeg: Arc<Vec<u8>>,
        device_width: Option<f64>,
        device_height: Option<f64>,
        fallback: bool,
    ) {
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let frame = Arc::new(FrameData {
            seq,
            jpeg,
            device_width,
            device_height,
            fallback,
            at_unix_ms: now_ms(),
        });
        self.tx.send_replace(Some(frame));
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<Arc<FrameData>>> {
        self.tx.subscribe()
    }

    pub fn latest_seq(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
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
        Self {
            injector,
            hub,
            mapping,
        }
    }
}

enum OutMsg {
    Text(String),
    Binary(Vec<u8>),
}

/// Loopback WS server hosting any number of human sessions, keyed by challenge id.
pub struct StreamServer {
    control: Arc<HumanControl>,
    sessions: Arc<Mutex<HashMap<String, Arc<RegisteredSession>>>>,
    accept_task: Mutex<Option<tokio::task::AbortHandle>>,
}

impl StreamServer {
    pub fn new(control: Arc<HumanControl>) -> Self {
        Self {
            control,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            accept_task: Mutex::new(None),
        }
    }

    pub fn register(&self, challenge_id: &str, session: RegisteredSession) {
        self.sessions
            .lock()
            .unwrap()
            .insert(challenge_id.to_string(), Arc::new(session));
    }

    /// Register a real tab: CDP screencast frames + faithful CDP input injection.
    pub fn register_tab(&self, challenge_id: &str, tab: Arc<dyn TabDriver>, mapping: ViewMapping) {
        let hub = FrameHub::spawn_for_tab(tab.clone(), 20, 70);
        self.register(
            challenge_id,
            RegisteredSession::new(Arc::new(TabInjector::new(tab)), hub, mapping),
        );
    }

    /// Register a real tab with server-side regional capture: frames contain only the lease crop
    /// (`Page.captureScreenshot` + `clip`), input mapping is the same as [`Self::register_tab`].
    pub fn register_tab_cropped(
        &self,
        challenge_id: &str,
        tab: Arc<dyn TabDriver>,
        mapping: ViewMapping,
        quality: u32,
        fps: u32,
    ) {
        let hub = FrameHub::spawn_for_tab_cropped(
            tab.clone(),
            mapping.crop,
            (mapping.viewport_width, mapping.viewport_height),
            mapping.device_pixel_ratio,
            quality,
            fps,
        );
        self.register(
            challenge_id,
            RegisteredSession::new(Arc::new(TabInjector::new(tab)), hub, mapping),
        );
    }

    pub fn unregister(&self, challenge_id: &str) {
        if let Some(session) = self.sessions.lock().unwrap().remove(challenge_id) {
            session.hub.stop();
        }
    }

    pub fn session_count(&self) -> usize {
        self.sessions.lock().unwrap().len()
    }

    /// Bind loopback on an ephemeral port and serve until `shutdown`.
    pub async fn bind(&self) -> Result<std::net::SocketAddr> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| StreamError::Internal)?;
        let addr = listener.local_addr().map_err(|_| StreamError::Internal)?;
        self.serve_on(listener);
        Ok(addr)
    }

    pub fn serve_on(&self, listener: TcpListener) {
        let server = ServerHandle {
            control: self.control.clone(),
            sessions: self.sessions.clone(),
        };
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    break;
                };
                let handle = server.clone();
                tokio::spawn(async move {
                    handle.handle(stream).await;
                });
            }
        });
        *self.accept_task.lock().unwrap() = Some(task.abort_handle());
    }

    pub async fn shutdown(&self) {
        if let Some(handle) = self.accept_task.lock().unwrap().take() {
            handle.abort();
        }
        let sessions: Vec<Arc<RegisteredSession>> =
            self.sessions.lock().unwrap().values().cloned().collect();
        for session in sessions {
            session.hub.stop();
        }
    }
}

#[derive(Clone)]
struct ServerHandle {
    control: Arc<HumanControl>,
    // Shared with StreamServer (same Mutex map under Arc via clone of the Arc<Mutex<..>>? see below).
    sessions: Arc<Mutex<HashMap<String, Arc<RegisteredSession>>>>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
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
}

impl MoveSlot {
    fn push(&self, point: MovePoint) {
        *self.latest.lock().unwrap() = Some(point);
        self.notify.notify_one();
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
    Down {
        css: (f64, f64),
        button: MouseButton,
        click_count: u32,
        modifiers: Modifiers,
    },
    Up {
        css: (f64, f64),
        button: MouseButton,
        click_count: u32,
        modifiers: Modifiers,
    },
    Cancel {
        modifiers: Modifiers,
    },
}

/// Pointer pump: owns the drag path and drives it toward the latest target at ~8ms cadence
/// (dispatch-bound in practice). `down`/`up`/`cancel` are handled between steps, so they never
/// wait behind a queue of stale moves; `up` flushes the remaining path with a bounded, sleep-free
/// burst before releasing the button.
async fn run_pointer_pump(
    injector: Arc<dyn InputInjector>,
    mut commands: mpsc::Receiver<PointerCmd>,
    slot: Arc<MoveSlot>,
) {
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
                    PointerCmd::Down { css, button, click_count, modifiers } => {
                        let _ = injector.pointer(PointerEvent::Move { x: css.0, y: css.1, modifiers }).await;
                        let _ = injector.pointer(PointerEvent::Down { x: css.0, y: css.1, button, click_count, modifiers }).await;
                        last = Some(css);
                        dragging = true;
                    }
                    PointerCmd::Up { css, button, click_count, modifiers } => {
                        // One shared budget: the pending target and the up point together can
                        // never cost more than UP_FLUSH_MAX_STEPS dispatches.
                        let mut budget = UP_FLUSH_MAX_STEPS;
                        if let Some(pending) = slot.take() {
                            flush_toward(&*injector, &mut last, pending.css, pending.modifiers, &mut budget).await;
                        }
                        flush_toward(&*injector, &mut last, css, modifiers, &mut budget).await;
                        let _ = injector.pointer(PointerEvent::Up { x: css.0, y: css.1, button, click_count, modifiers }).await;
                        last = Some(css);
                        dragging = false;
                    }
                    PointerCmd::Cancel { modifiers } => {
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
        let dispatches = batch.iter().map(|point| {
            injector.pointer(PointerEvent::Move {
                x: point.0,
                y: point.1,
                modifiers,
            })
        });
        futures_util::future::join_all(dispatches).await;
        *last = batch.last().copied();
    }
}

impl ServerHandle {
    async fn handle(&self, stream: TcpStream) {
        let socket: WebSocketStream<TcpStream> = match accept_async(stream).await {
            Ok(socket) => socket,
            Err(_) => return,
        };
        // One id per connection: the lease records who is driving, so a second operator is
        // refused while this one is attached and a replaced connection stops being accepted.
        let conn_id = random_id(8);
        let (mut ws_tx, mut ws_rx) = socket.split();
        let (out_tx, mut out_rx) = mpsc::channel::<OutMsg>(OUT_QUEUE);
        let writer = tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                let wire = match msg {
                    OutMsg::Text(text) => Message::Text(text.into()),
                    OutMsg::Binary(bytes) => Message::Binary(bytes.into()),
                };
                if ws_tx.send(wire).await.is_err() {
                    break;
                }
            }
            let _ = ws_tx.send(Message::Close(None)).await;
        });

        // First frame: auth / resume.
        let first = tokio::time::timeout(AUTH_TIMEOUT, ws_rx.next()).await;
        let Ok(Some(Ok(first))) = first else {
            drop(out_tx);
            let _ = tokio::time::timeout(Duration::from_millis(200), writer).await;
            return;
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
        let pump = tokio::spawn(run_pointer_pump(
            session.injector.clone(),
            pointer_rx,
            move_slot.clone(),
        ));

        // Frame + status forwarders, aborted when this connection ends.
        let ack_window = Arc::new(Mutex::new(AckWindow::new(ACK_WINDOW)));
        let mut forwards: Vec<tokio::task::AbortHandle> = Vec::new();
        {
            let mut frames_rx = session.hub.subscribe();
            let frame_tx = out_tx.clone();
            let ack = ack_window.clone();
            let mapping = session.mapping;
            forwards.push(
                tokio::spawn(async move {
                    loop {
                        if frames_rx.changed().await.is_err() {
                            break;
                        }
                        let Some(frame) = frames_rx.borrow().clone() else {
                            continue;
                        };
                        if !ack.lock().unwrap().should_forward(frame.seq) {
                            continue; // drop-not-block: the hub already holds only the latest
                        }
                        let header = FrameHeader {
                            protocol: PROTOCOL_VERSION,
                            kind: "frame".into(),
                            seq: frame.seq,
                            at_unix_ms: frame.at_unix_ms,
                            viewport_width: mapping.viewport_width,
                            viewport_height: mapping.viewport_height,
                            device_width: frame.device_width,
                            device_height: frame.device_height,
                            device_pixel_ratio: mapping.device_pixel_ratio,
                            crop: mapping.crop,
                            fallback: frame.fallback,
                        };
                        let bytes = encode_frame(&header, &frame.jpeg);
                        if frame_tx.try_send(OutMsg::Binary(bytes)).is_err() {
                            // Slow consumer: drop this frame rather than block the hub.
                            continue;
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
            forwards.push(
                tokio::spawn(async move {
                    loop {
                        match events.recv().await {
                            Ok(event) if event.challenge_id == wanted => {
                                let text = serde_json::to_string(&event).unwrap_or_default();
                                if status_tx.try_send(OutMsg::Text(text)).is_err() {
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

        while let Some(next) = ws_rx.next().await {
            let Ok(message) = next else { break };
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
                            }
                        }
                        "ping" => {
                            let _ = out_tx.try_send(OutMsg::Text(
                                json!({ "protocol": PROTOCOL_VERSION, "type": "pong" }).to_string(),
                            ));
                        }
                        "pointer" => {
                            let _ = self
                                .handle_pointer(&session, &msg, &pointer_tx, &move_slot)
                                .await;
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
                            let _ = session.injector.key(event).await;
                        }
                        "text" => {
                            if let Some(text) = &msg.text {
                                let _ = session.injector.insert_text(text).await;
                            }
                        }
                        "ime" => {
                            let text = msg.text.clone().unwrap_or_default();
                            let _ = session
                                .injector
                                .ime_composition(
                                    &text,
                                    msg.selection_start.unwrap_or(0),
                                    msg.selection_end.unwrap_or(0),
                                )
                                .await;
                        }
                        "touch" => {
                            let _ = self.handle_touch(&session, &msg).await;
                        }
                        "focus" => {
                            let _ = session.injector.focus().await;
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
        for handle in forwards {
            handle.abort();
        }
        // Dropped without release while controlling: start the reconnect grace now. A resume
        // within it keeps `human_active`; otherwise the lease fails `human_disconnected`,
        // credentials are revoked and the fallback is signalled.
        if self
            .control
            .note_disconnected(&challenge_id, &conn_id)
            .is_some()
        {
            let control = self.control.clone();
            let grace = control.disconnect_grace();
            tokio::spawn(async move {
                tokio::time::sleep(grace).await;
                control.expire_disconnected_now();
            });
        }
        // Ask the pump to cancel any held button, then let it drain.
        let _ = pointer_tx.try_send(PointerCmd::Cancel {
            modifiers: Modifiers::NONE,
        });
        drop(pointer_tx);
        let _ = tokio::time::timeout(Duration::from_millis(250), pump).await;
        // Drain queued replies (e.g. `substituted`) before closing instead of aborting them.
        drop(out_tx);
        let _ = tokio::time::timeout(Duration::from_millis(500), writer).await;
    }

    /// Returns `((), session, challenge_id)` on success after sending `auth_ok`; on failure sends a
    /// generic error and returns `None`. The resume ticket travels only in this reply.
    async fn authenticate(
        &self,
        msg: &ClientMsg,
        out_tx: &mpsc::Sender<OutMsg>,
        conn_id: &str,
    ) -> Option<(Arc<RegisteredSession>, String)> {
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
        if token.is_empty()
            || msg.protocol == Some(0)
            || (msg.protocol.is_some() && msg.protocol != Some(PROTOCOL_VERSION))
        {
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
            if claimed
                .iter()
                .any(|(claim, bound)| claim.is_some_and(|c| c != bound.as_str()))
            {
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

    async fn handle_touch(&self, session: &RegisteredSession, msg: &ClientMsg) -> Result<()> {
        let (cw, ch) = client_size(msg, session.mapping);
        let points: Vec<TouchPoint> = msg
            .points
            .iter()
            .map(|p| {
                let (x, y) = session.mapping.client_to_css(p.x, p.y, cw, ch);
                TouchPoint { x, y, id: p.id }
            })
            .collect();
        if points.is_empty() {
            return Err(StreamError::BadRequest);
        }
        session
            .injector
            .touch(msg.phase.as_deref().unwrap_or("move"), &points)
            .await
    }

    async fn handle_pointer(
        &self,
        session: &RegisteredSession,
        msg: &ClientMsg,
        pump: &mpsc::Sender<PointerCmd>,
        slot: &MoveSlot,
    ) -> Result<()> {
        let (x, y) = (
            msg.x.ok_or(StreamError::BadRequest)?,
            msg.y.ok_or(StreamError::BadRequest)?,
        );
        let (cw, ch) = client_size(msg, session.mapping);
        let css = session.mapping.client_to_css(x, y, cw, ch);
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
            session
                .injector
                .touch(
                    touch_phase,
                    &[TouchPoint {
                        x: css.0,
                        y: css.1,
                        id: 0,
                    }],
                )
                .await?;
            return Ok(());
        }

        match phase {
            "down" => {
                // A hover pending before the press is obsolete; moves sent after it are not.
                slot.take();
                pump.send(PointerCmd::Down {
                    css,
                    button,
                    click_count,
                    modifiers,
                })
                .await
                .map_err(|_| StreamError::Internal)?;
            }
            "move" => slot.push(MovePoint { css, modifiers }),
            "up" => {
                pump.send(PointerCmd::Up {
                    css,
                    button,
                    click_count,
                    modifiers,
                })
                .await
                .map_err(|_| StreamError::Internal)?;
            }
            "wheel" => {
                session
                    .injector
                    .pointer(PointerEvent::Wheel {
                        x: css.0,
                        y: css.1,
                        delta_x: msg.delta_x.unwrap_or(0.0),
                        delta_y: msg.delta_y.unwrap_or(0.0),
                        modifiers,
                    })
                    .await?;
            }
            "cancel" => {
                pump.send(PointerCmd::Cancel { modifiers })
                    .await
                    .map_err(|_| StreamError::Internal)?;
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
    Crop {
        x,
        y,
        width: crop.width.clamp(1.0, (viewport.0 - x).max(1.0)),
        height: crop.height.clamp(1.0, (viewport.1 - y).max(1.0)),
    }
}

fn error_json(code: &str) -> String {
    json!({ "protocol": PROTOCOL_VERSION, "type": "error", "code": code }).to_string()
}

fn client_size(msg: &ClientMsg, mapping: ViewMapping) -> (f64, f64) {
    let cw = msg
        .client_width
        .filter(|v| *v > 0.0)
        .unwrap_or(mapping.crop.width.max(1.0));
    let ch = msg
        .client_height
        .filter(|v| *v > 0.0)
        .unwrap_or(mapping.crop.height.max(1.0));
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
