//! Coordinate mapping and drag interpolation.
//!
//! The human client displays a crop of the viewport. Client coordinates are relative to that crop
//! display (`0..client_width`, `0..client_height`); the server maps them to page CSS pixels:
//! `css = crop.origin + client / client_size * crop.size`. CDP mouse input takes CSS (device
//! independent) pixels; device pixels are `css * device_pixel_ratio * page_zoom`, used only for
//! frame metadata. Mapping is clamped to the crop so a stray pointer cannot drive outside it.

/// A rectangular region of the viewport, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Crop {
    pub fn viewport(width: f64, height: f64) -> Self {
        Self { x: 0.0, y: 0.0, width, height }
    }
}

/// Everything needed to translate between client, CSS and device coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewMapping {
    pub crop: Crop,
    /// CSS viewport size.
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub device_pixel_ratio: f64,
    pub page_zoom: f64,
    /// Viewport scroll origin in page CSS coordinates (0,0 when at top-left).
    pub page_x: f64,
    pub page_y: f64,
}

impl ViewMapping {
    pub fn new(crop: Crop, viewport_width: f64, viewport_height: f64) -> Self {
        Self { crop, viewport_width, viewport_height, device_pixel_ratio: 1.0, page_zoom: 1.0, page_x: 0.0, page_y: 0.0 }
    }

    pub fn with_dpr(mut self, dpr: f64) -> Self {
        self.device_pixel_ratio = if dpr > 0.0 { dpr } else { 1.0 };
        self
    }

    pub fn with_page_offset(mut self, page_x: f64, page_y: f64) -> Self {
        self.page_x = if page_x.is_finite() { page_x } else { 0.0 };
        self.page_y = if page_y.is_finite() { page_y } else { 0.0 };
        self
    }

    pub fn with_page_zoom(mut self, page_zoom: f64) -> Self {
        self.page_zoom = if page_zoom.is_finite() && page_zoom > 0.0 { page_zoom } else { 1.0 };
        self
    }

    /// Client (crop-display) point → page CSS point, clamped into the crop region.
    pub fn client_to_css(&self, client_x: f64, client_y: f64, client_w: f64, client_h: f64) -> (f64, f64) {
        let (rx, ry) = self.client_ratio(client_x, client_y, client_w, client_h);
        (self.crop.x + rx * self.crop.width, self.crop.y + ry * self.crop.height)
    }

    /// Page CSS point → client (crop-display) point (inverse of `client_to_css`).
    pub fn css_to_client(&self, css_x: f64, css_y: f64, client_w: f64, client_h: f64) -> (f64, f64) {
        let rx = ratio(css_x - self.crop.x, self.crop.width);
        let ry = ratio(css_y - self.crop.y, self.crop.height);
        (rx * client_w.max(1.0), ry * client_h.max(1.0))
    }

    /// Page CSS point → device pixels (frame metadata only).
    pub fn css_to_device(&self, css_x: f64, css_y: f64) -> (f64, f64) {
        let scale = self.device_pixel_ratio.max(0.1) * self.page_zoom.max(0.1);
        (css_x * scale, css_y * scale)
    }

    /// Device pixels → page CSS point.
    pub fn device_to_css(&self, dev_x: f64, dev_y: f64) -> (f64, f64) {
        let scale = self.device_pixel_ratio.max(0.1) * self.page_zoom.max(0.1);
        (dev_x / scale, dev_y / scale)
    }

    fn client_ratio(&self, client_x: f64, client_y: f64, client_w: f64, client_h: f64) -> (f64, f64) {
        (ratio(client_x, client_w), ratio(client_y, client_h))
    }
}

fn ratio(value: f64, size: f64) -> f64 {
    if size <= 0.0 || !value.is_finite() { 0.0 } else { (value / size).clamp(0.0, 1.0) }
}

/// Interpolated points from `from` (exclusive) to `to` (inclusive) with at most `max_step` CSS px
/// between consecutive points. A zero-distance drag yields just the target.
pub fn interpolate_points(from: (f64, f64), to: (f64, f64), max_step: f64) -> Vec<(f64, f64)> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let dist = dx.hypot(dy);
    if dist < f64::EPSILON {
        return vec![to];
    }
    let step = if max_step > 0.0 { max_step } else { 12.0 };
    let steps = ((dist / step).ceil() as usize).clamp(1, 256);
    (1..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            (from.0 + dx * t, from.1 + dy * t)
        })
        .collect()
}

/// Pointer-move coalescing: emit at most one move per `interval_ms`. Moves arriving sooner are
/// deferred (the caller keeps the latest point and emits it when the interval elapses).
pub fn should_emit_move(last_emit_ms: u64, now_ms: u64, interval_ms: u64) -> bool {
    now_ms.saturating_sub(last_emit_ms) >= interval_ms
}

