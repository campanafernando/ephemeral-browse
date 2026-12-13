//! Scrape tools (v1): `extract`, `network_har`, `download`, `job_status`, `job_cancel`.
//! Jobs live in memory in a store shared by the five tools; scrape jobs take a per-tab lease
//! (one scrape job per tab, no queue). Legacy tools are untouched and may still interleave
//! on the same tab — declared limitation. Everything is lost on relay restart.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine as _;
use browse_core::{
    CallOptions, Evaluated, Realm, Returns, TabDriver, TabId, Tool, ToolContext, ToolOutput, ToolSpec, World,
};
use serde_json::{Value, json};

use crate::network::CapturedEntry;
use crate::{arg_bool, arg_int, arg_str, bail_user, files, respond, state, tab_schema, target_tab};

const MIB: usize = 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 5 * MIB;
const DEFAULT_OUTPUT_BYTES: usize = MIB;
const MAX_CELL_CHARS: usize = 10_000;
const MAX_ROWS: usize = 1000;
const MAX_REGISTRY: usize = 128;
const MAX_DOWNLOAD_BYTES: usize = 5 * MIB;
const CHUNK: usize = 16 * 1024;
const HAR_MAX_BYTES: usize = 25_000_000;

// ---------------------------------------------------------------------------
// Job store (in-memory; seam for the post-v1 Postgres job table)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(crate) struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }
    fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // InputRequired is part of the status contract (login-wall/captcha), unused in v1 paths.
enum JobStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    InputRequired,
}

impl JobStatus {
    fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Running => "running",
            JobStatus::Completed => "completed",
            JobStatus::Failed => "failed",
            JobStatus::Cancelled => "cancelled",
            JobStatus::InputRequired => "input_required",
        }
    }
}

struct Job {
    kind: String,
    tab: Option<TabId>,
    status: JobStatus,
    started_at: String,
    finished_at: Option<String>,
    error_kind: Option<String>,
    result: Option<Value>,
    path: Option<String>,
    sha256: Option<String>,
    cancel: CancelToken,
}

#[derive(Default)]
struct StoreInner {
    jobs: HashMap<String, Job>,
    order: VecDeque<String>,
    leases: HashMap<TabId, String>,
    idem: HashMap<String, (String, String)>, // key -> (dest, job_id)
}

#[derive(Clone, Default)]
pub(crate) struct JobStore(Arc<Mutex<StoreInner>>);

impl JobStore {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Registers a job (and its tab lease) before execution. Err is the actionable busy message.
    fn register(
        &self,
        kind: &str,
        tab: TabId,
        idem: Option<(String, String)>,
    ) -> Result<(String, CancelToken), String> {
        let mut inner = self.0.lock().unwrap();
        if let Some(owner) = inner.leases.get(&tab) {
            return Err(format!(
                "tab {tab} is busy: scrape job {owner} is running on it; wait for it with job_status or cancel it with job_cancel"
            ));
        }
        while inner.jobs.len() >= MAX_REGISTRY {
            let Some(old) = inner.order.pop_front() else { break };
            inner.jobs.remove(&old);
            inner.leases.retain(|_, owner| owner != &old);
            inner.idem.retain(|_, (_, job)| job != &old);
        }
        let id = format!("job-{}-{}", browse_core::time::now_ms(), browse_core::rand::random_hex(4));
        let token = CancelToken::new();
        inner.jobs.insert(
            id.clone(),
            Job {
                kind: kind.to_string(),
                tab: Some(tab),
                status: JobStatus::Running,
                started_at: browse_core::time::iso(browse_core::time::now_ms()),
                finished_at: None,
                error_kind: None,
                result: None,
                path: None,
                sha256: None,
                cancel: token.clone(),
            },
        );
        inner.order.push_back(id.clone());
        inner.leases.insert(tab, id.clone());
        if let Some((key, dest)) = idem {
            inner.idem.insert(key, (dest, id.clone()));
        }
        Ok((id, token))
    }

    fn finish(&self, job_id: &str, status: JobStatus, result: Option<Value>, error_kind: Option<String>) {
        let mut inner = self.0.lock().unwrap();
        let Some(job) = inner.jobs.get_mut(job_id) else { return };
        if job.status != JobStatus::Running {
            return; // first terminal state wins (cancel may beat the worker)
        }
        let tab = job.tab;
        job.status = status;
        job.finished_at = Some(browse_core::time::iso(browse_core::time::now_ms()));
        job.error_kind = error_kind;
        if let Some(result) = &result {
            job.path = result.get("path").and_then(Value::as_str).map(str::to_string);
            job.sha256 = result.get("sha256").and_then(Value::as_str).map(str::to_string);
        }
        job.result = result;
        if let Some(tab) = tab
            && inner.leases.get(&tab).is_some_and(|owner| owner == job_id) {
            inner.leases.remove(&tab);
        }
    }

    /// Cooperative cancel. Some(status) when the job is known (completed stays completed).
    fn cancel(&self, job_id: &str) -> Option<&'static str> {
        let mut inner = self.0.lock().unwrap();
        let job = inner.jobs.get_mut(job_id)?;
        match job.status {
            JobStatus::Running => {
                job.cancel.cancel();
                job.status = JobStatus::Cancelled;
                job.finished_at = Some(browse_core::time::iso(browse_core::time::now_ms()));
                let tab = job.tab;
                if let Some(tab) = tab
                    && inner.leases.get(&tab).is_some_and(|owner| owner == job_id) {
                    inner.leases.remove(&tab);
                }
                Some(JobStatus::Cancelled.as_str())
            }
            status => Some(status.as_str()),
        }
    }

    fn status_json(&self, job_id: &str) -> Option<Value> {
        let inner = self.0.lock().unwrap();
        let job = inner.jobs.get(job_id)?;
        let mut out = json!({
            "job_id": job_id,
            "kind": job.kind,
            "tab": job.tab,
            "status": job.status.as_str(),
            "started_at": job.started_at,
        });
        let map = out.as_object_mut().unwrap();
        if let Some(finished) = &job.finished_at {
            map.insert("finished_at".into(), json!(finished));
        }
        if let Some(error_kind) = &job.error_kind {
            map.insert("error_kind".into(), json!(error_kind));
        }
        if let Some(path) = &job.path {
            map.insert("path".into(), json!(path));
        }
        if let Some(sha256) = &job.sha256 {
            map.insert("sha256".into(), json!(sha256));
        }
        if let Some(result) = &job.result {
            map.insert("result".into(), result.clone());
        }
        Some(out)
    }

    /// Prior completed result for an idempotency key + destination, if any.
    fn idem_result(&self, key: &str, dest: &str) -> Option<Value> {
        let inner = self.0.lock().unwrap();
        let (stored_dest, job_id) = inner.idem.get(key)?;
        if stored_dest != dest {
            return None;
        }
        let job = inner.jobs.get(job_id)?;
        if job.status == JobStatus::Completed {
            job.result.clone()
        } else {
            None
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.lock().unwrap().jobs.len()
    }
}

fn finish_error(store: &JobStore, job_id: &str, token: &CancelToken, message: &str) {
    let (status, kind) = if token.is_cancelled() || message.contains("cancelled") {
        (JobStatus::Cancelled, "cancelled")
    } else if message.contains("timed out") {
        (JobStatus::Failed, "timeout")
    } else {
        (JobStatus::Failed, "error")
    };
    store.finish(job_id, status, None, Some(kind.to_string()));
}

fn finish_from_result(store: &JobStore, job_id: &str, token: &CancelToken, result: anyhow::Result<Value>) {
    match result {
        Ok(value) => store.finish(job_id, JobStatus::Completed, Some(value), None),
        Err(error) => finish_error(store, job_id, token, &format!("{error:#}")),
    }
}

/// Registers the job, then runs it sync (result + job_id) or spawned when `is_async`.
async fn run_job<Fut>(
    store: JobStore,
    kind: &str,
    tab: TabId,
    timeout_ms: u64,
    is_async: bool,
    idem: Option<(String, String)>,
    make: impl FnOnce(String, CancelToken, Instant) -> Fut,
) -> anyhow::Result<ToolOutput>
where
    Fut: std::future::Future<Output = anyhow::Result<Value>> + Send + 'static,
{
    let (job_id, token) = store
        .register(kind, tab, idem)
        .map_err(|message| anyhow::anyhow!("{message}"))?;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    if is_async {
        let spawned_store = store.clone();
        let spawned_id = job_id.clone();
        let spawned_token = token.clone();
        let fut = make(job_id.clone(), token.clone(), deadline);
        tokio::spawn(async move {
            let result = fut.await;
            finish_from_result(&spawned_store, &spawned_id, &spawned_token, result);
        });
        return crate::json_output(&json!({ "job_id": job_id, "kind": kind, "tab": tab, "status": "running" }));
    }
    let result = make(job_id.clone(), token.clone(), deadline).await;
    match result {
        Ok(mut value) => {
            if let Some(object) = value.as_object_mut() {
                object.insert("job_id".into(), json!(job_id));
            }
            store.finish(&job_id, JobStatus::Completed, Some(value.clone()), None);
            Ok(ToolOutput::text(serde_json::to_string(&value)?))
        }
        Err(error) => {
            finish_error(&store, &job_id, &token, &format!("{error:#}"));
            Err(error)
        }
    }
}

// ---------------------------------------------------------------------------
// Shared arg helpers
// ---------------------------------------------------------------------------

fn strings_arg(args: &Value, name: &str) -> anyhow::Result<Vec<String>> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string).ok_or_else(|| anyhow::anyhow!("{name} must be strings")))
            .collect(),
        Some(_) => {
            bail_user!("{name} must be an array of strings");
        }
    }
}

