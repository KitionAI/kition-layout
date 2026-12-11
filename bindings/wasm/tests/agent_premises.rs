//! Every write an agent is offered tells the premise guard what it rests on, naming each object by
//! the typed tool id the guard sees in others' changes (decision 2026-12-11 after the silent loss
//! of protection found in kition-photo: premises that named `12` while the guard saw `shape:12`
//! held nothing, and premise answers of `None` hold nothing either).
//!
//! For each offered command that changes the document, a call as an agent writes it (typed ids,
//! the agent's forms) on one layout: its premise answer (`KitDocument::under`) exists and names
//! something, and every object it names (premises, windows' parents, place members) is either the
//! root or resolves in the object model as a tool id. Without an answer the command must name its
//! items as targets (the SDK then holds them whole) or make a new object from its values alone. A command added to the catalogue without a
//! row here fails the test. The end-to-end outcome (a colleague's change refused, an unrelated one
//! applied) is asserted per family through the kits' tools in
//! `bindings/headless/tests/one_way.rs::each_kept_write_holds_what_it_reads_by_its_typed_id`.
//! This file serves the agent's face for the whole process, so it holds this one test only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use kition_kit::KitDocument;
use kition_kit::session::model::Exchange;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

/// The layout every call is asked about, made with the editor's commands before the process
/// serves agents: two text frames (`Alpha`, `Beta`), a graphic frame, two frames to group and a
/// group, swatches, styles of three families, two more layers, a second page, a table.
fn layout() -> LayoutDocument {
    let mut doc = LayoutDocument::create("Premises.klayout", 612, 792).unwrap();
    let mut run = |command: &str, params: Value| doc.execute(command, params).unwrap_or_else(|e| panic!("{command}: {e}"));
    let named = |run: &mut dyn FnMut(&str, Value) -> Value, frame: Value, name: &str| {
        let id = run("frame.add", frame)["id"].clone();
        run("object.rename", json!({"id": id, "name": name}));
        id
    };
    named(&mut run, json!({"frame":{"x":20,"y":20,"width":200,"height":80},"text":"Alpha text","caret":false}), "Alpha");
    named(&mut run, json!({"frame":{"x":20,"y":200,"width":300,"height":300},"text":"Beta text","caret":false}), "Beta");
    named(&mut run, json!({"frame":{"x":300,"y":20,"width":100,"height":100},"content":"graphic"}), "Graphic");
    named(&mut run, json!({"frame":{"x":420,"y":20,"width":40,"height":40},"content":"unassigned"}), "Empty");
    let g1 = named(&mut run, json!({"frame":{"x":420,"y":200,"width":40,"height":40},"content":"unassigned"}), "G1");
    let g2 = named(&mut run, json!({"frame":{"x":480,"y":200,"width":40,"height":40},"content":"unassigned"}), "G2");
    let group = run("arrange.group", json!({"ids":[g1, g2]}))["id"].clone();
    run("object.rename", json!({"id": group, "name": "Group"}));
    for name in ["S1", "S2"] {
        run("swatch.add", json!({"name": name, "color": {"c": 10, "m": 20, "y": 30, "k": 0}}));
    }
    run("style.paragraph.add", json!({"name": "P1"}));
    run("style.character.add", json!({"name": "C1"}));
    run("style.object.add", json!({"name": "O1"}));
    for name in ["L1", "L2"] {
        run("layer.new", json!({"name": name}));
    }
    run("layout.pages.insert", json!({"count": 1}));
    drop(run);
    doc
}

fn by_name<'a>(list: &'a Value, name: &str) -> &'a Value {
    &list.as_array().unwrap().iter().find(|o| o["name"] == name).unwrap_or_else(|| panic!("no {name} in {list}"))["id"]
}

fn items(read: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for spread in read["spreads"].as_array().unwrap().iter().chain(read["masterPages"].as_array().unwrap()) {
        let mut stack: Vec<Value> = spread["items"].as_array().unwrap().clone();
        while let Some(item) = stack.pop() {
            if let Some(children) = item["children"].as_array() {
                stack.extend(children.iter().cloned());
            }
            out.push(item);
        }
    }
    out
}

/// Writes that make a new object from the values given and read nothing that exists.
const CREATES_FROM_VALUES: [&str; 4] = ["swatch.add", "style.paragraph.add", "style.character.add", "style.object.add"];

/// Whether the agent's `command` names the items it acts on as its targets.
fn targets(doc: &LayoutDocument, command: &str) -> bool {
    doc.commands().into_iter().find(|c| c.id == command).is_some_and(|c| c.targets.is_some())
}

