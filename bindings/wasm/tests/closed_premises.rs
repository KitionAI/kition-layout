//! What the editor's own writes rest on, for commands closed to agents (decision 2026-12-11),
//! read from the kit's premise answer (`KitDocument::under`, and `covered` for a place) on the
//! editor's path: the premises the agent-path tests in `bindings/headless/tests/outside/` asserted
//! before these commands were kept for a person.
//!
//! - A cut point and a feather vector are spread coordinates mapped through every ancestor's
//!   transform: `path.split` and `object.gradientFeather` hold the group's transform and place.
//! - A form field's default name is the first one no field has: `form.addField` without a name holds
//!   every other field's `props.formField` and asks about fields others add; with a name it reads
//!   no other field.
//! - Deleting an alternate layout deletes its pages and their items: `layout.deleteAlternate`
//!   holds the alternate's spread place, its pages and each item on them whole. Creating one copies
//!   the source pages: `layout.addAlternate` holds the source page and each of its items whole.
//! - A guide on a parent spread named by its prefix: `guide.liquid` holds the parents' prefixes
//!   and their places in the list of parents.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

/// A layout with three unassigned frames on its first page.
fn fixture() -> (LayoutDocument, Value, Value, Value) {
    let mut doc = LayoutDocument::create("Premises.klayout", 612, 792).unwrap();
    let mut ids = Vec::new();
    for x in [20, 100, 180] {
        ids.push(
            doc.execute("frame.add", json!({"frame":{"x": x, "y": 20, "width": 40, "height": 40},"content":"unassigned"})).unwrap()["id"].clone(),
        );
    }
    (doc, ids[0].clone(), ids[1].clone(), ids[2].clone())
}

fn under(doc: &LayoutDocument, command: &str, params: Value) -> Value {
    serde_json::to_value(doc.under(command, &params).unwrap()).unwrap()
}

/// The premise `under` states on `id`.
fn premise(under: &Value, id: &Value) -> Value {
    under["premises"].as_array().unwrap().iter().find(|p| &p["id"] == id).cloned().unwrap_or_else(|| panic!("no premise on {id}: {under}"))
}

/// A premise without `fields` and `positions` holds the whole object.
fn whole(premise: &Value) -> bool {
    premise.get("fields").is_none() && premise.get("positions").is_none()
}

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().map(|list| list.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

#[test]
fn point_writes_hold_their_ancestors_transforms() {
    let (mut doc, a, b, _) = fixture();
    let group = doc.execute("arrange.group", json!({"ids":[a,b]})).unwrap()["id"].clone();
    for (command, params) in
        [("path.split", json!({"id":a,"at":[40,20]})), ("object.gradientFeather", json!({"ids":[a,b],"from":[20,40],"to":[60,40]}))]
    {
        let under = under(&doc, command, params);
        let held = premise(&under, &group);
        assert!(strings(&held["positions"]).contains(&"xf"), "{command} holds the group's transform: {under}");
        assert!(strings(&held["positions"]).contains(&"items"), "{command} holds the group's children: {under}");
    }
    // Without a group above, no ancestor is held.
    let (doc, a, _, _) = fixture();
    let alone = under(&doc, "path.split", json!({"id":a,"at":[40,20]}));
    assert!(alone.is_null() || alone["premises"].as_array().unwrap().iter().all(|p| p["id"] != a || !whole(p)), "{alone}");
}

#[test]
fn form_default_name_holds_the_other_fields() {
    let (mut doc, a, b, c) = fixture();
    doc.execute("form.addField", json!({"ids":[b],"kind":"text","name":"Text Field 1"})).unwrap();
    let default = under(&doc, "form.addField", json!({"ids":[a],"kind":"text"}));
    assert_eq!(strings(&premise(&default, &b)["fields"]), ["props.formField"], "the other field's name is read: {default}");
    assert_eq!(strings(&default["covers"]["fields"]), ["props.formField"], "a field another writer adds is asked about: {default}");
    assert!(default["premises"].as_array().unwrap().iter().all(|p| p["id"] != c), "an item that is no field is not read: {default}");
    let covered = doc.covered("form.addField", &json!({"ids":[a],"kind":"text"}), &[]).unwrap().unwrap();
    assert_eq!(covered.under, vec![b.clone()], "the fields at basis");
    let named = under(&doc, "form.addField", json!({"ids":[a],"kind":"text","name":"Mine"}));
    assert!(named.is_null(), "an explicit name reads no other field: {named}");
}

#[test]
fn alternate_layouts_hold_their_pages_and_sources() {
    let (mut doc, a, b, c) = fixture();
    let source = under(&doc, "layout.addAlternate", json!({"name":"Tablet","width":400,"height":600}));
    let objects = source["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 4, "the source page and its three frames: {source}");
    for id in objects {
        assert!(whole(&premise(&source, id)), "addAlternate holds {id} whole: {source}");
    }
    for id in [&a, &b, &c] {
        assert!(objects.contains(id), "addAlternate holds the source item {id}: {source}");
    }

    doc.execute("layout.addAlternate", json!({"name":"Phone","width":300,"height":500})).unwrap();
    let deleted = under(&doc, "layout.deleteAlternate", json!({"name":"Phone"}));
    let first_spread = premise(&source, &json!("layout"));
    assert!(strings(&first_spread["fields"]).contains(&"spreads"), "addAlternate holds the list of spreads: {source}");
    let spreads: Vec<Value> = deleted["within"].as_array().unwrap().iter().filter(|w| w["field"] == "pages").map(|w| w["parent"].clone()).collect();
    assert_eq!(spreads.len(), 2, "the first spread's pages and the alternate's: {deleted}");
    let alternate = spreads.iter().find(|s| source["within"].as_array().unwrap().iter().all(|w| &w["parent"] != *s)).unwrap();
    assert!(strings(&premise(&deleted, alternate)["positions"]).contains(&"spreads"), "deleteAlternate holds the alternate's place: {deleted}");
    let held = deleted["objects"].as_array().unwrap();
    assert_eq!(held.len(), 4, "the alternate's page and the copies of the three frames: {deleted}");
    for id in held {
        assert!(whole(&premise(&deleted, id)), "deleteAlternate holds {id} whole: {deleted}");
        assert!(![&a, &b, &c].contains(&id), "the copies, not the source items: {deleted}");
    }
}

#[test]
fn parent_guides_hold_the_parent_prefix() {
    let (mut doc, _, _, _) = fixture();
    doc.execute("layout.parents.new", json!({"prefix":"B","name":"Other"})).unwrap();
    doc.execute("guide.add", json!({"spread":{"kind":"parent","index":0},"page":0,"orientation":"horizontal","position":100})).unwrap();
    doc.execute("guide.add", json!({"spread":{"kind":"parent","index":1},"page":0,"orientation":"horizontal","position":200})).unwrap();
    let liquid = under(&doc, "guide.liquid", json!({"spread":"A","page":0,"index":0}));
    let prefixed = liquid["premises"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| strings(&p["fields"]).contains(&"prefix"))
        .unwrap_or_else(|| panic!("guide.liquid holds the parent's prefix: {liquid}"));
    assert!(strings(&prefixed["positions"]).contains(&"parents"), "and its place among the parents: {liquid}");
    assert!(
        liquid["within"].as_array().unwrap().iter().any(|w| w["parent"] == prefixed["id"] && w["field"] == "guides"),
        "and the guides of that parent: {liquid}"
    );
}