fn idem_arg(args: &Value) -> anyhow::Result<Option<String>> {
    match arg_str(args, "idempotency_key")? {
        Some(key) if !key.is_empty() => Ok(Some(key.to_string())),
        Some(_) => bail_user!("idempotency_key must be non-empty"),
        None => Ok(None),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256Mini::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Minimal SHA-256 (FIPS 180-4): avoids a new dependency edge (and Cargo.lock churn) for two call sites;
/// correctness pinned by known-answer tests below.
struct Sha256Mini {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

impl Sha256Mini {
    fn new() -> Self {
        Self {
            state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: [0u8; 64],
            buf_len: 0,
            total: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate().take(16) {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let (x, y) = (w[i - 15], w[i - 2]);
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let big_s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(big_s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let big_s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = big_s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state_word, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *state_word = state_word.wrapping_add(value);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let fill = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + fill].copy_from_slice(&data[..fill]);
            self.buf_len += fill;
            data = &data[fill..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            Self::compress(&mut self.state, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        self.update(&bit_len.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

fn is_cancelled_or_timed_out(token: &CancelToken, deadline: Instant, label: &str) -> anyhow::Result<()> {
    if token.is_cancelled() {
        bail_user!("{label} cancelled");
    }
    if Instant::now() >= deadline {
        bail_user!("{label} timed out");
    }
    Ok(())
}

/// Evaluates in the tab's main frame (driver level: no eval-tool 100k cap), honoring cancel/deadline.
async fn eval_json(
    driver: &dyn TabDriver,
    expression: &str,
    world: World,
    label: &str,
    token: &CancelToken,
    deadline: Instant,
) -> anyhow::Result<Value> {
    is_cancelled_or_timed_out(token, deadline, label)?;
    let frames = driver.frames().await?;
    let main = frames.first().ok_or_else(|| anyhow::anyhow!("the page has no main frame"))?.id.clone();
    let realm = Realm { frame: main, world };
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        bail_user!("{label} timed out");
    }
    let opts = CallOptions { returns: Returns::Json, await_promise: true, user_activation: false };
    match tokio::time::timeout(remaining, driver.evaluate(&realm, expression, opts)).await {
        Err(_) => {
            bail_user!("{label} timed out");
        }
        Ok(Ok(Ok(Evaluated::Json(value)))) => Ok(value),
        Ok(Ok(Ok(_))) => Ok(Value::Null),
        Ok(Ok(Err(error))) => {
            bail_user!("{label} failed in page: {}", error.message);
        }
        Ok(Err(error)) => Err(error.into()),
    }
}

// ---------------------------------------------------------------------------
// extract
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct FieldSpec {
    name: String,
    selector: Option<String>,
    attr: Option<String>,
}

#[derive(Clone)]
enum Source {
    Css(String),
    Xpath(String),
    JsonLd,
}

#[derive(Clone)]
struct ExtractReq {
    tab: TabId,
    source: Source,
    fields: Vec<FieldSpec>,
    schema: Option<Value>,
    required: Vec<String>,
    dedupe_key: Option<String>,
    limit: usize,
    max_bytes: usize,
    world: World,
    timeout_ms: u64,
    is_async: bool,
    idempotency_key: Option<String>,
}

/// Structural CSS selector validation (Rust-side, before any page eval): empty selector,
/// unclosed/unmatched quote, `[]` or `()`, unquoted `{`/`}`, and a trailing combinator or
/// selector-list comma. NOT full CSS grammar — balanced-but-invalid selectors (e.g. `..foo`)
/// pass here and are caught by the in-page `CSS.supports`/querySelector try-catch layers
/// (field_errors for css fields, actionable page error for a bad main selector).
fn validate_css_selector(sel: &str, ctx: &str) -> anyhow::Result<()> {
    let trimmed = sel.trim();
    if trimmed.is_empty() {
        bail_user!("{ctx} invalid css selector {sel:?}: empty selector");
    }
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut brackets: i32 = 0;
    let mut parens: i32 = 0;
    for ch in trimmed.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '[' => brackets += 1,
            ']' => {
                brackets -= 1;
                if brackets < 0 {
                    bail_user!("{ctx} invalid css selector {sel:?}: unmatched ']'");
                }
            }
            '(' => parens += 1,
            ')' => {
                parens -= 1;
                if parens < 0 {
                    bail_user!("{ctx} invalid css selector {sel:?}: unmatched ')'");
                }
            }
            '{' | '}' => bail_user!("{ctx} invalid css selector {sel:?}: unquoted {ch:?}"),
            _ => {}
        }
    }
    if quote.is_some() {
        bail_user!("{ctx} invalid css selector {sel:?}: unclosed quote");
    }
    if brackets > 0 {
        bail_user!("{ctx} invalid css selector {sel:?}: unclosed '['");
    }
    if parens > 0 {
        bail_user!("{ctx} invalid css selector {sel:?}: unclosed '('");
    }
    if let Some(last) = trimmed.chars().last()
        && matches!(last, '>' | '+' | '~' | ',') {
        bail_user!("{ctx} invalid css selector {sel:?}: trailing combinator or selector-list terminator {last:?}");
    }
    Ok(())
}

fn parse_extract(args: &Value) -> anyhow::Result<ExtractReq> {
    let tab = target_tab(args)?;
    let css = arg_str(args, "css")?.map(str::to_string);
    let xpath = arg_str(args, "xpath")?.map(str::to_string);
    let json_ld = arg_bool(args, "json_ld")?.unwrap_or(false);
    let sources = css.is_some() as usize + xpath.is_some() as usize + json_ld as usize;
    if sources != 1 {
        bail_user!("pass exactly one of css, xpath or json_ld:true (got {sources} sources)");
    }
    let fields = match args.get("fields") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            let mut parsed = Vec::with_capacity(items.len());
            for item in items {
                let Some(object) = item.as_object() else { bail_user!("fields must be objects like {{\"name\":\"price\"}}") };
                for key in object.keys() {
                    if !matches!(key.as_str(), "name" | "selector" | "attr") {
                        bail_user!("fields: unknown key {key:?}; use name, selector, attr");
                    }
                }
                let name = arg_str(item, "name")?.filter(|text| !text.is_empty()).ok_or_else(|| {
                    anyhow::Error::new(crate::UserError("fields[].name is required and must be non-empty".into()))
                })?;
                if parsed.iter().any(|field: &FieldSpec| field.name == name) {
                    bail_user!("fields: duplicate name {name:?}");
                }
                parsed.push(FieldSpec {
                    name: name.to_string(),
                    selector: arg_str(item, "selector")?.map(str::to_string),
                    attr: arg_str(item, "attr")?.map(str::to_string),
                });
            }
            parsed
        }
        Some(_) => bail_user!("fields must be an array of {{name, selector?, attr?}}"),
    };
    let source = if let Some(css) = css {
        Source::Css(css)
    } else if let Some(xpath) = xpath {
        Source::Xpath(xpath)
    } else {
        if fields.iter().any(|field| field.attr.is_some()) {
            bail_user!("fields.attr is not supported with json_ld; use selector as a dotted path");
        }
        Source::JsonLd
    };
    if let Source::Css(selector) = &source {
        validate_css_selector(selector, "css")?;
    }
    // fields[].selector is a CSS query for css+xpath sources (ROW_JS get); json_ld fields
    // are dotted paths, not selectors, so they are not validated here.
    if !matches!(source, Source::JsonLd) {
        for field in &fields {
            if let Some(selector) = &field.selector {
                validate_css_selector(selector, &format!("fields[{}]", field.name))?;
            }
        }
    }
    let schema = match args.get("schema") {
        None | Some(Value::Null) => None,
        Some(schema) => {
            validate_schema_subset(schema)?;
            Some(schema.clone())
        }
    };
    let world = match arg_str(args, "world")?.unwrap_or("isolated") {
        "isolated" => World::Isolated,
        "main" => World::Main,
        other => bail_user!("world must be isolated or main, not {other:?}"),
    };
    Ok(ExtractReq {
        tab,
        source,
        fields,
        schema,
        required: strings_arg(args, "required")?,
        dedupe_key: arg_str(args, "dedupe_key")?.map(str::to_string),
        limit: arg_int(args, "limit", 1, MAX_ROWS as i64)?.unwrap_or(100) as usize,
        max_bytes: arg_int(args, "max_bytes", 1, MAX_OUTPUT_BYTES as i64)?.unwrap_or(DEFAULT_OUTPUT_BYTES as i64)
            as usize,
        world,
        timeout_ms: arg_int(args, "timeout_ms", 1, 120_000)?.unwrap_or(30_000) as u64,
        is_async: arg_bool(args, "async")?.unwrap_or(false),
        idempotency_key: idem_arg(args)?,
    })
}

/// JSON-Schema subset used for row validation: type/properties/items/required. Unknown keyword = error.
fn validate_schema_subset(schema: &Value) -> anyhow::Result<()> {
    let Some(object) = schema.as_object() else { bail_user!("schema must be an object") };
    for (keyword, value) in object {
        match keyword.as_str() {
            "type" => {
                let types: Vec<&str> = match value {
                    Value::String(text) => vec![text.as_str()],
                    Value::Array(items) => {
                        let mut collected = Vec::with_capacity(items.len());
                        for item in items {
                            let Some(text) = item.as_str() else { bail_user!("schema.type entries must be strings") };
                            collected.push(text);
                        }
                        collected
                    }
                    _ => bail_user!("schema.type must be a string or array of strings"),
                };
                if types.is_empty()
                    || types.iter().any(|kind| {
                        !matches!(*kind, "object" | "array" | "string" | "number" | "integer" | "boolean" | "null")
                    })
                {
                    bail_user!("schema.type must be one of object/array/string/number/integer/boolean/null");
                }
            }
            "properties" => {
                let Some(properties) = value.as_object() else { bail_user!("schema.properties must be an object") };
                for subschema in properties.values() {
                    validate_schema_subset(subschema)?;
                }
            }
            "items" => validate_schema_subset(value)?,
            "required" => {
                let Some(items) = value.as_array() else { bail_user!("schema.required must be an array of strings") };
                if items.iter().any(|item| !item.is_string()) {
                    bail_user!("schema.required must be an array of strings");
                }
            }
            other => {
                bail_user!("schema keyword {other:?} is not supported; subset is type/properties/items/required");
            }
        }
    }
    Ok(())
}

fn norm_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn trunc_chars(text: String, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        (text, false)
    } else {
        (text.chars().take(max).collect(), true)
    }
}

fn normalize_value(value: Value) -> (Value, bool) {
    match value {
        Value::String(text) => {
            let (text, truncated) = trunc_chars(norm_ws(&text), MAX_CELL_CHARS);
            (Value::String(text), truncated)
        }
        Value::Array(items) => {
            let mut truncated = false;
            let out = items
                .into_iter()
                .map(|item| {
                    let (item, cut) = normalize_value(item);
                    truncated |= cut;
                    item
                })
                .collect();
            (Value::Array(out), truncated)
        }
        Value::Object(map) => {
            let mut truncated = false;
            let out: Vec<(String, Value)> = map
                .into_iter()
                .map(|(key, item)| {
                    let (item, cut) = normalize_value(item);
                    truncated |= cut;
                    (key, item)
                })
                .collect();
            (Value::Object(out.into_iter().collect::<serde_json::Map<String, Value>>()), truncated)
        }
        other => (other, false),
    }
}

fn nonempty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        Some(_) => true,
    }
}

struct Processed {
    rows: Vec<Value>,
    dropped_schema: usize,
    dropped_required: usize,
    duplicates_removed: usize,
    cell_truncated: bool,
}

fn process_rows(
    raw: Value,
    limit: usize,
    schema: Option<&Value>,
    required: &[String],
    dedupe_key: Option<&str>,
) -> anyhow::Result<Processed> {
    let Some(rows) = raw.as_array() else { bail_user!("extract source did not return a list of rows") };
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut processed = Processed {
        rows: Vec::new(),
        dropped_schema: 0,
        dropped_required: 0,
        duplicates_removed: 0,
        cell_truncated: false,
    };
    for row in rows.iter().take(limit) {
        let (normalized, truncated) = normalize_value(row.clone());
        processed.cell_truncated |= truncated;
        let row = if normalized.is_object() { normalized } else { json!({ "text": normalized }) };
        if let Some(schema) = schema
            && browse_core::schema_mismatch(schema, &row).is_some() {
            processed.dropped_schema += 1;
            continue;
        }
        if required.iter().any(|key| !nonempty(row.get(key))) {
            processed.dropped_required += 1;
            continue;
        }
        let key = match dedupe_key {
            Some(field) => serde_json::to_string(row.get(field).unwrap_or(&Value::Null)).unwrap_or_default(),
            None => serde_json::to_string(&row).unwrap_or_default(),
        };
        if !seen.insert(key) {
            processed.duplicates_removed += 1;
            continue;
        }
        out.push(row);
    }
    processed.rows = out;
    Ok(processed)
}

/// Unpacks a JS result `{rows, <errors_key>}` (a bare array is tolerated as rows with no errors).
fn unpack_rows(raw: &Value, errors_key: &str, label: &str) -> anyhow::Result<(Vec<Value>, Vec<String>)> {
    if let Some(rows) = raw.as_array() {
        return Ok((rows.clone(), Vec::new()));
    }
    if let Some(object) = raw.as_object() {
        let rows = object.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let errors = object
            .get(errors_key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().map(str::to_string).unwrap_or_else(|| item.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        return Ok((rows, errors));
    }
    bail_user!("{label} source did not return rows; expected {{rows,{errors_key}}} from the page")
}

/// json_ld semantics: rows present (even with some parse errors) proceed; no rows + parse
/// errors = actionable `bail_user!` (never silent empty); no rows + no errors = zero
/// ld+json scripts, which is fine.
fn json_ld_rows(raw: &Value) -> anyhow::Result<(Vec<Value>, Vec<String>)> {
    let (rows, parse_errors) = unpack_rows(raw, "parse_errors", "json_ld")?;
    if rows.is_empty() && !parse_errors.is_empty() {
        bail_user!(
            "json_ld: {} script(s) failed to parse (first: {}); fix or remove the invalid application/ld+json script(s)",
            parse_errors.len(),
            parse_errors[0]
        )
    }
    Ok((rows, parse_errors))
}

/// css semantics (mirror json_ld): rows present proceed with field errors reported by the
/// caller; no rows + field errors = actionable `bail_user!` naming the first bad selector;
/// no rows + no errors = selector matched nothing, which is fine.
fn css_rows(raw: &Value) -> anyhow::Result<(Vec<Value>, Vec<String>)> {
    let (rows, field_errors) = unpack_rows(raw, "field_errors", "css")?;
    if rows.is_empty() && !field_errors.is_empty() {
        bail_user!(
            "css: {} field selector(s) invalid (first: {}); fix fields[].selector and retry",
            field_errors.len(),
            field_errors[0]
        )
    }
    Ok((rows, field_errors))
}

const ROW_JS: &str = "const norm=s=>String(s??'').replace(/\\s+/g,' ').trim();\
const get=(el,f)=>{let n=el;if(f.selector){if(!el||typeof el.querySelector!=='function')return null;try{n=el.querySelector(f.selector);}catch(e){if(typeof ferrs==='undefined')throw e;const m=f.name+': '+String((e&&e.message)||e)+' (selector '+JSON.stringify(f.selector)+')';if(!ferrs.some(x=>x.startsWith(f.name+': ')))ferrs.push(m);return null;}}if(!n)return null;if(f.attr)return n.getAttribute?n.getAttribute(f.attr):null;return norm(n.innerText??n.textContent??'');};\
const rowOf=el=>{if(!fields||!fields.length)return{text:norm(el.innerText??el.textContent??'')};const row={};for(const f of fields)row[f.name]=get(el,f);return row;};";

fn fields_json(fields: &[FieldSpec]) -> Value {
    Value::Array(
        fields
            .iter()
            .map(|field| {
                json!({
                    "name": field.name,
                    "selector": field.selector,
                    "attr": field.attr,
                })
            })
            .collect(),
    )
}

fn lit(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

fn extract_expr(req: &ExtractReq) -> anyhow::Result<String> {
    let fields = lit(&fields_json(&req.fields));
    let mut expr = String::from("(()=>{");
    match &req.source {
        Source::Css(selector) => {
            expr.push_str(&format!(
                "const sel={};const lim={};const fields={};const ferrs=[];",
                lit(&json!(selector)),
                req.limit,
                fields
            ));
            expr.push_str(ROW_JS);
            // Chrome querySelector(All) error-recovers some invalid selectors (e.g. an
            // unbalanced quote) to 0 matches instead of throwing, so validate syntax with
            // CSS.supports when available (fallback: try querySelector) before querying.
            expr.push_str(
                "for(const f of fields||[]){if(f.selector){let ok=false;try{if(typeof CSS!=='undefined'&&typeof CSS.supports==='function')ok=CSS.supports('selector('+f.selector+')');else{document.querySelector(f.selector);ok=true;}}catch(e){ok=false;}if(!ok)ferrs.push(f.name+': invalid selector '+JSON.stringify(f.selector));}}\
                 return {rows:[...document.querySelectorAll(sel)].slice(0,lim).map(rowOf),field_errors:ferrs};})()",
            );
        }
        Source::Xpath(xpath) => {
            expr.push_str(&format!("const xp={};const lim={};const fields={};", lit(&json!(xpath)), req.limit, fields));
            expr.push_str(ROW_JS);
            expr.push_str(
                "const res=document.evaluate(xp,document,null,XPathResult.ORDERED_NODE_SNAPSHOT_TYPE,null);\
                 const out=[];for(let i=0;i<res.snapshotLength&&i<lim;i++)out.push(rowOf(res.snapshotItem(i)));return out;})()",
            );
        }
        Source::JsonLd => {
            expr.push_str(&format!("const lim={};const fields={};", req.limit, fields));
            expr.push_str(
                "const out=[];const errs=[];const pushObj=o=>{if(o&&typeof o==='object'&&!Array.isArray(o)){if(Array.isArray(o['@graph']))o['@graph'].forEach(pushObj);else out.push(o);}};\
                 document.querySelectorAll('script[type=\"application/ld+json\"]').forEach(s=>{try{const v=JSON.parse(s.textContent);if(Array.isArray(v))v.forEach(pushObj);else pushObj(v);}catch(e){errs.push(String((e&&e.message)||e));}});\
                 const rows=out.slice(0,lim).map(o=>{if(!fields||!fields.length)return o;const row={};for(const f of fields){let cur=o;for(const part of String(f.selector||f.name).split('.')){cur=(cur&&typeof cur==='object')?cur[part]:null;if(cur===undefined)cur=null;}row[f.name]=cur;}return row;});return {rows:rows,parse_errors:errs};})()",
            );
        }
    }
    Ok(expr)
}

/// Whether this tab holds a value `fill_secret` filled (the tab secret registry is non-empty).
async fn tab_has_filled_secret(ctx: &ToolContext, tab: TabId) -> bool {
    browse_core::secrets::tab_registry(ctx, tab).await.map(|registry| !registry.is_empty()).unwrap_or(false)
}

const EXTRACT_MAIN_REFUSAL: &str = "extract with world \"main\" is refused on a tab where fill_secret filled a secret: main-world script could transform the filled value past redaction. Use isolated-world extract instead.";

async fn execute_extract(
    ctx: &ToolContext,
    req: &ExtractReq,
    token: &CancelToken,
    deadline: Instant,
) -> anyhow::Result<Value> {
    is_cancelled_or_timed_out(token, deadline, "extract")?;
    // G03: main-world extract is refused while a secret is registered, checked again at run time (an async
    // job may start after a fill that postdated the call-time check). The refusal precedes any page eval.
    if req.world == World::Main && tab_has_filled_secret(ctx, req.tab).await {
        bail_user!("{EXTRACT_MAIN_REFUSAL}");
    }
    let driver = ctx.browser.tab_driver(req.tab).await?;
    let expr = extract_expr(req)?;
    let raw = eval_json(driver.as_ref(), &expr, req.world, "extract", token, deadline).await?;
    is_cancelled_or_timed_out(token, deadline, "extract")?;
    let (raw, parse_errors, field_errors) = match &req.source {
        Source::JsonLd => {
            let (rows, errs) = json_ld_rows(&raw)?;
            (Value::Array(rows), errs, Vec::new())
        }
        Source::Css(_) => {
            let (rows, errs) = css_rows(&raw)?;
            (Value::Array(rows), Vec::new(), errs)
        }
        _ => (raw, Vec::new(), Vec::new()),
    };
    let is_json_ld = matches!(req.source, Source::JsonLd);
    let is_css = matches!(req.source, Source::Css(_));
    let processed = process_rows(raw, req.limit, req.schema.as_ref(), &req.required, req.dedupe_key.as_deref())?;
    let mut rows = processed.rows;
    let mut truncated = processed.cell_truncated;
    // Values fill_secret filled into this tab are scrubbed from the rows at any length.
    let registry = browse_core::secrets::tab_registry(ctx, req.tab).await.ok().filter(|registry| !registry.is_empty());
    loop {
        let row_count = rows.len();
        let mut out = json!({
            "kind": "extract",
            "tab": req.tab,
            "status": "completed",
            "rows": rows.clone(),
            "row_count": row_count,
            "truncated": truncated,
            "dropped_schema": processed.dropped_schema,
            "dropped_required": processed.dropped_required,
            "duplicates_removed": processed.duplicates_removed,
        });
        if is_json_ld
            && let Some(object) = out.as_object_mut() {
            object.insert("parse_errors".into(), json!(parse_errors.len()));
            object.insert(
                "parse_error_first".into(),
                parse_errors.first().map_or(Value::Null, |first| json!(first)),
            );
        }
        if is_css
            && let Some(object) = out.as_object_mut() {
            object.insert("field_errors".into(), json!(field_errors.len()));
            object.insert(
                "field_error_first".into(),
                field_errors.first().map_or(Value::Null, |first| json!(first)),
            );
        }
        if let Some(registry) = &registry {
            registry.redact_value(&mut out);
        }
        if serde_json::to_string(&out)?.len() <= req.max_bytes {
            return Ok(out);
        }
        if rows.pop().is_none() {
            // Even the empty result exceeds max_bytes (pathologically small); return it flagged.
            return Ok(out);
        }
        truncated = true;
    }
}

// ---------------------------------------------------------------------------
// network_har
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct HarReq {
    tab: TabId,
    path: Option<String>,
    is_async: bool,
    idempotency_key: Option<String>,
}

fn parse_har(args: &Value) -> anyhow::Result<HarReq> {
    let tab = target_tab(args)?;
    match arg_str(args, "action")?.unwrap_or("export") {
        "export" => {}
        other => bail_user!("network_har action must be \"export\", not {other:?}"),
    }
    Ok(HarReq {
        tab,
        path: arg_str(args, "path")?.map(str::to_string).filter(|path| !path.is_empty()),
        is_async: arg_bool(args, "async")?.unwrap_or(false),
        idempotency_key: idem_arg(args)?,
    })
}

fn headers_json(headers: &[crate::redaction::Header]) -> Value {
    json!(headers.iter().map(|header| json!({ "name": header.name, "value": header.value })).collect::<Vec<_>>())
}

fn raw_header<'a>(headers: &'a [crate::redaction::Header], name: &str) -> Option<&'a str> {
    headers.iter().find(|header| header.name.eq_ignore_ascii_case(name)).map(|header| header.value.as_str())
}

fn cookies_json(headers: &[crate::redaction::Header], set_cookie: bool) -> Value {
    let mut cookies = Vec::new();
    for header in headers {
        let lower = header.name.to_ascii_lowercase();
        if set_cookie && lower == "set-cookie" {
            if let Some(pair) = header.value.split(';').next()
                && let Some((name, value)) = pair.split_once('=') {
                cookies.push(json!({ "name": name.trim(), "value": value.trim() }));
            }
        } else if !set_cookie && lower == "cookie" {
            for pair in header.value.split(';') {
                if let Some((name, value)) = pair.split_once('=') {
                    cookies.push(json!({ "name": name.trim(), "value": value.trim() }));
                }
            }
        }
    }
    json!(cookies)
}

fn query_json(url: &str) -> Value {
    let Some(query) = url.split_once('?').map(|(_, query)| query.split('#').next().unwrap_or("")) else {
        return json!([]);
    };
    json!(query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            json!({ "name": name, "value": value })
        })
        .collect::<Vec<_>>())
}

fn entry_to_har(entry: &CapturedEntry) -> Value {
    let mut request = json!({
        "method": entry.request.method,
        "url": entry.request.url,
        "httpVersion": "HTTP/1.1",
        "cookies": cookies_json(&entry.request.headers, false),
        "headers": headers_json(&entry.request.headers),
        "queryString": query_json(&entry.request.url),
    });
    if let Some(body) = &entry.request.body
        && let Some(text) = &body.text {
        request["postData"] = json!({ "mimeType": body.mime_type, "text": text });
    }
    let response = match &entry.response {
        Some(response) => {
            let mut content = json!({ "size": 0, "mimeType": "" });
            if let Some(body) = &response.body {
                content["size"] = json!(body.size.unwrap_or_else(|| body.text.as_ref().map_or(0, String::len)));
                content["mimeType"] = json!(body.mime_type);
                if let Some(text) = &body.text {
                    content["text"] = json!(text);
                }
            }
            json!({
                "status": response.status,
                "statusText": response.status_text,
                "httpVersion": "HTTP/1.1",
                "cookies": cookies_json(&response.headers, true),
                "headers": headers_json(&response.headers),
                "content": content,
                "redirectURL": raw_header(&response.headers, "location").unwrap_or(""),
            })
        }
        None => json!({
            "status": 0, "statusText": "", "httpVersion": "", "cookies": [], "headers": [],
            "content": { "size": 0, "mimeType": "" }, "redirectURL": "",
        }),
    };
    json!({
        "startedDateTime": entry.started_date_time,
        "time": entry.duration_ms,
        "request": request,
        "response": response,
        "cache": {},
        "timings": { "blocked": -1, "dns": -1, "connect": -1, "send": 0, "wait": entry.duration_ms, "receive": 0, "ssl": -1 },
    })
}

/// Redacts via the network capture finisher (seeded with the tab's filled secrets, so a short vault value echoed
/// under an innocent name is scrubbed from the file too), then maps to HAR 1.2 (serde_json; `har` crate is not vendored).
fn har_bytes(entries: &[CapturedEntry], seed: &[String]) -> anyhow::Result<(Vec<u8>, usize, bool, usize)> {
    let (redacted, omissions) = crate::network::finish(entries, seed);
    let mut har_entries: Vec<Value> = redacted.iter().map(entry_to_har).collect();
    let mut truncated = false;
    loop {
        let first = har_entries
            .first()
            .and_then(|entry| entry.get("startedDateTime"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut har = json!({
            "log": {
                "version": "1.2",
                "creator": { "name": "ephemeral-browse", "version": env!("CARGO_PKG_VERSION") },
                "pages": [{ "id": "page_1", "title": "", "startedDateTime": first, "pageTimings": {} }],
                "entries": har_entries,
            }
        });
        // T-LEAK-10: finish() above already seeded its redactor with the tab registry; scrub the assembled
        // HAR once more with the same seed so no field finish() does not visit (e.g. status text) can carry
        // a filled value into the file, whenever the export runs relative to the capture stop.
        if !seed.is_empty() {
            let registry = browse_core::secrets::SecretRegistry::new();
            for value in seed {
                registry.register(value);
            }
            registry.redact_value(&mut har);
        }
        let bytes = serde_json::to_string(&har)?.into_bytes();
        if bytes.len() <= HAR_MAX_BYTES {
            let count = har_entries_len(&har);
            return Ok((bytes, count, truncated, omissions));
        }
        if har_entries.pop().is_none() {
            let count = 0;
            return Ok((bytes, count, true, omissions));
        }
        truncated = true;
    }
}

fn har_entries_len(har: &Value) -> usize {
    har.get("log").and_then(|log| log.get("entries")).and_then(Value::as_array).map_or(0, Vec::len)
}

/// Polls `pending` every 25 ms until it reaches 0, the token is cancelled, or `deadline` passes; returns the
/// last observed count (>0 only on timeout/cancel). Callers that export must report that count, never swallow it.
async fn wait_pending_drain<F, Fut>(token: &CancelToken, deadline: Instant, mut pending: F) -> usize
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = usize>,
{
    loop {
        let count = pending().await;
        if count == 0 || token.is_cancelled() || Instant::now() >= deadline {
            return count;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn execute_har(
    ctx: &ToolContext,
    req: &HarReq,
    token: &CancelToken,
    deadline: Instant,
) -> anyhow::Result<Value> {
    is_cancelled_or_timed_out(token, deadline, "network_har")?;
    // Drain-before-export: a finished request is committed asynchronously (finalizer fetches bodies, then
    // pushes), so an immediate snapshot can silently miss it under load. Wait (bounded) for the capture to
    // reach zero unfinalized requests; on timeout the snapshot below still exports, with pending>0 visible.
    let drain_deadline = (Instant::now() + Duration::from_secs(10)).min(deadline);
    let tab = req.tab;
    wait_pending_drain(token, drain_deadline, move || async move {
        match state::get(ctx, tab).await {
            Ok(capture) => capture.network.lock().await.pending_count(),
            Err(_) => 0,
        }
    })
    .await;
    is_cancelled_or_timed_out(token, deadline, "network_har")?;
    let (entries, pending) = {
        let capture = state::get(ctx, req.tab).await?;
        let network = capture.network.lock().await;
        (network.snapshot_entries(), network.pending_count())
    };
    let Some(entries) = entries else {
        bail_user!(
            "network capture has not run in this tab, so there is nothing to export; start one with the network tool (action=start) first — network_har does not start capture"
        );
    };
    is_cancelled_or_timed_out(token, deadline, "network_har")?;
    let seed = browse_core::secrets::tab_values(ctx, req.tab).await;
    let (bytes, count, truncated, omissions) = har_bytes(&entries, &seed)?;
    let raw = req.path.clone().unwrap_or_else(|| format!("network-{}.har", req.tab));
    let roots = ctx.file_roots.clone();
    let path = tokio::task::spawn_blocking(move || files::output_path(&roots, &raw, "network_har path"))
        .await
        .map_err(|error| anyhow::anyhow!("network_har path check failed: {error}"))??;
    let sha256 = sha256_hex(&bytes);
    let len = bytes.len();
    let roots = ctx.file_roots.clone();
    let write_path = path.clone();
    tokio::task::spawn_blocking(move || files::write(&roots, &write_path, &bytes, "network_har path"))
        .await
        .map_err(|error| anyhow::anyhow!("network_har write failed: {error}"))??;
    Ok(json!({
        "kind": "network_har",
        "tab": req.tab,
        "status": "completed",
        "path": path.display().to_string(),
        "entries": count,
        "bytes": len,
        "sha256": sha256,
        "truncated": truncated,
        "omissions": omissions,
        "pending": pending,
    }))
}

// ---------------------------------------------------------------------------
// download
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct DownloadReq {
    tab: TabId,
    url: Option<String>,
    selector: Option<String>,
    path: String,
    overwrite: bool,
    max_bytes: usize,
    timeout_ms: u64,
    is_async: bool,
    idempotency_key: Option<String>,
}

fn parse_download(args: &Value) -> anyhow::Result<DownloadReq> {
    let tab = target_tab(args)?;
    let url = arg_str(args, "url")?.map(str::to_string).filter(|text| !text.is_empty());
    let selector = arg_str(args, "selector")?.map(str::to_string).filter(|text| !text.is_empty());
    if url.is_some() == selector.is_some() {
        bail_user!("pass exactly one of url or selector");
    }
    let path = arg_str(args, "path")?.filter(|text| !text.is_empty()).ok_or_else(|| {
        anyhow::Error::new(crate::UserError("path is required: where to save the download".into()))
    })?;
    Ok(DownloadReq {
        tab,
        url,
        selector,
        path: path.to_string(),
        overwrite: arg_bool(args, "overwrite")?.unwrap_or(false),
        max_bytes: arg_int(args, "max_bytes", 1, MAX_DOWNLOAD_BYTES as i64)?.unwrap_or(MAX_DOWNLOAD_BYTES as i64)
            as usize,
        timeout_ms: arg_int(args, "timeout_ms", 1, 120_000)?.unwrap_or(30_000) as u64,
        is_async: arg_bool(args, "async")?.unwrap_or(false),
        idempotency_key: idem_arg(args)?,
    })
}

fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || scheme.is_empty() {
        return None;
    }
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), authority.to_ascii_lowercase()))
}

fn resolve_url(tab_url: &str, input: &str) -> anyhow::Result<String> {
    if input.contains("://") {
        return Ok(input.to_string());
    }
    let Some(origin) = origin_of(tab_url) else {
        bail_user!("the tab has no http(s) origin yet ({tab_url:?}); navigate to a page before download");
    };
    if let Some(stripped) = input.strip_prefix("//") {
        let scheme = tab_url.split_once("://").map(|(scheme, _)| scheme).unwrap_or("https");
        return Ok(format!("{scheme}://{stripped}"));
    }
    if input.starts_with('/') {
        Ok(format!("{origin}{input}"))
    } else {
        Ok(format!("{origin}/{input}"))
    }
}

fn ensure_same_origin(tab_url: &str, resolved: &str) -> anyhow::Result<()> {
    let (tab_origin, url_origin) = (origin_of(tab_url), origin_of(resolved));
    match (tab_origin, url_origin) {
        (Some(tab), Some(url)) if tab == url => Ok(()),
        (Some(tab), _) => {
            bail_user!("download is same-origin only in v1: {resolved} is not in {tab}; navigate there first");
        }
        _ => bail_user!("the tab has no http(s) origin yet ({tab_url:?}); navigate to a page before download"),
    }
}

fn window_key(job_id: &str) -> String {
    format!("__eb_dl_{}", job_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
}

async fn delete_window_buffer(driver: &dyn TabDriver, key: &str) {
    let expr = format!("(()=>{{delete window[{}];return true;}})()", lit(&json!(key)));
    let _ = eval_json(
        driver,
        &expr,
        World::Isolated,
        "download cleanup",
        &CancelToken::new(),
        Instant::now() + Duration::from_secs(2),
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn execute_download(
    ctx: &ToolContext,
    req: &DownloadReq,
    dest: &Path,
    job_id: &str,
    token: &CancelToken,
    deadline: Instant,
) -> anyhow::Result<Value> {
    is_cancelled_or_timed_out(token, deadline, "download")?;
    let driver = ctx.browser.tab_driver(req.tab).await?;
    let frames = driver.frames().await?;
    let tab_url = frames.first().map(|frame| frame.url.clone()).unwrap_or_default();
    let resolved = match (&req.url, &req.selector) {
        (Some(url), None) => resolve_url(&tab_url, url)?,
        (None, Some(selector)) => {
            let expr = format!(
                "(()=>{{const el=document.querySelector({});return el?(el.href||el.getAttribute('href')||null):null;}})()",
                lit(&json!(selector))
            );
            let href = eval_json(driver.as_ref(), &expr, World::Isolated, "download", token, deadline).await?;
            let Some(href) = href.as_str().filter(|text| !text.is_empty()) else {
                bail_user!("selector {selector:?} matched no element with an href");
            };
            resolve_url(&tab_url, href)?
        }
        _ => bail_user!("pass exactly one of url or selector"),
    };
    ensure_same_origin(&tab_url, &resolved)?;
    let key = window_key(job_id);
    let fetch_expr = format!(
        "(async()=>{{const r=await fetch({});if(!r.ok)throw new Error('fetch failed with status '+r.status);const b=await r.arrayBuffer();window[{}]=b;return b.byteLength;}})()",
        lit(&json!(resolved)),
        lit(&json!(key))
    );
    let total_value = eval_json(driver.as_ref(), &fetch_expr, World::Isolated, "download", token, deadline).await;
    let total = match total_value {
        Ok(value) => value.as_u64().ok_or_else(|| anyhow::anyhow!("download fetch did not return a byte length"))?,
        Err(error) => {
            delete_window_buffer(driver.as_ref(), &key).await;
            return Err(error);
        }
    };
    if total > req.max_bytes as u64 {
        delete_window_buffer(driver.as_ref(), &key).await;
        bail_user!("download is {total} bytes, over max_bytes {}; the file was not saved", req.max_bytes);
    }
    let file_name = dest.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    if file_name.is_empty() {
        bail_user!("download path must name a file");
    }
    let partial = dest.with_file_name(format!(".{file_name}.part-{job_id}"));
    let roots = ctx.file_roots.clone();
    if let Err(error) = files::prepare(&roots, dest, "download path") {
        delete_window_buffer(driver.as_ref(), &key).await;
        return Err(error);
    }
    let outcome = {
        let driver = driver.clone();
        let key = key.clone();
        let partial = partial.clone();
        let roots = roots.clone();
        let token = token.clone();
        async move {
            let mut file = files::create_new(&roots, &partial, "download path")?;
            let mut hasher = Sha256Mini::new();
            let mut written: usize = 0;
            let total = total as usize;
            while written < total {
                is_cancelled_or_timed_out(&token, deadline, "download")?;
                let len = CHUNK.min(total - written);
                let expr = format!(
                    "(()=>{{const b=window[{}];if(!b)throw new Error('download buffer is gone');const c=new Uint8Array(b,{written},{len});let s='';for(let i=0;i<c.length;i+=8192){{s+=String.fromCharCode.apply(null,c.subarray(i,Math.min(i+8192,c.length)));}}return btoa(s);}})()",
                    lit(&json!(key))
                );
                let raw = eval_json(driver.as_ref(), &expr, World::Isolated, "download", &token, deadline).await?;
                let Some(text) = raw.as_str() else { bail_user!("download chunk was not text") };
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(text.as_bytes())
                    .map_err(|error| anyhow::anyhow!("download chunk was not valid base64: {error}"))?;
                if decoded.is_empty() {
                    bail_user!("download stalled at {written} of {total} bytes");
                }
                file.write_all(&decoded)?;
                hasher.update(&decoded);
                written += decoded.len();
            }
            is_cancelled_or_timed_out(&token, deadline, "download")?;
            file.sync_all()?;
            drop(file);
            Ok::<(usize, String), anyhow::Error>((written, hex(&hasher.finalize())))
        }
        .await
    };
    delete_window_buffer(driver.as_ref(), &key).await;
    let (written, sha256) = match outcome {
        Ok(done) => done,
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
    };
    if token.is_cancelled() {
        let _ = std::fs::remove_file(&partial);
        bail_user!("download cancelled");
    }
    if !req.overwrite && dest.exists() {
        let _ = std::fs::remove_file(&partial);
        bail_user!("download destination {} already exists; pass overwrite=true or another path", dest.display());
    }
    files::commit(&ctx.file_roots, &partial, dest, "download path")?;
    Ok(json!({
        "kind": "download",
        "tab": req.tab,
        "status": "completed",
        "path": dest.display().to_string(),
        "bytes": written,
        "sha256": sha256,
        "idempotent_hit": false,
    }))
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

pub(crate) struct ExtractTool {
    pub store: JobStore,
}
pub(crate) struct NetworkHarTool {
    pub store: JobStore,
}
pub(crate) struct DownloadTool {
    pub store: JobStore,
}
pub(crate) struct JobStatusTool {
    pub store: JobStore,
}
pub(crate) struct JobCancelTool {
    pub store: JobStore,
}

#[async_trait]
impl Tool for ExtractTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "extract".into(),
            description: "Extract structured rows from the current page (no navigation, no fetch, no LLM). Pass exactly \
                one of css, xpath or json_ld:true. fields:[{name,selector,attr}] optional (default: one text column; \
                json_ld fields are dotted paths; json_ld scripts that fail to parse are reported as \
                parse_errors/parse_error_first, and if every ld+json script fails the call errors instead of \
                returning empty; css selectors (main css and, for css/xpath, fields[].selector) get \
                structural validation in Rust before any page eval (empty/unclosed quote or bracket or \
                paren/unquoted brace/trailing combinator is an actionable error; this is structural, \
                not full CSS grammar — grammar errors are still reported in-page); for css, invalid \
                selectors are reported as field_errors/field_error_first (count/first, 0/null when \
                valid), and if no rows match while field errors exist the call errors instead of \
                returning silent nulls/empty). \
                Optional schema (type/properties/items/required only) and required \
                drop invalid rows; counts are returned. Returns {job_id,rows,row_count,truncated,dropped_schema,\
                dropped_required,duplicates_removed}. While this tab holds a value fill_secret filled, \
                world \"main\" is refused (use isolated); isolated rows are scrubbed of the filled value."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "tab": tab_schema(),
                    "css": { "type": "string", "description": "CSS selector; one row per matched element." },
                    "xpath": { "type": "string", "description": "XPath; one row per matched node (ordered snapshot)." },
                    "json_ld": { "type": "boolean", "description": "Extract application/ld+json script objects (flattens @graph)." },
                    "fields": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "selector": { "type": "string" }, "attr": { "type": "string" } }, "required": ["name"], "additionalProperties": false }, "description": "Columns to read per row; default is the element text." },
                    "schema": { "type": "object", "description": "Row schema subset: type/properties/items/required only; any other keyword is an error." },
                    "required": { "type": "array", "items": { "type": "string" }, "description": "Row fields that must be present and non-empty." },
                    "dedupe_key": { "type": "string", "description": "Field to dedupe rows by (default: whole row)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Max rows (default 100)." },
                    "max_bytes": { "type": "integer", "minimum": 1, "maximum": 5242880, "description": "Max output bytes (default 1048576)." },
                    "world": { "type": "string", "enum": ["isolated", "main"], "description": "Script world (default isolated). \"main\" is refused on a tab where fill_secret filled a secret." },
                    "timeout_ms": { "type": "integer", "minimum": 1, "maximum": 120000, "description": "Default 30000." },
                    "async": { "type": "boolean", "description": "Run in background; poll job_status (default false)." },
                    "idempotency_key": { "type": "string" }
                },
                "required": ["tab"],
                "additionalProperties": false
            }),
            output_schema: None,
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        respond(
            async {
                let req = parse_extract(&args)?;
                let tab = req.tab;
                // G03: refuse main-world extract before any job (sync or async) runs a page eval.
                if req.world == World::Main && tab_has_filled_secret(&ctx, tab).await {
                    bail_user!("{EXTRACT_MAIN_REFUSAL}");
                }
                let timeout_ms = req.timeout_ms;
                let is_async = req.is_async;
                let idem = req.idempotency_key.clone().map(|key| (key, format!("extract:{tab}")));
                let store = self.store.clone();
                run_job(store, "extract", tab, timeout_ms, is_async, idem, move |_job_id, token, deadline| {
                    let ctx = ctx.clone();
                    let req = req.clone();
                    async move { execute_extract(&ctx, &req, &token, deadline).await }
                })
                .await
            }
            .await,
        )
        .await
    }
}

