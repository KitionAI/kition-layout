//! The independent settings and records on the editor's own path: a layout open in a session
//! takes another program's save of the file (`KitDocument::reconcile_reread`), which changed one
//! record, setting or item; the session then writes its own. The saved file holds both: the
//! global light, the primary story and a story's column direction beside a renamed frame; one
//! cross-reference format or composite font beside another; a cross-reference inserted or
//! re-formatted beside a changed format definition; one ink option beside another; a colour
//! group ungrouped or renamed beside a swatch moved between groups.
//! (The agent's tools no longer run these commands, decision 2026-12-11: this asserts the merge
//! the agent-path tests in `bindings/headless/tests/outside/independent.rs` and
//! `independent_settings.rs` asserted before.)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::session::model::Exchange;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

const FILE: &str = "Settings.klayout";

/// The file both programs open: two frames (`F0`, `F1`), a text frame holding `0123456789`, and
/// what `prepare` adds (its answer is `made`).
struct Doc {
    file: Vec<u8>,
    b: Value,
    frame: Value,
    story: Value,
    made: Value,
}

fn document(prepare: impl FnOnce(&mut LayoutDocument, &Value) -> Value) -> Doc {
    let mut doc = LayoutDocument::create(FILE, 612, 792).unwrap();
    let mut frames = Vec::new();
    for (n, x) in [20, 100].into_iter().enumerate() {
        let id = doc.execute("frame.add", json!({"frame":{"x":x,"y":20,"width":40,"height":40},"content":"unassigned"})).unwrap()["id"].clone();
        doc.execute("object.rename", json!({"id":id,"name":format!("F{n}")})).unwrap();
        frames.push(id);
    }
    let text = doc.execute("frame.add", json!({"frame":{"x":20,"y":500,"width":280,"height":200},"content":"text","text":"0123456789"})).unwrap();
    let story = text["story"].clone();
    let made = prepare(&mut doc, &story);
    Doc { file: doc.save(None).unwrap(), b: frames[1].clone(), frame: text["id"].clone(), story, made }
}

/// The session's `mine` after another program's `theirs`; the file the session saves, reopened.
fn both_kept(what: &str, doc: &Doc, theirs: impl FnOnce(&mut LayoutDocument), mine: &[(&str, Value)]) -> LayoutDocument {
    let mut session = LayoutDocument::open(FILE, &doc.file).unwrap();
    let mut other = LayoutDocument::open(FILE, &doc.file).unwrap();
    theirs(&mut other);
    let fresh = LayoutDocument::open(FILE, &other.save(None).unwrap()).unwrap();
    assert_eq!(session.reconcile_reread(&fresh), Ok(true), "{what}: the session takes the other program's save");
    for (command, params) in mine {
        session.execute(command, params.clone()).unwrap_or_else(|e| panic!("{what}: mine {command}: {e}"));
    }
    LayoutDocument::open(FILE, &session.save(None).unwrap()).unwrap()
}

fn run(doc: &mut LayoutDocument, steps: &[(&str, Value)]) {
    for (command, params) in steps {
        doc.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command}: {e}"));
    }
}

/// The layout's `settings` member `name` (colour groups, inks, …).
fn setting(doc: &mut LayoutDocument, name: &str) -> Value {
    root_member(doc, "settings")[name].clone()
}

/// The layout's Document Setup member `name` (global light, primary story, …).
fn setup(doc: &mut LayoutDocument, name: &str) -> Value {
    root_member(doc, "setup")[name].clone()
}

fn root_member(doc: &mut LayoutDocument, field: &str) -> Value {
    let root = Exchange::new().batch(doc, &json!({"ops":[],"load":[{"target":"layout","fields":[field]}]}), true).unwrap();
    root["loaded"][0]["fields"][field].clone()
}

fn renamed_kept(saved: &LayoutDocument, b: &Value, what: &str) {
    let inspected = saved.inspect().unwrap();
    let kept = inspected["spreads"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|spread| spread["items"].as_array().unwrap())
        .any(|item| item["id"] == *b && item["name"] == "Colleague");
    assert!(kept, "{what}: their rename is kept");
}

/// `mine` alone on the unchanged file: what its Document Setup member `name` reads.
fn mine_alone(doc: &Doc, mine: &[(&str, Value)], name: &str) -> Value {
    let mut alone = LayoutDocument::open(FILE, &doc.file).unwrap();
    run(&mut alone, mine);
    let mut alone = LayoutDocument::open(FILE, &alone.save(None).unwrap()).unwrap();
    setup(&mut alone, name)
}

