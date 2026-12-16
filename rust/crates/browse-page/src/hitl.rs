//! Small public HITL primitive for an interactive challenge (S4b–S4d): a per-tab session over the challenge's
//! `selector`/`frame`/`rect_css` (S4a), a cropped frame taken through the existing screenshot path (on-screen regions
//! are cut out of a clip-less viewport capture by the driver, never a CDP clip on a visible tab), and a click at a
//! fraction of that crop, mapped to viewport CSS pixels in the element's page frame and sent through the existing
//! click path. Fractions are supplied by a person looking at the frame; browse never solves a challenge itself. Any
//! failure (no usable target, expired or stale session, element gone) clears or stops and reports `fallback:
//! "handoff"`, so the caller falls back to the full `handoff` tool unchanged.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use base64::Engine;
use browse_core::{Content, ImageFormat, Rect, Screenshot, ScreenshotArea, TabId, ToolContext, ToolOutput, Viewport};
use serde_json::{Map, Value, json};

use crate::aftermath::AfterOptions;
use crate::challenge::{self, RectCss};
use crate::human::Point;
use crate::page::TabPage;
use crate::state::PageTab;
use crate::tools::{json_output, open, open_input, run_action, str_arg};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
const FALLBACK_NOTE: &str = "browse could not complete this HITL step; fall back to the full handoff tool in this tab asking the user to solve the security check, then click Continue.";

#[derive(Debug, Clone)]
pub struct HitlSession {
    pub id: String,
    pub selector: String,
    pub frame: String,
    pub rect_css: RectCss,
    pub vendor: &'static str,
    pub kind: &'static str,
    pub signal: String,
    pub deadline: Instant,
    pub seq: u64,
}

#[derive(Debug, Clone)]
pub struct HitlCompleted {
    pub id: String,
    pub outcome: &'static str,
}

enum SessionCheck {
    Live(HitlSession),
    Mismatch(HitlSession),
    Expired(HitlSession),
    None,
}

fn base(action: &str, tab: TabId, ok: bool, state: &str) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("action".into(), json!(action));
    out.insert("ok".into(), json!(ok));
    out.insert("state".into(), json!(state));
    out.insert("tab".into(), json!(tab));
    out
}

fn put_session(out: &mut Map<String, Value>, session: &HitlSession) {
    out.insert("sessionId".into(), json!(session.id));
    out.insert("vendor".into(), json!(session.vendor));
    out.insert("kind".into(), json!(session.kind));
    out.insert("signal".into(), json!(session.signal));
    out.insert("selector".into(), json!(session.selector));
    out.insert("frame".into(), json!(session.frame));
    out.insert("rect_css".into(), json!(session.rect_css));
    out.insert("seq".into(), json!(session.seq));
    out.insert("expiresInMs".into(), json!(session.deadline.saturating_duration_since(Instant::now()).as_millis() as u64));
}

fn fallback(mut out: Map<String, Value>, session: Option<&HitlSession>, note: &str) -> ToolOutput {
    if let Some(session) = session {
        put_session(&mut out, session);
    }
    out.insert("fallback".into(), json!("handoff"));
    out.insert("note".into(), json!(format!("{note} {FALLBACK_NOTE}")));
    json_output(Value::Object(out))
}

async fn clear_session(ctx: &ToolContext, tab_state: &PageTab, tab: TabId) {
    *tab_state.hitl.lock().unwrap() = None;
    ctx.browser.set_busy(tab, "hitl", false);
}

async fn check_session(ctx: &ToolContext, tab_state: &Arc<PageTab>, tab: TabId, id: Option<&str>) -> SessionCheck {
    let session = tab_state.hitl.lock().unwrap().clone();
    let Some(session) = session else { return SessionCheck::None };
    if session.deadline <= Instant::now() {
        clear_session(ctx, tab_state, tab).await;
        return SessionCheck::Expired(session);
    }
    if id.is_some_and(|id| id != session.id) {
        return SessionCheck::Mismatch(session);
    }
    SessionCheck::Live(session)
}

