//! Element-bound crop tracking for the human stream: padding clamp (8–24 CSS px), follow
//! hysteresis (>2 CSS px), freeze between `pointerdown` and `pointerup`, fail-closed stale state
//! (keeps the last known region instead of switching to a wrong one), page zoom/DPR capture clip
//! math and crop IoU helpers.
//!
//! Everything here is geometry/metadata: no frame bytes, no page text, no secret.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::coords::Crop;

/// Padding range around a challenge element, in CSS pixels.
pub const PADDING_MIN: f64 = 8.0;
pub const PADDING_MAX: f64 = 24.0;
pub const PADDING_DEFAULT: f64 = 12.0;
/// Follow cadence accepted by the policy (250–500 ms).
pub const FOLLOW_MIN_MS: u64 = 250;
pub const FOLLOW_MAX_MS: u64 = 500;
/// A rect moves only when its edges change by more than this many CSS pixels.
pub const FOLLOW_HYSTERESIS_CSS: f64 = 2.0;
/// Maximum image pixels per CSS pixel the crop capture asks Chrome for.
pub const MAX_CAPTURE_SCALE: f64 = 2.0;

/// Where a crop rectangle came from (closed; audit/metadata only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CropSource {
    Detector,
    Dom,
    Ax,
    OwnerChain,
}

impl CropSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Detector => "detector",
            Self::Dom => "dom",
            Self::Ax => "ax",
            Self::OwnerChain => "owner_chain",
        }
    }
}

/// Target identity of a challenge crop (agent/page metadata, never a secret or page text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSpec {
    pub raptor_id: String,
    pub tab_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
}

/// Current committed crop state (sent alongside the latest frame/header).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropState {
    pub rect: Crop,
    pub generation: u64,
    /// The target element disappeared or failed to resolve; the last rect is kept and marked
    /// stale instead of showing a different region.
    pub stale: bool,
    pub source: CropSource,
}

/// A CSS-pixel box before clamping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectCss {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RectCss {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }
}

/// Clamp padding into the documented 8–24 CSS px range; non-finite uses the default.
pub fn clamp_padding(padding: f64) -> f64 {
    if padding.is_finite() { padding.clamp(PADDING_MIN, PADDING_MAX) } else { PADDING_DEFAULT }
}

/// Follow cadence clamp to 250–500 ms.
pub fn clamp_follow_interval_ms(interval_ms: u64) -> u64 {
    interval_ms.clamp(FOLLOW_MIN_MS, FOLLOW_MAX_MS)
}

/// Whether a follow sample is due at `now_ms`.
pub fn follow_due(last_ms: u64, now_ms: u64, interval_ms: u64) -> bool {
    now_ms.saturating_sub(last_ms) >= clamp_follow_interval_ms(interval_ms)
}

/// Pad an element rect by `padding` (clamped 8–24) and clamp it into the viewport. Returns
/// `None` when the rect is invalid or completely outside the viewport (fail closed: the caller
/// scrolls into view / marks stale rather than capturing a wrong region).
pub fn pad_and_clamp(rect: RectCss, viewport: (f64, f64), padding: f64) -> Option<Crop> {
    let (vw, vh) = viewport;
    if !(rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite()) || rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    if !(vw.is_finite() && vh.is_finite()) || vw <= 0.0 || vh <= 0.0 {
        return None;
    }
    let pad = clamp_padding(padding);
    let x0 = (rect.x - pad).max(0.0);
    let y0 = (rect.y - pad).max(0.0);
    let x1 = (rect.x + rect.width + pad).min(vw);
    let y1 = (rect.y + rect.height + pad).min(vh);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(Crop { x: x0, y: y0, width: (x1 - x0).max(1.0), height: (y1 - y0).max(1.0) })
}

/// Largest edge change between two crops, in CSS pixels.
pub fn rect_diff_css(a: Crop, b: Crop) -> f64 {
    let edges_a = [a.x, a.y, a.x + a.width, a.y + a.height];
    let edges_b = [b.x, b.y, b.x + b.width, b.y + b.height];
    edges_a.iter().zip(edges_b).map(|(left, right)| (left - right).abs()).fold(0.0, f64::max)
}

