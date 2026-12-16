//! Rowser tools end to end: a temporary relay with the Rowser tools registered explicitly, real headless Chrome
//! Raptors (one process and profile each) and a loopback fixture site.
//!
//! Covers `spawn_raptor` (with a Flank), `tabs`/`navigate`/`eval` on a direct tab, `ax_snapshot` (compact and `ax`,
//! budgets and filters, field values never emitted), `imprint_save`/`imprint_clone` (encrypted, restored cookies
//! and storage, clone isolation, Raptor provenance), `request_flare` (timeout in headless, siblings keep running) and
//! `destroy_raptor` (tabs gone, secret registries wiped and audited, Chrome processes gone).
//!
//! With no Chrome found anywhere the test skips; when `OPENCODE_BROWSER_CHROME` is set (or the container Chrome is
//! there) a launch failure panics, so a broken driver never passes quietly.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use browse_core::secrets::tab_registry;
use browse_core::{Content, ToolCallRequest, ToolContext, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const SCENARIO_LIMIT: Duration = Duration::from_secs(240);
/// A fake filled value: it must never reach the relay log.
const REGISTRY_CANARY: &str = "CANARY-e2e-registry-value";

const FIXTURE_HOME: &str = concat!(
    "<!doctype html><html><head><title>Rowser Fixture</title></head><body>",
    "<h1>Rowser fixture</h1>",
    "<button id=\"save\" disabled>Save</button>",
    "<input id=\"secret\" aria-label=\"Secret field\" value=\"AX-CANARY\">",
    "<p>Plain paragraph for the tree</p>",
    "<ul><li>one</li><li>two</li><li>three</li><li>four</li></ul>",
    "<a href=\"/second\">Second</a>",
    "</body></html>"
);
const FIXTURE_SECOND: &str = concat!(
    "<!doctype html><html><head><title>Second Page</title></head><body>",
    "<h1>Second page</h1><p>another document on the same origin</p>",
    "</body></html>"
);
const FIXTURE_MISSING: &str = "<!doctype html><html><head><title>Not found</title></head><body><h1>Not found</h1></body></html>";

fn chrome_available() -> bool {
    if std::env::var_os("OPENCODE_BROWSER_CHROME").is_some() {
        return true;
    }
    if Path::new(CONTAINER_CHROME).is_file() {
        return true;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| ["google-chrome", "chromium", "chromium-browser", "chrome"].iter().any(|name| dir.join(name).is_file()))
}

/// A one-page-per-path HTTP fixture on loopback, served by a plain thread (no test-only HTTP dependency).
struct Fixture {
    origin: String,
}

fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            // One thread per connection: a socket Chrome opens but sends nothing on must never stall the fixture.
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
                let (status, body) = match path {
                    "/" => ("200 OK", FIXTURE_HOME),
                    "/second" => ("200 OK", FIXTURE_SECOND),
                    _ => ("404 Not Found", FIXTURE_MISSING),
                };
                let response =
                    format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    Fixture { origin: format!("http://127.0.0.1:{port}") }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-rowse-e2e-{}-{nanos}", std::process::id()))
}

