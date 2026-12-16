//! LA-P0-03/P3-09 token budget: pinned real-world HTML corpus (12 pages, offline fixtures) served on
//! loopback to real headless Chrome; `ax_snapshot` compact default per page; tokens counted with
//! chars/4 and tiktoken-rs (`o200k_base` target reference, `cl100k_base` cross-check) for the raw HTML
//! and for the AX rendering. Asserts the median reduction against raw HTML is >=80% (o200k) and that
//! HTML counts match the fixture manifest exactly while AX counts match it within AX_TOLERANCE_PCT
//! (bounds/layout rendering may vary slightly). The fixture server answers with
//! `Content-Security-Policy: default-src 'none'` so no external asset/script can load: the test is
//! offline and deterministic after build. With `TOKEN_BUDGET_DUMP=<path>` set, the compact AX texts
//! are written there as `{slug: text}` JSON for the Python HF cross-check
//! (`tests/fixtures/ax_corpus/measure_tokens.py`).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow, ensure};
use browse_core::{Content, ToolCallRequest, ToolOutput};
use browse_relay::paths::Paths;
use browse_relay::{Relay, ServeOptions, call_tool, start};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tiktoken_rs::CoreBPE;

const CONTAINER_CHROME: &str = "/tmp/opencode/chrome/chrome-linux64/chrome";
const SCENARIO_LIMIT: Duration = Duration::from_secs(300);
/// Documented AX tolerance vs the manifest: HTML counts are exact; AX compact rendering includes
/// bounds numbers that are layout-dependent, so AX counts may differ by up to this percent.
const AX_TOLERANCE_PCT: f64 = 5.0;

#[derive(Debug, Clone, Copy, Default)]
struct Counts {
    chars4: usize,
    o200k: usize,
    cl100k: usize,
}

#[derive(Debug, Clone)]
struct Page {
    slug: String,
    file: String,
    title: String,
    bytes: u64,
    expected_html: Option<Counts>,
    expected_ax: Option<Counts>,
}

#[derive(Debug, Clone)]
struct Row {
    slug: String,
    html: Counts,
    ax: Counts,
    ax_chars: usize,
}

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

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ax_corpus")
}

fn parse_counts(value: &Value) -> Option<Counts> {
    if !value.is_object() {
        return None;
    }
    Some(Counts { chars4: value["chars4"].as_u64()? as usize, o200k: value["o200k_base"].as_u64()? as usize, cl100k: value["cl100k_base"].as_u64()? as usize })
}

type Corpus = (Vec<Page>, HashMap<String, Vec<u8>>);

fn load_manifest() -> anyhow::Result<Corpus> {
    let dir = corpus_dir();
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).context("read corpus manifest")?).context("parse corpus manifest")?;
    let entries = manifest["pages"].as_array().context("manifest pages")?;
    let mut pages = Vec::new();
    let mut files = HashMap::new();
    for entry in entries {
        let slug = entry["slug"].as_str().context("page slug")?.to_string();
        let file = entry["file"].as_str().context("page file")?.to_string();
        let bytes = std::fs::read(dir.join(&file)).with_context(|| format!("read fixture {file}"))?;
        let recorded_bytes = entry["bytes"].as_u64().context("page bytes")?;
        ensure!(bytes.len() as u64 == recorded_bytes, "{slug}: fixture is {} bytes, manifest says {recorded_bytes}", bytes.len());
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let recorded_sha = entry["sha256"].as_str().context("page sha256")?;
        ensure!(digest == recorded_sha, "{slug}: fixture sha256 {digest} != manifest {recorded_sha}");
        files.insert(format!("/{file}"), bytes);
        pages.push(Page {
            slug,
            file,
            title: entry["title"].as_str().unwrap_or_default().to_string(),
            bytes: recorded_bytes,
            expected_html: parse_counts(&entry["tokens"]["html"]),
            expected_ax: parse_counts(&entry["tokens"]["ax"]),
        });
    }
    pages.sort_by(|a, b| a.file.cmp(&b.file));
    Ok((pages, files))
}

/// Loopback HTTP server for the pinned fixtures (one thread per connection, like `rowse_e2e`), with
/// a deny-all CSP so the test never touches the network beyond loopback.
fn serve(files: HashMap<String, Vec<u8>>) -> String {
    let files = Arc::new(files);
    let listener = TcpListener::bind("127.0.0.1:0").expect("the fixture binds a loopback port");
    let port = listener.local_addr().expect("the fixture address").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let files = files.clone();
            std::thread::spawn(move || {
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/").split('?').next().unwrap_or("/");
                let (status, body): (&str, Vec<u8>) = match files.get(path) {
                    Some(bytes) => ("200 OK", bytes.clone()),
                    None => ("404 Not Found", b"not found".to_vec()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-security-policy: default-src 'none'\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            });
        }
    });
    format!("http://127.0.0.1:{port}")
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    std::env::temp_dir().join(format!("browse-token-budget-{}-{nanos}", std::process::id()))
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