/// Intersection-over-union of two crops (1.0 identical, 0.0 disjoint).
pub fn crop_iou(a: Crop, b: Crop) -> f64 {
    let ax1 = a.x + a.width;
    let ay1 = a.y + a.height;
    let bx1 = b.x + b.width;
    let by1 = b.y + b.height;
    let ix = (ax1.min(bx1) - a.x.max(b.x)).max(0.0);
    let iy = (ay1.min(by1) - a.y.max(b.y)).max(0.0);
    let inter = ix * iy;
    let union = (a.width * a.height) + (b.width * b.height) - inter;
    if union > 0.0 { (inter / union).clamp(0.0, 1.0) } else { 0.0 }
}

/// Capture clip parameters for `Page.captureScreenshot`/screenshot path, folding page zoom into
/// the DIP clip and targeting `min(dpr, 2)` image pixels per CSS pixel (`scale` is the CDP clip
/// scale relative to CSS/DIP; output pixel width = clip.width * scale * dpr).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureClip {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub page_zoom: f64,
    pub device_pixel_ratio: f64,
    pub image_scale: f64,
}

impl CaptureClip {
    pub fn to_json(&self, quality: u32) -> Value {
        json!({
            "format": "jpeg",
            "quality": quality.clamp(1, 100),
            "clip": {
                "x": self.x,
                "y": self.y,
                "width": self.width,
                "height": self.height,
                "scale": self.scale,
            }
        })
    }

    /// Expected output image width in pixels for this crop.
    pub fn output_width(&self, crop: Crop) -> f64 {
        crop.width * self.image_scale
    }
}

/// Compute the capture clip for a CSS crop inside a viewport whose scroll offset is
/// `viewport_origin` (page_x, page_y in CSS px), at `dpr` and page `zoom`.
pub fn capture_clip(crop: Crop, viewport_origin: (f64, f64), dpr: f64, page_zoom: f64) -> CaptureClip {
    let zoom = if page_zoom.is_finite() && page_zoom > 0.0 { page_zoom } else { 1.0 };
    let ratio = if dpr.is_finite() && dpr > 0.0 { dpr } else { 1.0 };
    let image_scale = ratio.min(MAX_CAPTURE_SCALE);
    let scale = image_scale / (ratio * zoom);
    CaptureClip {
        x: (viewport_origin.0 + crop.x) * zoom,
        y: (viewport_origin.1 + crop.y) * zoom,
        width: crop.width * zoom,
        height: crop.height * zoom,
        scale,
        page_zoom: zoom,
        device_pixel_ratio: ratio,
        image_scale,
    }
}

/// Element-bound crop tracker: follow (hysteresis >2 CSS px), freeze during a pointer gesture,
/// stale fail-closed state and monotonic generation. One tracker per streamed tab/lease.
#[derive(Debug, Clone)]
pub struct CropTracker {
    viewport: (f64, f64),
    padding: f64,
    state: Option<CropState>,
    frozen: bool,
    pending: Option<(Crop, CropSource)>,
    ended: bool,
    last_follow_ms: u64,
    last_confirm_generation: u64,
    follow_interval_ms: u64,
}

impl CropTracker {
    pub fn new(viewport: (f64, f64), padding: f64) -> Self {
        Self {
            viewport: (viewport.0.max(1.0), viewport.1.max(1.0)),
            padding: clamp_padding(padding),
            state: None,
            frozen: false,
            pending: None,
            ended: false,
            last_follow_ms: 0,
            last_confirm_generation: 0,
            follow_interval_ms: clamp_follow_interval_ms(FOLLOW_MIN_MS),
        }
    }

    /// Start from an explicit (already padded or raw) crop region.
    pub fn with_initial(crop: Crop, source: CropSource, now_ms: u64) -> Self {
        let mut tracker = Self::new((crop.x + crop.width, crop.y + crop.height), PADDING_DEFAULT);
        tracker.state = Some(CropState { rect: crop, generation: 1, stale: false, source });
        tracker.last_follow_ms = now_ms;
        tracker
    }

    /// Start from an explicit crop region inside a known viewport (follow clamps to it).
    pub fn with_initial_in(viewport: (f64, f64), padding: f64, crop: Crop, source: CropSource) -> Self {
        let mut tracker = Self::new(viewport, padding);
        tracker.state = Some(CropState { rect: crop, generation: 1, stale: false, source });
        tracker
    }

    pub fn with_follow_interval_ms(mut self, interval_ms: u64) -> Self {
        self.follow_interval_ms = clamp_follow_interval_ms(interval_ms);
        self
    }

    pub fn padding(&self) -> f64 {
        self.padding
    }

    /// Update padding (clamped 8–24 CSS px) for subsequent follow samples.
    pub fn set_padding(&mut self, padding: f64) {
        self.padding = clamp_padding(padding);
    }

