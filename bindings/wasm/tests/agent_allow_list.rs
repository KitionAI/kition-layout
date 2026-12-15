//! The kit's own check of an agent's call is an allow-list (standard section 4, decision
//! 2026-12-11): an agent reaches only the commands its face lists (offered, run as the editor has
//! them, or run by the tools themselves); every other engine command is refused by the kit itself,
//! before the SDK's `agent.editorOnly` is consulted, and a command the engine gains later is closed
//! to agents until it is listed. The classification of every engine command into exactly one list
//! is `agent::catalog::tests::every_engine_command_is_in_exactly_one_list`.
//! This file serves the agent's face for the whole process, so it holds this one test only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_layout_kdm::kition_kit::kdm::Origin;
use kition_layout_kit::LayoutDocument;
use kition_layout_kit::agent::catalog;
use serde_json::{Value, json};

#[test]
fn an_agent_reaches_only_the_commands_its_face_lists() {
    let mut doc = LayoutDocument::create("Allowed.klayout", 612, 792).unwrap();
    doc.execute("frame.add", json!({"frame":{"x":20,"y":20,"width":100,"height":100},"text":"Text","caret":false})).unwrap();
    let layer = doc.inspect().unwrap()["layers"][0]["id"].clone();
    kition_layout_kit::agent::serve_agents();
    let agent = Origin::agent("agent:allow-list");
    let before = doc.save(None).unwrap();
    let engine: Vec<&str> = kition_layout_engine::cmd::command_specs().iter().map(|spec| spec.id).collect();
    let mut refused = 0;
    for id in &engine {
        if catalog::allowed(id) {
            continue;
        }
        let error = doc.execute_as(id, json!({}), &agent).expect_err(id);
        assert!(error.starts_with("unknown-command:") && error.contains("layout_commands"), "{id}: {error}");
        refused += 1;
    }
    assert!(refused > 350, "the editor's own commands are refused by the kit: {refused}");
    // A command no list names (one the engine might gain) is not reached either.
    assert!(!catalog::allowed("layout.someNewCommand"));
    let error = doc.execute_as("layout.someNewCommand", Value::Object(Default::default()), &agent).unwrap_err();
    assert!(error.starts_with("unknown-command:"), "{error}");
    assert_eq!(doc.save(None).unwrap(), before, "nothing ran");
    // The person's editor keeps them: the same command as a person runs.
    let person = Origin::person("person:local");
    doc.execute_as("layer.others", json!({"id": layer, "hidden": true}), &person).unwrap();
}
