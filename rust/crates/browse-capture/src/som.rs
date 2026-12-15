//! Set-of-Mark (SoM) for screenshots, on demand only (`screenshot som: true`): the visible interactive elements of
//! the viewport are numbered on the PNG and returned as a number → backendNodeId/role/name/bounds map. It is a
//! perception aid, never the primary one (`snapshot`/`ax_snapshot` stay that), it adds nothing to the page, and it
//! only runs after the B10 password-reveal guard in `screenshot.rs`. Only the AX `name` is ever read: a field's
//! `value` (and its value-bearing text descendants) never reach the map.

use std::collections::HashSet;

use browse_core::{TabDriver, Viewport};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::labels;
use crate::pixeldiff::Rgba;

/// Most numbers drawn on one image: keeps the map readable and the tags from covering the page.
pub(crate) const MAX_NUMBERS: usize = 80;
/// Longest accessible name kept in the map.
pub(crate) const MAX_NAME_CHARS: usize = 80;

/// The interactive roles worth marking (same set as `ax_snapshot`'s `interactive` filter).
const INTERACTIVE_ROLES: &[&str] = &[
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "option",
];

/// Viewport CSS pixels, as from `getBoundingClientRect`: click at the center to hit the element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One mark: the number drawn on the image and what it stands for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Node {
    pub n: u32,
    pub backend_node_id: i64,
    pub role: String,
    pub name: String,
    pub bounds: Bounds,
}

/// An AX node worth bounding: interactive, visible, with a backend id.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    pub backend_node_id: i64,
    pub role: String,
    pub name: String,
}

fn ax_text(node: &Value, key: &str) -> String {
    node.get(key).and_then(|value| value.get("value")).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Keeps the interactive, non-ignored AX nodes with a backend id, deduplicated by id. Only `role` and `name` are
/// read; `value` and `valueText` are never touched, so a field's value cannot reach the map.
pub(crate) fn candidates(nodes: &[Value]) -> Vec<Candidate> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for node in nodes {
        if node.get("ignored").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let role = ax_text(node, "role").to_ascii_lowercase();
        if !INTERACTIVE_ROLES.contains(&role.as_str()) {
            continue;
        }
        let Some(backend_node_id) = node.get("backendDOMNodeId").and_then(Value::as_i64) else { continue };
        if !seen.insert(backend_node_id) {
            continue;
        }
        let name = ax_text(node, "name").chars().take(MAX_NAME_CHARS).collect();
        out.push(Candidate { backend_node_id, role, name });
    }
    out
}

