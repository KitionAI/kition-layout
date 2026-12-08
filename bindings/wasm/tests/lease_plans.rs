//! The leases a live-editing host coordinates, planned by a trial run of the edit
//! (`LayoutDocument::collaboration_scopes`): what changes existing things leases them, text merges.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

fn plan(doc: &LayoutDocument, command: &str, params: Value) -> Vec<Value> {
    doc.collaboration_scopes(&json!({"command": command, "params": params}))
        .unwrap()
        .iter()
        .map(|scope| serde_json::from_str(scope).unwrap())
        .collect()
}

fn doc() -> (LayoutDocument, Value) {
    let mut doc = LayoutDocument::create("Plans.klayout", 612, 792).unwrap();
    let frame = doc.execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 328, "height": 228},"content":"text","text":"Hello"})).unwrap();
    // The replica exists once the first command is written.
    doc.version().unwrap();
    (doc, frame)
}

fn ids(scopes: &[Value]) -> Vec<String> {
    scopes.iter().map(|s| s["id"].as_str().map_or_else(|| s["page"].as_str().unwrap().to_owned(), str::to_owned)).collect()
}

#[test]
fn a_trial_run_plans_nothing_and_changes_nothing() {
    let (mut doc, frame) = doc();
    let version = doc.version().unwrap();
    let before = doc.save(Some("Plans.klayout")).unwrap();
    assert!(!plan(&doc, "object.opacity", json!({"ids":[frame["id"]],"opacity":0.5})).is_empty());
    assert!(!plan(&doc, "edit.delete", json!({"ids":[frame["id"]]})).is_empty());
    assert_eq!(doc.version().unwrap(), version);
    assert_eq!(doc.save(Some("Plans.klayout")).unwrap(), before);
}

#[test]
fn restyling_an_item_leases_it_in_its_containers_and_deleting_also_its_order() {
    let (doc, frame) = doc();
    let restyle = plan(&doc, "object.opacity", json!({"ids":[frame["id"]],"opacity":0.5}));
    assert!(!restyle.is_empty() && restyle.iter().all(|s| s["type"] == "object"), "{restyle:?}");
    let item = restyle[0]["id"].as_str().unwrap().to_owned();
    assert!(restyle.iter().all(|s| s["id"] == item.as_str()), "{restyle:?}");
    let delete = plan(&doc, "edit.delete", json!({"ids":[frame["id"]]}));
    assert!(delete.iter().any(|s| s["type"] == "page" && s["page"].as_str().unwrap().starts_with("order:")), "{delete:?}");
    assert!(delete.iter().any(|s| s["id"] == item.as_str()), "{delete:?}");
    assert!(!delete.iter().any(|s| s["page"] == "order:layout"), "a frame is not the document's page order: {delete:?}");
    let pages = plan(&doc, "layout.pages.insert", json!({}));
    assert!(pages.iter().any(|s| s["page"] == "order:layout"), "a new page joins the page order: {pages:?}");
}

#[test]
fn moving_a_page_leases_the_pages_it_passes() {
    let (mut doc, frame) = doc();
    doc.execute("layout.pages.insert", json!({"count": 2})).unwrap();
    doc.version().unwrap();
    let restyle = plan(&doc, "object.opacity", json!({"ids":[frame["id"]],"opacity":0.5}));
    let first_spread = restyle.iter().map(|s| s["page"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let moved = plan(&doc, "layout.pages.move", json!({"from": 0, "to": 2}));
    assert!(moved.iter().any(|s| s["page"] == "order:layout"), "{moved:?}");
    assert!(
        moved.iter().any(|s| s["type"] == "page" && first_spread.iter().any(|p| s["page"] == p.as_str())),
        "the page moved away from holds the frame's container: {moved:?} / {restyle:?}"
    );
}

#[test]
fn a_plan_that_cannot_be_made_is_an_error() {
    let (doc, _) = doc();
    assert!(doc.collaboration_scopes(&json!({"steps": [[5]]})).is_err());
}

#[test]
fn typing_needs_no_lease_and_a_new_frame_or_shape_takes_its_spread_order() {
    let (mut doc, frame) = doc();
    doc.execute("text.select", json!({"story": frame["story"], "anchor": 5, "focus": 5})).unwrap();
    assert_eq!(plan(&doc, "text.insert", json!({"text":" world"})), Vec::<Value>::new());
    for (command, params) in [
        ("frame.add", json!({"frame":{"x": 72, "y": 320, "width": 228, "height": 80},"content":"unassigned"})),
        ("line.add", json!({"a":[72,420],"b":[300,500]})),
    ] {
        let scopes = plan(&doc, command, params);
        assert_eq!(scopes.len(), 1, "{command}: {scopes:?}");
        assert!(scopes[0]["type"] == "page" && scopes[0]["page"].as_str().unwrap().starts_with("order:"), "{command}: {scopes:?}");
    }
}

#[test]
fn table_structure_story_options_conditions_variables_and_settings_are_leased() {
    let (mut doc, frame) = doc();
    doc.execute("text.select", json!({"story": frame["story"], "anchor": 5, "focus": 5})).unwrap();
    doc.execute("table.insert", json!({"rows": 2, "columns": 2})).unwrap();
    doc.execute("condition.new", json!({"name": "EU"})).unwrap();
    doc.execute("variable.define", json!({"name": "Total", "kind": "custom", "text": "of "})).unwrap();
    doc.version().unwrap();
    let row = plan(&doc, "table.insertRow", json!({}));
    assert!(!row.is_empty(), "a new row changes the table's structure");
    let condition = plan(&doc, "condition.options", json!({"name": "EU", "visible": false}));
    assert!(!condition.is_empty(), "a condition's options are leased");
    let variable = plan(&doc, "variable.define", json!({"name": "Total", "kind": "custom", "text": "of all "}));
    assert!(!variable.is_empty(), "redefining a text variable is leased");
    let direction = plan(&doc, "story.setDirection", json!({"story": frame["story"], "direction": "rightToLeft"}));
    assert!(!direction.is_empty(), "a story's options are leased");
    let setup = plan(&doc, "layout.documentSetup", json!({"bleed": 9}));
    assert!(ids(&setup).iter().any(|id| id.starts_with("layout#")), "the document's own fields: {setup:?}");
}

#[test]
fn undo_files_and_queries_plan_nothing() {
    let (doc, frame) = doc();
    for (command, params) in [("edit.undo", json!({})), ("file.inspect", json!({})), ("transform.info", json!({"ids":[frame["id"]]}))] {
        assert!(plan(&doc, command, params).is_empty(), "{command}");
    }
}
