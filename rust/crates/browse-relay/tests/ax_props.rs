//! Property tests for the generic AX pruning ([`prune_ax_nodes`]) and the name normalization, deterministic and
//! dependency-free: a small LCG drives hundreds of random trees over the P3-02 invariants (focus and actionable
//! nodes survive, kept nodes preserve role/name, names truncate to 100 chars without emptying, values never
//! influence or enter the result, unicode/empty fields never panic).

use browse_relay::rowse::{normalize_ax_name, prune_ax_nodes};
use serde_json::{Value, json};

/// Actionable roles: duplicated from the relay's private list on purpose, so a silent change there fails here.
const INTERACTIVE: &[&str] = &[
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

/// Deterministic 64-bit LCG (the Numerical Recipes constants): the same seed always builds the same trees.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

const ROLES: &[&str] =
    &["button", "link", "textbox", "searchbox", "combobox", "generic", "StaticText", "InlineTextBox", "heading", "slider", "", "日本語", "role with spaces"];
const NAMES: &[&str] = &["", "Save", "Salvar arquivo", "日本語のラベル", "x\"y\\z", "🙂 emoji", "\u{0}control"];

fn random_name(rng: &mut Lcg) -> String {
    match rng.below(10) {
        0 => "n".repeat(101 + rng.below(200) as usize),
        1 => "é".repeat(100),
        _ => (*rng.pick(NAMES)).to_string(),
    }
}

fn random_nodes(rng: &mut Lcg) -> Vec<Value> {
    let count = 1 + rng.below(40) as usize;
    let mut nodes: Vec<Value> = (0..count)
        .map(|index| {
            let mut node = json!({
                "nodeId": index + 1,
                "role": { "value": rng.pick(ROLES) },
                "name": { "value": random_name(rng) },
                "value": { "value": format!("VALUE-CANARY-{index}") },
            });
            if rng.chance(40) {
                node["ignored"] = json!(true);
            }
            if rng.chance(50) {
                node["backendDOMNodeId"] = json!(100 + index as i64);
            }
            if rng.chance(15) {
                node["properties"] = json!([{ "name": "focused", "value": { "value": true } }]);
            }
            node
        })
        .collect();
    // Random parent/child edges, so value-mirroring text can end up under a value-bearing role.
    for node in &mut nodes {
        let children: Vec<usize> = (0..count).filter(|_| rng.chance(12)).collect();
        if !children.is_empty() {
            node["childIds"] = json!(children.iter().map(|child| child + 1).collect::<Vec<_>>());
        }
    }
    nodes
}

fn focused(node: &Value) -> bool {
    node.get("properties")
        .and_then(Value::as_array)
        .is_some_and(|properties| properties.iter().any(|property| property["name"] == "focused" && property["value"]["value"] == true))
}

/// The invariants every pruning decision must hold for one tree.
fn check(nodes: &[Value]) {
    let pruned = prune_ax_nodes(nodes);
    assert_eq!(pruned.len(), nodes.len(), "one decision per node");
    let shown = format!("{pruned:?}");
    assert!(!shown.contains("VALUE-CANARY"), "a node value must never enter the result: {shown}");
    for (index, node) in nodes.iter().enumerate() {
        let prune = &pruned[index];
        let role = node["role"]["value"].as_str().unwrap_or_default();
        let name = node["name"]["value"].as_str().unwrap_or_default();
        if focused(node) {
            assert!(prune.keep, "a focused node is never pruned (index {index}): {node}");
        }
        if INTERACTIVE.contains(&role) && node.get("backendDOMNodeId").is_some() {
            assert!(prune.keep, "an actionable node with a backend id is never pruned (index {index}): {node}");
        }
        if prune.keep {
            assert_eq!(prune.role, role, "a kept node preserves its role: {node}");
            assert_eq!(prune.name, normalize_ax_name(name), "a kept node keeps its normalized name: {node}");
        }
        assert!(prune.name.chars().count() <= 100, "names are truncated to 100 chars: {prune:?}");
        assert_eq!(prune.name.is_empty(), name.is_empty(), "a non-empty name is never emptied: {node} -> {prune:?}");
        assert!(name.starts_with(prune.name.as_str()), "the reported name is a prefix: {node} -> {prune:?}");
    }
    // The value field is data the pruning never reads: the same tree without values decides the same.
    let stripped: Vec<Value> = nodes
        .iter()
        .map(|node| {
            let mut node = node.clone();
            if let Some(object) = node.as_object_mut() {
                object.remove("value");
            }
            node
        })
        .collect();
    assert_eq!(pruned, prune_ax_nodes(&stripped), "node values must not influence pruning");
}

#[test]
fn ax_prune_proptest_invariants() {
    for seed in 0u64..300 {
        let mut rng = Lcg(seed);
        let nodes = random_nodes(&mut rng);
        check(&nodes);
    }
}

#[test]
fn ax_prune_edge_cases() {
    // Focus wins over `ignored` and over the value-text heuristic.
    let focused_ignored = json!([{ "nodeId": 1, "ignored": true, "role": { "value": "generic" }, "name": { "value": "Focus" },
        "properties": [{ "name": "focused", "value": { "value": true } }] }]);
    assert!(prune_ax_nodes(focused_ignored.as_array().map(Vec::as_slice).unwrap_or_default())[0].keep);

    // Ignored, unfocused, non-actionable: pruned.
    let ignored = json!([{ "nodeId": 1, "ignored": true, "role": { "value": "generic" }, "name": { "value": "Gone" } }]);
    assert!(!prune_ax_nodes(ignored.as_array().map(Vec::as_slice).unwrap_or_default())[0].keep);

    // Value-mirroring text under a textbox is pruned; the field itself stays.
    let value_text = json!([
        { "nodeId": 1, "role": { "value": "textbox" }, "name": { "value": "Field" }, "childIds": [2] },
        { "nodeId": 2, "role": { "value": "StaticText" }, "name": { "value": "typed-value" } },
    ]);
    let pruned = prune_ax_nodes(value_text.as_array().map(Vec::as_slice).unwrap_or_default());
    assert!(pruned[0].keep && !pruned[1].keep, "{pruned:?}");

    // A focused value-mirroring text node survives the generic pruning.
    let focused_text = json!([
        { "nodeId": 1, "role": { "value": "textbox" }, "name": { "value": "Field" }, "childIds": [2] },
        { "nodeId": 2, "role": { "value": "StaticText" }, "name": { "value": "typed-value" },
          "properties": [{ "name": "focused", "value": { "value": true } }] },
    ]);
    assert!(prune_ax_nodes(focused_text.as_array().map(Vec::as_slice).unwrap_or_default())[1].keep);

    // An actionable node with a backend id survives, even ignored.
    let actionable = json!([{ "nodeId": 1, "ignored": true, "role": { "value": "button" }, "name": { "value": "Go" }, "backendDOMNodeId": 5 }]);
    assert!(prune_ax_nodes(actionable.as_array().map(Vec::as_slice).unwrap_or_default())[0].keep);

    // Empty and unicode fields never panic; long names truncate to exactly 100 chars.
    let odd = json!([{ "nodeId": 1, "role": { "value": "" }, "name": { "value": "" } },
        { "nodeId": 2, "role": { "value": "日本語" }, "name": { "value": "🙂".repeat(150) } }]);
    let pruned = prune_ax_nodes(odd.as_array().map(Vec::as_slice).unwrap_or_default());
    assert_eq!(pruned[1].name.chars().count(), 100, "{pruned:?}");
    assert_eq!(normalize_ax_name(""), "");
}
