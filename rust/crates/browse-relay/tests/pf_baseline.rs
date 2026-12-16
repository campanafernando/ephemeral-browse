//! PF-P0-01/PF-P0-02 measurement harness: baseline of the hot paths named in
//! `docs/rowser/RUST-PERF-LOWLEVEL.md` §6-§7, with p50/p95/p99/p999 instead of a mean.
//!
//! Measurement only: no production code is touched and nothing here asserts a timing, so it cannot
//! flake a gate. Numbers are printed with `--nocapture` and recorded in `docs/rowser/PF-P0-BASELINE.md`.
//!
//! Run with the product profile (release), from `rust/`:
//!
//! ```text
//! CARGO_TARGET_DIR=/tmp/opencode/target-research-pf CARGO_BUILD_JOBS=2 \
//! cargo test --release -p browse-relay --test pf_baseline --locked -- --nocapture --test-threads=1
//! ```
//!
//! In a debug build the sample counts drop to a token few: debug numbers are not comparable and this
//! must not slow the workspace suite. `PF_SAMPLES` overrides the release sample count.
//!
//! PF-P0-02 (`dhat`) is blocked in this lane: the crate is not in the offline cargo cache and the
//! lane does not own `Cargo.toml`. The `alloc_*` tests are a clearly labelled proxy: they report the
//! bytes actually retained by the returned value (capacity, not estimate) and never call themselves
//! dhat. Transient allocations inside the call are not counted; the doc lists them from the code.

use std::time::{Duration, Instant};

use base64::Engine as _;
use browse_relay::rowse::{AxPrune, prune_ax_nodes};
use rowser_imprint::{MAX_IMPRINT_PLAINTEXT_BYTES, encrypt_imprint};
use rowser_stream::coords::{Crop, interpolate_points};
use rowser_stream::protocol::{FrameHeader, encode_frame};
use serde_json::{Value, json};

