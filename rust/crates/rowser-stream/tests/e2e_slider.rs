//! E2E (P0 #5): real headless Chrome via `launch_raptor`, synthetic hCaptcha-style slider.
//!
//! Two concurrent Raptors take over human control over loopback WS, receive real JPEG screencast
//! frames, and the human drag (a few coarse client moves) is interpolated by the server into a
//! continuous CDP pointer drag that verifies on the page. Release resumes the agent per Raptor.
//!
//! Skips only when no Chrome is available and `OPENCODE_BROWSER_CHROME` is unset; with the env set
//! (or the container Chrome present) a launch failure panics.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::{
    BrowserDriver, CallOptions, Evaluated, FrameId, Modifiers, PointerEvent, Realm, TabDriver,
    TabOptions, TargetId, World,
};
use futures_util::{SinkExt, StreamExt};
use rowser_stream::coords::{Crop, ViewMapping};
use rowser_stream::gate::GatedTab;
use rowser_stream::protocol::decode_frame;
use rowser_stream::server::StreamServer;
use rowser_stream::state::{HumanControl, LeaseState};
use rowser_stream::token::{StreamKey, TokenService};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

type WsStream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
        return Some(PathBuf::from(path));
    }
    let container = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    if container.is_file() {
        return Some(container);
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

const SLIDER_PAGE: &str = r##"<!doctype html><html><head><title>slider</title></head><body>
<div id="track" style="position:relative;width:400px;height:48px;background:#dde;border:1px solid #999">
  <div id="knob" style="position:absolute;left:0px;top:0px;width:48px;height:48px;background:#36c"></div>
</div><p id="status">drag the knob</p>
<script>
window.__verified=false; window.__moves=0; window.__downAt=0; window.__span=0;
let dragging=false;
const track=document.getElementById('track'), knob=document.getElementById('knob');
knob.addEventListener('pointerdown', e=>{ dragging=true; window.__downAt=performance.now(); try{knob.setPointerCapture(e.pointerId);}catch(_){} });
document.addEventListener('pointermove', e=>{
  if(!dragging) return;
  window.__moves++;
  const r=track.getBoundingClientRect();
  const x=Math.max(0, Math.min(352, e.clientX-r.left-24));
  knob.style.left=x+'px';
});
document.addEventListener('pointerup', e=>{
  if(!dragging) return;
  dragging=false;
  const r=track.getBoundingClientRect();
  const x=e.clientX-r.left;
  window.__span=performance.now()-window.__downAt;
  window.__verified = window.__moves>=8 && window.__span>=80 && x>=330;
  document.getElementById('status').textContent = window.__verified ? 'verified' : 'rejected moves='+window.__moves+' span='+Math.round(window.__span)+' x='+Math.round(x);
});
</script></body></html>"##;

async fn serve_slider() -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{SLIDER_PAGE}",
                    SLIDER_PAGE.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

async fn open_tab(driver: &dyn BrowserDriver, url: &str) -> (TargetId, Arc<dyn TabDriver>) {
    let target = driver
        .open(Some(url), &TabOptions::default())
        .await
        .expect("opening a Raptor tab");
    let tab = driver
        .attach(&target)
        .await
        .expect("attaching to the Raptor tab");
    (target, tab)
}

async fn eval_opt(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm {
        frame: frame.clone(),
        world: World::Main,
    };
    match tab
        .evaluate(&realm, expression, CallOptions::default())
        .await
    {
        Ok(Ok(Evaluated::Json(value))) => Some(value),
        _ => None,
    }
}

async fn wait_for_load(tab: &dyn TabDriver, url: &str) -> FrameId {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.first()
            && eval_opt(tab, &main.id, "document.readyState")
                .await
                .as_ref()
                .and_then(Value::as_str)
                == Some("complete")
            && eval_opt(tab, &main.id, "location.href")
                .await
                .as_ref()
                .and_then(Value::as_str)
                == Some(url)
        {
            return main.id.clone();
        }
        assert!(
            Instant::now() < deadline,
            "slider page at {url} never finished loading"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn eval(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Value {
    eval_opt(tab, frame, expression)
        .await
        .unwrap_or_else(|| panic!("evaluating {expression}"))
}

async fn track_geometry(tab: &dyn TabDriver, frame: &FrameId) -> (Crop, (f64, f64)) {
    let value = eval(
        tab,
        frame,
        "(()=>{const r=document.getElementById('track').getBoundingClientRect(); \
         const k=document.getElementById('knob').getBoundingClientRect(); \
         return [r.x,r.y,r.width,r.height,k.x+k.width/2,k.y+k.height/2];})()",
    )
    .await;
    let nums: Vec<f64> = value
        .as_array()
        .expect("geometry array")
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    (
        Crop {
            x: nums[0],
            y: nums[1],
            width: nums[2],
            height: nums[3],
        },
        (nums[4], nums[5]),
    )
}

async fn ws_connect(addr: std::net::SocketAddr) -> WsStream {
    let (ws, _) = connect_async(format!("ws://{addr}/"))
        .await
        .expect("ws connect");
    ws
}

async fn ws_send_json(ws: &mut WsStream, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .expect("ws send");
}

async fn ws_recv_json(ws: &mut WsStream, what: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match tokio::time::timeout(Duration::from_secs(3), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => return serde_json::from_str(&text).expect("json"),
            Ok(Some(Ok(Message::Binary(_)))) => continue,
            Ok(Some(Ok(_))) => continue,
            Ok(other) => panic!("waiting for {what}: {other:?}"),
            Err(_) => assert!(Instant::now() < deadline, "timed out waiting for {what}"),
        }
    }
}

async fn ws_auth(addr: std::net::SocketAddr, msg: Value) -> (WsStream, Value) {
    let mut ws = ws_connect(addr).await;
    ws_send_json(&mut ws, msg).await;
    let reply = ws_recv_json(&mut ws, "auth reply").await;
    (ws, reply)
}

async fn ws_recv_frame(ws: &mut WsStream, what: &str) -> (rowser_stream::FrameHeader, Vec<u8>) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                let (header, body) = decode_frame(&bytes).expect("frame framing");
                return (header, body.to_vec());
            }
            Ok(Some(Ok(_))) => continue,
            Ok(other) => panic!("waiting for frame {what}: {other:?}"),
            Err(_) => assert!(
                Instant::now() < deadline,
                "timed out waiting for frame {what}"
            ),
        }
    }
}

