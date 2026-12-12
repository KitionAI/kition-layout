//! An agent working through the person's open editor meets the layout's agent face, as the
//! headless kit serves it (kition-sdk round 8: `agentInspect`, `agentCommands`, `agentCheck`, and
//! `executeAs` with an agent origin): it reads typed ids, is offered only the commands the kit's
//! own allow-list lets it reach, reads the preflight by typed ids, and its steps run in their one
//! form; the person's reads and commands stay the editor's. This process never serves the agent's
//! face (`serve_agents`): it is the editor's engine.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_layout_kdm::kition_kit::kdm::Origin;
use kition_layout_kit::LayoutDocument;
use kition_layout_kit::agent::catalog;
use serde_json::{Value, json};

/// The first text in `value` that starts with `prefix`.
fn first(value: &Value, prefix: &str) -> Option<String> {
    match value {
        Value::String(text) if text.starts_with(prefix) => Some(text.clone()),
        Value::Array(items) => items.iter().find_map(|item| first(item, prefix)),
        Value::Object(members) => members.values().find_map(|member| first(member, prefix)),
        _ => None,
    }
}

#[test]
fn an_agent_through_the_editor_reads_and_writes_the_agent_face() {
    let mut doc = LayoutDocument::create("Face.klayout", 612, 792).unwrap();
    doc.execute("frame.add", json!({"frame":{"x":20,"y":20,"width":100,"height":100},"text":"Text","caret":false})).unwrap();
    let person = doc.inspect().unwrap();
    assert!(first(&person, "shape:").is_none(), "the person's read is the editor's: {person}");
    let read = doc.agent_inspect().unwrap();
    let shape = first(&read, "shape:").unwrap_or_else(|| panic!("the agent reads typed ids: {read}"));
    let spread = first(&read, "spread:").unwrap_or_else(|| panic!("the agent reads typed spreads: {read}"));

    let offered: Vec<String> = doc.agent_commands().into_iter().map(|command| command.id).collect();
    assert!(offered.iter().all(|id| catalog::allowed(id)), "only what the allow-list lets an agent reach: {offered:?}");
    assert!(offered.iter().any(|id| id == "object.set") && offered.iter().any(|id| id == "frame.add"), "{offered:?}");
    assert!(!offered.iter().any(|id| id == "layer.others"), "never the editor's own commands");
    assert!(doc.commands().iter().any(|command| command.id == "layer.others"), "the person's editor keeps them");

    let agent = Origin::agent("agent:editor");
    let error = doc.execute_as("layer.others", json!({}), &agent).unwrap_err();
    assert!(error.starts_with("unknown-command:"), "the kit's allow-list holds in the editor too: {error}");
    let made = doc
        .execute_as("frame.add", json!({"spread": spread, "frame": {"x": 200, "y": 200, "width": 100, "height": 60}, "content": "graphic"}), &agent)
        .unwrap();
    let made = first(&made, "shape:").unwrap_or_else(|| panic!("the agent's step answers its typed id: {made}"));
    doc.execute_as("object.set", json!({"ids": [made.clone()], "name": "Band"}), &agent).unwrap();
    assert!(doc.agent_inspect().unwrap().to_string().contains("Band"));
    let bare = made.trim_start_matches("shape:").parse::<u64>().unwrap();
    assert!(doc.execute_as("object.set", json!({"ids": [bare], "name": "Bare"}), &agent).is_err(), "a bare number is refused: one form");
    assert_ne!(made, shape);

    let checked = serde_json::to_value(doc.agent_check()).unwrap();
    let person_checked = serde_json::to_value(doc.check()).unwrap();
    assert!(first(&checked, "item:").is_none(), "the agent's preflight names objects by typed ids: {checked}");
    assert_eq!(checked.as_array().map(Vec::len), person_checked.as_array().map(Vec::len), "the same findings");
}