    pub fn state(&self) -> Option<CropState> {
        self.state
    }

    pub fn current(&self) -> Option<Crop> {
        self.state.map(|state| state.rect)
    }

    pub fn generation(&self) -> u64 {
        self.state.map_or(0, |state| state.generation)
    }

    pub fn is_stale(&self) -> bool {
        self.state.is_some_and(|state| state.stale)
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    pub fn is_ended(&self) -> bool {
        self.ended
    }

    pub fn last_confirm_generation(&self) -> u64 {
        self.last_confirm_generation
    }

    pub fn last_follow_ms(&self) -> u64 {
        self.last_follow_ms
    }

    /// Follow sample: pad/clamp the element rect; while frozen only remember the pending target
    /// (mapping must not change between pointerdown and pointerup). Returns the committed state
    /// (unchanged while frozen). A rect within 2 CSS px of the current crop keeps the generation.
    pub fn update_target(&mut self, rect: RectCss, source: CropSource, now_ms: u64) -> Option<CropState> {
        if self.ended {
            return None;
        }
        self.last_follow_ms = now_ms;
        let Some(crop) = pad_and_clamp(rect, self.viewport, self.padding) else {
            return self.mark_missing(now_ms);
        };
        if self.frozen {
            self.pending = Some((crop, source));
            return self.state;
        }
        Some(self.commit(crop, source))
    }

    fn commit(&mut self, crop: Crop, source: CropSource) -> CropState {
        match self.state {
            Some(mut state) if rect_diff_css(state.rect, crop) <= FOLLOW_HYSTERESIS_CSS && state.source == source => {
                // Same region within hysteresis: keep generation/rect, clear stale.
                state.stale = false;
                self.state = Some(state);
                state
            }
            Some(state) => {
                let next = CropState { rect: crop, generation: state.generation.saturating_add(1).max(1), stale: false, source };
                self.state = Some(next);
                next
            }
            None => {
                let next = CropState { rect: crop, generation: 1, stale: false, source };
                self.state = Some(next);
                next
            }
        }
    }

    /// Target element vanished/failed: keep the last rect and mark stale, never switch region.
    pub fn mark_missing(&mut self, now_ms: u64) -> Option<CropState> {
        self.last_follow_ms = now_ms;
        let mut state = self.state?;
        state.stale = true;
        self.state = Some(state);
        Some(state)
    }

    /// Pointer down: freeze crop updates; input mapping uses the frame already displayed.
    pub fn begin_pointer(&mut self) -> Option<CropState> {
        self.frozen = true;
        self.state
    }

    /// Pointer up: unfreeze and apply the pending target (if any) as a new generation. Input
    /// mapping on the server only switches once the client confirms (acks) the new frame.
    pub fn end_pointer(&mut self) -> Option<CropState> {
        self.frozen = false;
        if let Some((crop, source)) = self.pending.take() {
            return Some(self.commit(crop, source));
        }
        self.state
    }

    /// Pointer cancel: unfreeze and discard the pending target (next follow will re-resolve).
    pub fn cancel_pointer(&mut self) -> Option<CropState> {
        self.frozen = false;
        self.pending = None;
        self.state
    }

    /// Client acked/confirmed a frame generation. Stale clears only on an explicit new target or
    /// a fresh valid target, never merely by acking the stale frame.
    pub fn confirm_frame(&mut self, generation: u64) {
        if generation > self.last_confirm_generation {
            self.last_confirm_generation = generation;
        }
    }

    /// End of lease/challenge: stop producing frames; terminal cleanup.
    pub fn end_stream(&mut self) {
        self.ended = true;
        self.pending = None;
    }
}

/// Visual-only optimistic cursor: drawn locally by the client for immediate feedback and never
/// dispatched to CDP; the server injects only faithful pointer events from the client.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OptimisticCursor {
    client_x: f64,
    client_y: f64,
    visual_only: bool,
}

impl OptimisticCursor {
    pub fn new() -> Self {
        Self { client_x: 0.0, client_y: 0.0, visual_only: true }
    }

    /// Move the visual cursor locally (crop-display coordinates, CSS px).
    pub fn local_move(&mut self, x: f64, y: f64) {
        if x.is_finite() && y.is_finite() {
            self.client_x = x;
            self.client_y = y;
        }
    }

    /// Reconcile toward the server-confirmed frame point.
    pub fn reconcile(&mut self, x: f64, y: f64) {
        self.local_move(x, y);
    }

