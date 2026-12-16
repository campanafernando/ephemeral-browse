//! A stand-in content host for the [`HostBackend`](rowser_engine::content_host::HostBackend) protocol.
//!
//! It is **not a browser**: it answers the closed protocol with an in-memory page model that mirrors
//! [`rowser_engine::conformance::fixture_page`] semantics, so the conformance scenario can run over
//! a real process boundary (spawn, pipes, serialization, lifecycle, isolation). The page semantics
//! are the double's; only the CDP conformance run touches a real engine.
//!
//! Cargo also runs this binary as a test target (`harness = false`). Without `--host-double` it
//! exits 0 immediately, so a normal `cargo test` run passes it as an empty test.
//!
//! Modes (args): `--host-double` serves the protocol; `--host-double-garbage` writes one non-JSON
//! line and exits; `--host-double-crash` exits right after answering the handshake. The breach
//! modes answer the handshake normally and then break the next answer, staying alive so the
//! client must close them: `--host-double-bad-json`, `--host-double-wrong-id`,
//! `--host-double-wrong-shape`, `--host-double-giant-line`.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};

use browse_core::DocumentId;
use rowser_engine::ax::{AxNode, AxOptions, AxSnapshot};
use rowser_engine::content_host::{HOST_PROTOCOL_VERSION, HostError, HostFrame, HostOp, HostRequest, HostResult, MAX_FRAME_BYTES};
use rowser_engine::engine::{Action, ActionOutcome, Navigation, ReadOutcome, ReadQuery, TabSummary};

/// One way a host can break the protocol after a good handshake.
#[derive(Clone, Copy)]
enum Breach {
    BadJson,
    WrongId,
    WrongShape,
    GiantLine,
}

fn breach_mode(args: &[String]) -> Option<Breach> {
    args.iter().find_map(|arg| match arg.as_str() {
        "--host-double-bad-json" => Some(Breach::BadJson),
        "--host-double-wrong-id" => Some(Breach::WrongId),
        "--host-double-wrong-shape" => Some(Breach::WrongShape),
        "--host-double-giant-line" => Some(Breach::GiantLine),
        _ => None,
    })
}

/// One in-memory page: URL, title, element text.
#[derive(Default)]
struct Page {
    url: String,
    title: String,
    elements: HashMap<String, String>,
}

impl Page {
    fn key(selector: &str) -> &str {
        selector.trim_start_matches('#')
    }

    fn navigate(&mut self, url: &str, storage: &mut HashMap<String, i64>) {
        self.url = url.to_string();
        if url.trim_end_matches('/').ends_with("storage") {
            let count = {
                let count = storage.entry("count".to_string()).or_insert(0);
                *count += 1;
                *count
            };
            self.title = "Storage Fixture".to_string();
            self.elements.insert("count".to_string(), count.to_string());
        } else {
            self.title = "Engine Fixture".to_string();
            self.elements.insert("title".to_string(), "hello engine".to_string());
            self.elements.insert("name".to_string(), String::new());
            self.elements.insert("echo".to_string(), String::new());
            self.elements.insert("btn".to_string(), "press".to_string());
            self.elements.insert("out".to_string(), String::new());
        }
    }

    fn act(&mut self, action: Action) -> ActionOutcome {
        match action {
            Action::Fill { selector, text } => {
                let key = Page::key(&selector);
                if !self.elements.contains_key(key) {
                    return ActionOutcome::Missing { selector };
                }
                self.elements.insert(key.to_string(), text.clone());
                if key == "name" {
                    self.elements.insert("echo".to_string(), text);
                }
                ActionOutcome::Filled { selector }
            }
            Action::Click { selector } => {
                let key = Page::key(&selector);
                if !self.elements.contains_key(key) {
                    return ActionOutcome::Missing { selector };
                }
                if key == "btn" {
                    self.elements.insert("out".to_string(), "clicked".to_string());
                }
                ActionOutcome::Clicked { selector }
            }
        }
    }

    fn read(&self, query: ReadQuery) -> ReadOutcome {
        match query {
            ReadQuery::Url => ReadOutcome::Url(self.url.clone()),
            ReadQuery::Title => ReadOutcome::Title(self.title.clone()),
            ReadQuery::Text { selector } => match self.elements.get(Page::key(&selector)) {
                Some(text) => ReadOutcome::Text(text.clone()),
                None => ReadOutcome::Missing,
            },
        }
    }

    /// A minimal AX tree with the same invariants the boundary checks: no `value` field, capped
    /// names, and a password field whose value is never emitted.
    fn ax(&self, options: &AxOptions) -> AxSnapshot {
        let mut nodes = vec![
            AxNode { reference: "e1".to_string(), backend_node_id: Some(1), role: "RootWebArea".to_string(), name: self.title.clone(), state: vec![] },
            AxNode {
                reference: "e2".to_string(),
                backend_node_id: Some(2),
                role: "heading".to_string(),
                name: self.elements.get("title").cloned().unwrap_or_default(),
                state: vec![],
            },
            AxNode { reference: "e3".to_string(), backend_node_id: Some(3), role: "textbox".to_string(), name: "name".to_string(), state: vec![] },
            AxNode { reference: "e4".to_string(), backend_node_id: Some(4), role: "button".to_string(), name: "press".to_string(), state: vec![] },
            AxNode { reference: "e5".to_string(), backend_node_id: Some(5), role: "textbox".to_string(), name: "password".to_string(), state: vec![] },
        ];
        if options.interactive {
            nodes.retain(|node| matches!(node.role.as_str(), "textbox" | "button"));
        }
        let truncated = nodes.len() > options.max_nodes.max(1);
        nodes.truncate(options.max_nodes.max(1));
        AxSnapshot { nodes, truncated }
    }
}

