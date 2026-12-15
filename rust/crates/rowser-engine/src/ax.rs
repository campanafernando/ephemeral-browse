//! The accessibility-tree snapshot at the engine boundary.
//!
//! The raw tree is the one a driver returns for `Accessibility.getFullAXTree`; this module
//! filters it into a closed [`AxSnapshot`]. A node's `value` is **never read**: only role,
//! name, ignored, backend id, structure and state properties decide what is kept, so text a
//! user typed into a field cannot leak through the snapshot.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::{EngineError, EngineResult};

/// Hard cap on the raw AX nodes one snapshot accepts, before any filtering. Matches the relay's
/// perception budget: a huge page fails closed instead of being materialized.
pub const MAX_AX_NODES: usize = 20_000;
/// Hard cap on the projected bytes of the kept nodes, checked before serializing.
pub const MAX_AX_BYTES: usize = 2_000_000;
/// Most characters kept of an accessible name (a prefix, never emptied).
pub const MAX_AX_NAME_CHARS: usize = 100;
/// Most kept nodes one caller may ask for.
pub const MAX_AX_ITEMS: usize = 1_000;

/// How much of the tree a caller wants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxOptions {
    /// Keep only actionable roles.
    pub interactive: bool,
    /// Most nodes to keep (clamped to `1..=MAX_AX_ITEMS`).
    pub max_nodes: usize,
}

impl Default for AxOptions {
    fn default() -> Self {
        Self { interactive: false, max_nodes: 200 }
    }
}

impl AxOptions {
    pub fn new(interactive: bool, max_nodes: usize) -> Self {
        Self { interactive, max_nodes: max_nodes.clamp(1, MAX_AX_ITEMS) }
    }
}

/// One kept node. There is deliberately no `value` field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxNode {
    /// Stable `eN` reference within this snapshot.
    pub reference: String,
    pub backend_node_id: Option<i64>,
    pub role: String,
    pub name: String,
    pub state: Vec<String>,
}

/// The filtered tree plus whether a budget cut it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxSnapshot {
    pub nodes: Vec<AxNode>,
    pub truncated: bool,
}