fn completed(tab_state: &PageTab, id: Option<&str>) -> Option<HitlCompleted> {
    let done = tab_state.hitl_completed.lock().unwrap().clone()?;
    (id.is_none() || id == Some(done.id.as_str())).then_some(done)
}

fn store_rect(tab_state: &PageTab, id: &str, frame: &str, rect: RectCss) {
    let mut slot = tab_state.hitl.lock().unwrap();
    if let Some(session) = slot.as_mut().filter(|s| s.id == id) {
        session.frame = frame.to_string();
        session.rect_css = rect;
    }
}

fn bump_seq(tab_state: &PageTab, id: &str) -> u64 {
    let mut slot = tab_state.hitl.lock().unwrap();
    match slot.as_mut().filter(|s| s.id == id) {
        Some(session) => {
            session.seq += 1;
            session.seq
        }
        None => 0,
    }
}

fn session_id_arg(args: &Value) -> Result<Option<String>> {
    match args.get("sessionId") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) if !id.trim().is_empty() => Ok(Some(id.trim().to_string())),
        _ => bail!("sessionId must be a non-empty string"),
    }
}

fn timeout_arg(args: &Value) -> Result<Duration> {
    match args.get("timeoutSeconds") {
        None | Some(Value::Null) => Ok(DEFAULT_TIMEOUT),
        Some(value) => match value.as_u64().filter(|s| (1..=3600).contains(s)) {
            Some(seconds) => Ok(Duration::from_secs(seconds)),
            None => bail!("timeoutSeconds must be a whole number of seconds, 1 to 3600 (it defaults to 600); got {value}"),
        },
    }
}

fn fraction_arg(args: &Value, name: &str) -> Result<f64> {
    let value = args.get(name).and_then(Value::as_f64).filter(|v| v.is_finite() && (0.0..=1.0).contains(v));
    value.ok_or_else(|| anyhow::anyhow!("{name} must be a number from 0 to 1 (a fraction of the crop)"))
}

/// A fraction of the crop in viewport CSS pixels (the rect is already composed into page coordinates).
fn fraction_point(rect: RectCss, fx: f64, fy: f64) -> Point {
    Point { x: rect.x + fx * rect.width, y: rect.y + fy * rect.height }
}

fn outside(viewport: &Viewport, rect: RectCss) -> bool {
    const SLACK: f64 = 0.5;
    rect.x < -SLACK || rect.y < -SLACK || rect.x + rect.width > viewport.width + SLACK || rect.y + rect.height > viewport.height + SLACK
}

fn in_viewport(viewport: &Viewport, point: Point) -> bool {
    const SLACK: f64 = 0.5;
    point.x >= -SLACK && point.y >= -SLACK && point.x <= viewport.width + SLACK && point.y <= viewport.height + SLACK
}

/// CSS rect to the DIP clip the screenshot path takes, at one image pixel per CSS pixel (the conversion
/// `browse-capture`'s screenshot applies). DPR cancels into the scale; page zoom is folded into the clip.
fn dip_clip(rect: RectCss, viewport: &Viewport) -> (Rect, f64) {
    let zoom = if viewport.page_zoom > 0.0 { viewport.page_zoom } else { 1.0 };
    let dpr = if viewport.device_pixel_ratio > 0.0 { viewport.device_pixel_ratio } else { 1.0 };
    (
        Rect { x: (viewport.page_x + rect.x) * zoom, y: (viewport.page_y + rect.y) * zoom, width: rect.width * zoom, height: rect.height * zoom },
        1.0 / (dpr * zoom),
    )
}

struct Fresh {
    frame: String,
    rect: RectCss,
}

/// The challenge element's box right now, scrolling it into view first when it fits outside the viewport.
async fn fresh_target(page: &Arc<TabPage>, selector: &str) -> Result<Option<Fresh>> {
    let Some(element) = challenge::locate(page, selector).await else { return Ok(None) };
    let rect = page.element_rect_in_page(&element).await?;
    let mut rect = RectCss { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };
    if let Ok(viewport) = page.driver().viewport().await
        && outside(&viewport, rect)
        && rect.width <= viewport.width
        && rect.height <= viewport.height
        && page.scroll_element_into_view(&element).await.is_ok()
    {
        let rect2 = page.element_rect_in_page(&element).await?;
        rect = RectCss { x: rect2.0, y: rect2.1, width: rect2.2, height: rect2.3 };
    }
    Ok(Some(Fresh { frame: element.frame.clone(), rect }))
}