fn text_of(output: &ToolOutput) -> String {
    output
        .content
        .iter()
        .filter_map(|content| match content {
            Content::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn relay_call(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<ToolOutput> {
    call_tool(relay, ToolCallRequest { name: name.to_string(), arguments }, None)
        .await
        .map_err(|(status, message)| anyhow!("the relay refused {name}: {status} {message}"))
}

/// Calls a tool that must succeed and returns its text output.
async fn call_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

/// Calls a tool that must succeed and parses its JSON output.
async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let text = call_text(relay, name, arguments).await?;
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

/// Calls a tool that must fail and returns what the caller saw.
async fn call_err(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    match relay_call(relay, name, arguments).await {
        Ok(output) => {
            let text = text_of(&output);
            ensure!(output.is_error, "{name} was expected to fail, but it returned: {text}");
            Ok(text)
        }
        Err(error) => Ok(error.to_string()),
    }
}

fn tab_entry(listed: &Value, tab: i64) -> anyhow::Result<&Value> {
    listed["tabs"]
        .as_array()
        .and_then(|tabs| tabs.iter().find(|entry| entry["tab"].as_i64() == Some(tab)))
        .ok_or_else(|| anyhow!("tab {tab} must be listed: {listed}"))
}

async fn tab_count(relay: &Arc<Relay>) -> anyhow::Result<usize> {
    let listed = call_json(relay, "tabs", json!({})).await?;
    Ok(listed["tabs"].as_array().map(Vec::len).unwrap_or(0))
}

fn record(spawned: &Mutex<Vec<i64>>, tab: i64) {
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
}

async fn scenario(relay: &Arc<Relay>, origin: &str, spawned: &Mutex<Vec<i64>>, bugs: &mut Vec<String>) -> anyhow::Result<()> {
    // 1. The relay registers the Rowser tools explicitly (independent of the env flag), next to the page tools.
    let names: Vec<String> = relay.tools.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().map(|tool| tool.spec().name).collect();
    for wanted in ["tabs", "navigate", "eval", "spawn_raptor", "destroy_raptor", "ax_snapshot", "imprint_save", "imprint_clone", "request_flare", "vault_fill"]
    {
        ensure!(names.iter().any(|name| name == wanted), "the relay must register {wanted}: {names:?}");
    }
    let baseline = call_json(relay, "tabs", json!({})).await?;
    ensure!(baseline["tabs"].as_array().is_some_and(Vec::is_empty), "a fresh relay lists no tabs: {baseline}");

    // 2. spawn_raptor: its own Chromium and profile, a Flank, the tabs list sees the direct tab.
    let spawn = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/"),
            "id": "r-e2e-1",
            "allowedOrigins": [origin],
            "flank": {
                "timezone": "America/Sao_Paulo",
                "locale": "pt-BR",
                "viewport": { "width": 900, "height": 600 },
                "geolocation": { "latitude": -23.55052, "longitude": -46.633308, "accuracy": 30 },
            },
        }),
    )
    .await?;
    let tab = spawn["tab"].as_i64().context("spawn_raptor must return a numeric tab")?;
    record(spawned, tab);
    ensure!(spawn["raptor_id"] == "r-e2e-1", "{spawn}");
    ensure!(spawn["status"] == "ready", "{spawn}");
    ensure!(spawn["url"] == format!("{origin}/"), "the first tab opened at the fixture: {spawn}");
    ensure!(spawn["title"] == "Rowser Fixture", "the first tab loaded the fixture: {spawn}");
    ensure!(spawn["flank"]["timezone"] == "America/Sao_Paulo" && spawn["flank"]["locale"] == "pt-BR", "the flank is reported without secrets: {spawn}");
    ensure!(spawn["flank"]["viewport"]["width"] == 900 && spawn["flank"]["viewport"]["height"] == 600, "{spawn}");
    ensure!(
        spawn["flank"]["geolocation"]["latitude"] == -23.55052 && spawn["flank"]["geolocation"]["accuracy"] == 30.0,
        "the flank geolocation is reported: {spawn}"
    );
    let listed = call_json(relay, "tabs", json!({})).await?;
    let source = tab_entry(&listed, tab)?;
    ensure!(source["id"] == "r-e2e-1", "the Raptor replaces the tab's chosen id: {source}");
    ensure!(source["url"].as_str().is_some_and(|url| url.starts_with(origin)), "{source}");

    // 3. The existing navigate tool drives the direct tab; the tab's allowlist covers the whole origin.
    let second = format!("{origin}/second");
    let navigated = call_json(relay, "navigate", json!({ "tab": tab, "url": second })).await?;
    ensure!(navigated["url"] == second, "navigate reports the committed URL: {navigated}");
    ensure!(navigated["title"] == "Second Page", "{navigated}");
    let back = call_json(relay, "navigate", json!({ "tab": tab, "url": format!("{origin}/") })).await?;
    ensure!(back["url"] == format!("{origin}/") && back["title"] == "Rowser Fixture", "{back}");

    // 4. eval sets the session state the imprint will carry, and reads the applied Flank.
    let cookie = call_json(
        relay,
        "eval",
        json!({
            "tab": tab,
            "world": "main",
            "expression": "(() => { localStorage.setItem('k', 'v-local'); sessionStorage.setItem('s', 'v-session'); document.cookie = 'c=v-cookie; path=/'; return document.cookie; })()",
        }),
    )
    .await?;
    ensure!(cookie.as_str().is_some_and(|cookie| cookie.contains("c=v-cookie")), "the fixture cookie must be set: {cookie}");
    let flank = call_json(
        relay,
        "eval",
        json!({
            "tab": tab,
            "world": "main",
            "expression": "({ tz: Intl.DateTimeFormat().resolvedOptions().timeZone, lang: navigator.language, w: innerWidth, h: innerHeight })",
        }),
    )
    .await?;
    ensure!(flank["tz"] == "America/Sao_Paulo", "the Flank timezone applies: {flank}");
    ensure!(flank["lang"] == "pt-BR", "the Flank locale applies: {flank}");
    ensure!(flank["w"] == 900 && flank["h"] == 600, "the Flank viewport applies: {flank}");
    let geo = call_json(
        relay,
        "eval",
        json!({
            "tab": tab,
            "world": "main",
            "expression": "new Promise((resolve) => navigator.geolocation.getCurrentPosition((position) => resolve({ latitude: position.coords.latitude, longitude: position.coords.longitude, accuracy: position.coords.accuracy }), (error) => resolve({ error: error.code, message: error.message }), { timeout: 15000, maximumAge: 0 }))",
        }),
    )
    .await?;
    ensure!(
        geo.get("error").is_none()
            && (geo["latitude"].as_f64().unwrap_or_default() + 23.55052).abs() < 1e-4
            && (geo["longitude"].as_f64().unwrap_or_default() + 46.633308).abs() < 1e-4,
        "the Flank geolocation applies: {geo}"
    );

    // 5. ax_snapshot: compact lines with refs, roles, states and bounds; field values never leave the page.
    let compact = call_text(relay, "ax_snapshot", json!({ "tab": tab })).await?;
    ensure!(compact.contains("button \"Save\" [disabled]"), "compact AX shows the disabled button: {compact}");
    ensure!(compact.contains("textbox \"Secret field\""), "compact AX shows the field's label, not its value: {compact}");
    ensure!(compact.lines().any(|line| line.starts_with("- e") && line.contains('@')), "compact AX carries refs and bounds: {compact}");
    ensure!(compact.contains("link \"Second\""), "compact AX shows the link: {compact}");
    if compact.contains("AX-CANARY") {
        bugs.push(format!("ax_snapshot compact output carries the input value AX-CANARY (field values must never be emitted):\n{compact}"));
    }
    ensure!(!compact.contains("(truncated:"), "the fixture fits the default budget: {compact}");

    let ax = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax" })).await?;
    let nodes = ax["nodes"].as_array().context("ax snapshot nodes")?;
    let total = nodes.len();
    ensure!(total >= 8, "the fixture has a tree: {ax}");
    let save = nodes.iter().find(|node| node["role"] == "button" && node["name"] == "Save").context("the Save button in the AX tree")?;
    ensure!(save["state"] == json!(["disabled"]), "the disabled state is reported: {save}");
    ensure!(save["backend_node_id"].as_i64().is_some(), "a DOM-backed node carries backend_node_id: {save}");
    ensure!(save["bounds"]["width"].as_f64().is_some_and(|width| width > 0.0), "a visible node carries bounds: {save}");
    let reference = save["ref"].as_str().context("the Save button has a ref")?;
    ensure!(
        reference.strip_prefix('e').is_some_and(|digits| !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_digit())),
        "refs look like eN: {reference}"
    );
    ensure!(nodes.iter().all(|node| node.get("value").is_none()), "no AX node carries a value: {ax}");
    if ax.to_string().contains("AX-CANARY") {
        let leaked: Vec<&Value> = nodes.iter().filter(|node| node["name"].as_str().is_some_and(|name| name.contains("AX-CANARY"))).collect();
        bugs.push(format!("ax_snapshot mode ax carries the input value AX-CANARY in node names: {leaked:?}"));
    }

    let cut = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax", "maxItems": 3, "includeBounds": false })).await?;
    ensure!(cut["count"] == 3 && cut["truncated"] == true, "maxItems truncates: {cut}");
    ensure!(cut["count"].as_u64().unwrap_or(0) < total as u64, "maxItems cut the list: {cut}");
    let budget = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax", "maxTokens": 100, "includeBounds": false })).await?;
    ensure!(budget["truncated"] == true, "maxTokens truncates: {budget}");
    ensure!(budget["count"].as_u64().unwrap_or(0) < total as u64, "maxTokens cut the list: {budget}");
    let found = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax", "find": "save", "includeBounds": false })).await?;
    let found_nodes = found["nodes"].as_array().context("find nodes")?;
    ensure!(
        !found_nodes.is_empty() && found_nodes.iter().any(|node| node["role"] == "button" && node["name"] == "Save"),
        "find keeps the Save button: {found}"
    );
    for node in found_nodes {
        let role = node["role"].as_str().unwrap_or_default().to_ascii_lowercase();
        let name = node["name"].as_str().unwrap_or_default().to_ascii_lowercase();
        ensure!(role.contains("save") || name.contains("save"), "find keeps only matching roles or names: {node}");
    }
    let interactive = call_json(relay, "ax_snapshot", json!({ "tab": tab, "mode": "ax", "interactive": true, "includeBounds": false })).await?;
    let interactive_nodes = interactive["nodes"].as_array().context("interactive nodes")?;
    ensure!(interactive_nodes.len() >= 3, "the fixture has three interactive nodes: {interactive}");
    for node in interactive_nodes {
        let role = node["role"].as_str().unwrap_or_default();
        ensure!(
            matches!(
                role,
                "button"
                    | "link"
                    | "textbox"
                    | "searchbox"
                    | "combobox"
                    | "listbox"
                    | "checkbox"
                    | "radio"
                    | "switch"
                    | "slider"
                    | "spinbutton"
                    | "menuitem"
                    | "menuitemcheckbox"
                    | "menuitemradio"
                    | "tab"
                    | "option"
            ),
            "interactive keeps actionable roles only: {node}"
        );
    }

    // 6. imprint_save: an encrypted envelope, counts and hashes only, never the session values.
    let imprint = call_json(relay, "imprint_save", json!({ "tab": tab, "origins": [origin] })).await?;
    let imprint_id = imprint["imprint_id"].as_str().context("imprint_save returns an imprint_id")?.to_string();
    ensure!(imprint_id.starts_with("imp-"), "{imprint}");
    let sha = imprint["sha256"].as_str().context("imprint_save returns a sha256")?;
    ensure!(sha.len() == 64 && sha.chars().all(|character| character.is_ascii_hexdigit()), "{imprint}");
    ensure!(imprint["entries"].as_u64().is_some_and(|entries| entries >= 2), "cookie + localStorage are captured: {imprint}");
    ensure!(imprint["bytes"].as_u64().is_some_and(|bytes| bytes > 0), "{imprint}");
    ensure!(imprint["encrypted"] == true && imprint["algorithm"] == "chacha20poly1305", "{imprint}");
    // P2-04: IndexedDB is an explicit PartialCapture, never a silent omission.
    ensure!(imprint["partial"] == true, "imprint_save must declare partial:true (IndexedDB excluded): {imprint}");
    ensure!(imprint["capture"]["cookies"] == true && imprint["capture"]["localStorage"] == true && imprint["capture"]["sessionStorage"] == true, "{imprint}");
    ensure!(
        imprint["capture"]["indexedDB"]["included"] == false && imprint["capture"]["indexedDB"]["explicit_partial"] == true,
        "imprint_save must declare indexedDB excluded explicitly: {imprint}"
    );
    ensure!(imprint["persisted"].is_boolean(), "imprint_save reports whether it persisted: {imprint}");
    let shown = imprint.to_string();
    ensure!(!shown.contains("v-cookie") && !shown.contains("v-local") && !shown.contains("v-session"), "imprint_save must never show session values: {shown}");
    // P2-08: the real output conforms to the tool's declared outputSchema.
    let save_spec = browse_relay::rowse_tools().into_iter().find(|tool| tool.spec().name == "imprint_save").expect("imprint_save registered").spec();
    let save_schema = save_spec.output_schema.expect("imprint_save declares outputSchema");
    ensure!(
        browse_core::schema_mismatch(&save_schema, &imprint).is_none(),
        "imprint_save output breaks its schema: {:?}",
        browse_core::schema_mismatch(&save_schema, &imprint)
    );

    // 7. imprint_clone: two isolated Raptors with the cookie and localStorage restored.
    let cloned = call_json(relay, "imprint_clone", json!({ "imprint_id": imprint_id, "count": 2, "url": format!("{origin}/") })).await?;
    let clone_ids = cloned["raptor_ids"].as_array().context("imprint_clone returns raptor_ids")?;
    let clone_tab_values = cloned["tabs"].as_array().context("imprint_clone returns tabs")?;
    ensure!(clone_ids.len() == 2 && clone_tab_values.len() == 2, "{cloned}");
    ensure!(cloned["partial"] == true && cloned["capture"]["indexedDB"]["included"] == false, "imprint_clone repeats the explicit partial capture: {cloned}");
    let clone_spec = browse_relay::rowse_tools().into_iter().find(|tool| tool.spec().name == "imprint_clone").expect("imprint_clone registered").spec();
    let clone_schema = clone_spec.output_schema.expect("imprint_clone declares outputSchema");
    ensure!(
        browse_core::schema_mismatch(&clone_schema, &cloned).is_none(),
        "imprint_clone output breaks its schema: {:?}",
        browse_core::schema_mismatch(&clone_schema, &cloned)
    );
    let clone_tabs: Vec<i64> = clone_tab_values.iter().filter_map(Value::as_i64).collect();
    ensure!(clone_tabs.len() == 2, "{cloned}");
    // G2-b provenance: every cloned Raptor is recorded under the imprint that spawned it.
    for clone_id in clone_ids {
        let id = clone_id.as_str().context("a clone id is a string")?;
        let provenance = relay.st().raptor_provenance.get(id).cloned().unwrap_or_default();
        ensure!(provenance.imprint_id.as_deref() == Some(imprint_id.as_str()), "clone {id} records its imprint provenance: {provenance:?}");
        ensure!(provenance.hunt_id.is_none(), "a clone carries no hunt provenance: {provenance:?}");
    }
    for clone in &clone_tabs {
        record(spawned, *clone);
    }
    for clone in &clone_tabs {
        let local = call_json(relay, "eval", json!({ "tab": clone, "world": "main", "expression": "localStorage.getItem('k')" })).await?;
        ensure!(local == "v-local", "clone {clone} restored its localStorage: {local}");
        let session = call_json(relay, "eval", json!({ "tab": clone, "world": "main", "expression": "sessionStorage.getItem('s')" })).await?;
        ensure!(session == "v-session", "clone {clone} restored its sessionStorage: {session}");
        let cookie = call_json(relay, "eval", json!({ "tab": clone, "world": "main", "expression": "document.cookie" })).await?;
        ensure!(cookie.as_str().is_some_and(|cookie| cookie.contains("c=v-cookie")), "clone {clone} restored its cookie: {cookie}");
    }
    let first = clone_tabs[0];
    let sibling = clone_tabs[1];
    let changed = call_json(
        relay,
        "eval",
        json!({ "tab": first, "world": "main", "expression": "(() => { localStorage.setItem('k', 'changed'); return localStorage.getItem('k'); })()" }),
    )
    .await?;
    ensure!(changed == "changed", "{changed}");
    let untouched = call_json(relay, "eval", json!({ "tab": sibling, "world": "main", "expression": "localStorage.getItem('k')" })).await?;
    ensure!(untouched == "v-local", "clones are isolated from each other: {untouched}");
    // The source is immutable: mutating a clone changed neither the sibling nor the tab the imprint came from.
    let source_local = call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "localStorage.getItem('k')" })).await?;
    let source_session = call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "sessionStorage.getItem('s')" })).await?;
    let source_cookie = call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "document.cookie" })).await?;
    ensure!(source_local == "v-local" && source_session == "v-session", "a clone never mutates the source: {source_local}/{source_session}");
    ensure!(source_cookie.as_str().is_some_and(|cookie| cookie.contains("c=v-cookie")), "the source keeps its cookie: {source_cookie}");
    // 7b. Registry scope + destroy wipe: register a fake value in a clone's registry (the same
    // per-tab registry a fill uses; a real fill needs an https frame and this fixture is loopback http,
    // so the fill paths are covered by vault_wiring/vault_residual). The registry must be keyed by the
    // real Raptor, and destroying the Raptor wipes it and audits the wipe under the imprint provenance
    // (checked after the destroys below). The value never reaches the log.
    let clone_registry = {
        let browser: Arc<dyn browse_core::Browser> = Arc::new(browse_relay::RelayBrowser(relay.clone()));
        tab_registry(&ToolContext { browser, file_roots: Vec::new() }, clone_tabs[1]).await?
    };
    let filled_raptor = clone_ids[1].as_str().context("the registered clone id")?.to_string();
    ensure!(clone_registry.raptor_id() == filled_raptor, "the live registry is keyed by the real Raptor id: {}", clone_registry.raptor_id());
    clone_registry.try_register(REGISTRY_CANARY)?;
    // A clone target on a foreign origin is refused before spawning anything (storage could not be restored there).
    let before_foreign = tab_count(relay).await?;
    let foreign = call_err(relay, "imprint_clone", json!({ "imprint_id": imprint_id, "url": "https://evil.example/" })).await?;
    ensure!(foreign.contains("scope"), "a foreign clone target is refused: {foreign}");
    ensure!(tab_count(relay).await? == before_foreign, "a foreign clone target must not spawn a Raptor");

    // P2-08 caps at the tool level: an oversize web storage is refused with `ResourceExhausted`, not truncated.
    let big = 2 * 1024 * 1024 + 1;
    let written = call_json(
        relay,
        "eval",
        json!({ "tab": tab, "world": "main", "expression": format!("(() => {{ localStorage.setItem('big', 'x'.repeat({big})); return localStorage.getItem('big').length; }})()") }),
    )
    .await?;
    ensure!(written.as_u64() == Some(big as u64), "the oversized value is in place: {written}");
    let capped = call_err(relay, "imprint_save", json!({ "tab": tab, "origins": [origin] })).await?;
    ensure!(capped.contains("ResourceExhausted") && capped.contains("MAX_STORAGE_BYTES"), "an oversize capture is a resource-exhausted error: {capped}");
    call_json(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "localStorage.removeItem('big')" })).await?;

    let before_unknown = tab_count(relay).await?;
    let missing = call_err(relay, "imprint_clone", json!({ "imprint_id": "imp-unknown-e2e" })).await?;
    ensure!(missing.contains("no imprint"), "{missing}");
    ensure!(tab_count(relay).await? == before_unknown, "an unknown imprint id must not spawn a Raptor");

    // 8. request_flare waits on the human only in its own tab: a sibling Raptor keeps answering while it waits.
    let flare_relay = relay.clone();
    let flare = tokio::spawn(async move { call_json(&flare_relay, "request_flare", json!({ "tab": tab, "message": "E2E flare", "timeoutSeconds": 5 })).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    let listed = call_json(relay, "tabs", json!({})).await?;
    let source = tab_entry(&listed, tab)?;
    ensure!(source["busy"] == true, "the flare's tab is busy while it waits: {source}");
    ensure!(source["handoff"]["message"] == "E2E flare", "the flare's handoff card is listed with its message: {source}");
    // Unified HITL: the flare owns one HumanControl lease on the tab (paused), not a parallel token path.
    let hc = call_json(relay, "human_control", json!({ "action": "status", "tab": tab })).await?;
    let lease = &hc["challenges"][0];
    ensure!(lease["state"] == "paused" && lease["agent_paused"] == true && lease["challenge_kind"] == "flare", "request_flare creates the unified lease: {hc}");
    let challenge = lease["challenge_id"].as_str().context("the flare lease id")?.to_string();
    ensure!(!hc.to_string().contains("rstr1."), "the lease status never carries the capability: {hc}");
    let token = browse_relay::human_control::take_pending_token(relay, &challenge).context("the flare capability is delivered out of band")?;
    ensure!(token.starts_with("rstr1."), "the out-of-band capability is a stream token");
    // Dispatch gate: while the human lease holds the tab, the agent's other calls on it are refused.
    let gated = call_err(relay, "eval", json!({ "tab": tab, "world": "main", "expression": "1 + 1" })).await?;
    ensure!(gated.contains("paused_for_human"), "the agent is refused on the paused tab: {gated}");
    ensure!(!gated.contains(&token), "the refusal never carries the capability: {gated}");
    let during = call_json(relay, "eval", json!({ "tab": first, "world": "main", "expression": "1 + 1" })).await?;
    ensure!(during == 2, "a sibling Raptor keeps running while the flare waits: {during}");
    let timed = tokio::time::timeout(Duration::from_secs(30), flare).await.context("request_flare never returned")?;
    let joined = timed.context("the request_flare task was cancelled")?;
    let outcome = joined?;
    ensure!(outcome["outcome"] == "timeout", "nobody clicks Continue in headless, so the flare times out: {outcome}");
    let audit = browse_relay::human_control::flare_audit(relay).join("\n");
    ensure!(audit.contains("\"event\":\"timed_out\""), "the unified audit records the timeout: {audit}");
    ensure!(audit.contains("\"event\":\"paused\"") && !audit.contains(&token) && !audit.contains("rstr1."), "the audit is metadata-only: {audit}");

    // 9. destroy_raptor: every Raptor by tab or id; unknown ids and no argument are clear errors.
    let destroyed_first = call_json(relay, "destroy_raptor", json!({ "tab": first })).await?;
    ensure!(destroyed_first["destroyed"] == true && destroyed_first["raptor_id"].is_string(), "{destroyed_first}");
    let destroyed_sibling = call_json(relay, "destroy_raptor", json!({ "tab": sibling })).await?;
    ensure!(destroyed_sibling["destroyed"] == true, "{destroyed_sibling}");
    let destroyed_source = call_json(relay, "destroy_raptor", json!({ "raptor_id": "r-e2e-1" })).await?;
    ensure!(destroyed_source["destroyed"] == true && destroyed_source["raptor_id"] == "r-e2e-1", "{destroyed_source}");
    ensure!(tab_count(relay).await? == 0, "every Raptor tab is gone after destroy_raptor");
    // The destroy was audited metadata-only: the wipe line names the real Raptor and its imprint
    // provenance (exactly one line: only the clone that held a value), and the canary never reaches the log.
    let logged = std::fs::read_to_string(relay.paths.relay_log()).unwrap_or_default();
    let audit_lines: Vec<&str> = logged.lines().filter(|line| line.contains("vault_audit")).collect();
    ensure!(
        audit_lines.iter().any(|line| line.contains("event=vault.registry_cleared")
            && line.contains(&format!("raptor_id={filled_raptor}"))
            && line.contains(&format!("imprint_id={imprint_id}"))),
        "destroy_raptor audits the registry wipe under the real Raptor and imprint provenance: {audit_lines:?}"
    );
    ensure!(
        audit_lines.iter().filter(|line| line.contains("event=vault.registry_cleared")).count() == 1,
        "only the Raptor that held a value is audited on destroy: {audit_lines:?}"
    );
    ensure!(!logged.contains(REGISTRY_CANARY), "the registered value never reaches the relay log");
    let unknown = call_err(relay, "destroy_raptor", json!({ "raptor_id": "r-e2e-unknown" })).await?;
    ensure!(unknown.contains("no Rowser Raptor"), "{unknown}");
    let empty = call_err(relay, "destroy_raptor", json!({})).await?;
    ensure!(empty.contains("needs a raptor_id or a tab"), "{empty}");

    ensure!(bugs.is_empty(), "the Rowser E2E found {} product bug(s):\n{}", bugs.len(), bugs.join("\n\n"));
    Ok(())
}

/// Browser processes a Raptor launch leaves: the remote-debugging browser process of a `rowse-raptor-` profile, not
/// its helpers (`--type=`) and not the operator's own Chrome.
#[cfg(target_os = "linux")]
fn raptor_processes() -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return found };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if cmdline.contains("--remote-debugging-port=0") && cmdline.contains("rowse-raptor-") && !cmdline.contains("--type=") {
            found.push(pid);
        }
    }
    found
}

#[cfg(not(target_os = "linux"))]
fn raptor_processes() -> Vec<u32> {
    Vec::new()
}

async fn wait_for_raptor_exit(before: &HashSet<u32>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let leaked: Vec<u32> = raptor_processes().into_iter().filter(|pid| !before.contains(pid)).collect();
        if leaked.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Chrome processes from the test are still alive: {leaked:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rowse_tools_end_to_end_on_real_headless_chrome() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let scratch = Scratch(root.clone());
    let before: HashSet<u32> = raptor_processes().into_iter().collect();
    let fixture = fixture();
    let origin = fixture.origin.clone();

    let paths = Paths::rooted(scratch.0.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    let handle = start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));
    let mut bugs: Vec<String> = Vec::new();

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario(&relay, &origin, &spawned, &mut bugs)).await;

    // Whatever the scenario did, its Raptors are destroyed and the relay is stopped before the process check.
    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before).await;

    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the Rowser E2E scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    }
}