/// A quad (x0, y0, x1, y1, ...) as its axis-aligned box.
fn bounds_from_quad(quad: &[Value]) -> Option<Bounds> {
    let numbers: Vec<f64> = quad.iter().filter_map(Value::as_f64).collect();
    if numbers.len() < 8 {
        return None;
    }
    let xs = numbers.iter().step_by(2);
    let ys = numbers.iter().skip(1).step_by(2);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in xs.zip(ys) {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    (x0.is_finite() && y0.is_finite() && x1 > x0 && y1 > y0).then_some(Bounds { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
}

/// The element's box in viewport CSS pixels. `DOM.getBoxModel` already answers in viewport coordinates;
/// `DOM.getContentQuads` answers in document coordinates, so the scroll offset is subtracted there.
async fn viewport_bounds(driver: &dyn TabDriver, backend_node_id: i64, viewport: &Viewport) -> Option<Bounds> {
    if let Ok(result) = driver.protocol_send("DOM.getBoxModel", json!({ "backendNodeId": backend_node_id })).await {
        let quad = result.pointer("/model/border").and_then(Value::as_array).or_else(|| result.pointer("/model/content").and_then(Value::as_array));
        if let Some(bounds) = quad.and_then(|quad| bounds_from_quad(quad)) {
            return Some(bounds);
        }
    }
    let result = driver.protocol_send("DOM.getContentQuads", json!({ "backendNodeId": backend_node_id })).await.ok()?;
    let quad = result.get("quads").and_then(Value::as_array)?.first()?.as_array()?;
    let bounds = bounds_from_quad(quad)?;
    Some(Bounds { x: bounds.x - viewport.page_x, y: bounds.y - viewport.page_y, ..bounds })
}

/// Clips a box to the viewport; `None` when nothing meaningful is visible.
fn clip_to_viewport(bounds: &Bounds, viewport: &Viewport) -> Option<Bounds> {
    let left = bounds.x.max(0.0);
    let top = bounds.y.max(0.0);
    let right = (bounds.x + bounds.width).min(viewport.width);
    let bottom = (bounds.y + bounds.height).min(viewport.height);
    (right - left > 1.0 && bottom - top > 1.0).then_some(Bounds { x: left, y: top, width: right - left, height: bottom - top })
}

/// Keeps the boxes visible in the viewport, orders them by reading position (top, left, backend id) and numbers
/// them 1..N with N ≤ `cap`.
pub(crate) fn assemble(found: Vec<(Candidate, Bounds)>, viewport: &Viewport, cap: usize) -> Vec<Node> {
    let mut visible: Vec<(Candidate, Bounds)> =
        found.into_iter().filter_map(|(candidate, bounds)| clip_to_viewport(&bounds, viewport).map(|clipped| (candidate, clipped))).collect();
    visible.sort_by(|(a, ab), (b, bb)| ab.y.total_cmp(&bb.y).then(ab.x.total_cmp(&bb.x)).then(a.backend_node_id.cmp(&b.backend_node_id)));
    visible.truncate(cap);
    visible
        .into_iter()
        .enumerate()
        .map(|(index, (candidate, bounds))| Node {
            n: index as u32 + 1,
            backend_node_id: candidate.backend_node_id,
            role: candidate.role,
            name: candidate.name,
            bounds,
        })
        .collect()
}

/// Reads the AX tree through the tab's driver and marks the interactive elements visible in the viewport.
pub(crate) async fn collect(driver: &dyn TabDriver, viewport: &Viewport) -> anyhow::Result<Vec<Node>> {
    let tree = driver
        .protocol_send("Accessibility.getFullAXTree", json!({}))
        .await
        .map_err(|error| anyhow::anyhow!("couldn't read the accessibility tree through this tab's driver: {error}"))?;
    let Some(nodes) = tree.get("nodes").and_then(Value::as_array) else {
        anyhow::bail!("the browser answered Accessibility.getFullAXTree without a nodes list");
    };
    let mut found = Vec::new();
    for candidate in candidates(nodes) {
        if let Some(bounds) = viewport_bounds(driver, candidate.backend_node_id, viewport).await {
            found.push((candidate, bounds));
        }
    }
    Ok(assemble(found, viewport, MAX_NUMBERS))
}

/// Draws each number in a tag at its element's top-left corner, scaled to image pixels per CSS pixel (the same
/// glyphs and tag as `labels`). Nothing is added to the page.
pub(crate) fn draw(image: &mut Rgba, nodes: &[Node], scale: f64) {
    let marks: Vec<labels::Label> = nodes
        .iter()
        .map(|node| labels::Label {
            label: node.n,
            role: node.role.clone(),
            text: node.name.clone(),
            context: None,
            selector: String::new(),
            rect: [node.bounds.x, node.bounds.y, node.bounds.width, node.bounds.height],
        })
        .collect();
    labels::draw(image, &marks, scale);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport(width: f64, height: f64) -> Viewport {
        Viewport {
            page_x: 0.0,
            page_y: 0.0,
            width,
            height,
            layout_width: Some(width),
            layout_height: Some(height),
            content_width: width,
            content_height: height,
            device_pixel_ratio: 1.0,
            page_zoom: 1.0,
        }
    }

    fn ax_node(role: &str, name: &str, backend: i64) -> Value {
        json!({
            "role": { "value": role },
            "name": { "value": name },
            "backendDOMNodeId": backend,
        })
    }

    fn candidate(id: i64) -> Candidate {
        Candidate { backend_node_id: id, role: "button".into(), name: format!("b{id}") }
    }

    #[test]
    fn candidates_keep_only_interactive_non_ignored_unique_nodes() {
        let nodes = vec![
            ax_node("button", "Save", 1),
            json!({ "role": { "value": "button" }, "name": { "value": "gone" }, "ignored": true, "backendDOMNodeId": 2 }),
            ax_node("paragraph", "text", 3),
            json!({ "role": { "value": "link" }, "name": { "value": "no backend" } }),
            ax_node("link", "Open", 4),
            ax_node("button", "Save again", 1),
        ];
        let kept = candidates(&nodes);
        assert_eq!(kept.iter().map(|c| c.backend_node_id).collect::<Vec<_>>(), vec![1, 4]);
        assert_eq!((kept[0].role.as_str(), kept[0].name.as_str()), ("button", "Save"));
        assert_eq!(kept[1].name, "Open");
    }

    #[test]
    fn candidate_names_are_truncated_and_values_are_never_read() {
        const CANARY: &str = "AX-CANARY-value-must-not-leak";
        let long = "x".repeat(MAX_NAME_CHARS + 50);
        let nodes = vec![json!({
            "role": { "value": "textbox" },
            "name": { "value": long },
            "value": { "value": CANARY },
            "valueText": CANARY,
            "backendDOMNodeId": 9,
        })];
        let kept = candidates(&nodes);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].name.chars().count(), MAX_NAME_CHARS);
        let node = assemble(vec![(kept[0].clone(), Bounds { x: 0.0, y: 0.0, width: 10.0, height: 10.0 })], &viewport(100.0, 100.0), 80);
        let serialized = serde_json::to_string(&node).unwrap();
        assert!(!serialized.contains(CANARY), "{serialized}");
        assert!(!serialized.contains("value"), "{serialized}");
    }

    #[test]
    fn assemble_clips_to_the_viewport_numbers_stably_and_caps() {
        let vp = viewport(100.0, 100.0);
        let found = vec![
            (candidate(3), Bounds { x: 50.0, y: 40.0, width: 20.0, height: 10.0 }),
            (candidate(1), Bounds { x: 90.0, y: 5.0, width: 30.0, height: 10.0 }),
            (candidate(2), Bounds { x: 10.0, y: 10.0, width: 20.0, height: 10.0 }),
            // Fully outside: dropped.
            (candidate(4), Bounds { x: 200.0, y: 200.0, width: 10.0, height: 10.0 }),
            // Above the viewport: dropped.
            (candidate(5), Bounds { x: 10.0, y: -50.0, width: 10.0, height: 10.0 }),
        ];
        let nodes = assemble(found, &vp, 80);
        assert_eq!(nodes.iter().map(|n| n.n).collect::<Vec<_>>(), vec![1, 2, 3]);
        // Reading order sorts by top edge first: (90, 5) before (10, 10) before (50, 40).
        assert_eq!(nodes.iter().map(|n| n.backend_node_id).collect::<Vec<_>>(), vec![1, 2, 3]);
        // The node reaching past the right edge is clipped to the viewport.
        assert_eq!(nodes[0].bounds, Bounds { x: 90.0, y: 5.0, width: 10.0, height: 10.0 });
        let capped = assemble(
            vec![(candidate(1), Bounds { x: 0.0, y: 0.0, width: 10.0, height: 10.0 }), (candidate(2), Bounds { x: 20.0, y: 20.0, width: 10.0, height: 10.0 })],
            &vp,
            1,
        );
        assert_eq!(capped.len(), 1);
        assert_eq!(capped[0].n, 1);
    }

    #[test]
    fn bounds_from_quad_takes_the_axis_aligned_box() {
        let quad = json!([10.0, 20.0, 30.0, 20.0, 30.0, 50.0, 10.0, 50.0]);
        assert_eq!(bounds_from_quad(quad.as_array().unwrap()), Some(Bounds { x: 10.0, y: 20.0, width: 20.0, height: 30.0 }));
        assert_eq!(bounds_from_quad(json!([1.0, 2.0]).as_array().unwrap()), None);
    }

    #[test]
    fn draw_changes_the_tag_region_and_leaves_the_rest() {
        let mut image = Rgba { width: 120, height: 80, data: vec![0; 120 * 80 * 4] };
        let nodes =
            vec![Node { n: 7, backend_node_id: 1, role: "button".into(), name: "Save".into(), bounds: Bounds { x: 20.0, y: 30.0, width: 40.0, height: 20.0 } }];
        draw(&mut image, &nodes, 1.0);
        let pixel = |x: usize, y: usize| {
            let offset = (y * 120 + x) * 4;
            [image.data[offset], image.data[offset + 1], image.data[offset + 2]]
        };
        // The tag sits just above the element's top-left corner.
        let tag = (12..30).flat_map(|y| (20..32).map(move |x| (x, y))).any(|(x, y)| pixel(x, y) != [0, 0, 0]);
        assert!(tag, "no tag pixels drawn above the element");
        assert_eq!(pixel(100, 70), [0, 0, 0], "outside the tag nothing changed");
    }
}