async fn call_json(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<Value> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    serde_json::from_str(&text).with_context(|| format!("{name} returned non-JSON text: {text}"))
}

async fn call_text(relay: &Arc<Relay>, name: &str, arguments: Value) -> anyhow::Result<String> {
    let output = relay_call(relay, name, arguments).await?;
    let text = text_of(&output);
    ensure!(!output.is_error, "{name} failed: {text}");
    Ok(text)
}

fn count_text(text: &str, o200k: &CoreBPE, cl100k: &CoreBPE) -> Counts {
    Counts { chars4: text.chars().count().div_ceil(4), o200k: o200k.encode_ordinary(text).len(), cl100k: cl100k.encode_ordinary(text).len() }
}

fn assert_within(actual: usize, expected: usize, tolerance_pct: Option<f64>, label: &str) {
    match tolerance_pct {
        None => assert_eq!(actual, expected, "{label}: count differs from the manifest"),
        Some(pct) => {
            let allowed = ((expected as f64) * pct / 100.0).ceil() as usize;
            assert!(actual.abs_diff(expected) <= allowed, "{label}: count {actual} differs from manifest {expected} by more than {pct}%");
        }
    }
}

fn median(values: &[f64]) -> f64 {
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 { sorted[mid] } else { (sorted[mid - 1] + sorted[mid]) / 2.0 }
}

fn p95(values: &[f64]) -> f64 {
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let rank = ((0.95 * sorted.len() as f64).ceil() as usize).max(1);
    sorted[rank.min(sorted.len()) - 1]
}

fn reduction(html: usize, ax: usize) -> f64 {
    1.0 - ax as f64 / html.max(1) as f64
}

async fn scenario(relay: &Arc<Relay>, origin: &str, pages: &[Page], files: &HashMap<String, Vec<u8>>, spawned: &Mutex<Vec<i64>>) -> anyhow::Result<Vec<Row>> {
    let o200k = tiktoken_rs::o200k_base().expect("load the o200k_base tokenizer");
    let cl100k = tiktoken_rs::cl100k_base().expect("load the cl100k_base tokenizer");

    let first = &pages[0];
    let spawn = call_json(
        relay,
        "spawn_raptor",
        json!({
            "url": format!("{origin}/{}", first.file),
            "id": "r-token-budget",
            "allowedOrigins": [origin],
        }),
    )
    .await?;
    let tab = spawn["tab"].as_i64().context("spawn_raptor must return a numeric tab")?;
    spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(tab);
    ensure!(spawn["status"] == "ready", "the token-budget Raptor is ready: {spawn}");

    let mut rows = Vec::new();
    let mut ax_dump: serde_json::Map<String, Value> = serde_json::Map::new();
    for page in pages {
        if page.file != first.file {
            let navigated = call_json(relay, "navigate", json!({ "tab": tab, "url": format!("{origin}/{}", page.file) })).await?;
            ensure!(navigated["url"].as_str().is_some_and(|url| url.ends_with(&page.file)), "navigate committed {}: {navigated}", page.file);
        }
        // Compact default exactly as the tool defaults: no mode/budget overrides.
        let ax_text = call_text(relay, "ax_snapshot", json!({ "tab": tab })).await?;
        let lines = ax_text.lines().filter(|line| !line.trim().is_empty()).count();
        ensure!(lines >= 3 && ax_text.len() > 50, "{}: AX snapshot is trivial ({lines} lines): {ax_text:.200}", page.slug);

        let html_text = String::from_utf8_lossy(files.get(&format!("/{}", page.file)).expect("fixture bytes")).into_owned();
        let html = count_text(&html_text, &o200k, &cl100k);
        let ax = count_text(&ax_text, &o200k, &cl100k);

        if let Some(expected) = page.expected_html {
            assert_within(html.chars4, expected.chars4, None, &format!("{} html chars4", page.slug));
            assert_within(html.o200k, expected.o200k, None, &format!("{} html o200k", page.slug));
            assert_within(html.cl100k, expected.cl100k, None, &format!("{} html cl100k", page.slug));
        }
        if let Some(expected) = page.expected_ax {
            assert_within(ax.chars4, expected.chars4, Some(AX_TOLERANCE_PCT), &format!("{} ax chars4", page.slug));
            assert_within(ax.o200k, expected.o200k, Some(AX_TOLERANCE_PCT), &format!("{} ax o200k", page.slug));
            assert_within(ax.cl100k, expected.cl100k, Some(AX_TOLERANCE_PCT), &format!("{} ax cl100k", page.slug));
        }
        ax_dump.insert(page.slug.clone(), Value::String(ax_text.clone()));
        rows.push(Row { slug: page.slug.clone(), html, ax, ax_chars: ax_text.chars().count() });
    }

    if let Ok(dump_path) = std::env::var("TOKEN_BUDGET_DUMP") {
        let path = PathBuf::from(dump_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create the AX dump directory");
        }
        std::fs::write(&path, serde_json::to_string_pretty(&Value::Object(ax_dump)).expect("serialize the AX dump")).expect("write the AX dump");
    }
    Ok(rows)
}