fn pointer_msg(phase: &str, x: f64, y: f64, cw: f64, ch: f64) -> Value {
    json!({
        "protocol": 1, "type": "pointer", "phase": phase, "x": x, "y": y,
        "client_width": cw, "client_height": ch,
        "button": "left", "buttons": if phase == "up" { 0 } else { 1 },
        "modifiers": 0, "click_count": 1, "pointer_type": "mouse",
    })
}

/// Send a coarse drag (few client moves); the server interpolates. Returns per-move latencies (ms)
/// from send until the page's move counter advances.
async fn drag_slider(
    ws: &mut WsStream,
    tab: &dyn TabDriver,
    frame: &FrameId,
    crop: Crop,
) -> Vec<f64> {
    let (cw, ch) = (crop.width, crop.height);
    ws_send_json(ws, pointer_msg("down", 24.0, crop.height / 2.0, cw, ch)).await;
    let mut samples = Vec::new();
    let mut last_moves = eval(tab, frame, "window.__moves")
        .await
        .as_f64()
        .unwrap_or(0.0);
    for x in [80.0, 160.0, 240.0, 320.0, 384.0] {
        let started = Instant::now();
        ws_send_json(ws, pointer_msg("move", x, crop.height / 2.0, cw, ch)).await;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let moves = eval(tab, frame, "window.__moves")
                .await
                .as_f64()
                .unwrap_or(0.0);
            if moves > last_moves {
                last_moves = moves;
                break;
            }
            assert!(
                Instant::now() < deadline,
                "page never saw moves after x={x}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let up_started = Instant::now();
    ws_send_json(ws, pointer_msg("up", 384.0, crop.height / 2.0, cw, ch)).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if eval(tab, frame, "window.__verified").await.as_bool() == Some(true) {
            samples.push(up_started.elapsed().as_secs_f64() * 1000.0);
            break;
        }
        assert!(Instant::now() < deadline, "slider never verified");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    samples
}

fn p95_ms(samples: &[f64]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idx = ((sorted.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

#[tokio::test]
async fn e2e_slider_takeover_drag_release_two_raptors() {
    let Some(executable) = chrome() else {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let url_a = serve_slider().await;
    let url_b = serve_slider().await;
    let origin_a = url_a.trim_end_matches('/').to_string();
    let origin_b = url_b.trim_end_matches('/').to_string();

    let flank = FlankConfig {
        executable: Some(executable.clone()),
        viewport: Some((800, 600)),
        ..Default::default()
    };
    let driver_a = launch_raptor(flank.clone())
        .await
        .expect("Raptor A launches");
    let driver_b = launch_raptor(flank).await.expect("Raptor B launches");
    let (target_a, tab_a) = open_tab(driver_a.as_ref(), &url_a).await;
    let (target_b, tab_b) = open_tab(driver_b.as_ref(), &url_b).await;
    let frame_a = wait_for_load(tab_a.as_ref(), &url_a).await;
    let frame_b = wait_for_load(tab_b.as_ref(), &url_b).await;
    let (crop_a, _knob_a) = track_geometry(tab_a.as_ref(), &frame_a).await;
    let (crop_b, _knob_b) = track_geometry(tab_b.as_ref(), &frame_b).await;

    let control = Arc::new(HumanControl::new(Arc::new(TokenService::new(Arc::new(
        StreamKey::from_bytes([23u8; 32]),
    )))));
    let server = Arc::new(StreamServer::new(control.clone()));

    let begin_a = control
        .begin_challenge("raptor-a", target_a.as_str(), &origin_a, "captcha")
        .expect("begin A");
    let begin_b = control
        .begin_challenge("raptor-b", target_b.as_str(), &origin_b, "captcha")
        .expect("begin B");
    server.register_tab(
        &begin_a.challenge_id,
        tab_a.clone(),
        ViewMapping::new(crop_a, 800.0, 600.0),
    );
    server.register_tab(
        &begin_b.challenge_id,
        tab_b.clone(),
        ViewMapping::new(crop_b, 800.0, 600.0),
    );
    let take_a = control
        .take_over(&begin_a.challenge_id, Duration::from_secs(120))
        .expect("takeover A");
    let take_b = control
        .take_over(&begin_b.challenge_id, Duration::from_secs(120))
        .expect("takeover B");
    let gated_a = GatedTab::new(tab_a.clone(), control.clone(), &begin_a.challenge_id);
    let addr = server.bind().await.expect("server binds loopback");

    // Cross-scope: A's token presented with B's claimed scope is rejected and does not spend it.
    let (_bad, bad_reply) = ws_auth(
        addr,
        json!({
            "protocol": 1, "type": "auth", "token": take_a.token.token(),
            "raptor_id": "raptor-b", "tab_id": target_b.as_str(), "origin": origin_b,
            "challenge_id": begin_b.challenge_id,
        }),
    )
    .await;
    assert_eq!(
        bad_reply["type"], "error",
        "cross-scope auth must fail: {bad_reply}"
    );

    // Agent gate: writes refused while the human holds A.
    let gated_err = gated_a
        .pointer(PointerEvent::Move {
            x: crop_a.x + 24.0,
            y: crop_a.y + 24.0,
            modifiers: Modifiers::NONE,
        })
        .await;
    assert!(
        gated_err.is_err(),
        "gated agent pointer must be refused during takeover: {gated_err:?}"
    );

    let auth_started = Instant::now();
    let (mut ws_a, auth_a) = ws_auth(
        addr,
        json!({ "protocol": 1, "type": "auth", "token": take_a.token.token() }),
    )
    .await;
    assert_eq!(auth_a["type"], "auth_ok", "{auth_a}");
    let (mut ws_b, auth_b) = ws_auth(
        addr,
        json!({ "protocol": 1, "type": "auth", "token": take_b.token.token() }),
    )
    .await;
    assert_eq!(auth_b["type"], "auth_ok", "{auth_b}");
    assert_eq!(
        control.state(&begin_a.challenge_id).unwrap().state,
        LeaseState::HumanActive
    );
    assert_eq!(
        control.state(&begin_b.challenge_id).unwrap().state,
        LeaseState::HumanActive
    );

    // Real JPEG frames from both Raptors, with crop metadata; ack each.
    let (header_a, jpeg_a) = ws_recv_frame(&mut ws_a, "A first frame").await;
    let frame_latency_ms = auth_started.elapsed().as_secs_f64() * 1000.0;
    assert!(header_a.seq >= 1, "frame seq: {}", header_a.seq);
    assert!(
        rowser_stream::protocol::looks_like_jpeg(&jpeg_a),
        "frame A is a JPEG"
    );
    assert_eq!(header_a.crop, crop_a);
    ws_send_json(
        &mut ws_a,
        json!({ "protocol": 1, "type": "ack", "seq": header_a.seq }),
    )
    .await;

    let (header_b, jpeg_b) = ws_recv_frame(&mut ws_b, "B first frame").await;
    assert!(
        rowser_stream::protocol::looks_like_jpeg(&jpeg_b),
        "frame B is a JPEG"
    );
    assert_eq!(header_b.crop, crop_b);
    ws_send_json(
        &mut ws_b,
        json!({ "protocol": 1, "type": "ack", "seq": header_b.seq }),
    )
    .await;
    eprintln!(
        "e2e: first-frame latency A auth->frame {:.1}ms seqA={} seqB={}",
        frame_latency_ms, header_a.seq, header_b.seq
    );

    // Drag A through the human tunnel; B must stay unverified and human-held.
    let samples_a = drag_slider(&mut ws_a, tab_a.as_ref(), &frame_a, crop_a).await;
    assert_eq!(
        eval(tab_a.as_ref(), &frame_a, "window.__verified").await,
        json!(true)
    );
    let moves_a = eval(tab_a.as_ref(), &frame_a, "window.__moves").await;
    let span_a = eval(tab_a.as_ref(), &frame_a, "window.__span").await;
    eprintln!("e2e: A verified moves={moves_a} span_ms={span_a}");
    assert_eq!(
        eval(tab_b.as_ref(), &frame_b, "window.__verified").await,
        json!(false),
        "B untouched by A's drag"
    );

    // Release A only: A resumes (agent writable again), B stays human-held.
    let resumed_a = control.release(&begin_a.challenge_id).expect("release A");
    assert_eq!(resumed_a.state, LeaseState::Resumed);
    assert_eq!(
        control.state(&begin_b.challenge_id).unwrap().state,
        LeaseState::HumanActive
    );
    gated_a
        .pointer(PointerEvent::Move {
            x: crop_a.x + 100.0,
            y: crop_a.y + 24.0,
            modifiers: Modifiers::NONE,
        })
        .await
        .expect("agent pointer works again after release");
    assert_eq!(
        eval(
            tab_a.as_ref(),
            &frame_a,
            "document.getElementById('status').textContent"
        )
        .await,
        json!("verified")
    );

    // Drag B now; both eventually verified, latencies reported (target p95 <= 250ms locally).
    let samples_b = drag_slider(&mut ws_b, tab_b.as_ref(), &frame_b, crop_b).await;
    assert_eq!(
        eval(tab_b.as_ref(), &frame_b, "window.__verified").await,
        json!(true)
    );
    let mut all = samples_a.clone();
    all.extend(samples_b.iter().copied());
    let p95 = p95_ms(&all);
    eprintln!(
        "e2e: input latency samples(A)={samples_a:?} samples(B)={samples_b:?} p95_ms={p95:.1} (target <=250ms, reported not asserted)"
    );
    assert!(p95 < 5000.0, "sanity bound only; measured p95 {p95}ms");

    assert_eq!(
        control.release(&begin_b.challenge_id).unwrap().state,
        LeaseState::Resumed
    );

    drop(ws_a);
    drop(ws_b);
    server.shutdown().await;
    driver_a.shutdown().await;
    driver_b.shutdown().await;
}