    pub fn position(&self) -> (f64, f64) {
        (self.client_x, self.client_y)
    }

    /// Always true: the optimistic cursor has no dispatch path.
    pub fn is_visual_only(&self) -> bool {
        self.visual_only
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> RectCss {
        RectCss::new(100.0, 80.0, 200.0, 100.0)
    }

    #[test]
    fn padding_clamps_to_8_24_and_clamps_into_viewport() {
        assert_eq!(clamp_padding(0.0), 8.0);
        assert_eq!(clamp_padding(2.0), 8.0);
        assert_eq!(clamp_padding(12.0), 12.0);
        assert_eq!(clamp_padding(99.0), 24.0);
        assert_eq!(clamp_padding(f64::NAN), PADDING_DEFAULT);
        let padded = pad_and_clamp(rect(), (400.0, 300.0), 99.0).expect("clamped into viewport");
        assert_eq!(padded, Crop { x: 76.0, y: 56.0, width: 248.0, height: 148.0 });
        let padded = pad_and_clamp(rect(), (400.0, 300.0), 1.0).expect("min padding");
        assert_eq!(padded, Crop { x: 92.0, y: 72.0, width: 216.0, height: 116.0 });
        // Near the viewport edge padding never escapes the viewport.
        let edge = pad_and_clamp(RectCss::new(0.0, 0.0, 400.0, 300.0), (400.0, 300.0), 16.0).unwrap();
        assert_eq!(edge, Crop { x: 0.0, y: 0.0, width: 400.0, height: 300.0 });
        // Completely offscreen or invalid: fail closed (None -> stale), never a wrong region.
        assert!(pad_and_clamp(RectCss::new(500.0, 0.0, 10.0, 10.0), (400.0, 300.0), 12.0).is_none());
        assert!(pad_and_clamp(RectCss::new(0.0, 0.0, 0.0, 10.0), (400.0, 300.0), 12.0).is_none());
        assert!(pad_and_clamp(RectCss::new(f64::NAN, 0.0, 10.0, 10.0), (400.0, 300.0), 12.0).is_none());
    }

    #[test]
    fn follow_uses_hysteresis_over_2_css_px_and_clamps_cadence() {
        assert_eq!(clamp_follow_interval_ms(0), 250);
        assert_eq!(clamp_follow_interval_ms(900), 500);
        assert!(!follow_due(0, 249, 250));
        assert!(follow_due(0, 250, 250));
        let mut tracker = CropTracker::new((800.0, 600.0), 12.0);
        let first = tracker.update_target(rect(), CropSource::Detector, 100).expect("first target");
        assert_eq!((first.generation, first.stale), (1, false));
        // 2 CSS px move: hysteresis keeps the same rect/generation.
        let near = tracker.update_target(RectCss::new(102.0, 80.0, 200.0, 100.0), CropSource::Detector, 400).unwrap();
        assert_eq!(near.generation, 1);
        assert_eq!(near.rect, first.rect);
        // >2 CSS px move: new generation/new rect.
        let moved = tracker.update_target(RectCss::new(110.0, 80.0, 200.0, 100.0), CropSource::Dom, 700).unwrap();
        assert_eq!(moved.generation, 2);
        assert_ne!(moved.rect, first.rect);
        assert!(crop_iou(first.rect, moved.rect) > 0.9, "stable crop IoU >= 0.9: {}", crop_iou(first.rect, moved.rect));
        // Missing target keeps last rect and marks stale (never another region).
        let stale = tracker.mark_missing(900).unwrap();
        assert!(stale.stale);
        assert_eq!(stale.rect, moved.rect);
        assert_eq!(stale.generation, 2);
        // A fresh valid target clears stale and moves generation.
        let back = tracker.update_target(rect(), CropSource::Detector, 1000).unwrap();
        assert!(!back.stale);
        assert!(back.generation > 2);
        tracker.end_stream();
        assert!(tracker.update_target(rect(), CropSource::Detector, 1200).is_none());
        assert!(tracker.current().is_some(), "terminal keeps last state for audit metadata only");
    }

    #[test]
    fn freeze_between_pointer_down_and_up_holds_mapping_and_applies_after_up() {
        let mut tracker = CropTracker::new((800.0, 600.0), 12.0);
        let initial = tracker.update_target(rect(), CropSource::Detector, 0).unwrap();
        assert_eq!(initial.generation, 1);
        tracker.begin_pointer();
        assert!(tracker.is_frozen());
        let moved = tracker.update_target(RectCss::new(300.0, 180.0, 200.0, 100.0), CropSource::Detector, 100).unwrap();
        assert_eq!(moved, initial, "frozen mapping never changes mid-gesture");
        let again = tracker.update_target(RectCss::new(320.0, 190.0, 200.0, 100.0), CropSource::Dom, 200).unwrap();
        assert_eq!(again.rect, initial.rect, "later follow samples stay pending");
        let up = tracker.end_pointer().unwrap();
        assert!(!tracker.is_frozen());
        assert_eq!(up.generation, 2, "new generation only applied after pointerup");
        assert_eq!(tracker.current(), Some(up.rect));
        // Cancel discards pending and never commits a new region.
        tracker.begin_pointer();
        let pending = tracker.update_target(rect(), CropSource::Detector, 300).unwrap();
        assert_eq!(pending.generation, 2);
        let cancelled = tracker.cancel_pointer().unwrap();
        assert_eq!(cancelled.generation, 2);
        assert_eq!(cancelled.rect, up.rect);
        // Confirmation tracks acked generation monotonically.
        tracker.confirm_frame(2);
        assert_eq!(tracker.last_confirm_generation(), 2);
        tracker.confirm_frame(1);
        assert_eq!(tracker.last_confirm_generation(), 2);
        tracker.end_stream();
        assert!(tracker.is_ended());
    }

    #[test]
    fn capture_clip_folds_zoom_and_targets_min_dpr_2() {
        let crop = Crop { x: 100.0, y: 50.0, width: 200.0, height: 100.0 };
        // DPR 2, zoom 1.25: clip in DIP, scale=1.25? image scale=min(2,2)=2 px/CSS.
        let clip = capture_clip(crop, (10.0, 20.0), 2.0, 1.25);
        assert_eq!((clip.x, clip.y, clip.width, clip.height), (137.5, 87.5, 250.0, 125.0));
        assert_eq!(clip.scale, 0.8);
        assert_eq!(clip.image_scale, 2.0);
        assert!((clip.output_width(crop) - 400.0).abs() < 1e-9);
        let width = clip.width * clip.scale * clip.device_pixel_ratio;
        assert!((width - 400.0).abs() < 1e-9, "output px = clip.width * scale * dpr: {width}");
        // DPR 3 is capped at 2 image pixels per CSS pixel.
        let capped = capture_clip(crop, (0.0, 0.0), 3.0, 1.0);
        assert_eq!(capped.image_scale, 2.0);
        assert!((capped.width * capped.scale * capped.device_pixel_ratio - 400.0).abs() < 1e-9);
        // DPR 1.5 keeps 1.5 (min(dpr,2)), zoom 2.
        let mixed = capture_clip(crop, (0.0, 0.0), 1.5, 2.0);
        assert_eq!(mixed.image_scale, 1.5);
        assert_eq!((mixed.x, mixed.width), (200.0, 400.0));
        assert!((mixed.width * mixed.scale * mixed.device_pixel_ratio - 300.0).abs() < 1e-9);
        // Invalid values fall back to 1.0.
        let fallback = capture_clip(crop, (0.0, 0.0), 0.0, -2.0);
        assert_eq!((fallback.image_scale, fallback.scale, fallback.page_zoom), (1.0, 1.0, 1.0));
        let params = clip.to_json(70);
        assert_eq!(params["format"], "jpeg");
        assert_eq!(params["quality"], 70);
        assert_eq!(params["clip"]["width"], 250.0);
    }

    #[test]
    fn crop_iou_and_cursor_visual_only() {
        let a = Crop { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let b = Crop { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let shifted = Crop { x: 5.0, y: 0.0, width: 100.0, height: 100.0 };
        let disjoint = Crop { x: 200.0, y: 200.0, width: 10.0, height: 10.0 };
        assert_eq!(crop_iou(a, b), 1.0);
        assert!(crop_iou(a, shifted) >= 0.9);
        assert_eq!(crop_iou(a, disjoint), 0.0);
        let mut cursor = OptimisticCursor::new();
        cursor.local_move(10.0, 20.0);
        assert_eq!(cursor.position(), (10.0, 20.0));
        cursor.reconcile(12.0, 19.0);
        assert_eq!(cursor.position(), (12.0, 19.0));
        assert!(cursor.is_visual_only());
        // No dispatch method exists on the cursor; the server only injects pointer messages.
        let debug = format!("{cursor:?}");
        assert!(debug.contains("visual_only: true"), "{debug}");
    }
}