const AX_STATE_FLAGS: &[&str] = &["disabled", "checked", "focused", "expanded", "required", "readonly", "selected", "pressed"];
const AX_INTERACTIVE_ROLES: &[&str] = &[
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

fn ax_text(node: &Value, key: &str) -> String {
    node.get(key).and_then(|value| value.get("value")).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Whether one AX property is on (`true`, or the string "true": Chrome sends booleans, some
/// drivers strings).
fn ax_property_on(node: &Value, name: &str) -> bool {
    node.get("properties").and_then(Value::as_array).is_some_and(|properties| {
        properties.iter().any(|property| {
            property.get("name").and_then(Value::as_str) == Some(name) && {
                let value = property.get("value").and_then(|value| value.get("value"));
                matches!(value, Some(Value::Bool(true))) || value.and_then(Value::as_str).is_some_and(|text| text.eq_ignore_ascii_case("true"))
            }
        })
    })
}

fn ax_state(node: &Value) -> Vec<String> {
    AX_STATE_FLAGS.iter().filter(|flag| ax_property_on(node, flag)).map(|flag| (*flag).to_string()).collect()
}

/// Chrome sends AX node ids and `childIds` as strings; tests may use numbers. Parse either.
fn ax_id(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

/// Indexes of text nodes (`StaticText`/`InlineTextBox`) descending from a value-bearing role.
/// Chrome mirrors an input's value into such descendants, so keeping them would leak field
/// values through their names.
fn ax_value_text_nodes(nodes: &[Value]) -> HashSet<usize> {
    const VALUE_ROLES: &[&str] = &["textbox", "searchbox", "combobox", "spinbutton", "slider"];
    let index_of: HashMap<i64, usize> = nodes.iter().enumerate().filter_map(|(index, node)| node.get("nodeId").and_then(ax_id).map(|id| (id, index))).collect();
    let roles: Vec<String> = nodes.iter().map(|node| ax_text(node, "role").to_ascii_lowercase()).collect();
    let mut hidden = HashSet::new();
    let mut stack: Vec<(usize, bool)> =
        nodes.iter().enumerate().filter(|(index, _)| VALUE_ROLES.contains(&roles[*index].as_str())).map(|(index, _)| (index, false)).collect();
    let mut seen = HashSet::new();
    while let Some((index, inside)) = stack.pop() {
        if inside && matches!(roles[index].as_str(), "statictext" | "inlinetextbox") {
            hidden.insert(index);
        }
        if !seen.insert((index, inside)) {
            continue;
        }
        if let Some(children) = nodes[index].get("childIds").and_then(Value::as_array) {
            for child in children.iter().filter_map(ax_id).filter_map(|id| index_of.get(&id).copied()) {
                stack.push((child, true));
            }
        }
    }
    hidden
}

/// The name a snapshot reports: at most [`MAX_AX_NAME_CHARS`] characters.
pub fn normalize_ax_name(name: &str) -> String {
    name.chars().take(MAX_AX_NAME_CHARS).collect()
}

/// The projected serialized size of one kept node; used to enforce [`MAX_AX_BYTES`] before
/// anything is serialized.
fn projected_bytes(node: &AxNode) -> usize {
    let state: usize = node.state.iter().map(|flag| flag.len() + 3).sum();
    32 + node.reference.len() + node.role.len() + node.name.len() + state
}

/// Filters a raw AX tree into a closed snapshot.
///
/// Kept: focused nodes, actionable nodes with a backend id, and every non-ignored node that is
/// not text mirroring a field's value. `interactive` narrows to actionable roles. Budgets:
/// [`MAX_AX_NODES`] raw (fails closed), `options.max_nodes` kept (truncates), [`MAX_AX_BYTES`]
/// projected (fails closed).
pub fn snapshot_from_raw(nodes: &[Value], options: &AxOptions) -> EngineResult<AxSnapshot> {
    if nodes.len() > MAX_AX_NODES {
        return Err(EngineError::ResourceExhausted { what: "AX nodes", limit: MAX_AX_NODES });
    }
    let max_items = options.max_nodes.clamp(1, MAX_AX_ITEMS);
    let value_text = ax_value_text_nodes(nodes);
    let mut kept = Vec::new();
    let mut projected = 0usize;
    let mut truncated = false;
    for (index, node) in nodes.iter().enumerate() {
        let role = ax_text(node, "role");
        let name = normalize_ax_name(&ax_text(node, "name"));
        let focused = ax_property_on(node, "focused");
        let ignored = node.get("ignored").and_then(Value::as_bool) == Some(true);
        let backend_node_id = node.get("backendDOMNodeId").and_then(Value::as_i64);
        let actionable = AX_INTERACTIVE_ROLES.contains(&role.as_str()) && backend_node_id.is_some();
        if !(focused || actionable || (!ignored && !value_text.contains(&index))) {
            continue;
        }
        if options.interactive && !AX_INTERACTIVE_ROLES.contains(&role.as_str()) {
            continue;
        }
        if kept.len() >= max_items {
            truncated = true;
            break;
        }
        let candidate = AxNode { reference: format!("e{}", kept.len() + 1), backend_node_id, role, name, state: ax_state(node) };
        projected = projected.saturating_add(projected_bytes(&candidate));
        if projected > MAX_AX_BYTES {
            return Err(EngineError::ResourceExhausted { what: "AX snapshot bytes", limit: MAX_AX_BYTES });
        }
        kept.push(candidate);
    }
    Ok(AxSnapshot { nodes: kept, truncated })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn raw(role: &str, name: &str) -> Value {
        json!({ "role": { "value": role }, "name": { "value": name } })
    }

    #[test]
    fn a_field_value_never_reaches_the_snapshot() {
        let nodes = vec![
            raw("RootWebArea", "Fixture"),
            json!({
                "nodeId": 2,
                "role": { "value": "textbox" },
                "name": { "value": "password" },
                "value": { "value": "CANARY-VALUE" },
                "backendDOMNodeId": 7,
                "childIds": ["3"],
            }),
            json!({
                "nodeId": 3,
                "role": { "value": "StaticText" },
                "name": { "value": "CANARY-VALUE" },
                "childIds": [],
            }),
        ];
        let snapshot = snapshot_from_raw(&nodes, &AxOptions::default()).expect("a small tree");
        let rendered = serde_json::to_string(&snapshot.nodes).expect("serializable");
        assert!(!rendered.contains("CANARY-VALUE"), "the value leaked: {rendered}");
        assert!(snapshot.nodes.iter().any(|node| node.role == "textbox"), "the field itself is kept");
    }

    #[test]
    fn value_mirroring_text_under_a_field_is_dropped_but_focus_survives() {
        let nodes = vec![
            json!({ "nodeId": 1, "role": { "value": "textbox" }, "name": { "value": "user" }, "childIds": ["2"] }),
            json!({ "nodeId": 2, "role": { "value": "StaticText" }, "name": { "value": "typed" } }),
            json!({ "nodeId": 3, "role": { "value": "StaticText" }, "name": { "value": "focused text" },
                    "properties": [{ "name": "focused", "value": { "value": true } }] }),
        ];
        let snapshot = snapshot_from_raw(&nodes, &AxOptions::default()).expect("a small tree");
        let names: Vec<&str> = snapshot.nodes.iter().map(|node| node.name.as_str()).collect();
        assert!(!names.contains(&"typed"), "value-mirroring text is dropped: {names:?}");
        assert!(names.contains(&"focused text"), "a focused node is always kept: {names:?}");
    }

    #[test]
    fn ignored_nodes_are_dropped_and_actionable_ones_with_an_id_survive() {
        let nodes = vec![
            json!({ "ignored": true, "role": { "value": "generic" }, "name": { "value": "gone" } }),
            json!({ "ignored": true, "role": { "value": "button" }, "name": { "value": "keep" }, "backendDOMNodeId": 9 }),
        ];
        let snapshot = snapshot_from_raw(&nodes, &AxOptions::default()).expect("a small tree");
        assert_eq!(snapshot.nodes.len(), 1);
        assert_eq!(snapshot.nodes[0].name, "keep");
    }

    #[test]
    fn budgets_truncate_and_fail_closed() {
        let nodes: Vec<Value> = (0..5).map(|index| raw("button", &format!("b{index}"))).collect();
        let snapshot = snapshot_from_raw(&nodes, &AxOptions::new(false, 2)).expect("under the caps");
        assert_eq!(snapshot.nodes.len(), 2);
        assert!(snapshot.truncated);

        let oversized: Vec<Value> = (0..=MAX_AX_NODES).map(|index| raw("button", &format!("b{index}"))).collect();
        match snapshot_from_raw(&oversized, &AxOptions::default()) {
            Err(EngineError::ResourceExhausted { what, limit }) => {
                assert_eq!(what, "AX nodes");
                assert_eq!(limit, MAX_AX_NODES);
            }
            other => panic!("expected the node cap to fail closed, got {other:?}"),
        }
    }

    #[test]
    fn names_are_capped_and_interactive_filters_roles() {
        let long = "n".repeat(MAX_AX_NAME_CHARS + 20);
        let nodes = vec![
            json!({ "role": { "value": "heading" }, "name": { "value": long } }),
            json!({ "role": { "value": "button" }, "name": { "value": "press" }, "backendDOMNodeId": 3 }),
        ];
        let snapshot = snapshot_from_raw(&nodes, &AxOptions::new(true, 200)).expect("a small tree");
        assert_eq!(snapshot.nodes.len(), 1);
        assert_eq!(snapshot.nodes[0].role, "button");

        let all = snapshot_from_raw(&nodes, &AxOptions::default()).expect("a small tree");
        assert_eq!(all.nodes[0].name.chars().count(), MAX_AX_NAME_CHARS);
    }
}