#[async_trait]
impl Tool for NetworkHarTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "network_har".into(),
            description: "Export this tab's existing network capture (started with the network tool, action=start) as a \
                redacted HAR 1.2 file in the file roots. Does not start or stop capture; errors if no capture has run. \
                Waits up to 10 s for in-flight capture finalizers to land before exporting. \
                Credentials are always redacted (headers, URL, bodies), seeded with the values fill_secret filled into this tab, including when the export runs after capture has stopped. Returns {job_id,path,entries,bytes,sha256,truncated,omissions,pending} \
                where omissions counts bodies dropped during redaction and pending counts capture requests not yet finalized \
                at export (0 normally; >0 means the wait timed out and the HAR may be partial)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "tab": tab_schema(),
                    "action": { "type": "string", "enum": ["export"], "description": "Default export." },
                    "path": { "type": "string", "description": "Where to write the .har file (default network-<tab>.har in the file roots)." },
                    "async": { "type": "boolean" },
                    "idempotency_key": { "type": "string" }
                },
                "required": ["tab"],
                "additionalProperties": false
            }),
            output_schema: None,
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        respond(
            async {
                let req = parse_har(&args)?;
                let tab = req.tab;
                // B10: refuse the HAR export before any capture material is read or written.
                browse_page::refuse_if_password_revealed(&ctx, tab).await?;
                let dest_label = req.path.clone().unwrap_or_else(|| format!("network-{tab}.har"));
                let idem = req.idempotency_key.clone().map(|key| (key, dest_label));
                let is_async = req.is_async;
                let store = self.store.clone();
                run_job(store, "network_har", tab, 120_000, is_async, idem, move |_job_id, token, deadline| {
                    let ctx = ctx.clone();
                    let req = req.clone();
                    async move { execute_har(&ctx, &req, &token, deadline).await }
                })
                .await
            }
            .await,
        )
        .await
    }
}