/// One interpolation step from `from` toward `to`, at most `max_step` CSS px. Returns `to` when
/// already within a step, so a pump walking this repeatedly always terminates exactly on target.
pub fn step_point(from: (f64, f64), to: (f64, f64), max_step: f64) -> (f64, f64) {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let dist = dx.hypot(dy);
    if dist <= max_step.max(f64::EPSILON) {
        return to;
    }
    let t = max_step / dist;
    (from.0 + dx * t, from.1 + dy * t)
}

/// Minimal frame forwarder with an ack window: drop-not-block backpressure. Frames beyond the
/// window past the last acked sequence are dropped (the hub keeps only the latest anyway).
#[derive(Debug, Clone)]
pub struct AckWindow {
    last_acked: u64,
    window: u64,
}

impl AckWindow {
    pub fn new(window: u64) -> Self {
        Self { last_acked: 0, window: window.max(1) }
    }
    pub fn on_ack(&mut self, seq: u64) {
        if seq > self.last_acked {
            self.last_acked = seq;
        }
    }
    pub fn should_forward(&self, seq: u64) -> bool {
        seq.saturating_sub(self.last_acked) <= self.window
    }
    pub fn last_acked(&self) -> u64 {
        self.last_acked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_mapping_and_clamping() {
        let m = ViewMapping::new(Crop { x: 100.0, y: 50.0, width: 400.0, height: 200.0 }, 1280.0, 720.0);
        assert_eq!(m.client_to_css(0.0, 0.0, 400.0, 200.0), (100.0, 50.0));
        assert_eq!(m.client_to_css(400.0, 200.0, 400.0, 200.0), (500.0, 250.0));
        assert_eq!(m.client_to_css(200.0, 100.0, 400.0, 200.0), (300.0, 150.0));
        // Outside the display clamps into the crop, never outside it.
        assert_eq!(m.client_to_css(-50.0, 9999.0, 400.0, 200.0), (100.0, 250.0));
        // A differently-sized display of the same crop maps coherently.
        assert_eq!(m.client_to_css(100.0, 50.0, 200.0, 100.0), (300.0, 150.0));
        let back = m.css_to_client(300.0, 150.0, 400.0, 200.0);
        assert_eq!(back, (200.0, 100.0));
    }

    #[test]
    fn dpr_roundtrip() {
        let m = ViewMapping::new(Crop::viewport(1280.0, 720.0), 1280.0, 720.0).with_dpr(2.0);
        let dev = m.css_to_device(100.0, 50.0);
        assert_eq!(dev, (200.0, 100.0));
        assert_eq!(m.device_to_css(dev.0, dev.1), (100.0, 50.0));
    }

    #[test]
    fn interpolation_steps_are_bounded_and_reach_target() {
        let pts = interpolate_points((0.0, 0.0), (120.0, 0.0), 12.0);
        assert_eq!(pts.len(), 10);
        assert_eq!(*pts.last().unwrap(), (120.0, 0.0));
        for w in pts.windows(2) {
            assert!((w[1].0 - w[0].0).abs() <= 12.0);
        }
        assert_eq!(interpolate_points((5.0, 5.0), (5.0, 5.0), 12.0), vec![(5.0, 5.0)]);
        let diag = interpolate_points((0.0, 0.0), (30.0, 40.0), 12.0);
        assert_eq!(*diag.last().unwrap(), (30.0, 40.0));
        assert!(diag.len() >= 5);
    }

    #[test]
    fn coalescing_interval() {
        assert!(should_emit_move(0, 12, 12));
        assert!(!should_emit_move(0, 11, 12));
        assert!(!should_emit_move(100, 16, 12));
        assert!(should_emit_move(100, 112, 12));
    }

    #[test]
    fn step_toward_target_is_bounded_and_reaches_it() {
        let mut point = (0.0, 0.0);
        let target = (100.0, 50.0);
        let mut steps = 0;
        while point != target {
            let next = step_point(point, target, 16.0);
            assert!((next.0 - point.0).hypot(next.1 - point.1) <= 16.0 + 1e-9);
            point = next;
            steps += 1;
            assert!(steps < 100, "must converge");
        }
        assert!(steps >= 7);
        // Already at target / within one step: exact target, never overshoot.
        assert_eq!(step_point(target, target, 16.0), target);
        assert_eq!(step_point((95.0, 50.0), target, 16.0), target);
    }

    #[test]
    fn ack_window_drops_beyond_window() {
        let mut w = AckWindow::new(4);
        assert!(w.should_forward(1));
        assert!(w.should_forward(4));
        assert!(!w.should_forward(5));
        w.on_ack(3);
        assert!(w.should_forward(7));
        assert!(!w.should_forward(8));
        w.on_ack(2);
        assert_eq!(w.last_acked(), 3, "stale ack does not rewind");
    }
}
