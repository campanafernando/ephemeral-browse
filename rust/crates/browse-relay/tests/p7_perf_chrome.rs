//! Fase 7 (`p7-engine-stress`): real-Chrome streaming measurement (no relay, own Raptor/profile):
//! full-viewport screencast vs regional crop (`Page.captureScreenshot` clip) on a synthetic
//! animated loopback page. Prints fps, bytes/frame, interval and frame age p50/p95 for the report.
//!
//! Skips when no Chrome is available; with `BROWSE_TEST_CHROME`/`OPENCODE_BROWSER_CHROME` set a
//! launch failure panics. Run with `--test-threads=1` and the pinned Chrome.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use browse_cdp::browser::{FlankConfig, launch_raptor};
use browse_core::{CallOptions, Evaluated, FrameId, Realm, TabDriver, TabOptions, World};
use rowser_stream::coords::Crop;
use rowser_stream::server::FrameHub;
use serde_json::Value;
use tokio::time::Instant as TokioInstant;

const ANIMATED_PAGE: &str = r##"<!doctype html><html><head><title>P7 Stream Perf</title>
<style>html,body{margin:0;background:#111}</style></head><body>
<canvas id="c" width="800" height="600"></canvas>
<script>
const c = document.getElementById('c');
const ctx = c.getContext('2d');
let i = 0;
function draw() {
  i++;
  ctx.fillStyle = 'hsl(' + (i % 360) + ',80%,50%)';
  ctx.fillRect(0, 0, 800, 600);
  ctx.fillStyle = '#fff';
  ctx.fillRect((i * 7) % 760, 200, 40, 40);
  window.__frames = i;
  requestAnimationFrame(draw);
}
draw();
</script></body></html>"##;

fn chrome() -> Option<PathBuf> {
    for key in ["BROWSE_TEST_CHROME", "OPENCODE_BROWSER_CHROME"] {
        if let Some(path) = std::env::var_os(key) {
            return Some(PathBuf::from(path));
        }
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

async fn serve_page() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    let page = ANIMATED_PAGE.to_string();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let page = page.clone();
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

fn p95_ms(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sorted[((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1).min(sorted.len() - 1)]
}

fn median_ms(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sorted[sorted.len() / 2]
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

async fn eval_opt(tab: &dyn TabDriver, frame: &FrameId, expression: &str) -> Option<Value> {
    let realm = Realm { frame: frame.clone(), world: World::Main };
    match tab.evaluate(&realm, expression, CallOptions::default()).await {
        Ok(Ok(Evaluated::Json(value))) => Some(value),
        _ => None,
    }
}

async fn wait_for_load(tab: &dyn TabDriver, url: &str) -> FrameId {
    let deadline = TokioInstant::now() + Duration::from_secs(20);
    loop {
        if let Ok(frames) = tab.frames().await
            && let Some(main) = frames.first()
            && eval_opt(tab, &main.id, "document.readyState").await.as_ref().and_then(Value::as_str) == Some("complete")
            && eval_opt(tab, &main.id, "location.href").await.as_ref().and_then(Value::as_str) == Some(url)
        {
            return main.id.clone();
        }
        assert!(TokioInstant::now() < deadline, "animated page at {url} never finished loading");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

struct Sample {
    frames: usize,
    bytes: Vec<u64>,
    ages: Vec<f64>,
    intervals: Vec<f64>,
    elapsed: Duration,
}

async fn collect_frames(hub: &FrameHub, _warmup: Duration, collect: Duration) -> Sample {
    let mut rx = hub.subscribe();
    let mut last_seq = 0u64;
    // Wait for the first frame (bounded), then collect for `collect`.
    let first_deadline = TokioInstant::now() + Duration::from_secs(15);
    loop {
        tokio::select! {
            changed = rx.changed() => {
                changed.expect("frame hub closed before the first frame");
                if let Some(frame) = rx.borrow_and_update().clone()
                    && frame.seq > last_seq
                {
                    last_seq = frame.seq;
                    break;
                }
            }
            _ = tokio::time::sleep_until(first_deadline) => panic!("no first frame arrived within 15s"),
        }
    }
    let started = TokioInstant::now();
    let end = started + collect;
    let mut bytes = Vec::new();
    let mut ages = Vec::new();
    let mut intervals = Vec::new();
    let mut previous_at: Option<u64> = None;
    let mut frames = 0usize;
    while TokioInstant::now() < end {
        match tokio::time::timeout_at(end, rx.changed()).await {
            Ok(Ok(())) => {
                let frame = rx.borrow_and_update().clone();
                if let Some(frame) = frame
                    && frame.seq > last_seq
                {
                    last_seq = frame.seq;
                    frames += 1;
                    bytes.push(frame.jpeg.len() as u64);
                    ages.push(now_ms().saturating_sub(frame.at_unix_ms) as f64);
                    if let Some(previous) = previous_at {
                        intervals.push(frame.at_unix_ms.saturating_sub(previous) as f64);
                    }
                    previous_at = Some(frame.at_unix_ms);
                }
            }
            Ok(Err(_)) => break,
            Err(_) => break,
        }
    }
    let elapsed = started.elapsed();
    Sample { frames, bytes, ages, intervals, elapsed }
}

fn report(label: &str, sample: &Sample) {
    let fps = sample.frames as f64 / sample.elapsed.as_secs_f64().max(f64::EPSILON);
    let mean_bytes = if sample.bytes.is_empty() { 0.0 } else { sample.bytes.iter().sum::<u64>() as f64 / sample.bytes.len() as f64 };
    let max_bytes = sample.bytes.iter().copied().max().unwrap_or(0);
    let age_p50 = median_ms(&sample.ages);
    let age_p95 = p95_ms(&sample.ages);
    let interval_p50 = median_ms(&sample.intervals);
    let interval_p95 = p95_ms(&sample.intervals);
    eprintln!(
        "P7_STREAM_PERF {label} frames={} elapsed_ms={} fps={fps:.1} mean_bytes={mean_bytes:.0} max_bytes={max_bytes} \
         age_p50_ms={age_p50:.1} age_p95_ms={age_p95:.1} interval_p50_ms={interval_p50:.1} interval_p95_ms={interval_p95:.1}",
        sample.frames,
        sample.elapsed.as_millis()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn p7_stream_perf_chrome_full_and_crop() {
    let Some(executable) = chrome() else {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    let url = serve_page().await;
    let flank = FlankConfig { executable: Some(executable), viewport: Some((800, 600)), ..Default::default() };
    let launch_started = Instant::now();
    let driver = launch_raptor(flank).await.expect("Raptor launches");
    let launch_ms = launch_started.elapsed().as_secs_f64() * 1000.0;
    let target = driver.open(Some(&url), &TabOptions::default()).await.expect("open tab");
    let tab = driver.attach(&target).await.expect("attach tab");
    tab.navigate(&url, None).await.expect("navigate");
    let frame = wait_for_load(tab.as_ref(), &url).await;
    // Wait until the animation loop has advanced.
    let deadline = TokioInstant::now() + Duration::from_secs(10);
    loop {
        let frames = eval_opt(tab.as_ref(), &frame, "window.__frames").await.and_then(|value| value.as_u64()).unwrap_or(0);
        if frames >= 5 {
            break;
        }
        assert!(TokioInstant::now() < deadline, "animated page loop never started");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    let full = FrameHub::spawn_for_tab(tab.clone(), 20, 70);
    let full_sample = collect_frames(&full, Duration::from_millis(500), Duration::from_millis(1500)).await;
    report("full", &full_sample);
    assert!(full_sample.frames >= 5, "full screencast yielded too few frames: {}", full_sample.frames);
    assert!(full_sample.bytes.iter().all(|bytes| *bytes > 100), "full frames must carry real JPEG bytes");
    assert!(p95_ms(&full_sample.ages) < 5_000.0, "full frame age p95 too high: {:.1} ms", p95_ms(&full_sample.ages));
    full.stop();
    tokio::time::sleep(Duration::from_millis(150)).await;

    let crop = Crop { x: 100.0, y: 50.0, width: 400.0, height: 200.0 };
    let cropped = FrameHub::spawn_for_tab_cropped(tab.clone(), crop, (800.0, 600.0), 1.0, 70, 10);
    let crop_sample = collect_frames(&cropped, Duration::from_millis(400), Duration::from_millis(1500)).await;
    report("crop", &crop_sample);
    assert!(crop_sample.frames >= 3, "cropped capture yielded too few frames: {}", crop_sample.frames);
    assert!(crop_sample.bytes.iter().all(|bytes| *bytes > 50), "crop frames must carry real JPEG bytes");
    assert!(p95_ms(&crop_sample.ages) < 5_000.0, "crop frame age p95 too high: {:.1} ms", p95_ms(&crop_sample.ages));
    cropped.stop();
    eprintln!("P7_RAPTOR_LAUNCH_MS {launch_ms:.1}");
    driver.shutdown().await;
}