#[async_trait]
impl Tool for DownloadTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "download".into(),
            description: "Download a same-origin file from the current page into the file roots via in-page fetch (no \
                custom headers or cookies). Pass exactly one of url or selector, plus path. Writes atomically via a \
                .part file; existing destination needs overwrite:true. Returns {job_id,path,bytes,sha256,status,idempotent_hit}."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "tab": tab_schema(),
                    "url": { "type": "string", "description": "Absolute or page-relative URL (same-origin only)." },
                    "selector": { "type": "string", "description": "CSS selector of an element with an href." },
                    "path": { "type": "string", "description": "Destination inside the file roots." },
                    "overwrite": { "type": "boolean", "description": "Replace an existing destination (default false)." },
                    "max_bytes": { "type": "integer", "minimum": 1, "maximum": 5242880, "description": "Max download bytes (default 5242880)." },
                    "timeout_ms": { "type": "integer", "minimum": 1, "maximum": 120000, "description": "Default 30000." },
                    "async": { "type": "boolean" },
                    "idempotency_key": { "type": "string", "description": "Same key + same path returns the prior completed result without re-fetching." }
                },
                "required": ["tab", "path"],
                "additionalProperties": false
            }),
            output_schema: None,
        }
    }

    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        respond(
            async {
                let req = parse_download(&args)?;
                let roots = ctx.file_roots.clone();
                let raw_path = req.path.clone();
                let dest = tokio::task::spawn_blocking(move || files::output_path(&roots, &raw_path, "download path"))
                    .await
                    .map_err(|error| anyhow::anyhow!("download path check failed: {error}"))??;
                let dest_label = dest.display().to_string();
                if let Some(key) = &req.idempotency_key
                    && let Some(mut prior) = self.store.idem_result(key, &dest_label) {
                    if let Some(object) = prior.as_object_mut() {
                        object.insert("idempotent_hit".into(), json!(true));
                    }
                    return crate::json_output(&prior);
                }
                if !req.overwrite && dest.exists() {
                    bail_user!(
                        "download destination {} already exists; pass overwrite=true or another path",
                        dest.display()
                    );
                }
                let tab = req.tab;
                let timeout_ms = req.timeout_ms;
                let is_async = req.is_async;
                let idem = req.idempotency_key.clone().map(|key| (key, dest_label));
                let store = self.store.clone();
                run_job(store, "download", tab, timeout_ms, is_async, idem, move |job_id, token, deadline| {
                    let ctx = ctx.clone();
                    let req = req.clone();
                    let dest = dest.clone();
                    async move { execute_download(&ctx, &req, &dest, &job_id, &token, deadline).await }
                })
                .await
            }
            .await,
        )
        .await
    }
}