#[test]
fn global_light_beside_their_rename() {
    let doc = document(|_, _| Value::Null);
    let before = setup(&mut LayoutDocument::open(FILE, &doc.file).unwrap(), "globalLight");
    let mine = [("object.globalLight", json!({"angle":80}))];
    let mut saved = both_kept("object.globalLight", &doc, |other| run(other, &[("object.rename", json!({"id":doc.b,"name":"Colleague"}))]), &mine);
    renamed_kept(&saved, &doc.b, "object.globalLight");
    let light = setup(&mut saved, "globalLight");
    assert_ne!(light, before, "the session's light angle is written");
    assert_eq!(light, mine_alone(&doc, &mine, "globalLight"));
}

#[test]
fn primary_text_frame_beside_their_rename() {
    let doc = document(|_, _| Value::Null);
    let mine = [("object.primaryTextFrame", json!({"ids":[doc.frame]}))];
    let mut saved =
        both_kept("object.primaryTextFrame", &doc, |other| run(other, &[("object.rename", json!({"id":doc.b,"name":"Colleague"}))]), &mine);
    renamed_kept(&saved, &doc.b, "object.primaryTextFrame");
    let primary = setup(&mut saved, "primaryStory");
    assert!(!primary.is_null(), "a primary story is set");
    assert_eq!(primary, mine_alone(&doc, &mine, "primaryStory"), "the text frame's story is the primary story");
}

#[test]
fn story_direction_of_the_selected_frame_beside_their_rename() {
    let doc = document(|_, _| Value::Null);
    let mine = [("select.set", json!({"ids":[doc.frame]})), ("story.setDirection", json!({"direction":"rightToLeft"}))];
    let mut saved = both_kept("story.setDirection", &doc, |other| run(other, &[("object.rename", json!({"id":doc.b,"name":"Colleague"}))]), &mine);
    renamed_kept(&saved, &doc.b, "story.setDirection");
    assert_eq!(saved.execute("story.get", json!({"story":doc.story})).unwrap()["direction"], "rightToLeft", "the selected frame's story");
}

fn two_formats(doc: &mut LayoutDocument) {
    run(
        doc,
        &[
            ("xref.defineFormat", json!({"name":"Read","definition":"Original"})),
            ("xref.defineFormat", json!({"name":"Other","definition":"Other"})),
        ],
    );
}

fn format_definition(saved: &mut LayoutDocument, name: &str) -> Value {
    let records = saved.execute("xref.formats", json!({})).unwrap();
    records.as_array().unwrap().iter().find(|record| record["name"] == name).unwrap()["definition"].clone()
}

#[test]
fn xref_format_definition_beside_their_other_format() {
    let doc = document(|doc, _| {
        two_formats(doc);
        Value::Null
    });
    let mut saved = both_kept(
        "xref.defineFormat",
        &doc,
        |other| run(other, &[("xref.defineFormat", json!({"name":"Other","definition":"Colleague"}))]),
        &[("xref.defineFormat", json!({"name":"Read","definition":"Mine"}))],
    );
    assert_eq!(format_definition(&mut saved, "Read"), "Mine");
    assert_eq!(format_definition(&mut saved, "Other"), "Colleague");
}

#[test]
fn composite_font_beside_their_other_font() {
    let doc = document(|doc, _| {
        run(
            doc,
            &[
                ("style.compositeFont.set", json!({"name":"Read","entries":[{"fontFamily":"Inter"}]})),
                ("style.compositeFont.set", json!({"name":"Other","entries":[{"fontFamily":"Inter"}]})),
            ],
        );
        Value::Null
    });
    let mut saved = both_kept(
        "style.compositeFont.set",
        &doc,
        |other| run(other, &[("style.compositeFont.set", json!({"name":"Other","entries":[{"fontFamily":"Inter","relativeSize":1.25}]}))]),
        &[("style.compositeFont.set", json!({"name":"Read","entries":[{"fontFamily":"Inter","relativeSize":1.5}]}))],
    );
    let records = saved.execute("style.compositeFont.list", json!({})).unwrap();
    let size = |name: &str| records.as_array().unwrap().iter().find(|record| record["name"] == name).unwrap()["entries"][0]["relativeSize"].clone();
    assert_eq!(size("Read"), 1.5);
    assert_eq!(size("Other"), 1.25);
}