/// One host process: its tabs and the per-process storage the isolation test observes.
#[derive(Default)]
struct Host {
    tabs: BTreeMap<i64, Page>,
    next: i64,
    storage: HashMap<String, i64>,
}

impl Host {
    fn summary(tab: i64, page: &Page) -> TabSummary {
        TabSummary { tab, url: page.url.clone() }
    }

    fn unknown(tab: i64) -> HostResult {
        HostResult::Error { error: HostError::UnknownTab { tab } }
    }

    fn serve(&mut self, op: HostOp) -> HostResult {
        match op {
            HostOp::Hello { protocol } => {
                if protocol == HOST_PROTOCOL_VERSION {
                    HostResult::Hello { protocol: HOST_PROTOCOL_VERSION, name: "rowser-host-double".to_string() }
                } else {
                    HostResult::Error { error: HostError::Unavailable { reason: format!("protocol {protocol} is not {HOST_PROTOCOL_VERSION}") } }
                }
            }
            HostOp::OpenTab { url } => {
                self.next += 1;
                let tab = self.next;
                let mut page = Page { url: url.clone().unwrap_or_else(|| "about:blank".to_string()), ..Page::default() };
                if let Some(url) = url {
                    page.navigate(&url, &mut self.storage);
                }
                let summary = Host::summary(tab, &page);
                self.tabs.insert(tab, page);
                HostResult::Opened { tab: summary }
            }
            HostOp::AttachTab { tab } => match self.tabs.get(&tab) {
                Some(page) => HostResult::Attached { tab: Host::summary(tab, page) },
                None => Host::unknown(tab),
            },
            HostOp::Tabs => HostResult::Tabs { tabs: self.tabs.iter().map(|(tab, page)| Host::summary(*tab, page)).collect() },
            HostOp::CloseTab { tab } => {
                if self.tabs.remove(&tab).is_some() {
                    HostResult::Closed
                } else {
                    Host::unknown(tab)
                }
            }
            HostOp::Navigate { tab, url } => {
                let storage = &mut self.storage;
                let Some(page) = self.tabs.get_mut(&tab) else {
                    return Host::unknown(tab);
                };
                page.navigate(&url, storage);
                HostResult::Navigated { navigation: Navigation { url: page.url.clone(), document: DocumentId::next() } }
            }
            HostOp::Act { tab, action } => match self.tabs.get_mut(&tab) {
                Some(page) => HostResult::Acted { outcome: page.act(action) },
                None => Host::unknown(tab),
            },
            HostOp::Read { tab, query } => match self.tabs.get(&tab) {
                Some(page) => HostResult::Read { outcome: page.read(query) },
                None => Host::unknown(tab),
            },
            HostOp::AxSnapshot { tab, options } => match self.tabs.get(&tab) {
                Some(page) => HostResult::Ax { snapshot: page.ax(&options) },
                None => Host::unknown(tab),
            },
            HostOp::Shutdown => HostResult::Shutdown,
        }
    }
}

fn write_frame(stdout: &mut std::io::Stdout, frame: &HostFrame) -> bool {
    let Ok(encoded) = serde_json::to_string(frame) else {
        return false;
    };
    writeln!(stdout, "{encoded}").is_ok() && stdout.flush().is_ok()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if !args.iter().any(|arg| arg == "--host-double") {
        // Cargo runs this binary as an empty test target; only a spawn serves the protocol.
        return;
    }
    let garbage = args.iter().any(|arg| arg == "--host-double-garbage");
    let crash_after_hello = args.iter().any(|arg| arg == "--host-double-crash");
    let breach = breach_mode(&args);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut host = Host::default();
    let mut hello_answered = false;
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            return;
        };
        if garbage {
            let _ = writeln!(stdout, "this is not a host frame");
            let _ = stdout.flush();
            return;
        }
        let request = match serde_json::from_str::<HostRequest>(&line) {
            Ok(request) => request,
            Err(_) => {
                let frame = HostFrame { id: 0, result: HostResult::Error { error: HostError::Malformed { reason: "unparseable request".to_string() } } };
                if !write_frame(&mut stdout, &frame) {
                    return;
                }
                continue;
            }
        };
        let hello = matches!(request.op, HostOp::Hello { .. });
        let shutdown = matches!(request.op, HostOp::Shutdown);
        if hello_answered && let Some(breach) = breach {
            match breach {
                Breach::BadJson => {
                    let _ = writeln!(stdout, "this is not a host frame");
                }
                Breach::WrongId => {
                    let frame = HostFrame { id: request.id + 1000, result: HostResult::Tabs { tabs: Vec::new() } };
                    let _ = write_frame(&mut stdout, &frame);
                }
                Breach::WrongShape => {
                    let frame = HostFrame { id: request.id, result: HostResult::Tabs { tabs: Vec::new() } };
                    let _ = write_frame(&mut stdout, &frame);
                }
                Breach::GiantLine => {
                    // No newline: only a capped reader can fail fast here.
                    let chunk = [b'x'; 64 * 1024];
                    let mut remaining = MAX_FRAME_BYTES + 1;
                    while remaining > 0 {
                        let take = remaining.min(chunk.len());
                        if stdout.write_all(&chunk[..take]).is_err() {
                            return;
                        }
                        remaining -= take;
                    }
                }
            }
            let _ = stdout.flush();
            continue;
        }
        let frame = HostFrame { id: request.id, result: host.serve(request.op) };
        if !write_frame(&mut stdout, &frame) {
            return;
        }
        if hello {
            hello_answered = true;
        }
        if shutdown || (crash_after_hello && hello) {
            return;
        }
    }
}