fn parse_job_id(args: &Value) -> anyhow::Result<String> {
    let job_id = arg_str(args, "job_id")?.filter(|text| !text.is_empty()).ok_or_else(|| {
        anyhow::Error::new(crate::UserError("job_id is required".into()))
    })?;
    Ok(job_id.to_string())
}

#[async_trait]
impl Tool for JobStatusTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "job_status".into(),
            description: "Status of a scrape job (extract/network_har/download) by job_id: \
                running|completed|failed|cancelled|input_required, with result/path/sha256 when finished. \
                Unknown or pruned job ids are an actionable error (jobs are in-memory, last 128 kept)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "Job id returned by extract/network_har/download." }
                },
                "required": ["job_id"],
                "additionalProperties": false
            }),
            output_schema: None,
        }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        respond(
            async {
                let job_id = parse_job_id(&args)?;
                match self.store.status_json(&job_id) {
                    Some(status) => crate::json_output(&status),
                    None => {
                        bail_user!(
                            "unknown job_id {job_id:?}; scrape jobs are kept in memory (last 128) and lost on relay restart — start a new job"
                        );
                    }
                }
            }
            .await,
        )
        .await
    }
}

#[async_trait]
impl Tool for JobCancelTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "job_cancel".into(),
            description: "Cooperatively cancel a running scrape job by job_id. Cancelling a completed (or already \
                cancelled/failed) job succeeds idempotently and returns its status. Cancel does not undo effects \
                already committed (e.g. a finished download rename)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "Job id returned by extract/network_har/download." }
                },
                "required": ["job_id"],
                "additionalProperties": false
            }),
            output_schema: None,
        }
    }

    async fn call(&self, _ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput> {
        respond(
            async {
                let job_id = parse_job_id(&args)?;
                match self.store.cancel(&job_id) {
                    Some(status) => crate::json_output(&json!({ "job_id": job_id, "status": status })),
                    None => {
                        bail_user!(
                            "unknown job_id {job_id:?}; scrape jobs are kept in memory (last 128) and lost on relay restart — start a new job"
                        );
                    }
                }
            }
            .await,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redaction::Header;

    #[test]
    fn sha256_known_answers() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // FIPS multi-block vector, fed in odd-sized chunks to exercise buffering.
        let mut hasher = Sha256Mini::new();
        for chunk in b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".chunks(7) {
            hasher.update(chunk);
        }
        assert_eq!(
            hex(&hasher.finalize()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn schema_subset_accepts_and_rejects_unknown_keywords() {
        assert!(validate_schema_subset(&json!({
            "type": "object",
            "properties": { "name": { "type": "string" }, "tags": { "type": "array", "items": { "type": "integer" } } },
            "required": ["name"],
        }))
        .is_ok());
        assert!(validate_schema_subset(&json!({ "type": "object", "format": "date" })).is_err(), "unknown keyword");
        assert!(validate_schema_subset(&json!({ "type": "object", "properties": { "n": { "minimum": 1 } } })).is_err());
        assert!(validate_schema_subset(&json!({ "type": "weird" })).is_err());
        assert!(validate_schema_subset(&json!({ "type": "object", "required": "name" })).is_err());
    }

    #[test]
    fn extract_requires_exactly_one_source() {
        assert!(parse_extract(&json!({ "tab": 1, "css": "a", "xpath": "//a" })).is_err(), "two sources");
        assert!(parse_extract(&json!({ "tab": 1 })).is_err(), "no source");
        assert!(parse_extract(&json!({ "tab": 1, "css": "a", "json_ld": true })).is_err(), "css+json_ld");
        assert!(parse_extract(&json!({ "tab": 1, "css": "a" })).is_ok());
        assert!(parse_extract(&json!({ "tab": 1, "json_ld": true })).is_ok());
        assert!(parse_extract(&json!({ "tab": 1, "json_ld": false })).is_err(), "json_ld false is no source");
    }

    #[test]
    fn rows_are_validated_deduped_and_cells_capped() {
        let long = "x".repeat(MAX_CELL_CHARS + 5);
        let raw = json!([
            { "id": "1", "name": " Ada  Lovelace ", "bio": long },
            { "id": "1", "name": "dup" },
            { "name": "missing id" },
            { "id": "2", "name": "" },
            { "id": "3", "name": 42 },
        ]);
        let schema = json!({ "type": "object", "properties": { "id": { "type": "string" }, "name": { "type": "string" } }, "required": ["id"] });
        let processed = process_rows(raw, 100, Some(&schema), &["name".to_string()], Some("id")).unwrap();
        assert_eq!(processed.rows.len(), 1, "{:?}", processed.rows);
        assert_eq!(processed.rows[0]["name"], "Ada Lovelace");
        assert_eq!(processed.rows[0]["bio"].as_str().unwrap().chars().count(), MAX_CELL_CHARS);
        assert!(processed.cell_truncated);
        assert_eq!(processed.duplicates_removed, 1);
        assert_eq!(processed.dropped_required, 1, "empty name only (missing id fails schema first)");
        assert_eq!(processed.dropped_schema, 2, "missing id + numeric name both fail schema");
    }

    #[test]
    fn har_mapping_redacts_fake_bearer() {
        use crate::network::{CapturedBody, CapturedEntry, CapturedRequest, CapturedResponse};
        let entry = CapturedEntry {
            id: "request-1".into(),
            started_date_time: "2026-12-10T00:00:00.000Z".into(),
            duration_ms: 7,
            request: CapturedRequest {
                method: "GET".into(),
                url: "https://api.test/data?api_key=sekrit12345&page=1".into(),
                headers: vec![
                    Header { name: "Authorization".into(), value: "Bearer FAKE-BEARER-not-a-real-token-123".into() },
                    Header { name: "Cookie".into(), value: "sid=FAKECOOKIEvalue123".into() },
                ],
                resource_type: "Fetch".into(),
                // Unparseable JSON body: redactor cannot check it, so finish() omits it (omissions=1).
                body: Some(CapturedBody {
                    size: Some(28),
                    mime_type: "application/json".into(),
                    text: Some("{not json FAKE-BODY-SECRET-123".into()),
                    truncated: false,
                    omitted: None,
                }),
                redirected_from: None,
            },
            response: Some(CapturedResponse {
                status: 200,
                status_text: "OK".into(),
                headers: vec![Header { name: "Content-Type".into(), value: "application/json".into() }],
                body: Some(CapturedBody {
                    size: Some(2),
                    mime_type: "application/json".into(),
                    text: Some("{}".into()),
                    truncated: false,
                    omitted: None,
                }),
            }),
            failure: None,
        };
        let (bytes, count, truncated, omissions) = har_bytes(&[entry], &[]).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(count, 1);
        assert!(!truncated);
        assert!(omissions >= 1, "unparseable request body must count as an omission, got {omissions}");
        for secret in ["FAKE-BEARER-not-a-real-token-123", "FAKECOOKIEvalue123", "sekrit12345", "FAKE-BODY-SECRET-123"] {
            assert!(!text.contains(secret), "{secret} leaked into HAR: {text}");
        }
        let har: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(har["log"]["version"], "1.2");
        assert_eq!(har["log"]["entries"][0]["request"]["method"], "GET");
        assert_eq!(har["log"]["entries"][0]["response"]["status"], 200);
        assert!(text.contains("[redacted]"), "{text}");
    }

    #[test]
    fn har_bytes_scrubs_seeded_vault_values() {
        use crate::network::{CapturedBody, CapturedEntry, CapturedRequest};
        // T-LEAK-09/11: filled secrets of every length class (PIN4, OTP7, MID10, LONG16+) echoed in query
        // values and an innocent JSON field never reach the written HAR bytes once har_bytes is seeded with
        // the tab's registry.
        let entry = CapturedEntry {
            id: "request-9".into(),
            started_date_time: "2026-12-10T00:00:00.000Z".into(),
            duration_ms: 7,
            request: CapturedRequest {
                method: "POST".into(),
                url: "https://api.test/login?next=4821&otp=7392046&mid=midcanary9".into(),
                headers: vec![],
                resource_type: "Fetch".into(),
                body: Some(CapturedBody {
                    size: Some(24),
                    mime_type: "application/json".into(),
                    text: Some(r#"{"note":"the pin is 4821 ok","otp":"7392046","mid":"midcanary9","long":"LONGCANARY-16plus-value"}"#.into()),
                    truncated: false,
                    omitted: None,
                }),
                redirected_from: None,
            },
            response: None,
            failure: None,
        };
        let seed: Vec<String> = ["4821", "7392046", "midcanary9", "LONGCANARY-16plus-value"].iter().map(|value| value.to_string()).collect();
        let (bytes, count, _, _) = har_bytes(&[entry], &seed).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(count, 1);
        for secret in ["4821", "7392046", "midcanary9", "LONGCANARY-16plus-value"] {
            assert!(!text.contains(secret), "the seeded {secret} leaked into HAR bytes: {text}");
        }
        assert!(text.contains("[redacted]"), "{text}");
        let har: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            har["log"]["entries"][0]["request"]["postData"]["text"],
            r#"{"note":"the pin is [redacted] ok","otp":"[redacted]","mid":"[redacted]","long":"[redacted]"}"#
        );
        assert_eq!(har["log"]["entries"][0]["request"]["queryString"][0]["value"], "[redacted]");
        assert_eq!(har["log"]["entries"][0]["request"]["queryString"][1]["value"], "[redacted]");
        assert_eq!(har["log"]["entries"][0]["request"]["queryString"][2]["value"], "[redacted]");
    }

    #[test]
    fn json_ld_rows_partial_all_invalid_and_empty() {
        // All-invalid: actionable error naming count + first parse message, never silent empty.
        let err = json_ld_rows(&json!({ "rows": [], "parse_errors": ["Unexpected token } in JSON", "also bad"] }))
            .unwrap_err()
            .to_string();
        assert!(err.contains("json_ld: 2 script(s) failed to parse"), "{err}");
        assert!(err.contains("Unexpected token } in JSON"), "{err}");
        // Partial: rows proceed, errors carried for the caller to report.
        let (rows, errs) = json_ld_rows(&json!({
            "rows": [{ "name": "Gamma" }],
            "parse_errors": ["Unexpected token } in JSON"],
        }))
        .unwrap();
        assert_eq!(Value::Array(rows), json!([{ "name": "Gamma" }]));
        assert_eq!(errs, vec!["Unexpected token } in JSON".to_string()]);
        // Valid @graph (already flattened by the JS): unchanged, no errors.
        let (rows, errs) = json_ld_rows(&json!({
            "rows": [{ "name": "Gamma", "age": 30 }, { "name": "Delta", "age": 40 }],
            "parse_errors": [],
        }))
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["name"], "Gamma");
        assert!(errs.is_empty());
        // Zero ld+json scripts: empty is fine, not an error.
        let (rows, errs) = json_ld_rows(&json!({ "rows": [], "parse_errors": [] })).unwrap();
        assert!(rows.is_empty() && errs.is_empty());
        // Malformed shape: actionable error, no panic.
        assert!(json_ld_rows(&json!("nope")).is_err());
        assert!(json_ld_rows(&json!(42)).is_err());
    }

    #[test]
    fn css_rows_partial_all_invalid_bare_and_zero() {
        let bad = "f: invalid selector \"input[value=\\\"unbalanced\"";
        // All-error (no rows): actionable bail naming count + first bad selector, never silent.
        let err = css_rows(&json!({ "rows": [], "field_errors": [bad] })).unwrap_err().to_string();
        assert!(err.contains("css: 1 field selector(s) invalid"), "{err}");
        assert!(err.contains(bad), "{err}");
        assert!(err.contains("fields[].selector"), "{err}");
        // Partial: rows proceed, errors carried for the caller to report as field_errors.
        let (rows, errs) = css_rows(&json!({ "rows": [{ "f": null }], "field_errors": [bad] })).unwrap();
        assert_eq!(Value::Array(rows), json!([{ "f": null }]));
        assert_eq!(errs, vec![bad.to_string()]);
        // Bare array tolerated (xpath/other shapes unchanged): rows, no errors.
        let (rows, errs) = css_rows(&json!([{ "f": "x" }])).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(errs.is_empty());
        let (rows, errs) = json_ld_rows(&json!([{ "name": "Gamma" }])).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(errs.is_empty());
        // Zero errors is fine, including zero rows (selector matched nothing).
        let (rows, errs) = css_rows(&json!({ "rows": [], "field_errors": [] })).unwrap();
        assert!(rows.is_empty() && errs.is_empty());
        let (rows, errs) = css_rows(&json!({ "rows": [{ "f": "x" }], "field_errors": [] })).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(errs.is_empty());
        // Malformed shape: actionable error, no panic.
        assert!(css_rows(&json!("nope")).is_err());
        assert!(css_rows(&json!(42)).is_err());
    }

    #[test]
    fn css_selector_structure_valid_and_invalid() {
        for valid in [
            "input[value=\"x\"]",
            "div > .a:hover",
            ":not(.a, .b)",
            "a[href^=\"https://x\"] > span::before",
            "input[data-q=\"a\\\"b\"]",
        ] {
            assert!(validate_css_selector(valid, "css").is_ok(), "valid: {valid:?}");
        }
        for (invalid, reason) in [
            ("input[value=\"unbalanced", "unclosed quote"),
            ("div[attr", "unclosed '['"),
            (":not(.a", "unclosed '('"),
            ("div >", "trailing"),
            ("div,", "trailing"),
            ("", "empty"),
            ("div}", "unquoted"),
        ] {
            let err = validate_css_selector(invalid, "css").unwrap_err().to_string();
            assert!(err.contains("css invalid css selector"), "{err}");
            assert!(err.contains(&format!("{invalid:?}")), "{err}");
            assert!(err.contains(reason), "{err}");
        }
    }

    #[test]
    fn parse_extract_rejects_structurally_bad_selectors_before_page_eval() {
        // T7 step0 exact case: unbalanced-quote field selector under css source.
        let err = parse_extract(&json!({
            "tab": 1,
            "css": "li.r",
            "fields": [{ "name": "f", "selector": "input[value=\"unbalanced" }],
        }))
        .err()
        .unwrap()
        .to_string();
        assert!(err.contains("fields[f]"), "{err}");
        assert!(err.contains("unbalanced"), "{err}");
        assert!(err.contains("unclosed quote"), "{err}");
        // Bad MAIN css selector.
        let err = parse_extract(&json!({ "tab": 1, "css": "input[value=\"unbalanced" })).err().unwrap().to_string();
        assert!(err.contains("css invalid css selector"), "{err}");
        assert!(err.contains("unclosed quote"), "{err}");
        // xpath source: fields selectors are css queries, so they are validated too.
        let err = parse_extract(&json!({
            "tab": 1,
            "xpath": "//li",
            "fields": [{ "name": "f", "selector": "div>" }],
        }))
        .err()
        .unwrap()
        .to_string();
        assert!(err.contains("fields[f]"), "{err}");
        assert!(err.contains("div>"), "{err}");
        assert!(err.contains("trailing"), "{err}");
        // json_ld: field selectors are dotted paths, not validated as CSS.
        let req = parse_extract(&json!({
            "tab": 1,
            "json_ld": true,
            "fields": [{ "name": "a", "selector": "a.b" }],
        }))
        .unwrap();
        assert!(matches!(req.source, Source::JsonLd));
        // Balanced-but-grammar-invalid passes Rust (JS layer catches it in-page).
        assert!(parse_extract(&json!({
            "tab": 1,
            "css": ".item",
            "fields": [{ "name": "f", "selector": "..foo" }],
        }))
        .is_ok());
    }

    #[test]
    fn css_expr_validates_field_selectors_xpath_expr_unchanged_shape() {
        // `..foo` is structurally balanced (passes Rust) but grammar-invalid (JS layers catch it).
        let req = parse_extract(&json!({
            "tab": 1,
            "css": ".item",
            "fields": [{ "name": "f", "selector": "..foo" }],
        }))
        .unwrap();
        let expr = extract_expr(&req).unwrap();
        // Syntax validation without evaluating page code beyond queries.
        assert!(expr.contains("typeof CSS.supports==='function'"), "{expr}");
        assert!(expr.contains("CSS.supports('selector('+f.selector+')')"), "{expr}");
        assert!(expr.contains("document.querySelector(f.selector)"), "fallback: {expr}");
        // Per-field query wrapped in try/catch collecting into ferrs.
        assert!(expr.contains("try{n=el.querySelector(f.selector);}catch(e)"), "{expr}");
        assert!(expr.contains("ferrs.push"), "{expr}");
        // Structured css return.
        assert!(expr.contains("return {rows:"), "{expr}");
        assert!(expr.contains("field_errors:ferrs"), "{expr}");
        // XPath: no CSS.supports validation, bare-array return kept; invalid field query
        // rethrows (no ferrs in scope) so evaluate still errors instead of silent nulls.
        let req = parse_extract(&json!({
            "tab": 1,
            "xpath": "//div",
            "fields": [{ "name": "f", "selector": "span" }],
        }))
        .unwrap();
        let expr = extract_expr(&req).unwrap();
        assert!(!expr.contains("CSS.supports"), "{expr}");
        assert!(!expr.contains("field_errors:ferrs"), "{expr}");
        assert!(expr.contains("return out;"), "{expr}");
        assert!(expr.contains("if(typeof ferrs==='undefined')throw e;"), "{expr}");
    }

    #[test]
    fn jobstore_lease_busy_release_cancel_and_prune() {
        let store = JobStore::new();
        let (first, _token) = store.register("extract", 1, None).unwrap();
        let busy = store.register("download", 1, None).unwrap_err();
        assert!(busy.contains(&first) && busy.contains("busy"), "{busy}");
        let (other_tab, _token) = store.register("extract", 2, None).unwrap();
        assert_ne!(other_tab, first);
        // Cancelling a running job is terminal and releases the lease.
        assert_eq!(store.cancel(&first), Some("cancelled"));
        assert_eq!(store.cancel(&first), Some("cancelled"), "idempotent terminal cancel");
        let (third, _token) = store.register("extract", 1, None).unwrap();
        store.finish(&third, JobStatus::Completed, Some(json!({ "sha256": "abc" })), None);
        assert_eq!(store.cancel(&third), Some("completed"), "completed cancel keeps completed");
        let status = store.status_json(&third).unwrap();
        assert_eq!(status["status"], "completed");
        assert_eq!(status["sha256"], "abc");
        assert!(store.status_json("job-nope").is_none());
        assert!(store.cancel("job-nope").is_none());
        // FIFO prune at 128.
        let store = JobStore::new();
        let mut first_id = String::new();
        for tab in 0..200 {
            let (id, _token) = store.register("extract", tab, None).unwrap();
            if tab == 0 {
                first_id = id;
            }
        }
        assert_eq!(store.len(), MAX_REGISTRY);
        assert!(store.status_json(&first_id).is_none(), "oldest pruned");
    }

    #[test]
    fn same_origin_resolution() {
        assert_eq!(origin_of("https://Ex.com:8443/a?x=1"), origin_of("https://ex.com:8443/b"));
        assert_ne!(origin_of("https://ex.com/a"), origin_of("https://ex.com:8443/a"));
        assert_eq!(resolve_url("https://ex.com/app", "/f.bin").unwrap(), "https://ex.com/f.bin");
        assert_eq!(resolve_url("https://ex.com/app", "f.bin").unwrap(), "https://ex.com/f.bin");
        assert_eq!(resolve_url("http://ex.com/app", "//cdn.test/f").unwrap(), "http://cdn.test/f");
        assert!(ensure_same_origin("https://ex.com/a", "https://ex.com/f").is_ok());
        assert!(ensure_same_origin("https://ex.com/a", "https://other.test/f").is_err());
        assert!(resolve_url("about:blank", "/f").is_err());
    }

    #[tokio::test]
    async fn wait_pending_drain_reaches_zero_times_out_and_stops_on_cancel() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        // Decreasing fake counter: 2, 1, 0 — returns 0 quickly, well before the deadline.
        let counter = Arc::new(AtomicUsize::new(3));
        let started = Instant::now();
        let count = wait_pending_drain(&CancelToken::new(), Instant::now() + Duration::from_secs(30), || {
            let counter = counter.clone();
            async move { counter.fetch_sub(1, Ordering::SeqCst).saturating_sub(1) }
        })
        .await;
        assert_eq!(count, 0);
        assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
        // Never-decreasing fake: returns the last count at the deadline, not earlier.
        let started = Instant::now();
        let count = wait_pending_drain(&CancelToken::new(), Instant::now() + Duration::from_millis(80), || async { 2 }).await;
        assert_eq!(count, 2);
        assert!(started.elapsed() >= Duration::from_millis(80), "{:?}", started.elapsed());
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
        // Cancelled token: stops immediately with the last count.
        let token = CancelToken::new();
        token.cancel();
        let started = Instant::now();
        let count = wait_pending_drain(&token, Instant::now() + Duration::from_secs(30), || async { 5 }).await;
        assert_eq!(count, 5);
        assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    }
}