/// Re-probes the challenge without waiting out a non-interactive one.
async fn reprobe(page: &Arc<TabPage>) -> Option<challenge::Outcome> {
    challenge::detect(page, Duration::ZERO).await
}

fn cleared(outcome: &Option<challenge::Outcome>) -> bool {
    outcome.is_none() || outcome.as_ref().is_some_and(|o| o.status == "cleared")
}

fn refresh_from(tab_state: &PageTab, session: &HitlSession, outcome: &challenge::Outcome) {
    if outcome.selector.as_deref() == Some(session.selector.as_str())
        && let (Some(frame), Some(rect)) = (outcome.frame.as_ref(), outcome.rect_css)
    {
        store_rect(tab_state, &session.id, frame, rect);
    }
}

pub(crate) async fn hitl(ctx: ToolContext, args: Value) -> Result<ToolOutput> {
    // Like every page tool, a missing tab is refused before anything else.
    browse_core::require_tab(&args)?;
    let action = str_arg(&args, "action").unwrap_or_default().to_string();
    match action.as_str() {
        "start" => start(&ctx, &args).await,
        "frame" => frame(&ctx, &args).await,
        "click" => click(&ctx, &args).await,
        "status" => status(&ctx, &args).await,
        "resume" => resume(&ctx, &args).await,
        _ => bail!("action must be one of: start, frame, click, status, resume"),
    }
}

async fn start(ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
    let c = open(ctx, args).await?;
    let tab = c.page.tab();
    let wanted = session_id_arg(args)?;
    let timeout = timeout_arg(args)?;
    match check_session(ctx, &c.tab_state, tab, wanted.as_deref()).await {
        SessionCheck::Live(session) => {
            let mut out = base("start", tab, true, "active");
            put_session(&mut out, &session);
            out.insert("reused".into(), json!(true));
            return Ok(json_output(Value::Object(out)));
        }
        SessionCheck::Mismatch(session) => {
            return Ok(fallback(base("start", tab, false, "mismatch"), Some(&session), "Another HITL session is active in this tab."));
        }
        SessionCheck::Expired(_) | SessionCheck::None => {}
    }
    let Some(outcome) = reprobe(&c.page).await.filter(|o| o.status != "cleared") else {
        let mut out = base("start", tab, false, "cleared");
        out.insert("note".into(), json!("No bot challenge is showing in this tab, so there is nothing to hand over."));
        return Ok(json_output(Value::Object(out)));
    };
    let usable = outcome.kind == "interactive" && outcome.selector.is_some() && outcome.frame.is_some() && outcome.rect_css.is_some();
    if !usable {
        let mut out = base("start", tab, false, outcome.status);
        out.insert("vendor".into(), json!(outcome.vendor));
        out.insert("kind".into(), json!(outcome.kind));
        out.insert("signal".into(), json!(outcome.signal));
        if let Some(selector) = outcome.selector.as_ref() {
            out.insert("selector".into(), json!(selector));
        }
        if let Some(frame) = outcome.frame.as_ref() {
            out.insert("frame".into(), json!(frame));
        }
        if let Some(rect) = outcome.rect_css {
            out.insert("rect_css".into(), json!(rect));
        }
        if let Some(warning) = challenge::warning(&outcome) {
            out.insert("warning".into(), json!(warning));
        }
        out.insert("challenge".into(), serde_json::to_value(&outcome).unwrap_or(Value::Null));
        return Ok(fallback(out, None, "The challenge has no usable cropped target (not an interactive challenge with a visible element)."));
    }
    let session = HitlSession {
        id: browse_core::rand::random_hex(16),
        selector: outcome.selector.clone().expect("usable"),
        frame: outcome.frame.clone().expect("usable"),
        rect_css: outcome.rect_css.expect("usable"),
        vendor: outcome.vendor,
        kind: outcome.kind,
        signal: outcome.signal.clone(),
        deadline: Instant::now() + timeout,
        seq: 0,
    };
    *c.tab_state.hitl.lock().unwrap() = Some(session.clone());
    *c.tab_state.hitl_completed.lock().unwrap() = None;
    ctx.browser.set_busy(tab, "hitl", true);
    let mut out = base("start", tab, true, "active");
    put_session(&mut out, &session);
    Ok(json_output(Value::Object(out)))
}

