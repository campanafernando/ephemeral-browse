//! AX pruning bench (P3-11): the per-node cost of the generic pruning on a 5,000-node tree.
//!
//! `cargo bench --bench ax` compiles this target, but libtest runs no `#[test]` in bench mode, so the numbers
//! come from `cargo test -p browse-relay --bench ax -- --test-threads=1 --nocapture`. The end-to-end p95 of the
//! `ax_snapshot` tool against real Chrome lives in `tests/ax_e2e.rs` (`ax_bench_p95_five_thousand_nodes`).

use std::time::{Duration, Instant};

use browse_relay::rowse::prune_ax_nodes;
use serde_json::json;

const NODES: usize = 5_000;
const SAMPLES: usize = 30;

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

#[test]
fn ax_bench_prune_5k_nodes() {
    let nodes: Vec<serde_json::Value> = (0..NODES)
        .map(|index| {
            json!({
                "nodeId": index + 1,
                "role": { "value": if index % 3 == 0 { "button" } else { "generic" } },
                "name": { "value": format!("Node number {index} with a label") },
                "backendDOMNodeId": index as i64 + 100,
                "ignored": index % 7 == 0,
            })
        })
        .collect();
    for _ in 0..5 {
        let pruned = prune_ax_nodes(&nodes);
        assert_eq!(pruned.len(), NODES);
    }
    let mut samples: Vec<Duration> = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let pruned = prune_ax_nodes(&nodes);
        samples.push(start.elapsed());
        assert_eq!(pruned.len(), NODES);
    }
    samples.sort();
    let p50 = percentile(&samples, 50);
    let p95 = percentile(&samples, 95);
    let max = *samples.last().unwrap_or(&Duration::ZERO);
    eprintln!("ax_bench_prune_5k: n={SAMPLES} nodes={NODES} p50={p50:?} p95={p95:?} max={max:?}");
    assert!(p95 < Duration::from_millis(500), "p95 {p95:?} must stay under 500 ms (p50 {p50:?}, max {max:?})");
}
