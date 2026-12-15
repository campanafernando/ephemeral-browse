//! CLI surface: `--version`, `protocol`, `states`, `--help` and an unknown command.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rowse-stream"))
        .args(args)
        .output()
        .expect("the CLI runs")
}

#[test]
fn cli_version_protocol_states_help() {
    let out = run(&["--version"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("rowse-stream") && text.contains(env!("CARGO_PKG_VERSION")),
        "{text}"
    );

    let out = run(&["protocol"]);
    assert!(out.status.success());
    let contract: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("protocol prints valid JSON");
    assert_eq!(contract["protocol"], 1);
    assert_eq!(contract["contract"], "v1");

    let out = run(&["states"]);
    assert!(out.status.success());
    let states = String::from_utf8_lossy(&out.stdout);
    for expected in ["running", "human_active", "resumed", "failed", "expired"] {
        assert!(
            states.lines().any(|line| line == expected),
            "{expected} missing: {states}"
        );
    }
    assert_eq!(states.lines().count(), 9);

    let out = run(&["--help"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("USAGE"));

    let out = run(&["nope"]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
}