#[test]
fn every_offered_write_holds_what_it_reads_by_the_ids_the_guard_sees() {
    let mut doc = layout();
    kition_layout_kit::agent::serve_agents();
    // A table in Beta's story, as an agent inserts it.
    let read = doc.inspect().unwrap();
    let all = items(&read);
    let item = |name: &str| all.iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("no item {name}"))["id"].clone();
    let beta = item("Beta");
    let table = doc.execute("table.insert", json!({"id": beta, "at": 0, "rows": 2, "columns": 2})).unwrap()["id"].clone();
    let read = doc.inspect().unwrap();
    let all = items(&read);
    let item = |name: &str| all.iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("no item {name}"))["id"].clone();
    let (alpha, graphic, empty, group) = (item("Alpha"), item("Graphic"), item("Empty"), item("Group"));
    let story = all.iter().find(|i| i["name"] == "Alpha").unwrap()["story"].clone();
    let (s1, s2) = (by_name(&read["swatches"], "S1").clone(), by_name(&read["swatches"], "S2").clone());
    let style = |name: &str| by_name(&read["styles"], name).clone();
    let (l1, l2) = (by_name(&read["layers"], "L1").clone(), by_name(&read["layers"], "L2").clone());
    let spread = read["spreads"][0]["id"].clone();
    let pages: Vec<Value> =
        read["spreads"].as_array().unwrap().iter().flat_map(|s| s["pages"].as_array().unwrap().clone()).map(|p| p["id"].clone()).collect();
    let master = read["masterPages"][0]["id"].clone();
    let frame = json!({"x": 40, "y": 600, "width": 100, "height": 50});
    let range = json!({"start": 0, "end": 5});
    let calls: Vec<(&str, Value)> = vec![
        ("frame.add", json!({"spread": spread, "frame": frame, "text": "New"})),
        ("path.add", json!({"spread": spread, "d": "M 10 10 L 100 100"})),
        ("file.place", json!({"path": "missing.png", "id": graphic})),
        ("object.set", json!({"ids": [alpha], "name": "Mine", "fill": {"swatch": s1}})),
        ("object.transform", json!({"ids": [alpha], "dx": 5})),
        ("arrange.bringToFront", json!({"ids": [empty]})),
        ("arrange.bringForward", json!({"ids": [empty]})),
        ("arrange.sendBackward", json!({"ids": [empty]})),
        ("arrange.sendToBack", json!({"ids": [empty]})),
        ("object.reparent", json!({"ids": [empty], "parent": l1})),
        ("arrange.group", json!({"ids": [empty, graphic]})),
        ("arrange.ungroup", json!({"ids": [group]})),
        ("edit.delete", json!({"ids": [empty]})),
        ("edit.duplicate", json!({"ids": [empty], "offset": [10, 10]})),
        ("arrange.align", json!({"ids": [empty, graphic], "edge": "left"})),
        ("arrange.distribute", json!({"ids": [empty, graphic, alpha], "axis": "horizontal"})),
        ("object.fit", json!({"ids": [graphic], "fit": "centerContent"})),
        ("object.combine", json!({"ids": [empty, graphic], "operation": "union"})),
        ("frame.fitText", json!({"ids": [alpha]})),
        ("story.replaceRange", json!({"id": story, "range": range, "text": "Gamma"})),
        ("text.char", json!({"id": story, "range": range, "attrs": {"fontSize": 20}})),
        ("text.para", json!({"id": story, "range": range, "attrs": {"spaceBefore": 6}})),
        ("style.paragraph.apply", json!({"id": story, "range": range, "style": style("P1")})),
        ("style.character.apply", json!({"id": story, "range": range, "style": style("C1")})),
        ("text.insertSpecial", json!({"id": story, "at": 2, "character": "columnBreak"})),
        ("footnote.insert", json!({"id": story, "at": 2, "text": "Note"})),
        ("frame.thread", json!({"from": alpha, "to": empty})),
        ("frame.unthread", json!({"id": alpha})),
        ("style.paragraph.add", json!({"name": "P2"})),
        ("style.paragraph.edit", json!({"id": style("P1"), "chars": {"fontSize": 14}})),
        ("style.paragraph.delete", json!({"id": style("P1")})),
        ("style.character.add", json!({"name": "C2"})),
        ("style.character.edit", json!({"id": style("C1"), "chars": {"fontSize": 14}})),
        ("style.character.delete", json!({"id": style("C1")})),
        ("style.object.add", json!({"name": "O2"})),
        ("style.object.edit", json!({"id": style("O1"), "fill": {"swatch": s2}})),
        ("style.object.delete", json!({"id": style("O1")})),
        ("style.object.apply", json!({"ids": [graphic], "style": style("O1")})),
        ("swatch.add", json!({"name": "S3", "color": {"cmyk": [0, 0, 1, 0]}})),
        ("swatch.set", json!({"id": s1, "color": {"cmyk": [0.5, 0.5, 0, 0]}})),
        ("swatch.delete", json!({"id": s1, "replaceWith": s2})),
        ("page.add", json!({"before": pages[0]})),
        ("page.delete", json!({"ids": [pages[1]]})),
        ("page.move", json!({"ids": [pages[1]], "before": pages[0]})),
        ("page.set", json!({"ids": [pages[0]], "margins": {"top": 10, "bottom": 10, "inside": 10, "outside": 10}})),
        ("spread.duplicate", json!({"id": spread})),
        ("file.setup", json!({"width": 500})),
        ("masterPage.add", json!({"prefix": "B"})),
        ("masterPage.set", json!({"id": master, "name": "Main"})),
        ("masterPage.delete", json!({"id": master})),
        ("page.overrideMasterItems", json!({"id": pages[0]})),
        ("layer.new", json!({"name": "L3"})),
        ("layer.set", json!({"id": l1, "name": "Mine"})),
        ("layer.delete", json!({"id": l2})),
        ("layer.move", json!({"id": l2, "before": l1})),
        ("table.insert", json!({"id": story, "at": 0, "rows": 2, "columns": 2})),
        ("table.insertRow", json!({"id": table, "at": 1})),
        ("table.insertColumn", json!({"id": table, "at": 1})),
        ("table.deleteRow", json!({"id": table, "row": 0})),
        ("table.deleteColumn", json!({"id": table, "column": 0})),
        ("table.merge", json!({"id": table, "cells": {"from": {"row": 0, "column": 0}, "to": {"row": 0, "column": 1}}})),
        ("table.unmerge", json!({"id": table, "cell": {"row": 0, "column": 0}})),
        ("table.setRowHeight", json!({"id": table, "row": 0, "height": 30})),
        ("table.setColumnWidth", json!({"id": table, "column": 0, "width": 60})),
        ("table.setCell", json!({"id": table, "cells": {"from": {"row": 0, "column": 0}, "to": {"row": 0, "column": 0}}, "text": "x"})),
        ("table.delete", json!({"id": table})),
    ];
    let asked: BTreeSet<&str> = calls.iter().map(|(command, _)| *command).collect();
    let offered: BTreeSet<&str> = kition_layout_kit::agent::catalog::kept().into_iter().filter(|k| k.mutates).map(|k| k.id).collect();
    assert_eq!(asked, offered, "a row for every offered write");
    let mut model = Exchange::new();
    let mut failures = Vec::new();
    for (command, params) in &calls {
        let under = match doc.under(command, params) {
            Ok(Some(under)) => serde_json::to_value(under).unwrap(),
            // No answer: the SDK holds the command's targets (`ids` of `shape:` ids) whole, every
            // field and place, as the guard sees them (typed in the parameters).
            Ok(None) if targets(&doc, command) => continue,
            // A new swatch or style rests on nothing that exists: its name is made unique, and the
            // editor's own command declares nothing either (declarations_independent.rs rows).
            Ok(None) if CREATES_FROM_VALUES.contains(command) => continue,
            Ok(None) => {
                failures.push(format!("{command}: no premise answer and no targets (holds nothing)"));
                continue;
            }
            Err(error) => {
                failures.push(format!("{command}: {error}"));
                continue;
            }
        };
        let mut named: Vec<Value> = Vec::new();
        named.extend(under["premises"].as_array().into_iter().flatten().map(|p| p["id"].clone()));
        named.extend(under["within"].as_array().into_iter().flatten().map(|w| w["parent"].clone()));
        named.extend(under["objects"].as_array().into_iter().flatten().cloned());
        if named.is_empty() {
            failures.push(format!("{command}: names nothing: {under}"));
        }
        for id in named {
            if id == "layout" {
                continue;
            }
            let Some(text) = id.as_str() else {
                failures.push(format!("{command}: names {id}, which is no tool id: {under}"));
                continue;
            };
            if model.batch(&mut doc, &json!({"ops": [], "load": [{"target": text}]}), true).is_err() {
                failures.push(format!("{command}: names {id}, which the object model does not know: {under}"));
            }
        }
    }
    assert!(failures.is_empty(), "{} of {} writes:\n{}", failures.len(), calls.len(), failures.join("\n"));
}