/// Browser processes a Raptor launch leaves: the remote-debugging browser process of a `rowse-raptor-`
/// profile, not its helpers (`--type=`) and not the operator's own Chrome (same scan as `rowse_e2e`).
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
async fn token_budget_ax_corpus_median_reduction_on_real_headless_chrome() {
    if !chrome_available() {
        eprintln!("skipping: no Chromium/Chrome found (set OPENCODE_BROWSER_CHROME)");
        return;
    }
    let (pages, files) = load_manifest().expect("load the pinned AX corpus");
    assert!(pages.len() >= 10, "the corpus must pin at least 10 pages, found {}", pages.len());

    let root = scratch_dir();
    std::fs::create_dir_all(&root).expect("the scratch directory is created");
    let _scratch = Scratch(root.clone());
    let before: HashSet<u32> = raptor_processes().into_iter().collect();
    let origin = serve(files.clone());

    let paths = Paths::rooted(root.join("browse"));
    let mut tools = browse_relay::tools();
    tools.extend(browse_page::tools());
    tools.extend(browse_relay::rowse_tools());
    let options = ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..ServeOptions::default() };
    let handle = start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();
    let spawned: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));

    let outcome = tokio::time::timeout(SCENARIO_LIMIT, scenario(&relay, &origin, &pages, &files, &spawned)).await;

    let recorded: Vec<i64> = spawned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    for tab in recorded {
        let _ = call_tool(&relay, ToolCallRequest { name: "destroy_raptor".into(), arguments: json!({ "tab": tab }) }, None).await;
    }
    handle.stop();
    handle.wait().await;
    wait_for_raptor_exit(&before).await;

    let rows = match outcome {
        Ok(Ok(rows)) => rows,
        Ok(Err(error)) => panic!("{error:#}"),
        Err(_) => panic!("the token_budget scenario didn't finish within {} s", SCENARIO_LIMIT.as_secs()),
    };

    eprintln!(
        "page | html_bytes | title | ax_chars | html_chars4 | ax_chars4 | html_o200k | ax_o200k | html_cl100k | ax_cl100k | red_chars4_% | red_o200k_% | red_cl100k_%"
    );
    for (page, row) in pages.iter().zip(&rows) {
        eprintln!(
            "{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.2} | {:.2} | {:.2}",
            row.slug,
            page.bytes,
            page.title,
            row.ax_chars,
            row.html.chars4,
            row.ax.chars4,
            row.html.o200k,
            row.ax.o200k,
            row.html.cl100k,
            row.ax.cl100k,
            reduction(row.html.chars4, row.ax.chars4) * 100.0,
            reduction(row.html.o200k, row.ax.o200k) * 100.0,
            reduction(row.html.cl100k, row.ax.cl100k) * 100.0,
        );
    }
    let red_chars4: Vec<f64> = rows.iter().map(|row| reduction(row.html.chars4, row.ax.chars4)).collect();
    let red_o200k: Vec<f64> = rows.iter().map(|row| reduction(row.html.o200k, row.ax.o200k)).collect();
    let red_cl100k: Vec<f64> = rows.iter().map(|row| reduction(row.html.cl100k, row.ax.cl100k)).collect();
    eprintln!(
        "MEDIANS n={} chars4={:.4} o200k={:.4} cl100k={:.4} | P95 o200k={:.4} | MIN o200k={:.4}",
        rows.len(),
        median(&red_chars4),
        median(&red_o200k),
        median(&red_cl100k),
        p95(&red_o200k),
        red_o200k.iter().copied().fold(f64::INFINITY, f64::min),
    );
    assert!(median(&red_o200k) >= 0.80, "LA-P0-03/P3-09: median o200k reduction {:.2}% < 80% over {} pages", median(&red_o200k) * 100.0, rows.len());
}
