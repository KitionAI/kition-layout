//! The guard of an agent's write asks the engine that has the layout what the write rests on: the
//! headless kit's, or the page's when the layout is open in the editor (`ai/premise`). Both name
//! objects by the typed tool ids the guard sees in others' changes
//! (regressions/issue-open-document-premise-ids). This file serves the agent's face for the whole
//! process halfway, so it holds this one test only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::{KitDocument, premise};
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

/// Every object an answer names, wherever it stands in it. A derived object's `values` are the kit's
/// own: the guard compares them whole and matches nothing in them.
fn ids(answer: &Value, out: &mut Vec<Value>) {
    match answer {
        Value::Array(items) => items.iter().for_each(|item| ids(item, out)),
        Value::Object(members) => {
            for (name, member) in members {
                match (name.as_str(), member) {
                    ("id" | "parent", id) => out.push(id.clone()),
                    // The objects a step holds whole and those at a place are ids themselves.
                    ("objects" | "under", Value::Array(named)) if named.iter().all(|one| !one.is_object()) => out.extend(named.iter().cloned()),
                    ("values", _) => {}
                    _ => ids(member, out),
                }
            }
        }
        _ => {}
    }
}

#[test]
fn the_page_names_what_a_write_rests_on_as_the_headless_kit_does() {
    let mut doc = LayoutDocument::create("Open.klayout", 612, 792).unwrap();
    let frame = |y: u32, text: &str| json!({ "frame": { "x": 20, "y": y, "width": 200, "height": 80 }, "text": text, "caret": false });
    let person = doc.execute("frame.add", frame(20, "Alpha text")).unwrap();
    doc.execute("frame.add", frame(200, "Beta text")).unwrap();
    let pair = [330, 420].map(|y| doc.execute("frame.add", frame(y, "Pair")).unwrap()["id"].clone());
    let group = doc.execute("arrange.group", json!({ "ids": pair })).unwrap()["id"].clone();
    doc.execute("swatch.add", json!({ "name": "Ink", "color": { "cmyk": [0.1, 0.2, 0.3, 0.0] } })).unwrap();
    doc.execute("style.paragraph.add", json!({ "name": "Body copy" })).unwrap();
    doc.execute("layer.new", json!({ "name": "Notes" })).unwrap();

    let read = doc.agent_inspect().unwrap();
    let named = |list: &str, name: &str| read[list].as_array().unwrap().iter().find(|one| one["name"] == name).unwrap()["id"].clone();
    let (shape, story) = (json!(format!("shape:{}", person["id"])), json!(format!("story:{}", person["story"])));
    let (spread, page, master) = (&read["spreads"][0]["id"], &read["spreads"][0]["pages"][0]["id"], &read["masterPages"][0]["id"]);
    let range = json!({ "start": 0, "end": 5 });
    let writes = [
        ("object.set", json!({ "ids": [shape], "name": "Mine", "fill": { "swatch": named("swatches", "Ink") } })),
        ("object.transform", json!({ "ids": [shape], "dx": 5 })),
        ("frame.add", json!({ "spread": spread, "frame": { "x": 40, "y": 600, "width": 100, "height": 50 }, "text": "New" })),
        ("story.replaceRange", json!({ "id": story, "range": range, "text": "Gamma" })),
        ("text.para", json!({ "id": story, "range": range, "attrs": { "spaceBefore": 6 } })),
        ("style.paragraph.edit", json!({ "id": named("styles", "Body copy"), "chars": { "fontSize": 14 } })),
        ("swatch.set", json!({ "id": named("swatches", "Ink"), "color": { "cmyk": [0.5, 0.5, 0, 0] } })),
        ("layer.set", json!({ "id": named("layers", "Notes"), "name": "Mine" })),
        ("page.set", json!({ "ids": [page], "margins": { "top": 10, "bottom": 10, "inside": 10, "outside": 10 } })),
        ("masterPage.set", json!({ "id": master, "name": "Main" })),
    ];
    // Others typed after the range since, which leaves it where it was.
    let typed = json!({ "id": story, "before": { "text": "Alpha text and more\n" } });
    let group = json!(format!("shape:{group}"));
    let moved = json!({ "id": group, "fields": ["xf"] });
    let asks: Vec<(String, &str, Value)> = writes
        .iter()
        .map(|(command, params)| ((*command).to_owned(), "under", json!({ "command": command, "params": params })))
        .chain([
            ("covered".to_owned(), "covered", json!({ "command": writes[3].0, "params": writes[3].1, "objects": [typed] })),
            ("derived".to_owned(), "derived", json!({ "ids": [shape, story, page] })),
            ("carried".to_owned(), "carried", json!({ "ids": [group], "changes": [moved] })),
        ])
        .collect();
    let answers = |doc: &LayoutDocument| -> Vec<Value> {
        asks.iter().map(|(what, method, ask)| premise::read(doc, method, ask).unwrap_or_else(|error| panic!("{what}: {error}"))).collect()
    };

    // The layout is open in the editor: this process serves the person.
    let page_answers = answers(&doc);
    let typing = json!({ "story": person["story"], "start": 0, "end": 5, "text": "Gamma" });
    let own = serde_json::to_value(doc.under("story.replaceRange", &typing).unwrap()).unwrap();
    let mut persons = Vec::new();
    ids(&own, &mut persons);
    assert!(persons.contains(&person["story"]), "the person's own answer names the editor's numbers: {own}");

    kition_layout_kit::agent::serve_agents();
    for (((what, _, _), page), headless) in asks.iter().zip(&page_answers).zip(answers(&doc)) {
        assert_eq!(page, &headless, "{what}: the page answers what the headless kit does");
        let mut named = Vec::new();
        ids(page, &mut named);
        let bare: Vec<&Value> = named.iter().filter(|id| **id != "layout" && !id.as_str().is_some_and(|id| id.contains(':'))).collect();
        assert!(bare.is_empty(), "{what} names {bare:?}, which is no tool id: {page}");
        assert!(!named.is_empty(), "{what} names nothing: {page}");
    }
    // The write on a story rests on that story, and what was at its range then was that story.
    let mut held = Vec::new();
    ids(&page_answers[3], &mut held);
    assert!(held.contains(&story), "{}", page_answers[3]);
    assert_eq!(page_answers[writes.len()]["under"], json!([story]));
}