async fn frame(ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
    let c = open(ctx, args).await?;
    let tab = c.page.tab();
    // B10: a revealed filled password refuses the frame before any capture: the crop could carry its pixels.
    crate::secret::refuse_if_password_revealed(ctx, &c.page, &c.tab_state).await?;
    let wanted = session_id_arg(args)?;
    let session = match check_session(ctx, &c.tab_state, tab, wanted.as_deref()).await {
        SessionCheck::Live(session) => session,
        SessionCheck::Expired(session) => return Ok(fallback(base("frame", tab, false, "expired"), Some(&session), "The HITL session expired.")),
        SessionCheck::Mismatch(session) => {
            return Ok(fallback(base("frame", tab, false, "mismatch"), Some(&session), "Another HITL session is active in this tab."));
        }
        SessionCheck::None => return Ok(fallback(base("frame", tab, false, "none"), None, "No HITL session is active in this tab; call hitl start first.")),
    };
    let format = match str_arg(args, "format") {
        None | Some("jpeg" | "jpg") => ImageFormat::Jpeg,
        Some("png") => ImageFormat::Png,
        Some("webp") => ImageFormat::Webp,
        Some(other) => bail!("format must be png, jpeg or webp, not {other}"),
    };
    let quality = args.get("quality").and_then(Value::as_i64).filter(|q| (1..=100).contains(q));
    if args.get("quality").is_some() && quality.is_none() {
        bail!("quality must be an integer from 1 to 100");
    }
    let fresh = match fresh_target(&c.page, &session.selector).await {
        Ok(Some(fresh)) => fresh,
        Ok(None) => {
            clear_session(ctx, &c.tab_state, tab).await;
            return Ok(fallback(base("frame", tab, false, "gone"), Some(&session), "The challenge element is gone."));
        }
        Err(_) => return Ok(fallback(base("frame", tab, false, "blocked"), Some(&session), "The challenge element could not be located.")),
    };
    let viewport = match c.page.driver().viewport().await {
        Ok(viewport) => viewport,
        Err(_) => return Ok(fallback(base("frame", tab, false, "blocked"), Some(&session), "The tab's viewport could not be read.")),
    };
    if outside(&viewport, fresh.rect) {
        return Ok(fallback(
            base("frame", tab, false, "blocked"),
            Some(&session),
            "The challenge element is outside the viewport and could not be scrolled into view without a clip.",
        ));
    }
    store_rect(&c.tab_state, &session.id, &fresh.frame, fresh.rect);
    let seq = bump_seq(&c.tab_state, &session.id);
    let (dip, scale) = dip_clip(fresh.rect, &viewport);
    // beyond_viewport false: on-screen regions are cut from a clip-less viewport capture by the driver.
    let shot = Screenshot {
        format,
        quality: (format != ImageFormat::Png).then(|| quality.unwrap_or(80)),
        area: ScreenshotArea::Clip { rect: dip, beyond_viewport: false },
        scale,
    };
    let captured_at = Instant::now();
    let image = match c.page.driver().screenshot(shot).await {
        Ok(image) => image,
        Err(_) => return Ok(fallback(base("frame", tab, false, "blocked"), Some(&session), "The cropped frame could not be captured.")),
    };
    let capture_ms = captured_at.elapsed().as_millis() as u64;
    let age_ms = captured_at.elapsed().as_millis() as u64;
    let (width, height) = browse_core::image::image_size(&image.bytes).unwrap_or((0, 0));
    let round2 = |v: f64| (v * 100.0).round() / 100.0;
    let mut summary = base("frame", tab, true, "active");
    put_session(&mut summary, &session);
    summary.insert("seq".into(), json!(seq));
    summary.insert("generation".into(), json!(seq));
    summary.insert("view".into(), json!("crop"));
    summary.insert("capture_ms".into(), json!(capture_ms));
    summary.insert("age_ms".into(), json!(age_ms));
    summary.insert("stale".into(), json!(false));
    summary.insert("rect_css".into(), json!(fresh.rect));
    summary.insert("frame".into(), json!(fresh.frame));
    summary.insert("width".into(), json!(width));
    summary.insert("height".into(), json!(height));
    summary.insert("format".into(), json!(image.format.name()));
    let scale = round2(image_width_scale(width, fresh.rect.width));
    summary.insert("scale".into(), json!(scale));
    summary.insert("image_scale".into(), json!(scale));
    summary.insert("dpr".into(), json!(viewport.device_pixel_ratio));
    summary.insert("pageZoom".into(), json!(viewport.page_zoom));
    summary.insert("viewport".into(), json!({ "width": viewport.width, "height": viewport.height }));
    if let Some(note) = image.note.as_ref() {
        summary.insert("note".into(), json!(note));
    }
    let content = Content::Image { data: base64::engine::general_purpose::STANDARD.encode(&image.bytes), mime_type: image.format.mime().to_string() };
    Ok(ToolOutput {
        content: vec![content, Content::Text { text: serde_json::to_string(&Value::Object(summary))? }],
        is_error: false,
        structured_content: None,
    })
}