/// Two formats, an anchor `Destination` at the story's start and one cross-reference to it in
/// format `Other`; answers the anchor.
fn referenced(doc: &mut LayoutDocument, story: &Value) -> Value {
    two_formats(doc);
    doc.execute("text.select", json!({"story":story,"anchor":0})).unwrap();
    let anchor = doc.execute("anchor.add", json!({"name":"Destination"})).unwrap()["id"].clone();
    doc.execute("text.select", json!({"story":story,"anchor":4})).unwrap();
    doc.execute("xref.insert", json!({"anchor":anchor,"format":"Other"})).unwrap();
    anchor
}

/// The session refers to the anchor (or re-formats the first reference) in `format` after
/// another program changed that format's definition.
fn reference_beside_their_definition(command: &str, format: &str, named: bool) {
    let doc = document(referenced);
    let mut params = if command == "xref.insert" { json!({"anchor":doc.made}) } else { json!({"story":doc.story,"index":0}) };
    if named {
        params["format"] = json!(format);
    }
    let mut saved = both_kept(
        command,
        &doc,
        |other| run(other, &[("xref.defineFormat", json!({"name":format,"definition":"Colleague"}))]),
        &[("text.select", json!({"story":doc.story,"anchor":8})), (command, params)],
    );
    assert_eq!(format_definition(&mut saved, format), "Colleague", "{command}: their definition is kept");
    let refs = saved.execute("xref.list", json!({})).unwrap();
    assert_eq!(refs.as_array().unwrap().len(), if command == "xref.insert" { 2 } else { 1 }, "{command}: {refs}");
    if command == "xref.setFormat" {
        assert_eq!(refs[0]["format"], format);
    }
}

#[test]
fn xref_insert_with_a_format_beside_their_changed_definition() {
    reference_beside_their_definition("xref.insert", "Read", true);
}

#[test]
fn xref_insert_with_the_default_format_beside_their_changed_definition() {
    reference_beside_their_definition("xref.insert", "Full Paragraph & Page Number", false);
}

#[test]
fn xref_set_format_beside_their_changed_definition() {
    reference_beside_their_definition("xref.setFormat", "Read", true);
}

#[test]
fn ink_all_to_process_beside_their_ink_list() {
    let doc = document(|_, _| Value::Null);
    let mut saved = both_kept(
        "ink.options",
        &doc,
        |other| {
            let ops = json!([{"op":"map.set","target":"layout","field":"settings","key":"inks","value":{"allToProcess":false,"toProcess":["Unrelated"],"aliases":[]}}]);
            Exchange::new().batch(other, &json!({ "ops": ops }), false).unwrap();
        },
        &[("ink.options", json!({"allToProcess":true}))],
    );
    let inks = setting(&mut saved, "inks");
    assert_eq!(inks["allToProcess"], true, "{inks}");
    assert_eq!(inks["toProcess"], json!(["Unrelated"]), "{inks}");
}

fn red_and_two_groups(doc: &mut LayoutDocument) {
    run(
        doc,
        &[
            ("swatch.add", json!({"name":"Red","color":[255,0,0]})),
            ("swatch.newColorGroup", json!({"name":"Read"})),
            ("swatch.newColorGroup", json!({"name":"Other"})),
        ],
    );
}

fn group(groups: &Value, name: &str) -> Option<Value> {
    groups.as_array().unwrap().iter().find(|group| group["name"] == name).cloned()
}

#[test]
fn ungroup_beside_their_move_into_another_group() {
    let doc = document(|doc, _| {
        red_and_two_groups(doc);
        Value::Null
    });
    let mut saved = both_kept(
        "swatch.ungroupColorGroup",
        &doc,
        |other| run(other, &[("swatch.moveToGroup", json!({"group":"Other","swatches":["Red"]}))]),
        &[("swatch.ungroupColorGroup", json!({"name":"Read"}))],
    );
    let groups = setting(&mut saved, "colorGroups");
    assert_eq!(group(&groups, "Read"), None, "{groups}");
    assert_eq!(group(&groups, "Other").unwrap()["swatches"].as_array().unwrap().len(), 1, "their move is kept: {groups}");
}

#[test]
fn group_rename_keeps_their_new_member() {
    let doc = document(|doc, _| {
        red_and_two_groups(doc);
        Value::Null
    });
    let mut saved = both_kept(
        "swatch.renameColorGroup",
        &doc,
        |other| run(other, &[("swatch.moveToGroup", json!({"group":"Read","swatches":["Red"]}))]),
        &[("swatch.renameColorGroup", json!({"name":"Read","to":"Mine"}))],
    );
    let groups = setting(&mut saved, "colorGroups");
    assert_eq!(group(&groups, "Read"), None, "{groups}");
    assert_eq!(group(&groups, "Mine").unwrap()["swatches"].as_array().unwrap().len(), 1, "their new member is kept: {groups}");
}
