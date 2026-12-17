//! `file.render`, the kit's render command (`kit.json` `agent.render`; Kition platform rule K21,
//! KHP A24, A39): `layout_inspect` with `preview: true` draws through it. It takes `scale`,
//! `maxSize` and `target` (a page, a spread, or an object, in the shape of a diagnostic's target)
//! and answers a top-level base64 `png`; without a target it draws the whole canvas exactly as the
//! conformance expected previews show it. It never changes the document.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

fn repo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn open(name: &str) -> LayoutDocument {
    LayoutDocument::open(name, &std::fs::read(repo().join("conformance").join(name)).unwrap()).unwrap()
}

fn base64_decode(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0u32, 0u32);
    for byte in text.trim_end_matches('=').bytes() {
        buffer = (buffer << 6) | ALPHABET.iter().position(|known| *known == byte).unwrap() as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    out
}

/// The command's answer, decoded: the PNG it answered at the top of its result.
fn render(doc: &mut LayoutDocument, params: Value) -> image::RgbaImage {
    let answer = doc.execute("file.render", params.clone()).unwrap_or_else(|error| panic!("file.render {params}: {error}"));
    let png = base64_decode(answer["png"].as_str().unwrap_or_else(|| panic!("a top-level png in {answer}")));
    let picture = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap().to_rgba8();
    assert_eq!((answer["width"].as_u64(), answer["height"].as_u64()), (Some(u64::from(picture.width())), Some(u64::from(picture.height()))));
    picture
}

fn expected(name: &str) -> image::RgbaImage {
    image::open(repo().join("conformance/expected").join(name)).unwrap().to_rgba8()
}

/// The expected previews' tolerance (`conformance/expected/tolerance.json`).
fn assert_like(what: &str, got: &image::RgbaImage, want: &image::RgbaImage) {
    assert_eq!(got.dimensions(), want.dimensions(), "{what}: size");
    let different = got.pixels().zip(want.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 2)).count();
    assert!(different <= 1500, "{what}: {different} pixels differ");
}

#[test]
fn the_manifest_declares_the_render_command() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["agent"]["render"], "file.render");
    let doc = open("basic.klayout");
    let command = doc.commands().into_iter().find(|command| command.id == "file.render").expect("offered");
    assert!(!command.mutates, "a preview is never an edit");
    let schema = command.schema.unwrap();
    for param in ["scale", "maxSize", "target", "slide"] {
        assert!(schema.get(param).is_some() || schema["properties"].get(param).is_some(), "{param} in {schema}");
    }
}

#[test]
fn without_a_target_it_draws_the_canvas_as_the_expected_previews() {
    let mut doc = open("basic.klayout");
    let whole = render(&mut doc, json!({ "scale": 1 }));
    let canvas = doc.render(0.0, 0.0, 1.0, doc.width(), doc.height()).unwrap();
    assert_eq!(whole.as_raw(), &canvas, "the canvas, exactly");
    assert_like("scale 1", &whole, &expected("basic.png"));
    assert_like("scale 2", &render(&mut doc, json!({ "scale": 2 })), &expected("basic-scale-2.png"));
    assert!(!doc.dirty());
}

#[test]
fn a_page_a_spread_and_an_object_are_drawn_alone() {
    let mut doc = open("check-overset.klayout");
    // A page (counted from 1, as diagnostics count) and its spread: a letter page, 612 x 792 points.
    assert_eq!(render(&mut doc, json!({ "scale": 1, "target": { "page": 1 } })).dimensions(), (612, 792));
    assert_eq!(render(&mut doc, json!({ "scale": 2, "target": { "spread": 0 } })).dimensions(), (1224, 1584));
    assert_eq!(render(&mut doc, json!({ "scale": 1, "slide": 0 })).dimensions(), (612, 792), "the host's part number, from 0");
    // A diagnostic's target, passed on unchanged: the overset frame alone.
    let found = doc.check();
    let target = serde_json::to_value(&found[0].target).unwrap();
    assert!(target["path"].as_str().unwrap().starts_with("item:"), "{target}");
    let frame = render(&mut doc, json!({ "scale": 1, "target": target }));
    assert!(frame.width() < 612 && frame.height() < 792, "the frame, not the page: {:?}", frame.dimensions());
    // `maxSize` bounds the longer side.
    let small = render(&mut doc, json!({ "scale": 2, "maxSize": 200 }));
    assert!(small.width().max(small.height()) <= 200 && small.width().max(small.height()) >= 199, "{:?}", small.dimensions());
    assert!(!doc.dirty(), "rendering changes nothing");
}

#[test]
fn what_it_cannot_draw_is_an_error() {
    let mut doc = open("basic.klayout");
    for params in [
        json!({ "scale": 3 }),
        json!({ "scale": 0 }),
        json!({ "scale": 1, "maxSize": 5000 }),
        json!({ "scale": 1, "target": { "page": 9 } }),
        json!({ "scale": 1, "target": { "spread": 4 } }),
        json!({ "scale": 1, "target": { "path": "item:999999" } }),
        json!({ "scale": 1, "target": { "path": "story:1" } }),
    ] {
        assert!(doc.execute("file.render", params.clone()).is_err(), "{params}");
    }
}

