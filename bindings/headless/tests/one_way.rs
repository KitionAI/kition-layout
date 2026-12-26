//! One way per thing: what an agent is offered is exactly what the kit takes, through the kits'
//! MCP server's tools on the `kition-layout` executable, as an agent calls them.
//!
//! - The guide's start section stays within 3,500 characters, and every example in the guide runs
//!   as written from a new document.
//! - Written forms: each command offered lists exactly the members it takes; an unlisted one is
//!   refused naming it; each member of a fill, a stroke, corners, sides, margins, a frame and a
//!   colour is taken, and an unlisted one refused.
//! - Each command and parameter `kit.json` keeps for a person (`agent.editorOnly`) is refused,
//!   naming the kept way, and is not listed; every command the kit has is either offered or kept.
//! - Read and write use one name: each item `layout_inspect` reads, its `frame`, `fill`, `stroke`,
//!   `corners`, `opacity`, `blend`, `wrap` and `textOptions` written back with `object.set` and
//!   `object.transform`, reads the same.
//! - On the kit's own files (`conformance/*.klayout`): two runs of two steps with `basis` are not
//!   refused, and a layout saves unchanged, keeping its ids. (No file another program made is in
//!   the repository; these are files the kit wrote itself.)
//! - Ids are typed in every read and answer; a bare number or an id of another kind is refused
//!   naming the form; `on` and `target` name nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");
const MANIFEST: &str = include_str!("../../../kit.json");
const AGENT: &str = "agent-one-way";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(MANIFEST).unwrap()
}

/// `agent.editorOnly`: each key with what an agent uses instead.
fn closed() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["agent"]["editorOnly"].as_object().unwrap().iter().map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned())).collect()
}

/// The commands an agent is offered: the kit's own list in its agent face.
fn offered() -> BTreeSet<String> {
    kition_layout_kit::agent::catalog::kept()
        .into_iter()
        .map(|k| k.id.to_owned())
        .chain(kition_layout_kit::agent::catalog::PASSTHROUGH.iter().map(|id| (*id).to_owned()))
        .collect()
}

struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-layout-one-way-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-layout"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), AGENT).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    /// The refusal's message: the call must not run.
    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(output) => panic!("{tool} {input} ran: {}", output.output),
            Err(error) => format!("{} {}", error.message, error.structured()),
        }
    }

    /// One `layout_run` of steps; the steps' answers.
    async fn run(&self, path: &str, steps: Value) -> Vec<Value> {
        let ran = self.ok("layout_run", json!({ "path": path, "steps": steps })).await;
        ran["completed"].as_array().unwrap().iter().map(|step| step["result"].clone()).collect()
    }

    async fn step(&self, path: &str, command: &str, params: Value) -> Value {
        self.run(path, json!([{ "command": command, "params": params }])).await.remove(0)
    }

    async fn step_refused(&self, path: &str, command: &str, params: Value) -> String {
        self.refused("layout_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await
    }

    async fn read(&self, path: &str) -> Value {
        self.ok("layout_inspect", json!({ "path": path })).await["details"].clone()
    }

    async fn listed(&self, path: &str, command: &str) -> Option<Value> {
        let answer = self.ok("layout_commands", json!({ "path": path, "query": command })).await;
        answer["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).cloned()
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn items(details: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for spread in details["spreads"].as_array().unwrap().iter().chain(details["masterPages"].as_array().unwrap()) {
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

fn item(details: &Value, id: &Value) -> Value {
    items(details).into_iter().find(|i| &i["id"] == id).unwrap_or_else(|| panic!("no item {id}"))
}

// The scenario of an agent making a layout from nothing.

#[tokio::test(flavor = "multi_thread")]
async fn a_layout_made_from_nothing() {
    let ws = Workspace::new("scenario");
    let path = "Zine.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let new = ws.read(path).await;
    println!("new: spread {} page {} layer {}", new["spreads"][0]["id"], new["spreads"][0]["pages"][0]["id"], new["layers"][0]["id"]);
    let r = ws
        .run(
            path,
            json!([
                { "command": "file.setup", "params": { "facingPages": true } },
                { "command": "page.add", "params": { "count": 2 }, "as": "pages" },
                { "command": "swatch.add", "params": { "name": "Ocean", "color": { "cmyk": [1, 0.3, 0, 0.1] } }, "as": "ocean" },
                { "command": "style.paragraph.add", "params": { "name": "Body", "chars": { "fontSize": 11 } }, "as": "body" },
                { "command": "style.character.add", "params": { "name": "Strong", "chars": { "fontStyle": "Bold" } }, "as": "strong" },
                { "command": "masterPage.add", "params": { "name": "Folio" }, "as": "master" },
            ]),
        )
        .await;
    let (ocean, body, strong, master) = (r[2]["id"].clone(), r[3]["id"].clone(), r[4]["id"].clone(), r[5]["id"].clone());
    let details = ws.read(path).await;
    assert_eq!(details["document"]["facingPages"], true);
    let spreads = details["spreads"].as_array().unwrap().clone();
    assert!(spreads.len() >= 2, "{details}");
    let (first, second) = (spreads[0]["id"].clone(), spreads[1]["id"].clone());
    let page2 = spreads[1]["pages"][0]["id"].clone();
    // A folio on the master, a box with the ocean swatch, two threaded frames, a picture.
    let png = {
        let mut bytes = Vec::new();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 40, 40, 255]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    };
    std::fs::write(ws.dir.join("photo.png"), png).unwrap();
    let r = ws
        .run(
            path,
            json!([
                { "command": "frame.add", "params": { "spread": master, "frame": { "x": 36, "y": 750, "width": 100, "height": 20 }, "text": "Folio" } },
                { "command": "frame.add", "params": { "spread": first, "frame": { "x": 36, "y": 36, "width": 200, "height": 120 }, "shape": "rectangle", "content": "unassigned", "fill": { "swatch": ocean } }, "as": "box" },
                { "command": "frame.add", "params": { "spread": second, "frame": { "x": 36, "y": 200, "width": 240, "height": 80 }, "text": "The tide comes in twice a day.\nIt goes out twice too." }, "as": "a" },
                { "command": "frame.add", "params": { "spread": second, "frame": { "x": 648, "y": 36, "width": 240, "height": 300 }, "content": "text" }, "as": "b" },
                { "command": "frame.thread", "params": { "from": "$a", "to": "$b" } },
                { "command": "style.paragraph.apply", "params": { "id": "$a", "style": body } },
                { "command": "style.character.apply", "params": { "id": "$a", "range": { "start": 4, "end": 8 }, "style": strong } },
                { "command": "file.place", "params": { "path": "photo.png", "spread": first, "frame": { "x": 300, "y": 36, "width": 120, "height": 90 } } },
                { "command": "table.insert", "params": { "id": "$a", "at": 0, "rows": 2, "columns": 2 }, "as": "t" },
                { "command": "table.setCell", "params": { "id": "$t", "cells": { "from": { "row": 0, "column": 0 }, "to": { "row": 0, "column": 0 } }, "text": "Low" } },
                { "command": "page.set", "params": { "ids": [page2], "masterPage": master } },
            ]),
        )
        .await;
    println!("made: {r:?}");
    let details = ws.read(path).await;
    println!("{}", serde_json::to_string_pretty(&details["stories"]).unwrap());
    let preview = ws.ok("layout_inspect", json!({ "path": path, "preview": true })).await;
    assert!(preview.get("details").is_some());
    let exported = ws.ok("layout_export", json!({ "path": path, "to": "Zine.pdf" })).await;
    println!("export: {exported}");
    assert!(std::fs::read(ws.dir.join("Zine.pdf")).unwrap().starts_with(b"%PDF"));
    ws.close().await;
}

/// Placing into a frame named never takes away what the frame holds: a picture into a frame with
/// text is refused, naming the frame and the ways that keep the text, a text file into it goes on
/// after the text, and a text file into a picture's frame is refused.
#[tokio::test(flavor = "multi_thread")]
async fn placing_into_a_frame_keeps_what_it_holds() {
    let ws = Workspace::new("placing");
    let path = "Page.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let spread = ws.read(path).await["spreads"][0]["id"].clone();
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([20, 140, 40, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    std::fs::write(ws.dir.join("photo.png"), &png).unwrap();
    std::fs::write(ws.dir.join("clip.wav"), b"RIFF").unwrap();
    std::fs::write(ws.dir.join("notes.txt"), "Placed").unwrap();
    let boxed = |x: u32| json!({ "x": x, "y": 36, "width": 120, "height": 90 });
    let frame = |x: u32, content: Value| {
        let mut params = json!({ "spread": spread, "frame": boxed(x) });
        params.as_object_mut().unwrap().extend(content.as_object().unwrap().clone());
        params
    };
    let full = ws.step(path, "frame.add", frame(36, json!({ "text": "Kept text" }))).await["id"].clone();
    let empty = ws.step(path, "frame.add", frame(200, json!({ "content": "text" }))).await["id"].clone();
    let story = |details: &Value, id: &Value| {
        let story = item(details, id)["story"].clone();
        details["stories"].as_array().unwrap().iter().find(|s| s["id"] == story).cloned().unwrap_or(Value::Null)
    };

    let before = ws.read(path).await;
    for file in ["photo.png", "clip.wav"] {
        let refused = ws.step_refused(path, "file.place", json!({ "path": file, "id": full })).await;
        assert!(refused.contains(full.as_str().unwrap()) && refused.contains("holds text"), "{file}: {refused}");
        assert!(refused.contains("story.replaceRange") && refused.contains("spread"), "what to do instead: {refused}");
    }
    assert_eq!(ws.read(path).await["stories"], before["stories"], "the text is there");

    // An empty text frame takes a picture.
    ws.step(path, "file.place", json!({ "path": "photo.png", "id": empty })).await;
    assert_eq!(item(&ws.read(path).await, &empty)["kind"], "image");
    // A text file goes on after the text of the frame, and not into the picture's frame.
    assert_eq!(ws.step(path, "file.place", json!({ "path": "notes.txt", "id": full })).await["id"], full);
    let details = ws.read(path).await;
    assert_eq!(story(&details, &full)["preview"], "Kept text\nPlaced", "{details}");
    let refused = ws.step_refused(path, "file.place", json!({ "path": "notes.txt", "id": empty })).await;
    assert!(refused.contains(empty.as_str().unwrap()) && refused.contains("picture"), "{refused}");
    assert_eq!(item(&ws.read(path).await, &empty)["kind"], "image", "the picture is there");
    ws.close().await;
}

/// A layout file is no picture or text: `file.place` says so and makes nothing (it answered an
/// empty frame as if the file were in it, and put the file's objects beside it).
#[tokio::test(flavor = "multi_thread")]
async fn placing_a_layout_file_is_refused() {
    let ws = Workspace::new("placing-layout");
    let path = "Page.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let spread = ws.read(path).await["spreads"][0]["id"].clone();
    let boxed = json!({ "x": 36, "y": 36, "width": 120, "height": 90 });
    ws.step(path, "frame.add", json!({ "spread": spread, "frame": boxed, "text": "Text" })).await;
    std::fs::copy(ws.dir.join(path), ws.dir.join("Other.klayout")).unwrap();
    let before = ws.read(path).await;
    let place = json!({ "path": "Other.klayout", "spread": spread, "frame": boxed });
    let refused = ws.step_refused(path, "file.place", place).await;
    assert!(refused.contains("Other.klayout") && refused.contains("picture"), "{refused}");
    assert_eq!(items(&ws.read(path).await).len(), items(&before).len());
    ws.close().await;
}

/// A page's section is still at that page after the page before it is deleted, in the file too.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_page_keeps_a_later_pages_numbering() {
    let ws = Workspace::new("sections");
    let path = "Book.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let mut made = LayoutDocument::open(path, &std::fs::read(ws.dir.join(path)).unwrap()).unwrap();
    made.execute("layout.documentSetup", json!({ "pages": 3 })).unwrap();
    made.execute("layout.section", json!({ "page": 3, "startNumber": 20, "marker": "Appendix" })).unwrap();
    std::fs::write(ws.dir.join(path), made.save(None).unwrap()).unwrap();
    let pages: Vec<Value> = ws.read(path).await["spreads"].as_array().unwrap().iter().flat_map(|s| s["pages"].as_array().unwrap().clone()).collect();
    assert_eq!(pages.len(), 3);
    ws.step(path, "page.delete", json!({ "ids": [pages[1]["id"]] })).await;
    let saved = LayoutDocument::open(path, &std::fs::read(ws.dir.join(path)).unwrap()).unwrap().inspect().unwrap();
    let sections = saved["sections"].as_array().unwrap();
    assert_eq!(sections.len(), 2, "{sections:?}");
    assert_eq!((&sections[1]["marker"], &sections[1]["startNumber"]), (&json!("Appendix"), &json!(20)), "{sections:?}");
    ws.close().await;
}

/// The kit's own files, written by its generators.
const CORPUS: &[(&str, &[u8])] = &[
    ("basic.klayout", include_bytes!("../../../conformance/basic.klayout")),
    ("overflow.klayout", include_bytes!("../../../conformance/overflow.klayout")),
    ("check-overset.klayout", include_bytes!("../../../conformance/check-overset.klayout")),
    ("check-empty-frame.klayout", include_bytes!("../../../conformance/check-empty-frame.klayout")),
];

/// `value` with every number as a float: 1 and 1.0 are one number.
fn numeric(value: &Value) -> Value {
    match value {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(items) => Value::Array(items.iter().map(numeric).collect()),
        Value::Object(fields) => Value::Object(fields.iter().map(|(k, v)| (k.clone(), numeric(v))).collect()),
        other => other.clone(),
    }
}

fn members(listed: &Value) -> BTreeSet<String> {
    let schema = if listed.get("schema").is_some() { &listed["schema"] } else { listed };
    let props = if schema.get("properties").is_some() { &schema["properties"] } else { schema };
    props.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

// The guide.

fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    GUIDE[from..to].trim()
}

struct Call {
    tool: String,
    input: Value,
    answer: Option<String>,
}

fn examples() -> Vec<Vec<Call>> {
    fn finish(text: &mut String, calls: &mut Vec<Call>) {
        let call = std::mem::take(text);
        if call.trim().is_empty() {
            return;
        }
        let (tool, input) = call.trim().split_once(' ').unwrap_or_else(|| panic!("a call is `<tool> <input>`: {call}"));
        let input = serde_json::from_str(input).unwrap_or_else(|error| panic!("{tool}'s input is JSON ({error}): {input}"));
        calls.push(Call { tool: tool.to_owned(), input, answer: None });
    }
    let mut blocks = Vec::new();
    for block in GUIDE.split("```json").skip(1) {
        let block = block.split("```").next().unwrap();
        let (mut calls, mut text) = (Vec::new(), String::new());
        for line in block.lines() {
            if let Some(answer) = line.strip_prefix("→ ") {
                finish(&mut text, &mut calls);
                calls.last_mut().unwrap().answer = Some(answer.to_owned());
            } else if line.starts_with("layout_") {
                finish(&mut text, &mut calls);
                text = line.to_owned();
            } else {
                text.push('\n');
                text.push_str(line);
            }
        }
        finish(&mut text, &mut calls);
        blocks.push(calls);
    }
    blocks
}

fn codes(diagnostics: &Value) -> Vec<String> {
    diagnostics.as_array().unwrap().iter().map(|d| d["code"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let length = start().chars().count();
    assert!(length <= 3_500, "the start section is {length} characters");
    for said in ["shape:", "story:", "spread:", "swatch:", "frame", "range", "\"as\"", "layout_check"] {
        assert!(start().contains(said), "the start section says `{said}`");
    }
    for unsaid in ["text.select", "\"selection\"", "caret", "layout_batch", "item:<"] {
        assert!(!GUIDE.contains(unsaid), "the guide does not teach `{unsaid}`");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_example_in_the_guide_runs_as_written() {
    let blocks = examples();
    assert!(blocks.len() >= 2, "the start example and the one below it: {}", blocks.len());
    assert!(blocks[0].iter().any(|call| call.tool == "layout_create"), "the start section's example comes first");
    for (n, calls) in blocks.iter().enumerate() {
        let ws = Workspace::new(&format!("example-{n}"));
        for call in calls {
            let got = ws.ok(&call.tool, call.input.clone()).await;
            if call.tool == "layout_run" {
                let steps = call.input["steps"].as_array().unwrap();
                assert_eq!(got["completed"].as_array().map(Vec::len), Some(steps.len()), "example {n}: every step runs: {got}");
            }
            if let Some(said) = call.answer.as_deref() {
                let said: Value = serde_json::from_str(said).unwrap();
                assert_eq!(codes(&got["diagnostics"]), codes(&said["diagnostics"]), "example {n}: {}: {got}", call.tool);
            }
        }
        ws.close().await;
    }
}

// Written forms.

#[tokio::test(flavor = "multi_thread")]
async fn each_command_offered_lists_exactly_the_members_it_takes() {
    // Every command the kit has is offered or kept for a person.
    let doc = LayoutDocument::create("Plan.klayout", 612, 792).unwrap();
    let kept: BTreeSet<String> = closed().into_iter().map(|(key, _)| key).filter(|key| !key.contains('#')).collect();
    let defaults = ["file.inspect", "file.render", "file.export"];
    let neither: Vec<String> = doc
        .commands()
        .into_iter()
        .map(|command| command.id)
        .filter(|id| !offered().contains(id) && !kept.contains(id) && !defaults.contains(&id.as_str()))
        .collect();
    assert!(neither.is_empty(), "neither offered nor kept for a person: {neither:?}");
    for id in &kept {
        assert!(!offered().contains(id), "{id} is both offered and kept for a person");
    }
    let ws = Workspace::new("written-forms");
    ws.ok("layout_create", json!({ "path": "Plan.klayout" })).await;
    for id in offered() {
        let listed = ws.listed("Plan.klayout", &id).await.unwrap_or_else(|| panic!("{id} is listed"));
        let Some(kept) = kition_layout_kit::agent::catalog::find(&id) else { continue };
        let want: BTreeSet<String> = kept.schema.as_object().unwrap().keys().cloned().collect();
        assert_eq!(members(&listed["params"]), want, "{id} lists exactly what it takes: {listed}");
        let refused = ws.step_refused("Plan.klayout", &id, json!({ "zzz": 1 })).await;
        assert!(refused.contains("zzz"), "{id}: an unlisted member is refused by name: {refused}");
    }
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn each_member_of_a_value_is_taken_and_an_unlisted_one_refused() {
    let ws = Workspace::new("values");
    let path = "Values.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let colors = [
        json!({ "rgb": "#1E3A5F" }),
        json!({ "cmyk": [0.1, 0.2, 0.3, 0.4] }),
        json!({ "gray": 0.25 }),
        json!({ "spot": "Harbour Blue", "fallback": { "cmyk": [1, 0.4, 0, 0] } }),
    ];
    let mut swatches = Vec::new();
    for (i, color) in colors.iter().enumerate() {
        let name = if color.get("spot").is_some() { json!(null) } else { json!(format!("C{i}")) };
        let mut params = json!({ "color": color });
        if !name.is_null() {
            params["name"] = name;
        }
        swatches.push(ws.step(path, "swatch.add", params).await["id"].clone());
    }
    let details = ws.read(path).await;
    for (id, color) in swatches.iter().zip(&colors) {
        let read = details["swatches"].as_array().unwrap().iter().find(|s| &s["id"] == id).unwrap();
        assert_eq!(numeric(&read["color"]), numeric(color), "a colour reads as it was written: {read}");
    }
    for (bad, says) in [
        (json!({ "hex": "#000000" }), "kdm.Color"),
        (json!({ "cmyk": [10, 20, 30, 40] }), "kdm.Color"),
        (json!("#000000"), "kdm.Color"),
        (json!([0, 0, 0]), "kdm.Color"),
    ] {
        let refused = ws.step_refused(path, "swatch.add", json!({ "name": "Bad", "color": bad })).await;
        assert!(refused.contains(says), "{bad}: {refused}");
    }
    let spread = details["spreads"][0]["id"].clone();
    let made = ws
        .step(
            path,
            "frame.add",
            json!({ "spread": spread, "frame": { "x": 10, "y": 10, "width": 100, "height": 60 }, "content": "text", "text": "Hi" }),
        )
        .await;
    let id = made["id"].clone();
    let sw = swatches[1].clone();
    let writes = [
        json!({ "fill": { "swatch": sw, "tint": 0.5 } }),
        json!({ "stroke": { "swatch": sw, "tint": 0.5, "width": 2, "align": "inside", "cap": "round", "join": "bevel", "miterLimit": 6, "start": "barbed", "end": "circle" } }),
        json!({ "corners": { "topLeft": { "shape": "rounded", "size": 4 }, "topRight": { "shape": "bevel", "size": 6 }, "bottomRight": { "shape": "none", "size": 0 }, "bottomLeft": { "shape": "inset", "size": 2 } } }),
        json!({ "wrap": { "mode": "boundingBox", "offset": { "left": 1, "top": 2, "right": 3, "bottom": 4 }, "invert": false } }),
        json!({ "textOptions": { "columns": 2, "gutter": 9, "inset": { "left": 1, "top": 2, "right": 3, "bottom": 4 }, "verticalJustification": "center" } }),
        json!({ "opacity": 0.5, "blend": "multiply" }),
        json!({ "name": "Box", "hidden": false, "locked": false, "nonprinting": true, "altText": "A box" }),
    ];
    for write in &writes {
        let mut params = write.clone();
        params["ids"] = json!([id]);
        ws.step(path, "object.set", params).await;
        let read = item(&ws.read(path).await, &id);
        for (key, value) in write.as_object().unwrap() {
            assert_eq!(numeric(&read[key]), numeric(value), "object.set {key} reads back as written: {read}");
        }
    }
    for (member, bad) in [
        ("fill", json!({ "swatch": sw, "color": { "rgb": "#000000" } })),
        ("stroke", json!({ "weight": 2 })),
        ("stroke", json!({ "cap": "butt" })),
        ("corners", json!({ "topLeft": { "shape": "rounded", "size": 4 } })),
        ("corners", json!(4)),
        ("wrap", json!({ "mode": "boundingBox", "offset": [1, 2, 3, 4] })),
        ("textOptions", json!({ "inset": 4 })),
        ("fill", json!({ "swatch": "Black" })),
    ] {
        let refused = ws.step_refused(path, "object.set", json!({ "ids": [id], member: bad })).await;
        assert!(refused.contains(member), "{member} {bad}: {refused}");
    }
    let page = details["spreads"][0]["pages"][0]["id"].clone();
    ws.step(path, "page.set", json!({ "ids": [page], "margins": { "top": 10, "bottom": 20, "inside": 30, "outside": 40 } })).await;
    let read = ws.read(path).await;
    assert_eq!(numeric(&read["spreads"][0]["pages"][0]["margins"]), numeric(&json!({ "top": 10, "bottom": 20, "inside": 30, "outside": 40 })));
    let refused = ws.step_refused(path, "page.set", json!({ "ids": [page], "margins": { "left": 1, "top": 1, "right": 1, "bottom": 1 } })).await;
    assert!(refused.contains("inside"), "{refused}");
    let refused = ws.step_refused(path, "object.transform", json!({ "ids": [id], "frame": { "x": 0, "y": 0, "w": 10, "h": 10 } })).await;
    assert!(refused.contains("is not a member of a frame"), "{refused}");
    ws.close().await;
}

// Closed commands.

#[tokio::test(flavor = "multi_thread")]
async fn each_command_kept_for_a_person_is_refused_naming_the_kept_way() {
    let ws = Workspace::new("closed");
    ws.ok("layout_create", json!({ "path": "Plan.klayout" })).await;
    let before = ws.read("Plan.klayout").await;
    let closed = closed();
    assert!(closed.len() > 350, "{}", closed.len());
    for (key, instead) in &closed {
        let (command, params) = match key.split_once('#') {
            Some((command, param)) => (command.to_owned(), Value::Object([(param.to_owned(), json!("x"))].into_iter().collect())),
            None => (key.clone(), json!({})),
        };
        let refused = ws.step_refused("Plan.klayout", &command, params).await;
        assert!(refused.contains(instead.as_str()), "{key}: the refusal names `{instead}`: {refused}");
        if !key.contains('#') {
            assert!(ws.listed("Plan.klayout", &command).await.is_none(), "{key} is not listed");
        }
    }
    assert_eq!(ws.read("Plan.klayout").await, before, "nothing ran");
    ws.close().await;
}

// Ids.

#[tokio::test(flavor = "multi_thread")]
async fn ids_are_typed_everywhere_and_nothing_else_names_an_object() {
    let ws = Workspace::new("ids");
    std::fs::write(ws.dir.join("basic.klayout"), CORPUS[0].1).unwrap();
    let read = ws.read("basic.klayout").await;
    for (list, prefix) in [("spreads", "spread:"), ("layers", "layer:"), ("stories", "story:"), ("swatches", "swatch:"), ("styles", "style:")] {
        for object in read[list].as_array().unwrap() {
            assert!(object["id"].as_str().is_some_and(|id| id.starts_with(prefix)), "{list}: {object}");
        }
    }
    for page in read["spreads"].as_array().unwrap().iter().flat_map(|s| s["pages"].as_array().unwrap()) {
        assert!(page["id"].as_str().unwrap().starts_with("page:"), "{page}");
    }
    for editor in ["selection", "activeLayer", "tool", "keyObject", "placeQueue", "selectionContent"] {
        assert!(read.get(editor).is_none(), "no editor state `{editor}`");
    }
    let all = items(&read);
    let first = all[0]["id"].as_str().unwrap().to_owned();
    let number: u64 = first.trim_start_matches("shape:").parse().unwrap();
    let layer = read["layers"][0]["id"].clone();
    for (given, says) in [
        (json!([number]), "`shape:…`"),
        (json!([number.to_string()]), "`shape:…`"),
        (json!([layer]), "a `layer:` id"),
        (json!(["shape:999999"]), "no such"),
    ] {
        let refused = ws.step_refused("basic.klayout", "edit.delete", json!({ "ids": given })).await;
        assert!(refused.contains(says), "{given}: {refused}");
    }
    let refused = ws.step_refused("basic.klayout", "edit.delete", json!({})).await;
    assert!(refused.contains("ids"), "no selection stands in: {refused}");
    let refused = ws
        .refused(
            "layout_run",
            json!({ "path": "basic.klayout", "steps": [{ "command": "object.set", "on": [first], "params": { "ids": [first], "name": "x" } }] }),
        )
        .await;
    assert!(refused.contains("on"), "`on` names nothing: {refused}");
    // A diagnostic and its fix name objects as the commands take them.
    std::fs::write(ws.dir.join("empty.klayout"), CORPUS[3].1).unwrap();
    let checked = ws.ok("layout_check", json!({ "path": "empty.klayout" })).await;
    let found = checked["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "layout.empty-frame").unwrap().clone();
    assert!(found["target"]["objectId"].as_str().unwrap().starts_with("shape:"), "{found}");
    ws.step("empty.klayout", found["fix"]["command"].as_str().unwrap(), found["fix"]["params"].clone()).await;
    ws.close().await;
}

// Read and write.

#[tokio::test(flavor = "multi_thread")]
async fn each_item_read_written_back_reads_the_same() {
    let ws = Workspace::new("read-write");
    let path = "basic.klayout";
    std::fs::write(ws.dir.join(path), CORPUS[0].1).unwrap();
    let read = ws.read(path).await;
    let spread = read["spreads"][0]["id"].clone();
    // A turned and mirrored frame, as well as the file's own items.
    let made = ws.step(path, "frame.add", json!({ "spread": spread, "frame": { "x": 40, "y": 60, "width": 120, "height": 80, "rotation": 30, "flipV": true }, "content": "unassigned" })).await;
    let read = ws.read(path).await;
    let turned = item(&read, &made["id"]);
    assert_eq!(
        numeric(&turned["frame"]),
        numeric(&json!({ "x": 40, "y": 60, "width": 120, "height": 80, "rotation": 30, "flipV": true })),
        "{turned}"
    );
    for it in read["spreads"].as_array().unwrap().iter().flat_map(|s| s["items"].as_array().unwrap()) {
        let id = it["id"].clone();
        let mut set = json!({ "ids": [id] });
        for key in kition_layout_kit::agent::catalog::SET_MEMBERS {
            if let Some(v) = it.get(key) {
                set[key] = v.clone();
            }
        }
        ws.step(path, "object.set", set).await;
        if it.get("shear").is_none() {
            ws.step(path, "object.transform", json!({ "ids": [id], "frame": it["frame"] })).await;
        }
    }
    assert_eq!(ws.read(path).await["spreads"], read["spreads"], "every item reads as it was");
    ws.close().await;
}

// Runs with basis on the kit's files.

#[tokio::test(flavor = "multi_thread")]
async fn two_runs_of_two_steps_with_basis_are_not_refused_on_the_corpus() {
    let ws = Workspace::new("basis");
    for (name, bytes) in CORPUS {
        std::fs::write(ws.dir.join(name), bytes).unwrap();
        for round in 0..2 {
            let read = ws.ok("layout_inspect", json!({ "path": name })).await;
            let basis = read["revision"].clone();
            let details = &read["details"];
            let spread = details["spreads"][0]["id"].clone();
            let steps = match items(details).first() {
                Some(first) => json!([
                    { "command": "object.set", "params": { "ids": [first["id"]], "name": format!("Round {round}") } },
                    { "command": "object.transform", "params": { "ids": [first["id"]], "dx": 2, "dy": 0 } },
                ]),
                None => json!([
                    { "command": "frame.add", "as": "f", "params": { "spread": spread, "frame": { "x": 10, "y": 10, "width": 50, "height": 50 } } },
                    { "command": "object.set", "params": { "ids": ["$f"], "name": format!("Round {round}") } },
                ]),
            };
            let ran = ws.ok("layout_run", json!({ "path": name, "basis": basis, "steps": steps })).await;
            assert_eq!(ran["completed"].as_array().map(Vec::len), Some(2), "{name} round {round}: {ran}");
        }
    }
    ws.close().await;
}

// Open and save unchanged.

#[test]
fn a_layout_saves_unchanged_and_keeps_its_ids() {
    // The kit's own files: the repository holds no file another program made.
    for (name, bytes) in CORPUS {
        let doc = LayoutDocument::open(name, bytes).unwrap();
        let saved = doc.save(None).unwrap();
        let again = LayoutDocument::open(name, &saved).unwrap();
        assert_eq!(again.inspect().unwrap()["spreads"], doc.inspect().unwrap()["spreads"], "{name}: the same items with the same ids");
        assert_eq!(again.save(None).unwrap(), saved, "{name}: a second save writes the same bytes");
    }
}

// Each kept write holds what it reads, by the typed id the guard sees in others' changes.

/// The editor (another program) rewrites the file, as `outside.rs` does: older mtime, new bytes.
fn rewrite(path: &std::path::Path, steps: &[(&str, Value)]) {
    let modified = std::fs::metadata(path).unwrap().modified().unwrap();
    let mut doc = LayoutDocument::open("Held.klayout", &std::fs::read(path).unwrap()).unwrap();
    for (command, params) in steps {
        doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("colleague {command}: {error}"));
    }
    std::fs::write(path, doc.save(None).unwrap()).unwrap();
    std::fs::File::options().write(true).open(path).unwrap().set_modified(modified - std::time::Duration::from_secs(3600)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn each_kept_write_holds_what_it_reads_by_its_typed_id() {
    // The editor's own numbers and names, and the agent's typed ids for the same objects.
    let mut doc = LayoutDocument::create("Held.klayout", 612, 792).unwrap();
    let a = doc.execute("frame.add", json!({"frame": {"x": 20, "y": 20, "width": 200, "height": 80}, "text": "Alpha text", "caret": false})).unwrap();
    let b = doc.execute("frame.add", json!({"frame": {"x": 20, "y": 200, "width": 200, "height": 80}, "text": "Beta text", "caret": false})).unwrap();
    let c = doc.execute("frame.add", json!({"frame": {"x": 300, "y": 200, "width": 100, "height": 80}, "content": "unassigned"})).unwrap();
    for name in ["S1", "S2"] {
        doc.execute("swatch.add", json!({"name": name, "color": {"cmyk": [0.1, 0.2, 0.3, 0.0]}})).unwrap();
    }
    for name in ["L1", "L2"] {
        doc.execute("layer.new", json!({"name": name})).unwrap();
    }
    doc.execute("layout.pages.insert", json!({"count": 1})).unwrap();
    for name in ["P1", "P2"] {
        doc.execute("style.paragraph.add", json!({"name": name, "chars": {"fontFamily": format!("Missing{name}"), "fontStyle": "Regular"}})).unwrap();
    }
    let bytes = doc.save(None).unwrap();
    let ws = Workspace::new("held");
    let path = ws.dir.join("Held.klayout");
    std::fs::write(&path, &bytes).unwrap();
    let read = ws.read("Held.klayout").await;
    let sa = json!(format!("shape:{}", a["id"]));
    let master = read["masterPages"][0]["id"].clone();
    let ta = json!(format!("story:{}", a["story"]));
    let swatch = |name: &str| read["swatches"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()["id"].clone();
    let style = |name: &str| read["styles"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()["id"].clone();
    let layer = |name: &str| read["layers"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()["id"].clone();
    let number = |id: &Value| id.as_str().unwrap().split(':').nth(1).unwrap().parse::<u64>().unwrap();
    let pages: Vec<Value> =
        read["spreads"].as_array().unwrap().iter().flat_map(|s| s["pages"].as_array().unwrap().clone()).map(|p| p["id"].clone()).collect();
    let cmyk = json!({"cmyk": [0.5, 0.5, 0, 0]});
    // (write, the object it holds, the colleague's change of what it reads, an unrelated change)
    let cases: Vec<(&str, Value, Value, (&str, Value), (&str, Value))> = vec![
        (
            "object.set",
            json!({"ids": [sa], "name": "Mine"}),
            sa.clone(),
            ("object.rename", json!({"id": a["id"], "name": "Theirs"})),
            ("object.rename", json!({"id": b["id"], "name": "Theirs"})),
        ),
        (
            "object.set",
            json!({"ids": [sa], "fill": {"swatch": swatch("S1")}}),
            sa.clone(),
            ("object.fill", json!({"ids": [a["id"]], "swatch": "S2"})),
            ("object.fill", json!({"ids": [b["id"]], "swatch": "S2"})),
        ),
        (
            "object.transform",
            json!({"ids": [sa], "dx": 5}),
            sa.clone(),
            ("transform.move", json!({"ids": [a["id"]], "dx": 7, "dy": 0})),
            ("transform.move", json!({"ids": [b["id"]], "dx": 7, "dy": 0})),
        ),
        (
            "story.replaceRange",
            json!({"id": ta, "range": {"start": 0, "end": 5}, "text": "Gamma"}),
            ta.clone(),
            ("story.replaceRange", json!({"story": a["story"], "start": 1, "end": 2, "text": "L"})),
            ("story.replaceRange", json!({"story": b["story"], "start": 1, "end": 2, "text": "E"})),
        ),
        (
            "text.para",
            json!({"id": ta, "range": {"start": 0, "end": 5}, "attrs": {"spaceBefore": 6}}),
            ta.clone(),
            ("story.replaceRange", json!({"story": a["story"], "start": 1, "end": 2, "text": "L"})),
            ("story.replaceRange", json!({"story": b["story"], "start": 1, "end": 2, "text": "E"})),
        ),
        (
            "style.paragraph.apply",
            json!({"id": ta, "range": {"start": 0, "end": 5}, "style": style("P1")}),
            ta.clone(),
            ("story.replaceRange", json!({"story": a["story"], "start": 1, "end": 2, "text": "L"})),
            ("story.replaceRange", json!({"story": b["story"], "start": 1, "end": 2, "text": "E"})),
        ),
        // No premise answer: the SDK holds the targets (`ids`) whole.
        (
            "arrange.align",
            json!({"ids": [sa, json!(format!("shape:{}", c["id"]))], "edge": "left"}),
            sa.clone(),
            ("transform.move", json!({"ids": [a["id"]], "dx": 7, "dy": 0})),
            ("transform.move", json!({"ids": [b["id"]], "dx": 7, "dy": 0})),
        ),
        (
            "masterPage.set",
            json!({"id": master, "name": "Mine"}),
            master.clone(),
            ("layout.parents.set", json!({"parent": "A", "name": "Theirs"})),
            ("object.rename", json!({"id": b["id"], "name": "Theirs"})),
        ),
        (
            "text.char",
            json!({"id": ta, "range": {"start": 0, "end": 5}, "attrs": {"fontSize": 20}}),
            ta.clone(),
            ("story.replaceRange", json!({"story": a["story"], "start": 1, "end": 2, "text": "L"})),
            ("story.replaceRange", json!({"story": b["story"], "start": 1, "end": 2, "text": "E"})),
        ),
        (
            "swatch.set",
            json!({"id": swatch("S1"), "color": cmyk}),
            swatch("S1"),
            ("swatch.set", json!({"name": "S1", "color": {"cmyk": [0.9, 0.0, 0.0, 0.0]}})),
            ("swatch.set", json!({"name": "S2", "color": {"cmyk": [0.9, 0.0, 0.0, 0.0]}})),
        ),
        (
            "style.paragraph.edit",
            json!({"id": style("P1"), "chars": {"fontSize": 14}}),
            style("P1"),
            ("style.paragraph.edit", json!({"name": "P1", "chars": {"fontSize": 18}})),
            ("style.paragraph.edit", json!({"name": "P2", "chars": {"fontSize": 18}})),
        ),
        // A command an agent runs as the editor has it holds what the editor's holds: the font
        // uses of the whole layout (the root).
        (
            "font.replace",
            json!({"fontFamily": "MissingP1", "toFontFamily": "Inter"}),
            json!("layout"),
            ("style.paragraph.edit", json!({"name": "P1", "chars": {"fontStyle": "Italic"}})),
            ("object.rename", json!({"id": b["id"], "name": "Theirs"})),
        ),
        (
            "layer.set",
            json!({"id": layer("L1"), "name": "Mine"}),
            layer("L1"),
            ("layer.set", json!({"id": number(&layer("L1")), "name": "Theirs"})),
            ("layer.set", json!({"id": number(&layer("L2")), "name": "Theirs"})),
        ),
        (
            "page.set",
            json!({"ids": [pages[0]], "margins": {"top": 10, "bottom": 10, "inside": 10, "outside": 10}}),
            pages[0].clone(),
            ("layout.marginsAndColumns", json!({"pages": [0], "margins": 20})),
            ("layout.marginsAndColumns", json!({"pages": [1], "margins": 20})),
        ),
    ];
    for (command, params, held, same, other) in cases {
        for (related, change) in [(true, &same), (false, &other)] {
            std::fs::write(&path, &bytes).unwrap();
            let basis = ws.ok("layout_inspect", json!({"path": "Held.klayout"})).await["revision"].clone();
            rewrite(&path, std::slice::from_ref(change));
            let theirs = std::fs::read(&path).unwrap();
            let answer =
                ws.call("layout_run", &json!({"path": "Held.klayout", "basis": basis, "steps": [{"command": command, "params": params}]})).await;
            if related {
                let error = answer.err().unwrap_or_else(|| panic!("{command} after another's {}: must be refused", change.0)).structured();
                assert_eq!(error["error"]["code"], "conflict", "{command}: {error}");
                assert!(error["conflicts"].to_string().contains(&held.to_string()), "{command}: the conflict names {held}: {error}");
                assert_eq!(std::fs::read(&path).unwrap(), theirs, "{command}: the file is as the other writer left it");
            } else {
                answer.unwrap_or_else(|error| panic!("{command} after another's unrelated {}: {}", change.0, error.structured()));
                assert_ne!(std::fs::read(&path).unwrap(), theirs, "{command}: the write is saved beside the other's");
            }
        }
    }
    ws.close().await;
}

// A check's target, previewed as given.

/// regressions/issue-check-target-preview: each target `layout_check` reports on the conformance
/// fixtures with known problems, passed to `layout_inspect` with `preview: true` unchanged, draws a
/// preview; before, the kit's render command did not declare `objectId` and `part`, so the
/// preview refused the check's own targets.
#[tokio::test(flavor = "multi_thread")]
async fn each_check_target_previews_as_given() {
    let ws = Workspace::new("check-preview");
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance"));
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("check-") && name.ends_with(".klayout"))
        .collect();
    names.sort();
    let mut previewed = 0;
    for name in &names {
        std::fs::copy(dir.join(name), ws.dir.join(name)).unwrap();
        let checked = ws.ok("layout_check", json!({ "path": name })).await;
        for found in checked["diagnostics"].as_array().unwrap() {
            let Some(target) = found.get("target").filter(|target| target.as_object().is_some_and(|members| !members.is_empty())) else { continue };
            let output = ws
                .call("layout_inspect", &json!({ "path": name, "preview": true, "target": target }))
                .await
                .unwrap_or_else(|error| panic!("{name}: {target}: {}", error.structured()));
            assert!(!output.previews.is_empty(), "{name}: {target}: a preview");
            previewed += 1;
        }
    }
    assert!(previewed >= 3, "the fixtures' problems have targets: {previewed}");
    ws.close().await;
}

// A comment on what the tools answered.

/// regressions/issue-comment-typed-ids: `comment.add` takes the ids the tools answer in its
/// anchor, a frame's (`shape:7`), a story's (`story:8`) and a page's (`page:3`), and `comment.list`
/// gives the same ids back; before, it looked them up as stored object ids and refused each. What
/// names nothing the anchor can be on is refused by the name it was given.
#[tokio::test(flavor = "multi_thread")]
async fn a_comment_is_on_what_the_tools_answered() {
    let ws = Workspace::new("comment-ids");
    let path = "Zine.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let new = ws.read(path).await;
    let (spread, page) = (new["spreads"][0]["id"].clone(), new["spreads"][0]["pages"][0]["id"].clone());
    let frame = json!({ "x": 72, "y": 72, "width": 300, "height": 100 });
    let shape = ws.step(path, "frame.add", json!({ "spread": spread, "frame": frame, "text": "The tide comes in" })).await["id"].clone();
    let story = item(&ws.read(path).await, &shape)["story"].clone();

    let anchors = [
        json!({ "ids": [shape] }),
        json!({ "ids": [shape], "page": page, "point": { "x": 4, "y": 8 } }),
        json!({ "ids": [story], "field": "text", "range": { "start": 4, "end": 8 } }),
        json!({ "page": page, "point": { "x": 80, "y": 90 } }),
    ];
    for anchor in &anchors {
        ws.step(path, "comment.add", json!({ "body": "Look here", "anchor": anchor })).await;
    }
    let listed = ws.step(path, "comment.list", json!({})).await;
    let threads = listed["threads"].as_array().unwrap();
    assert_eq!(threads.len(), anchors.len(), "{listed}");
    for (thread, anchor) in threads.iter().zip(&anchors) {
        assert_eq!(thread["orphaned"], false, "{thread}");
        for (key, value) in anchor.as_object().unwrap() {
            assert_eq!(&thread["anchor"][key], value, "{key}: {thread}");
        }
    }
    assert_eq!(threads[2]["anchor"]["quote"], "tide");

    // The threads are on the objects themselves: they follow a frame that moves and end with it.
    ws.step(path, "edit.delete", json!({ "ids": [shape] })).await;
    let listed = ws.step(path, "comment.list", json!({})).await;
    let orphaned: Vec<bool> = listed["threads"].as_array().unwrap().iter().map(|thread| thread["orphaned"].as_bool().unwrap()).collect();
    assert_eq!(orphaned, [true, true, true, false], "{listed}");

    for (anchor, named) in [
        (json!({ "ids": ["shape:9999"] }), "shape:9999"),
        (json!({ "ids": [page] }), page.as_str().unwrap()),
        (json!({ "ids": ["story:9999"], "field": "text", "range": { "start": 0, "end": 1 } }), "story:9999"),
        (json!({ "page": "page:9999", "point": { "x": 1, "y": 1 } }), "page:9999"),
    ] {
        let refused = ws.step_refused(path, "comment.add", json!({ "body": "Nowhere", "anchor": anchor })).await;
        assert!(refused.contains(named), "{anchor}: {refused}");
    }
    ws.close().await;
}

/// Deleting a swatch leaves nothing named after it: what used it, a table's cell and an effect
/// among them, takes `[None]` (it kept the name of a swatch that was gone).
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_swatch_leaves_nothing_named_after_it() {
    let ws = Workspace::new("swatch-gone");
    let path = "Page.klayout";
    ws.ok("layout_create", json!({ "path": path })).await;
    let mut made = LayoutDocument::open(path, &std::fs::read(ws.dir.join(path)).unwrap()).unwrap();
    let mut run = |command: &str, params: Value| made.execute(command, params).unwrap_or_else(|e| panic!("{command}: {e}"));
    run("swatch.add", json!({ "name": "Harbour", "color": { "cmyk": [0.9, 0.3, 0.0, 0.0] } }));
    let frame = run("frame.add", json!({ "frame": { "x": 36, "y": 36, "width": 200, "height": 90 }, "text": "Text\n" }));
    run("object.fill", json!({ "ids": [frame["id"]], "swatch": "Harbour" }));
    run("object.dropShadow", json!({ "ids": [frame["id"]], "color": "Harbour" }));
    run("text.select", json!({ "story": frame["story"], "anchor": 5, "focus": 5 }));
    run("table.insert", json!({ "rows": 2, "columns": 2 }));
    run("table.setCell", json!({ "row": 0, "column": 0, "fill": "Harbour" }));
    std::fs::write(ws.dir.join(path), made.save(None).unwrap()).unwrap();
    let named = || {
        let content = kition_layout_format::container::read(&std::fs::read(ws.dir.join(path)).unwrap()).unwrap().content;
        String::from_utf8(content).unwrap().matches("Harbour").count()
    };
    assert!(named() > 3, "the swatch, the fill, the shadow and the cell: {}", named());

    let swatches = ws.read(path).await["swatches"].clone();
    let harbour = swatches.as_array().unwrap().iter().find(|s| s["name"] == "Harbour").unwrap()["id"].clone();
    ws.step(path, "swatch.delete", json!({ "id": harbour })).await;
    assert_eq!(named(), 0);
    ws.close().await;
}