/// Samples for a measurement: real counts only in a release build (debug runs are a smoke check).
fn samples(default: usize) -> usize {
    if cfg!(debug_assertions) {
        return 3;
    }
    std::env::var("PF_SAMPLES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

/// Prints n/min/p50/p95/p99/p999/max: the distribution, never a lone mean.
fn report(label: &str, mut samples: Vec<Duration>) {
    samples.sort();
    let n = samples.len();
    let at = |percent| percentile(&samples, percent);
    eprintln!(
        "PF-BASELINE {label}: n={n} min={:?} p50={:?} p95={:?} p99={:?} p999={:?} max={:?} total={:?}",
        samples[0],
        at(50),
        at(95),
        at(99),
        at(999),
        samples[n - 1],
        samples.iter().sum::<Duration>()
    );
}

/// Times one op per sample (the t0-before-work discipline), after a warmup.
fn time_loop(warmup: usize, n: usize, mut op: impl FnMut()) -> Vec<Duration> {
    for _ in 0..warmup {
        op();
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let started = Instant::now();
        op();
        out.push(started.elapsed());
    }
    out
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

/// 5,000 AX nodes shaped like a real tree: roles, names, ignored nodes, backend ids, and a
/// `StaticText` child under every value-bearing role (the value-mirror pruning path).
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
        let children: Vec<i64> = match index % 10 {
            0 => vec![(index + 1) as i64],
            _ => Vec::new(),
        };
        if !children.is_empty() {
            node["childIds"] = json!(children);
        }
        if index % 10 == 1 {
            node["properties"] = json!([{ "name": "focused", "value": { "value": index % 20 == 1 } }]);
        }
        nodes.push(node);
    }
    nodes
}

/// Retained bytes of one prune result: the Vec slots plus both owned strings per node.
fn prune_retained_bytes(pruned: &[AxPrune]) -> usize {
    std::mem::size_of_val(pruned) + pruned.iter().map(|node| node.role.capacity() + node.name.capacity()).sum::<usize>()
}

#[test]
fn pf_p0_01_frame_encode() {
    let header = frame_header();
    for size in [100 * 1024usize, 1024 * 1024] {
        let jpeg = vec![0xA5u8; size];
        let n = samples(2_000);
        let out = encode_frame(&header, &jpeg);
        assert_eq!(out.len(), 4 + serde_json::to_vec(&header).unwrap().len() + jpeg.len());
        eprintln!(
            "PF-BASELINE frame_encode fixture: jpeg={size} B header={} B out={} B out_capacity={} B",
            serde_json::to_vec(&header).unwrap().len(),
            out.len(),
            out.capacity()
        );
        report(
            &format!("frame_encode jpeg={size}B"),
            time_loop(100, n, || {
                std::hint::black_box(encode_frame(&header, &jpeg));
            }),
        );
    }
}

#[test]
fn pf_p0_01_base64_decode() {
    for size in [15 * 1024usize, 100 * 1024] {
        let data = base64::engine::general_purpose::STANDARD.encode(vec![7u8; size]);
        let n = samples(2_000);
        let decoded = base64::engine::general_purpose::STANDARD.decode(&data).unwrap();
        eprintln!("PF-BASELINE base64_decode fixture: payload={size} B base64={} B out={} B out_capacity={} B", data.len(), decoded.len(), decoded.capacity());
        report(
            &format!("base64_decode payload={size}B"),
            time_loop(100, n, || {
                std::hint::black_box(base64::engine::general_purpose::STANDARD.decode(&data).unwrap());
            }),
        );
    }
}

#[test]
fn pf_p0_01_ax_prune_5k() {
    let nodes = ax_nodes();
    let kept = prune_ax_nodes(&nodes).iter().filter(|node| node.keep).count();
    assert_eq!(prune_ax_nodes(&nodes).len(), nodes.len());
    eprintln!("PF-BASELINE ax_prune fixture: nodes={} kept={kept}", nodes.len());
    let n = samples(1_000);
    report(
        "ax_prune nodes=5000",
        time_loop(10, n, || {
            std::hint::black_box(prune_ax_nodes(&nodes));
        }),
    );
}

#[test]
fn pf_p0_01_imprint_encrypt() {
    let key = [7u8; 32];
    for size in [1024 * 1024usize, MAX_IMPRINT_PLAINTEXT_BYTES] {
        let plaintext = vec![0x5Au8; size];
        let n = samples(if size > 4 * 1024 * 1024 { 100 } else { 300 });
        let envelope = encrypt_imprint(&plaintext, &key, "pf-baseline", "https://example.com", None, Vec::new(), 1).unwrap();
        eprintln!(
            "PF-BASELINE imprint_encrypt fixture: plaintext={size} B ciphertext_b64={} B sha256={} B aad={} B",
            envelope.ciphertext.len(),
            envelope.sha256.len(),
            envelope.aad.len()
        );
        report(
            &format!("imprint_encrypt plaintext={size}B"),
            time_loop(10, n, || {
                std::hint::black_box(encrypt_imprint(&plaintext, &key, "pf-baseline", "https://example.com", None, Vec::new(), 1).unwrap());
            }),
        );
    }
}

#[test]
fn pf_p0_01_drag_interpolate() {
    let n = samples(2_000);
    let points = interpolate_points((10.0, 10.0), (300.0, 220.0), 16.0);
    eprintln!("PF-BASELINE drag_interpolate fixture: points={} retained={} B", points.len(), points.capacity() * std::mem::size_of::<(f64, f64)>());
    report(
        "drag_interpolate 16px",
        time_loop(100, n, || {
            std::hint::black_box(interpolate_points((10.0, 10.0), (300.0, 220.0), 16.0));
        }),
    );
}

/// PF-P0-02 proxy (not dhat): bytes retained by the value `encode_frame` returns.
#[test]
fn alloc_frame_encode_retained() {
    let header = frame_header();
    let jpeg = vec![0xA5u8; 100 * 1024];
    let kept: Vec<Vec<u8>> = (0..20).map(|_| encode_frame(&header, &jpeg)).collect();
    let per_op = kept.iter().map(Vec::capacity).sum::<usize>() / kept.len();
    eprintln!(
        "PF-ALLOC-PROXY frame_encode jpeg=102400B: retained_bytes_per_op={per_op} (Vec capacity of the returned frame; transient header Vec not counted)"
    );
}

/// PF-P0-02 proxy (not dhat): bytes retained by one 5k-node prune result.
#[test]
fn alloc_ax_prune_retained() {
    let nodes = ax_nodes();
    let pruned = prune_ax_nodes(&nodes);
    eprintln!(
        "PF-ALLOC-PROXY ax_prune nodes=5000: retained_bytes_per_op={} (Vec slots {} B + role/name capacities; {} nodes kept)",
        prune_retained_bytes(&pruned),
        std::mem::size_of_val(pruned.as_slice()),
        pruned.iter().filter(|node| node.keep).count()
    );
}

/// PF-P0-02 proxy (not dhat): bytes retained by one imprint envelope (1 MiB plaintext).
#[test]
fn alloc_imprint_retained() {
    let key = [7u8; 32];
    let plaintext = vec![0x5Au8; 1024 * 1024];
    let envelope = encrypt_imprint(&plaintext, &key, "pf-baseline", "https://example.com", None, Vec::new(), 1).unwrap();
    let retained = envelope.ciphertext.capacity()
        + envelope.sha256.capacity()
        + envelope.aad.capacity()
        + envelope.imprint_id.capacity()
        + envelope.origins.iter().map(String::capacity).sum::<usize>();
    eprintln!("PF-ALLOC-PROXY imprint_encrypt plaintext=1048576B: retained_bytes_per_op={retained} (base64 ciphertext + sha/aad/id strings)");
}
