//! A host's steps through the tools (`origin: "system"`) are in the form `layout_commands` lists, as
//! an agent's are, on a closed layout and on an open one (agent-interface R16), and the layout is
//! summed up by what is in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::testing::check_host_steps;
use kition_layout_kdm::kition_kit::kdm::Origin;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

fn layout() -> LayoutDocument {
    LayoutDocument::create("Notice.klayout", 612, 792).unwrap()
}

/// Runs `step`; `spread:5` stands for the layout's spread, as in the guide.
fn step(doc: &mut LayoutDocument, step: &Value, origin: &Origin) -> Result<Value, String> {
    let mut params = step["params"].clone();
    if params["spread"] == "spread:5" {
        params["spread"] = doc.agent_inspect().unwrap()["spreads"][0]["id"].clone();
    }
    doc.execute_as(step["command"].as_str().unwrap(), params, origin)
}

/// The steps of the guide's first `layout_run`.
fn guide() -> Value {
    let guide = include_str!("../../../agent/guide.md").split("\nlayout_run ").nth(1).unwrap();
    serde_json::Deserializer::from_str(guide).into_iter::<Value>().next().unwrap().unwrap()["steps"].clone()
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_steps_run_as_an_agents_do() {
    let doc = check_host_steps(&guide(), layout, step).unwrap();
    assert_eq!(doc.summary(), "1 page, 612 × 792 pt, 2 items");
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_comment_names_items_as_an_agents_does() {
    let steps = json!([
        { "command": "frame.add", "as": "band", "params": { "spread": "spread:5", "frame": { "x": 0, "y": 0, "width": 612, "height": 140 }, "content": "graphic" } },
        { "command": "comment.add", "params": { "anchor": { "ids": ["$band"] }, "body": "Teal?" } },
        { "command": "comment.list", "params": {} },
    ]);
    check_host_steps(&steps, layout, step).unwrap();
}

// regressions/issue-summary-is-a-size
#[test]
fn a_layout_is_summed_up_by_what_is_in_it() {
    let mut doc = layout();
    assert_eq!(doc.summary(), "1 page, 612 × 792 pt, empty");
    let frame = json!({ "frame": { "x": 20, "y": 20, "width": 100, "height": 100 }, "text": "Text", "caret": false });
    doc.execute("frame.add", frame.clone()).unwrap();
    assert_eq!(doc.summary(), "1 page, 612 × 792 pt, 1 item");
    doc.execute("frame.add", frame).unwrap();
    assert_eq!(doc.summary(), "1 page, 612 × 792 pt, 2 items");
}