/// regressions/issue-check-target-preview: the render command declares the members a check's
/// target has, as the agent reads the check (`objectId`, `part`) and as the editor's preflight
/// gives it (`path`, `page`), and no other.
#[test]
fn the_render_command_declares_the_check_target() {
    let doc = open("basic.klayout");
    let command = doc.commands().into_iter().find(|command| command.id == "file.render").expect("offered");
    let target = command.schema.unwrap()["target"].clone();
    for member in ["objectId", "part", "path", "page", "spread"] {
        assert!(target["properties"].get(member).is_some(), "{member} in {target}");
    }
    assert_eq!(target["additionalProperties"], false, "{target}");
}

/// regressions/issue-check-target-preview: every target the check reports on the conformance
/// fixtures with known problems, taken unchanged, draws: as the agent reads it (`{objectId:
/// "shape:N", part: "page:…"}`) it draws exactly what the editor's form of the same diagnostic
/// (`{path: "item:N", page}`) draws.
#[test]
fn a_checks_target_draws_what_it_names() {
    let mut names: Vec<String> = std::fs::read_dir(repo().join("conformance"))
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("check-") && name.ends_with(".klayout"))
        .collect();
    names.sort();
    assert!(names.len() >= 5, "{names:?}");
    let (mut objects, mut pages) = (0, 0);
    for name in &names {
        let mut doc = open(name);
        let typed = doc.agent_check();
        let plain = doc.check();
        assert_eq!(typed.len(), plain.len(), "{name}");
        for (typed, plain) in typed.iter().zip(&plain) {
            let target = serde_json::to_value(&typed.target).unwrap();
            if target.as_object().is_none_or(|members| members.is_empty()) {
                continue;
            }
            let drawn = render(&mut doc, json!({ "scale": 1, "target": target }));
            let same = render(&mut doc, json!({ "scale": 1, "target": plain.target }));
            assert_eq!(drawn.as_raw(), same.as_raw(), "{name}: {target} draws what {:?} draws", plain.target);
            if target.get("objectId").is_some() {
                objects += 1;
            } else if target.get("part").is_some() {
                pages += 1;
            }
        }
        assert!(!doc.dirty(), "{name}: rendering changes nothing");
    }
    assert!(objects >= 3, "the fixtures' problems name objects: {objects}");
    let _ = pages;
}

/// regressions/issue-check-target-preview: a target member that names nothing drawable, or that a
/// target does not have, is refused, naming the member.
#[test]
fn a_target_that_names_nothing_drawable_is_refused_naming_the_member() {
    let mut doc = open("check-overset.klayout");
    let target = serde_json::to_value(&doc.agent_check()[0].target).unwrap();
    assert!(target["objectId"].as_str().unwrap().starts_with("shape:"), "{target}");
    for (target, member) in [
        (json!({ "objectId": "story:1" }), "target.objectId"),
        (json!({ "objectId": "shape:999999" }), "target.objectId"),
        (json!({ "objectId": 7 }), "target.objectId"),
        (json!({ "part": "page:999999" }), "target.part"),
        (json!({ "part": "spread:1" }), "target.part"),
        (json!({ "objectId": target["objectId"], "path": "item:1" }), "target.path"),
        (json!({ "objectId": target["objectId"], "colour": "red" }), "target.colour"),
    ] {
        let error = doc.execute("file.render", json!({ "scale": 1, "target": target })).unwrap_err();
        assert!(error.contains(member), "{target}: {error}");
    }

    // An object named on a page it is not on: an overset frame on each of two pages.
    let mut doc = LayoutDocument::create("Two.klayout", 612, 792).unwrap();
    doc.execute("layout.documentSetup", json!({ "pages": 2, "facingPages": false })).unwrap();
    let words = "Words that do not fit in a small frame. ".repeat(40);
    for spread in [0, 1] {
        doc.execute(
            "frame.add",
            json!({ "spread": spread, "frame": { "x": 20, "y": 20, "width": 60, "height": 30 }, "content": "text", "text": words }),
        )
        .unwrap();
    }
    let targets: Vec<Value> =
        doc.agent_check().iter().filter(|d| d.code == "layout.overset").map(|d| serde_json::to_value(&d.target).unwrap()).collect();
    assert_eq!(targets.len(), 2, "{targets:?}");
    assert_ne!(targets[0]["part"], targets[1]["part"], "{targets:?}");
    for target in &targets {
        render(&mut doc, json!({ "scale": 1, "target": target }));
    }
    let crossed = json!({ "objectId": targets[0]["objectId"], "part": targets[1]["part"] });
    let error = doc.execute("file.render", json!({ "scale": 1, "target": crossed })).unwrap_err();
    assert!(error.contains("target.objectId") && error.contains("not on the page"), "{error}");
}
