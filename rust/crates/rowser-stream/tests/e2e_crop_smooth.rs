//! P0 smooth crop E2E with a synthetic own loopback drag-piece puzzle and pinned headless Chrome
//! (own fixture; no real captcha, no bypass/solver): element-bound crop with padding, header
//! view/generation/capture_ms/age_ms/image_scale/stale/crop_source, follow + freeze between
//! pointerdown/up, input mapping only after ack, 2D diagonal drag, metrics/histograms and zero
//! frames persisted on disk (scratch dir stays empty). Skips without Chrome.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::{CallOptions, Evaluated, FrameId, Realm, TabDriver, TabOptions, World};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::crop::{CropSource, RectCss};
use rowser_stream::inject::TabInjector;
use rowser_stream::protocol::{FrameView, decode_frame, looks_like_jpeg};
use rowser_stream::server::{CropCaptureConfig, FrameHub, RegisteredSession, StreamServer};
use rowser_stream::state::{HumanControl, LeaseState};
use rowser_stream::token::unix_now_ms;
use rowser_stream::token::{StreamKey, TokenService};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

type WsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME").or_else(|| std::env::var_os("BROWSE_TEST_CHROME")) {
        return Some(PathBuf::from(path));
    }
    let pinned = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    if pinned.is_file() {
        return Some(pinned);
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        for name in ["google-chrome", "chromium", "chromium-browser", "chrome"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

const PUZZLE_PAGE: &str = r##"<!doctype html><html><head><title>synthetic drag puzzle</title>
<style>
body{margin:0;background:#e2e8f0}
#challenge{position:absolute;left:40px;top:30px;width:460px;height:220px;background:#fff;border:1px solid #94a3b8}
#track{position:absolute;left:20px;top:40px;width:420px;height:120px;background:#dbeafe;border:1px solid #64748b}
#piece{position:absolute;left:0;top:0;width:48px;height:48px;background:#d9531e;border-radius:4px}
#done{position:absolute;right:8px;bottom:8px;width:48px;height:48px;border:2px dashed #0f172a}
#status{position:absolute;left:20px;top:180px;font:12px sans-serif}
</style></head><body>
<div id="challenge"><div id="track"><div id="piece"></div></div><div id="done"></div><p id="status">drag the piece</p></div>
<script>
window.__verified=false; window.__moves=0; window.__downAt=0; window.__span=0; window.__states=[]; window.__last=null;
let dragging=false;
const track=document.getElementById('track'), piece=document.getElementById('piece');
piece.addEventListener('pointerdown', e=>{ dragging=true; window.__downAt=performance.now(); try{piece.setPointerCapture(e.pointerId);}catch(_){} });
document.addEventListener('pointermove', e=>{
  window.__last=[e.clientX,e.clientY];
  if(!dragging) return;
  window.__moves++;
  const r=track.getBoundingClientRect(); const pr=piece.getBoundingClientRect();
  const x=Math.max(0, Math.min(r.width-pr.width, e.clientX-r.left-pr.width/2));
  const y=Math.max(0, Math.min(r.height-pr.height, e.clientY-r.top-pr.height/2));
  piece.style.left=x+'px'; piece.style.top=y+'px';
  window.__states.push([Math.round(x),Math.round(y)]);
});
document.addEventListener('pointerup', e=>{
  if(!dragging) return;
  dragging=false;
  window.__span=performance.now()-window.__downAt;
  const r=track.getBoundingClientRect(); const pr=piece.getBoundingClientRect();
  const cx=(pr.left+pr.width/2)-r.left, cy=(pr.top+pr.height/2)-r.top;
  window.__verified = window.__moves>=8 && window.__span>=80 && cx>=r.width-30 && cy>=r.height-30;
  document.getElementById('status').textContent = window.__verified ? 'verified' : 'rejected moves='+window.__moves+' span='+Math.round(window.__span)+' c='+Math.round(cx)+','+Math.round(cy);
});
</script></body></html>"##;

async fn serve_html(page: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

async fn eval_opt(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Main };
    match tab.evaluate(&realm, expression, CallOptions::default()).await {
        Ok(Ok(Evaluated::Json(value))) => Some(value),
        _ => None,
    }
}

async fn eval(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Value {
    eval_opt(tab, frame, expression).await.unwrap_or_else(|| panic!("evaluating {expression}"))
}

async fn wait_for_load(tab: &dyn TabDriver, url: &str) -> FrameId {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.first()
            && eval_opt(tab, &main.id, "document.readyState").await.as_ref().and_then(Value::as_str) == Some("complete")
            && eval_opt(tab, &main.id, "location.href").await.as_ref().and_then(Value::as_str) == Some(url)
        {
            return main.id.clone();
        }
        assert!(Instant::now() < deadline, "fixture at {url} never finished loading");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn ws_auth(addr: std::net::SocketAddr, msg: Value) -> (WsStream, Value) {
    let (mut ws, _) = connect_async(format!("ws://{addr}/")).await.expect("ws connect");
    ws.send(Message::Text(msg.to_string().into())).await.expect("send auth");
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let value: Value = serde_json::from_str(&text).expect("json");
                if value["type"] != "frame" {
                    return (ws, value);
                }
            }
            Ok(Some(Ok(_))) => continue,
            other => panic!("waiting for auth reply: {other:?}"),
        }
    }
}

async fn ws_recv_frame(ws: &mut WsStream, what: &str) -> (rowser_stream::protocol::FrameHeader, Vec<u8>) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for {what}");
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                let (header, body) = decode_frame(&bytes).expect("binary frame framing");
                return (header, body.to_vec());
            }
            Ok(Some(Ok(_))) => continue,
            other => panic!("waiting for {what}: {other:?}"),
        }
    }
}

