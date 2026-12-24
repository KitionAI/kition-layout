//! Regression (`regressions/issue-host-fonts`): a layout is set in the fonts installed where the host
//! runs. The kit names the families of its text and its pictures, takes the files the host lends
//! (engine contract E9b), and the font lists offer what it can lend. A test binary of its own, in one
//! test: lent fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_fontbook::testing::{TestFont, collection};
use kition_kit::KitDocument;
use kition_kit::fonts::{FontFamilyEntry, FontFile, FontUse};
use kition_layout_engine::cmd::base64_encode;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

fn run(doc: &mut LayoutDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn font(font_family: &str, weight: u16, italic: bool) -> FontUse {
    FontUse { font_family: font_family.into(), weight: Some(weight), italic: Some(italic) }
}

fn frame(doc: &mut LayoutDocument, y: u32, attrs: Value, text: &str) {
    let frame = json!({ "x": 72, "y": y, "width": 460, "height": 90 });
    let story = run(doc, "frame.add", json!({ "frame": frame, "content": "text", "text": text }))["story"].clone();
    run(doc, "text.select", json!({ "story": story, "anchor": 0, "focus": text.len() }));
    run(doc, "text.char", json!({ "attrs": attrs }));
    run(doc, "edit.deselectAll", json!({}));
}

fn drawn(doc: &LayoutDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, 700, 700).unwrap()
}

fn listed(doc: &mut LayoutDocument, family: &str) -> Value {
    let fonts = run(doc, "font.list", json!({}));
    fonts.as_array().unwrap().iter().find(|font| font["fontFamily"] == family).cloned().unwrap_or_else(|| panic!("{family} in {fonts}"))
}

#[test]
fn a_layout_is_set_in_the_fonts_the_host_lends() {
    kition_layout_fonts::no_system_fonts();
    let mut doc = LayoutDocument::create("Lent.klayout", 612, 792).unwrap();
    assert!(doc.font_families().is_empty());
    frame(&mut doc, 72, json!({ "fontFamily": "测试宋体" }), "中文标题 Q1");
    frame(&mut doc, 200, json!({ "fontFamily": "Test Sans", "fontStyle": "Bold Italic" }), "Report");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><style>.a { font-family: "Test Sans", serif; }</style><text class="a" x="10" y="40" font-size="24">A</text><text font-family="'Test Mono', Inter" x="90" y="40">B</text></svg>"#;
    run(&mut doc, "file.place", json!({ "base64": base64_encode(svg.as_bytes()), "name": "label.svg", "x": 72, "y": 400 }));
    let named = [font("Test Sans", 700, true), font("测试宋体", 400, false)];
    assert_eq!(doc.font_families()[..2], named);
    let pictures: Vec<String> = doc.font_families()[2..].iter().map(|font| font.font_family.clone()).collect();
    assert_eq!(pictures, ["Test Sans", "Test Mono", "Inter"]);

    // The fonts a command sets text in, before it runs, one of several run together too.
    let step = json!({ "text": "Total", "fontFamily": "Test Mono", "fontStyle": "SemiBold" });
    assert_eq!(doc.command_fonts("text.insert", &step), [font("Test Mono", 600, false)]);
    let batch = json!({ "steps": [{ "command": "text.insert", "params": step }, { "command": "font.families", "params": {} }, {}] });
    assert_eq!(doc.command_fonts("edit.batch", &batch), [font("Test Mono", 600, false)]);
    let replace = json!({ "fontFamily": "Test Sans", "toFontFamily": "Test Mono" });
    assert_eq!(doc.command_fonts("font.replace", &replace), [font("Test Mono", 400, false)]);
    for (command, params) in
        [("font.families", json!({ "fontFamily": "Test Mono" })), ("text.insert", json!({ "fontFamily": 7 })), ("text.insert", Value::Null)]
    {
        assert!(doc.command_fonts(command, &params).is_empty(), "{command} {params}");
    }

    // The lists offer what the host has before a text names it.
    LayoutDocument::set_font_families(&[
        FontFamilyEntry { font_family: "Test Song".into(), local_name: Some("测试宋体".into()) },
        FontFamilyEntry { font_family: "Test Sans".into(), local_name: None },
    ]);
    let families = run(&mut doc, "font.families", json!({}));
    let families = families.as_array().unwrap();
    assert!(families.contains(&json!("Test Song")) && families.contains(&json!("Test Sans")));
    let styles = run(&mut doc, "font.families", json!({ "fontFamily": "Test Sans" }));
    assert_eq!(styles["fontStyles"], json!(["Regular", "Bold", "Italic", "Bold Italic"]));
    assert_eq!(listed(&mut doc, "Test Sans")["missing"], json!(true), "not lent yet");

    // Another layout, whose text names none of them, and which has characters of theirs.
    let mut other = LayoutDocument::create("Other.klayout", 612, 792).unwrap();
    frame(&mut other, 72, json!({}), "Report 中文 \u{0E01}");
    let (before, others) = (drawn(&doc), drawn(&other));

    // One face of a collection, found by its Chinese name.
    let song = collection(&[TestFont::new("Test Hei"), TestFont::new("Test Song").named("测试宋体").chars("中文标题\u{0E01}")]);
    let sans = TestFont::new("Test Sans").style("Bold Italic", 700, true).build();
    let lend = || vec![FontFile { bytes: song.clone(), indices: vec![1] }, FontFile { bytes: sans.clone(), indices: vec![] }];
    assert_eq!(LayoutDocument::add_fonts(lend()), 2);
    assert_eq!(LayoutDocument::add_fonts(lend()), 0, "lent again");
    assert!(drawn(&doc) != before, "the open layout is set in them");
    for family in ["Test Sans", "测试宋体"] {
        let font = listed(&mut doc, family);
        assert_eq!((&font["missing"], &font["source"]), (&json!(false), &json!("installed")), "{font}");
    }
    assert!(!run(&mut doc, "font.families", json!({})).as_array().unwrap().contains(&json!("Test Hei")), "the face not lent");
    assert!(drawn(&other) == others, "a font lent for one layout draws nothing in another");
}
