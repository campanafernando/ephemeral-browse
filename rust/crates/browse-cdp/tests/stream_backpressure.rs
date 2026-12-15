//! Real-Chrome regression for the P0 backpressure lane: the bounded writer queue, the reduced broadcast/message
//! caps, and the bounded latest-only screencast (single ack task, no spawn per frame) must not change what a
//! consumer sees — frames still arrive, screenshots still work, and stop still ends the stream promptly.

use std::path::PathBuf;
use std::time::Duration;

use browse_cdp::PAGE_EVENT_CAPACITY;
use browse_cdp::browser::{BROWSER_EVENT_CAPACITY, OUTBOUND_QUEUE_CAPACITY, TAB_EVENT_CAPACITY, WS_EVENT_CAPACITY, WS_MAX_MESSAGE_SIZE, launch_raptor_typed};
use browse_core::{BrowserDriver, ImageFormat, ScreencastOptions, Screenshot, ScreenshotArea, TabOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;

fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENCODE_BROWSER_CHROME") {
        return Some(PathBuf::from(path));
    }
    let container = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    container.is_file().then_some(container)
}

async fn serve_fixture(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fixture binds");
    let addr = listener.local_addr().expect("fixture address");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let page = format!("<!doctype html><html><head><title>Stream Fixture</title></head><body>{body}</body></html>");
                let response =
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/")
}

#[test]
fn caps_are_bounded_well_below_the_old_unbounded_era() {
    assert_eq!(OUTBOUND_QUEUE_CAPACITY, 64);
    assert_eq!(WS_EVENT_CAPACITY, 512);
    assert_eq!(TAB_EVENT_CAPACITY, 512);
    assert_eq!(PAGE_EVENT_CAPACITY, 512);
    assert_eq!(BROWSER_EVENT_CAPACITY, 256);
    assert_eq!(WS_MAX_MESSAGE_SIZE, 128 << 20);
}

#[tokio::test]
async fn screencast_frames_and_screenshots_flow_over_the_bounded_pipeline() {
    let Some(executable) = chrome() else {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    };
    // An animated page keeps Chrome painting, so the native screencast (not only the screenshot fallback) flows.
    let body = "<div id=\"p\" style=\"width:300px;height:200px;background:#204060\"></div><script>setInterval(()=>{const p=document.getElementById('p');p.style.background=`hsl(${Date.now()%360},60%,40%)`;},50);</script>";
    let url = serve_fixture(body).await;
    let driver = launch_raptor_typed(browse_cdp::browser::FlankConfig { executable: Some(executable), ..Default::default() }).await.expect("a Raptor launches");
    let target = driver.open(Some(&url), &TabOptions::default()).await.expect("opening a tab");
    let tab = driver.attach(&target).await.expect("attaching the tab");
    tab.navigate(&url, None).await.expect("navigating");
    // Wait for the load before starting the screencast, without a fixed sleep.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let frames = tab.frames().await.expect("frames");
        if let Some(main) = frames.first() {
            let ready = tab
                .evaluate(
                    &browse_core::Realm { frame: main.id.clone(), world: browse_core::World::Main },
                    "document.readyState",
                    browse_core::CallOptions::default(),
                )
                .await;
            if matches!(ready, Ok(Ok(browse_core::Evaluated::Json(value))) if value == "complete") {
                break;
            }
        }
        assert!(Instant::now() < deadline, "the fixture page never finished loading");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let screencast = tab.capture().screencast().expect("CDP provides a screencast");
    let mut sub = screencast.start(ScreencastOptions { frame_rate: 30, quality: 80 }).await.expect("screencast starts");
    for index in 0..3 {
        let frame = tokio::time::timeout(Duration::from_secs(10), sub.recv()).await.unwrap_or_else(|_| panic!("frame {index} timed out"));
        let frame = frame.expect("the screencast stream stays open");
        assert!(frame.jpeg.len() > 100, "frame {index} carries a JPEG: {} bytes", frame.jpeg.len());
        assert_eq!(&frame.jpeg[..2], &[0xFF, 0xD8], "frame {index} is a JPEG (SOI marker)");
    }
    tokio::time::timeout(Duration::from_secs(5), sub.stop()).await.expect("screencast stop does not hang");

    let shot = tab
        .screenshot(Screenshot { format: ImageFormat::Jpeg, quality: Some(80), area: ScreenshotArea::Viewport, scale: 1.0 })
        .await
        .expect("a viewport screenshot under the reduced message cap");
    assert_eq!(&shot.bytes[..2], &[0xFF, 0xD8], "the screenshot is a JPEG");

    let stats = driver.stream_stats();
    assert!(stats.outbound_enqueued > 0, "commands flowed through the bounded writer queue: {stats:?}");
    assert_eq!(stats.outbound_enqueue_timeouts, 0, "no local command waits out the queue: {stats:?}");
    driver.shutdown().await;
}