fn image_width_scale(width: u32, css_width: f64) -> f64 {
    if css_width > 0.0 && width > 0 { width as f64 / css_width } else { 0.0 }
}

async fn click(ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
    let fx = fraction_arg(args, "fx")?;
    let fy = fraction_arg(args, "fy")?;
    let button = str_arg(args, "button").unwrap_or("left").to_string();
    if !matches!(button.as_str(), "left" | "right" | "middle") {
        bail!("button must be left, right or middle");
    }
    let c = open_input(ctx, args, "click").await?;
    let tab = c.page.tab();
    let wanted = session_id_arg(args)?;
    let session = match check_session(ctx, &c.tab_state, tab, wanted.as_deref()).await {
        SessionCheck::Live(session) => session,
        SessionCheck::Expired(session) => return Ok(fallback(base("click", tab, false, "expired"), Some(&session), "The HITL session expired.")),
        SessionCheck::Mismatch(session) => {
            return Ok(fallback(base("click", tab, false, "mismatch"), Some(&session), "Another HITL session is active in this tab."));
        }
        SessionCheck::None => return Ok(fallback(base("click", tab, false, "none"), None, "No HITL session is active in this tab; call hitl start first.")),
    };
    let fresh = match fresh_target(&c.page, &session.selector).await {
        Ok(Some(fresh)) => fresh,
        Ok(None) => {
            clear_session(ctx, &c.tab_state, tab).await;
            return Ok(fallback(base("click", tab, false, "gone"), Some(&session), "The challenge element is gone."));
        }
        Err(_) => return Ok(fallback(base("click", tab, false, "blocked"), Some(&session), "The challenge element could not be located.")),
    };
    // Dispatch-instant rect: fractions never click stale coordinates.
    let point = fraction_point(fresh.rect, fx, fy);
    let viewport = match c.page.driver().viewport().await {
        Ok(viewport) => viewport,
        Err(_) => return Ok(fallback(base("click", tab, false, "blocked"), Some(&session), "The tab's viewport could not be read.")),
    };
    if !in_viewport(&viewport, point) {
        return Ok(fallback(base("click", tab, false, "blocked"), Some(&session), "The click point is outside the viewport."));
    }
    store_rect(&c.tab_state, &session.id, &fresh.frame, fresh.rect);
    let output = run_action(&c, AfterOptions::default(), move |_c, input, _out| {
        Box::pin(async move {
            input.click(point, &button, 1).await?;
            Ok(())
        })
    })
    .await?;
    let text: String = output
        .content
        .iter()
        .filter_map(|c| match c {
            Content::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let Ok(Value::Object(merged)) = serde_json::from_str::<Value>(&text) else { return Ok(output) };
    let mut out = base("click", tab, true, "active");
    out.extend(merged);
    // Session fields win over aftermath echoes of the same names.
    let mut head = base("click", tab, true, "active");
    put_session(&mut head, &session);
    out.extend(head);
    out.insert("rect_css".into(), json!(fresh.rect));
    out.insert("frame".into(), json!(fresh.frame));
    out.insert("fx".into(), json!(fx));
    out.insert("fy".into(), json!(fy));
    out.insert("point".into(), json!({ "x": point.x, "y": point.y }));
    Ok(json_output(Value::Object(out)))
}

async fn status(ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
    let c = open(ctx, args).await?;
    let tab = c.page.tab();
    let wanted = session_id_arg(args)?;
    match check_session(ctx, &c.tab_state, tab, wanted.as_deref()).await {
        SessionCheck::Expired(session) => Ok(fallback(base("status", tab, false, "expired"), Some(&session), "The HITL session expired.")),
        SessionCheck::Mismatch(session) => Ok(fallback(base("status", tab, false, "mismatch"), Some(&session), "Another HITL session is active in this tab.")),
        SessionCheck::None => match completed(&c.tab_state, wanted.as_deref()) {
            Some(done) => {
                let mut out = base("status", tab, true, "completed");
                out.insert("sessionId".into(), json!(done.id));
                out.insert("outcome".into(), json!(done.outcome));
                Ok(json_output(Value::Object(out)))
            }
            None => {
                let mut out = base("status", tab, false, "none");
                out.insert("note".into(), json!("No HITL session is active in this tab; call hitl start first."));
                Ok(json_output(Value::Object(out)))
            }
        },
        SessionCheck::Live(session) => {
            if c.page.dialog().is_some() {
                let mut out = base("status", tab, true, "blocked");
                put_session(&mut out, &session);
                out.insert("note".into(), json!("A dialog is open in this tab."));
                return Ok(json_output(Value::Object(out)));
            }
            let outcome = reprobe(&c.page).await;
            let state = if cleared(&outcome) { "cleared" } else { "active" };
            if let Some(outcome) = outcome.as_ref() {
                refresh_from(&c.tab_state, &session, outcome);
            }
            let live = c.tab_state.hitl.lock().unwrap().clone().unwrap_or(session);
            let mut out = base("status", tab, true, state);
            put_session(&mut out, &live);
            if let Some(outcome) = outcome.as_ref().filter(|o| o.status != "cleared") {
                out.insert("challenge".into(), serde_json::to_value(outcome).unwrap_or(Value::Null));
            }
            Ok(json_output(Value::Object(out)))
        }
    }
}

async fn resume(ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
    let c = open(ctx, args).await?;
    let tab = c.page.tab();
    let wanted = session_id_arg(args)?;
    match check_session(ctx, &c.tab_state, tab, wanted.as_deref()).await {
        SessionCheck::Expired(session) => Ok(fallback(base("resume", tab, false, "expired"), Some(&session), "The HITL session expired.")),
        SessionCheck::Mismatch(session) => Ok(fallback(base("resume", tab, false, "mismatch"), Some(&session), "Another HITL session is active in this tab.")),
        SessionCheck::None => match completed(&c.tab_state, wanted.as_deref()) {
            Some(done) => {
                // Idempotent complete: replaying resume for a completed session answers the same outcome.
                let mut out = base("resume", tab, true, "completed");
                out.insert("sessionId".into(), json!(done.id));
                out.insert("outcome".into(), json!(done.outcome));
                out.insert("idempotent".into(), json!(true));
                Ok(json_output(Value::Object(out)))
            }
            None => {
                let mut out = base("resume", tab, false, "none");
                out.insert("note".into(), json!("No HITL session is active in this tab; call hitl start first."));
                Ok(json_output(Value::Object(out)))
            }
        },
        SessionCheck::Live(session) => {
            if c.page.dialog().is_some() {
                let mut out = base("resume", tab, false, "blocked");
                put_session(&mut out, &session);
                out.insert("note".into(), json!("A dialog is open in this tab; answer it before resuming."));
                return Ok(json_output(Value::Object(out)));
            }
            let outcome = reprobe(&c.page).await;
            if !cleared(&outcome) {
                if let Some(outcome) = outcome.as_ref() {
                    refresh_from(&c.tab_state, &session, outcome);
                }
                let live = c.tab_state.hitl.lock().unwrap().clone().unwrap_or(session);
                let mut out = base("resume", tab, false, "blocked");
                put_session(&mut out, &live);
                if let Some(outcome) = outcome {
                    out.insert("challenge".into(), serde_json::to_value(&outcome).unwrap_or(Value::Null));
                    if let Some(warning) = challenge::warning(&outcome) {
                        out.insert("warning".into(), json!(warning));
                    }
                }
                out.insert("note".into(), json!("The challenge is still showing, so the session stays active."));
                return Ok(json_output(Value::Object(out)));
            }
            clear_session(ctx, &c.tab_state, tab).await;
            *c.tab_state.hitl_completed.lock().unwrap() = Some(HitlCompleted { id: session.id.clone(), outcome: "cleared" });
            let mut out = base("resume", tab, true, "cleared");
            put_session(&mut out, &session);
            out.insert("outcome".into(), json!("cleared"));
            Ok(json_output(Value::Object(out)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> RectCss {
        RectCss { x: 400.0, y: 300.0, width: 200.0, height: 120.0 }
    }

    #[test]
    fn fraction_of_the_crop_maps_to_css_pixels() {
        assert_eq!(fraction_point(rect(), 0.0, 0.0), Point { x: 400.0, y: 300.0 });
        assert_eq!(fraction_point(rect(), 0.5, 0.5), Point { x: 500.0, y: 360.0 });
        assert_eq!(fraction_point(rect(), 1.0, 1.0), Point { x: 600.0, y: 420.0 });
        assert_eq!(fraction_point(rect(), 0.2, 1.0 / 3.0), Point { x: 440.0, y: 340.0 });
    }

    #[test]
    fn fraction_arguments_are_bounded() {
        assert_eq!(fraction_arg(&json!({ "fx": 0.25 }), "fx").unwrap(), 0.25);
        for bad in [json!({}), json!({ "fx": -0.1 }), json!({ "fx": 1.5 }), json!({ "fx": "0.5" })] {
            assert!(fraction_arg(&bad, "fx").is_err(), "{bad}");
        }
    }

    #[test]
    fn dip_conversion_folds_dpr_and_page_zoom() {
        // 125% page zoom on a 2x screen, viewport scrolled: CSS (40,40,80x40) is DIP ((10+40)*1.25, (100+40)*1.25).
        let viewport = Viewport {
            page_x: 10.0,
            page_y: 100.0,
            width: 960.0,
            height: 400.0,
            layout_width: None,
            layout_height: None,
            content_width: 960.0,
            content_height: 3000.0,
            device_pixel_ratio: 2.0,
            page_zoom: 1.25,
        };
        let (dip, scale) = dip_clip(RectCss { x: 40.0, y: 40.0, width: 80.0, height: 40.0 }, &viewport);
        assert_eq!((dip.x, dip.y, dip.width, dip.height), (62.5, 175.0, 100.0, 50.0));
        assert_eq!(scale, 0.4);
        // Image pixels at that scale are CSS pixels: 100 DIP * 2 dpr = 200 device px, * 0.4 scale = 80.
        assert_eq!(dip.width * scale * viewport.device_pixel_ratio, 80.0);
    }

    #[test]
    fn fractions_inside_the_crop_land_in_the_viewport_only_when_the_crop_does() {
        let viewport = Viewport {
            page_x: 0.0,
            page_y: 0.0,
            width: 1000.0,
            height: 800.0,
            layout_width: None,
            layout_height: None,
            content_width: 1000.0,
            content_height: 800.0,
            device_pixel_ratio: 1.0,
            page_zoom: 1.0,
        };
        assert!(in_viewport(&viewport, fraction_point(rect(), 1.0, 1.0)));
        let off = RectCss { x: 900.0, y: 700.0, width: 200.0, height: 120.0 };
        assert!(outside(&viewport, off));
        assert!(!in_viewport(&viewport, fraction_point(off, 1.0, 1.0)));
        assert!(in_viewport(&viewport, fraction_point(off, 0.25, 0.25)));
    }
}
