//! PF-P0-01 measurement harness for the JPEG path of `browse-cdp/src/raster.rs`: region crop plus
//! JPEG encode, the `jpeg_crop_encode` hotspot of `docs/rowser/RUST-PERF-LOWLEVEL.md` §6-§7.
//!
//! Measurement only. The two functions below mirror `crop` and `encode_jpeg` in `raster.rs` line for
//! line (they are private to the crate, so an integration test cannot call them); the fixture is a
//! synthetic RGBA viewport. Numbers go to `docs/rowser/PF-P0-BASELINE.md`.
//!
//! Run (release, from `rust/`):
//!
//! ```text
//! CARGO_TARGET_DIR=/tmp/opencode/target-research-pf CARGO_BUILD_JOBS=2 \
//! cargo test --release -p browse-cdp --test pf_baseline --locked -- --nocapture --test-threads=1
//! ```

use std::time::{Duration, Instant};

use browse_core::image::Rgba;
use jpeg_encoder::{ColorType, Encoder};

fn samples(default: usize) -> usize {
    if cfg!(debug_assertions) {
        return 2;
    }
    std::env::var("PF_SAMPLES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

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

/// `browse-cdp/src/raster.rs::crop`: the rows `[top, top + height)` and columns `[left, left + width)`.
fn crop(image: &Rgba, left: u32, top: u32, width: u32, height: u32) -> Rgba {
    let stride = image.width as usize * 4;
    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for row in top as usize..(top + height) as usize {
        let start = row * stride + left as usize * 4;
        data.extend_from_slice(&image.data[start..start + width as usize * 4]);
    }
    Rgba { width, height, data }
}

/// `browse-cdp/src/raster.rs::encode_jpeg`: the same encoder, quality clamp and RGBA color type.
fn encode_jpeg(image: &Rgba, quality: i64) -> Vec<u8> {
    let (Ok(width), Ok(height)) = (u16::try_from(image.width), u16::try_from(image.height)) else {
        panic!("too large for a JPEG");
    };
    let mut out = Vec::new();
    Encoder::new(&mut out, quality.clamp(1, 100) as u8).encode(&image.data, width, height, ColorType::Rgba).unwrap();
    out
}

fn viewport(width: u32, height: u32) -> Rgba {
    // A gradient with a little per-pixel variation, so the encoder does real work (flat color would
    // be the best case, not the worst).
    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            data.push((x % 256) as u8);
            data.push((y % 256) as u8);
            data.push(((x + y) % 256) as u8);
            data.push(255);
        }
    }
    Rgba { width, height, data }
}

#[test]
fn pf_p0_01_jpeg_crop_encode() {
    let image = viewport(1280, 720);
    for (label, region) in [("320x120", (0u32, 0u32, 320u32, 120u32)), ("1280x720", (0, 0, 1280, 720))] {
        let (left, top, width, height) = region;
        let n = samples(if width > 600 { 1_000 } else { 2_000 });
        let out = encode_jpeg(&crop(&image, left, top, width, height), 80);
        eprintln!("PF-BASELINE jpeg_crop_encode fixture: {label} region={region:?} jpeg_out={} B", out.len());
        let mut times = Vec::with_capacity(n);
        for _ in 0..10 {
            std::hint::black_box(encode_jpeg(&crop(&image, left, top, width, height), 80));
        }
        for _ in 0..n {
            let started = Instant::now();
            std::hint::black_box(encode_jpeg(&crop(&image, left, top, width, height), 80));
            times.push(started.elapsed());
        }
        report(&format!("jpeg_crop_encode region={label}"), times);
    }
}
