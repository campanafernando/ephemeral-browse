//! Minimal `rowse-stream` CLI: version, machine-readable protocol contract and state list.
//! It is not a server entry point (the transport is an internal detail of a running Raptor).

use std::process::ExitCode;

use rowser_stream::state::LeaseState;

const USAGE: &str = "\
rowse-stream - Rowser human-control protocol helper

USAGE:
    rowse-stream <COMMAND>

COMMANDS:
    protocol     Print the v1 protocol contract as JSON
    states       List the lease states, in lifecycle order
    --version    Print the version
    --help       Print this help
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("protocol") => {
            match serde_json::to_string_pretty(&rowser_stream::protocol::contract_json()) {
                Ok(text) => println!("{text}"),
                Err(_) => return ExitCode::FAILURE,
            }
        }
        Some("states") => {
            for state in LeaseState::all() {
                println!("{}", state.as_str());
            }
        }
        Some("--version") => println!("rowse-stream {}", env!("CARGO_PKG_VERSION")),
        Some("--help") | None => print!("{USAGE}"),
        Some(other) => {
            eprintln!("unknown command: {other}\n");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
