//! The conformance scenario against an in-memory engine: no browser, proves the harness and the
//! boundary semantics (including Raptor storage isolation) are honest on their own.

mod common;

use common::MemoryEngine;
use rowser_engine::conformance::{run_essential_operations, run_raptor_isolation};

const SITE: &str = "memory://fixture";

#[tokio::test]
async fn memory_engine_passes_the_essential_operations() {
    let engine = MemoryEngine::new();
    let report = run_essential_operations(&engine, SITE).await.expect("the in-memory engine conforms");
    for check in
        ["open_tab", "tabs", "attach_tab", "navigate", "read_title", "read_text", "ax_snapshot", "fill", "click", "missing_selector", "close_tab", "shutdown"]
    {
        assert!(report.checks.contains(&check), "{check} missing from {:?}", report.checks);
    }
}

#[tokio::test]
async fn two_memory_raptors_do_not_share_storage() {
    let first = MemoryEngine::new();
    let second = MemoryEngine::new();
    let report = run_raptor_isolation(&first, &second, SITE).await.expect("each in-memory Raptor has its own storage");
    assert!(report.checks.contains(&"storage_isolation"));
}
