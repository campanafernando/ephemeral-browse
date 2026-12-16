//! Fase 7 (`p7-engine-stress`): CPU-path micro-harness for the relay/stream hot ops at the
//! current commit: AX prune (5,000 nodes), frame encode (100 KiB / 1 MiB), drag interpolation.
//! Prints p50/p95/p99 and loose ceilings; real-Chrome AX p95 and token reduction live in the
//! existing named tests `ax_e2e` and `token_budget`, run alongside this lane.

use std::hint::black_box;
use std::time::{Duration, Instant};

use browse_relay::rowse::prune_ax_nodes;
use rowser_stream::coords::{Crop, interpolate_points};
use rowser_stream::protocol::{FrameHeader, encode_frame};
use serde_json::{Value, json};

fn samples(default: usize) -> usize {
    if cfg!(debug_assertions) { 5 } else { default }
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

fn report(label: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |percent: usize| percentile(&times, percent);
    println!("P7_PERF {label}: n={} p50={:?} p95={:?} p99={:?} max={:?}", times.len(), at(50), at(95), at(99), times.last().copied().unwrap_or_default());
}

fn ax_nodes() -> Vec<Value> {
    let mut nodes = Vec::with_capacity(5_000);
    for index in 0..5_000usize {
        let role = match index % 10 {
            0 => "textbox",
            1 => "button",
            2 => "StaticText",
            3 => "link",
            _ => "generic",
        };
        let mut node = json!({
            "nodeId": index + 1,
            "role": { "value": role },
            "name": { "value": format!("Node number {index} with a label") },
            "backendDOMNodeId": if index % 3 == 0 { Value::Null } else { json!(index as i64 + 100) },
            "ignored": index % 7 == 0,
        });
        if index % 10 == 0 {
            node["childIds"] = json!([(index + 1) as i64]);
        }
        if index % 10 == 1 {
            node["properties"] = json!([{ "name": "focused", "value": { "value": index % 20 == 1 } }]);
        }
        nodes.push(node);
    }
    nodes
}

fn frame_header() -> FrameHeader {
    FrameHeader {
        protocol: 1,
        kind: "frame".into(),
        seq: 42,
        at_unix_ms: 1_700_000_000_000,
        viewport_width: 1280.0,
        viewport_height: 720.0,
        device_width: Some(1280.0),
        device_height: Some(720.0),
        device_pixel_ratio: 1.0,
        crop: Crop::viewport(1280.0, 720.0),
        fallback: false,
        view: rowser_stream::protocol::FrameView::Full,
        generation: 0,
        capture_ms: 0,
        age_ms: 0,
        image_scale: 1.0,
        stale: false,
        crop_source: None,
    }
}

#[test]
fn p7_perf_ax_prune_frame_encode_and_drag() {
    let nodes = ax_nodes();
    for _ in 0..3 {
        let pruned = prune_ax_nodes(black_box(&nodes));
        assert_eq!(pruned.len(), 5_000);
    }
    let n = samples(60);
    let mut times = Vec::with_capacity(n);
    for _ in 0..n {
        let started = Instant::now();
        let pruned = prune_ax_nodes(black_box(&nodes));
        times.push(started.elapsed());
        assert_eq!(pruned.len(), 5_000);
        drop(black_box(pruned));
    }
    let p95 = {
        let mut sorted = times.clone();
        sorted.sort();
        percentile(&sorted, 95)
    };
    report("ax_prune_5k", times);
    assert!(p95 < Duration::from_millis(500), "AX prune p95 {p95:?} over 500 ms");

    let header = frame_header();
    for size in [100 * 1024usize, 1024 * 1024] {
        let jpeg = vec![0xA5u8; size];
        let n = samples(if size > 200 * 1024 { 200 } else { 500 });
        for _ in 0..3 {
            let out = encode_frame(black_box(&header), black_box(&jpeg));
            assert!(out.len() > size);
        }
        let mut times = Vec::with_capacity(n);
        for _ in 0..n {
            let started = Instant::now();
            let out = encode_frame(black_box(&header), black_box(&jpeg));
            times.push(started.elapsed());
            assert!(out.len() > size);
        }
        let p95 = {
            let mut sorted = times.clone();
            sorted.sort();
            percentile(&sorted, 95)
        };
        report(&format!("frame_encode_{size}B"), times);
        assert!(p95 < Duration::from_millis(50), "frame encode p95 {p95:?} over 50 ms for {size} B");
    }

    let n = samples(1_000);
    let mut times = Vec::with_capacity(n);
    for _ in 0..n {
        let started = Instant::now();
        let points = interpolate_points(black_box((10.0, 10.0)), black_box((300.0, 220.0)), 16.0);
        times.push(started.elapsed());
        assert!(points.len() >= 17);
    }
    report("drag_interpolate_23", times);
}