async fn send_json(ws: &mut WsStream, value: Value) {
    ws.send(Message::Text(value.to_string().into())).await.expect("send ws json");
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut index = 2;
    while index + 4 <= bytes.len() {
        if bytes[index] != 0xFF {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        index += 2;
        if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        let length = u16::from_be_bytes([bytes[index], bytes[index + 1]]) as usize;
        let is_sof = (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            if index + 7 > bytes.len() {
                return None;
            }
            let height = u16::from_be_bytes([bytes[index + 3], bytes[index + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
            return Some((width, height));
        }
        index += length;
    }
    None
}

fn clamp_crop(crop: Crop, viewport: (f64, f64)) -> Crop {
    let x = crop.x.clamp(0.0, viewport.0);
    let y = crop.y.clamp(0.0, viewport.1);
    Crop { x, y, width: crop.width.clamp(1.0, viewport.0 - x), height: crop.height.clamp(1.0, viewport.1 - y) }
}

#[tokio::test]
async fn e2e_smooth_crop_follow_freeze_input_and_zero_frame_files() {
    let Some(executable) = chrome() else {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME/BROWSE_TEST_CHROME)");
        return;
    };
    let url = serve_html(PUZZLE_PAGE).await;
    let origin = url.trim_end_matches('/').to_string();
    let flank = FlankConfig { executable: Some(executable), viewport: Some((800, 600)), ..Default::default() };
    let driver = launch_raptor(flank).await.expect("Raptor launches");
    let target = driver.open(Some(&url), &TabOptions::default()).await.expect("open fixture tab");
    let tab = driver.attach(&target).await.expect("attach fixture tab");
    let frame = wait_for_load(tab.as_ref(), &url).await;

    // Geometry from the page itself: challenge box + 12 px padded/clamped crop.
    let geo = eval(
        tab.as_ref(),
        &frame,
        "(()=>{const c=document.getElementById('challenge').getBoundingClientRect(); const t=document.getElementById('track').getBoundingClientRect(); const p=document.getElementById('piece').getBoundingClientRect(); return {c:[c.x,c.y,c.width,c.height], t:[t.x,t.y,t.width,t.height], p:[p.x,p.y,p.width,p.height], vw:innerWidth, vh:innerHeight};})()",
    )
    .await;
    let nums = |key: &str| -> Vec<f64> { geo[key].as_array().expect("array").iter().map(|v| v.as_f64().expect("number")).collect() };
    let c = nums("c");
    let t = nums("t");
    let p = nums("p");
    let vw = geo["vw"].as_f64().expect("vw");
    let vh = geo["vh"].as_f64().expect("vh");
    let padding = 12.0_f64;
    let initial_crop = clamp_crop(Crop { x: c[0] - padding, y: c[1] - padding, width: c[2] + padding * 2.0, height: c[3] + padding * 2.0 }, (vw, vh));

    let scratch = std::env::temp_dir().join(format!("rowser-stream-e2e-crop-frames-{}-{}", std::process::id(), unix_now_ms()));
    std::fs::create_dir_all(&scratch).expect("scratch dir");
    let _scratch = Scratch(scratch.clone());

    let control = Arc::new(HumanControl::new(Arc::new(TokenService::new(Arc::new(StreamKey::from_bytes([53u8; 32]))))));
    let server = Arc::new(StreamServer::new(control.clone()));
    let begin = control.begin_challenge("raptor-crop", target.as_str(), &origin, "captcha").expect("begin challenge");
    // Production-style tracked crop hub (padding 12, viewport origin 0, dpr 1 from Flank).
    let hub = FrameHub::spawn_for_tab_cropped_configured_gated(
        tab.clone(),
        CropCaptureConfig { crop: initial_crop, viewport: (vw, vh), viewport_origin: (0.0, 0.0), dpr: 1.0, page_zoom: 1.0, quality: 75, fps: 12 },
        None,
    );
    let mapping = ViewMapping::new(initial_crop, vw, vh);
    server.register(&begin.challenge_id, RegisteredSession::new(Arc::new(TabInjector::new(tab.clone())), hub.clone(), mapping));
    let take = control.take_over(&begin.challenge_id, Duration::from_secs(120)).expect("takeover");
    let addr = server.bind().await.expect("server binds loopback");
    let (mut ws, auth) = ws_auth(addr, json!({ "protocol": 1, "type": "auth", "token": take.token.token() })).await;
    assert_eq!(auth["type"], "auth_ok", "{auth}");

    let (header, jpeg) = ws_recv_frame(&mut ws, "first crop frame").await;
    assert!(looks_like_jpeg(&jpeg), "real JPEG frame");
    assert_eq!(header.view, FrameView::Crop);
    assert_eq!(header.generation, 1);
    assert!(!header.stale);
    assert_eq!(header.crop_source, Some(CropSource::Detector));
    assert_eq!(header.crop, initial_crop);
    assert!((header.image_scale - 1.0).abs() < 1e-9, "image scale min(dpr,2): {}", header.image_scale);
    assert!(header.capture_ms <= 2_000, "capture_ms populated: {}", header.capture_ms);
    assert!(header.age_ms <= 5_000, "age_ms populated: {}", header.age_ms);
    let (width, height) = jpeg_dimensions(&jpeg).expect("JPEG SOF dimensions");
    assert!((width as f64 - initial_crop.width).abs() <= 2.0, "image width {width} vs crop {}", initial_crop.width);
    assert!((height as f64 - initial_crop.height).abs() <= 2.0, "image height {height} vs crop {}", initial_crop.height);
    send_json(&mut ws, json!({ "protocol": 1, "type": "ack", "seq": header.seq })).await;
    let mut last_seq = header.seq;

    // Pointer down freezes follow: a new target stays pending and no frame changes generation.
    let piece_cx = p[0] + p[2] / 2.0;
    let piece_cy = p[1] + p[3] / 2.0;
    let to_client = |css_x: f64, css_y: f64| (css_x - initial_crop.x, css_y - initial_crop.y);
    let (start_x, start_y) = to_client(piece_cx, piece_cy);
    send_json(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "down", "x": start_x, "y": start_y,
                "client_width": initial_crop.width, "client_height": initial_crop.height,
                "button": "left", "buttons": 1, "modifiers": 0, "click_count": 1 }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let shifted_raw = RectCss { x: c[0] + 36.0, y: c[1] + 18.0, width: c[2], height: c[3] };
    let pending = hub.update_crop_target(shifted_raw, CropSource::Dom, unix_now_ms()).expect("frozen pending state");
    assert_eq!(pending.generation, 1, "crop generation must not change while pointer is down");
    assert_eq!(pending.rect, initial_crop);
    // Frames published during the freeze still carry generation 1 / the frozen crop.
    let frozen_deadline = Instant::now() + Duration::from_millis(700);
    while Instant::now() < frozen_deadline {
        if let Ok(Some(Ok(Message::Binary(bytes)))) = tokio::time::timeout(Duration::from_millis(450), ws.next()).await {
            let (h, _) = decode_frame(&bytes).expect("header");
            if h.seq > last_seq {
                assert_eq!(h.generation, 1, "frozen frame stays generation 1");
                assert_eq!(h.crop, initial_crop);
                last_seq = h.seq;
                send_json(&mut ws, json!({ "protocol": 1, "type": "ack", "seq": h.seq })).await;
            }
        }
    }

    // Diagonal 2D drag of the piece to the bottom-right done zone (moves in crop-display coordinates).
    let target_css_x = t[0] + t[2] - 24.0;
    let target_css_y = t[1] + t[3] - 24.0;
    for step in 1..=12 {
        let frac = step as f64 / 12.0;
        let x = start_x + (target_css_x - initial_crop.x - start_x) * frac;
        let y = start_y + (target_css_y - initial_crop.y - start_y) * frac;
        send_json(
            &mut ws,
            json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": x, "y": y,
                    "client_width": initial_crop.width, "client_height": initial_crop.height,
                    "button": "left", "buttons": 1, "modifiers": 0 }),
        )
        .await;
        tokio::time::sleep(Duration::from_millis(12)).await;
    }
    let (end_x, end_y) = to_client(target_css_x, target_css_y);
    send_json(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "up", "x": end_x, "y": end_y,
                "client_width": initial_crop.width, "client_height": initial_crop.height,
                "button": "left", "buttons": 0, "click_count": 1, "modifiers": 0 }),
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while eval(tab.as_ref(), &frame, "window.__verified").await != json!(true) {
        assert!(Instant::now() < deadline, "drag never verified: {}", eval(tab.as_ref(), &frame, "document.getElementById('status').textContent").await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let moves = eval(tab.as_ref(), &frame, "window.__moves").await.as_u64().unwrap_or(0);
    let span = eval(tab.as_ref(), &frame, "window.__span").await.as_f64().unwrap_or(0.0);
    let states = eval(tab.as_ref(), &frame, "JSON.stringify(window.__states)").await;
    assert!(moves >= 8, "faithful interpolated moves >=8: {moves}");
    assert!(span >= 80.0, "gesture span >=80ms: {span}");
    let states_json: Vec<Vec<f64>> = serde_json::from_str(states.as_str().unwrap_or("[]")).unwrap_or_default();
    let max_x = states_json.iter().filter_map(|p| p.first().copied()).fold(0.0f64, f64::max);
    let max_y = states_json.iter().filter_map(|p| p.get(1).copied()).fold(0.0f64, f64::max);
    let min_x = states_json.iter().filter_map(|p| p.first().copied()).fold(f64::INFINITY, f64::min);
    let min_y = states_json.iter().filter_map(|p| p.get(1).copied()).fold(f64::INFINITY, f64::min);
    assert!(max_x - min_x >= 100.0, "2D drag moves x across the track: {states_json:?}");
    assert!(max_y - min_y >= 20.0, "2D drag moves y as well (free 2D, not horizontal-only): {states_json:?}");

    // Pointerup commits the pending follow target as generation 2; header reports the new crop and
    // the input mapping only switches after the client acks that new frame.
    let (new_header, _) = loop {
        let (h, body) = ws_recv_frame(&mut ws, "post-freeze generation frame").await;
        if h.generation >= 2 {
            break (h, body);
        }
        if h.seq > last_seq {
            send_json(&mut ws, json!({ "protocol": 1, "type": "ack", "seq": h.seq })).await;
        }
    };
    let expected_shifted =
        clamp_crop(Crop { x: shifted_raw.x - 12.0, y: shifted_raw.y - 12.0, width: shifted_raw.width + 24.0, height: shifted_raw.height + 24.0 }, (vw, vh));
    assert_eq!(new_header.crop, expected_shifted, "follow target applied after pointerup");
    assert_eq!(new_header.crop_source, Some(CropSource::Dom));
    assert_eq!(new_header.generation, 2);
    assert!(!new_header.stale);

    // Before acking the new frame, input still maps through the old (acked) crop.
    let center_old = (initial_crop.x + initial_crop.width / 2.0, initial_crop.y + initial_crop.height / 2.0);
    send_json(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": initial_crop.width / 2.0, "y": initial_crop.height / 2.0,
                "client_width": initial_crop.width, "client_height": initial_crop.height, "modifiers": 0 }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let last = eval(tab.as_ref(), &frame, "window.__last").await;
    let last_arr: Vec<f64> = last.as_array().map(|items| items.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    assert!(
        (last_arr[0] - center_old.0).abs() <= 2.0 && (last_arr[1] - center_old.1).abs() <= 2.0,
        "input before ack uses old crop: {last_arr:?} vs {center_old:?}"
    );

    send_json(&mut ws, json!({ "protocol": 1, "type": "ack", "seq": new_header.seq })).await;
    tokio::time::sleep(Duration::from_millis(30)).await;
    send_json(
        &mut ws,
        json!({ "protocol": 1, "type": "pointer", "phase": "move", "x": expected_shifted.width / 2.0, "y": expected_shifted.height / 2.0,
                "client_width": expected_shifted.width, "client_height": expected_shifted.height, "modifiers": 0 }),
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let last = eval(tab.as_ref(), &frame, "window.__last").await;
        let arr: Vec<f64> = last.as_array().map(|items| items.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        if arr.len() == 2
            && (arr[0] - (expected_shifted.x + expected_shifted.width / 2.0)).abs() <= 2.0
            && (arr[1] - (expected_shifted.y + expected_shifted.height / 2.0)).abs() <= 2.0
        {
            break;
        }
        assert!(Instant::now() < deadline, "input after ack must use new crop mapping; last={arr:?}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    // Missing target keeps the last rect and marks the header stale; never switches region.
    let missing = hub.mark_crop_missing(unix_now_ms()).expect("stale state keeps last rect");
    assert!(missing.stale);
    assert_eq!(missing.rect, expected_shifted);
    let stale_header = loop {
        let (h, _) = ws_recv_frame(&mut ws, "stale frame").await;
        if h.stale {
            break h;
        }
        if h.seq > last_seq {
            send_json(&mut ws, json!({ "protocol": 1, "type": "ack", "seq": h.seq })).await;
        }
    };
    assert_eq!(stale_header.generation, 2);
    assert_eq!(stale_header.crop, expected_shifted, "stale failure is closed: last region only");

    // Metrics/histograms are populated metadata only, and no frame file was written to scratch.
    let metrics = server.metrics();
    assert!(metrics.frames_sent > 0, "{metrics:?}");
    assert!(metrics.capture_p95_ms > 0, "{metrics:?}");
    assert!(metrics.frame_bytes_avg > 0, "{metrics:?}");
    assert!(metrics.input_dispatch_p95_ms <= 250, "input→dispatch p95 <=250ms: {metrics:?}");
    let entries = std::fs::read_dir(&scratch).expect("scratch readable").count();
    assert_eq!(entries, 0, "zero frames persisted to disk");

    assert_eq!(control.release(&begin.challenge_id).unwrap().state, LeaseState::Resumed);
    hub.stop();
    assert!(hub.is_stopped());
    drop(ws);
    server.shutdown().await;
    driver.shutdown().await;
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
