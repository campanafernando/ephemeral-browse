//! AX pruning bench (P3-11): the per-node cost of the generic pruning on a 5,000-node tree.
//!
//! `cargo bench -p browse-relay --bench ax --locked` runs this measurement (`harness = false`). The
//! end-to-end p95 of the `ax_snapshot` tool against real headless Chrome (5,000 nodes, loopback) lives in
//! `tests/ax_e2e.rs` (`ax_bench_p95_five_thousand_nodes`) and is the §12 P3-11 gate; this bench isolates the
//! relay-side prune cost for future PF-P1/PF-P2 comparisons.

use std::hint::black_box;
use std::time::{Duration, Instant};

use browse_relay::rowse::prune_ax_nodes;
use serde_json::{Value, json};

const NODES: usize = 5_000;
const SAMPLES: usize = 30;

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

fn build_nodes() -> Vec<Value> {
    (0..NODES)
        .map(|index| {
            json!({
                "nodeId": index + 1,
                "role": { "value": if index % 3 == 0 { "button" } else { "generic" } },
                "name": { "value": format!("Node number {index} with a label") },
                "backendDOMNodeId": index as i64 + 100,
                "ignored": index % 7 == 0,
            })
        })
        .collect()
}

fn main() {
    let nodes = build_nodes();
    for _ in 0..5 {
        let pruned = prune_ax_nodes(black_box(&nodes));
        assert_eq!(pruned.len(), NODES);
    }
    let mut samples: Vec<Duration> = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let pruned = prune_ax_nodes(black_box(&nodes));
        samples.push(start.elapsed());
        assert_eq!(pruned.len(), NODES);
        drop(black_box(pruned));
    }
    samples.sort();
    let p50 = percentile(&samples, 50);
    let p95 = percentile(&samples, 95);
    let p99 = percentile(&samples, 99);
    let max = samples.last().copied().unwrap_or(Duration::ZERO);
    println!("ax_bench_prune_5k: n={SAMPLES} nodes={NODES} p50={p50:?} p95={p95:?} p99={p99:?} max={max:?}");
    assert!(p95 < Duration::from_millis(500), "p95 {p95:?} must stay under 500 ms (p50 {p50:?}, max {max:?})");
}
