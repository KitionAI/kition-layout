//! A layout a released Kition Desktop saved opens in this build with what it holds, saves and opens
//! again as the same layout, and what an edit writes takes the current stored form. The fixture
//! `fixtures/previous-release/tideline-magazine.klayout` is a person's file saved by Desktop 0.2.4
//! (Layout 0.2.4): its colours are `{kind, r, g, b}` / `{kind, c, m, y, k}` and its note options
//! name `paraStyle`, the forms stored before Layout 0.2.7.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::sync::Arc;

use kition_layout_doc::color::{ColorType, InkColor, SwatchValue};
use kition_layout_doc::{Document, FieldKind, FieldOption, FieldValue, FormField, LiveCaption};
use kition_layout_format::container;
use kition_layout_kdm::kition_kit::kdm::Origin;
use kition_layout_kdm::{open_file, save_file};
use serde_json::json;

const TIDELINE: &[u8] = include_bytes!("fixtures/previous-release/tideline-magazine.klayout");

fn swatch(doc: &Document, name: &str) -> SwatchValue {
    doc.swatches.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no swatch {name}")).value.clone()
}

#[test]
fn a_file_of_the_previous_release_opens_saves_and_reopens() {
    let (session, base) = open_file(TIDELINE).unwrap_or_else(|error| panic!("the file opens: {error}"));
    let doc = session.document().clone();
    assert_eq!(doc.title, "Tideline magazine");
    assert_eq!(doc.page_count(), 3);
    assert_eq!(swatch(&doc, "[Paper]"), SwatchValue::Paper { color: InkColor::WHITE });
    match swatch(&doc, "Deep Sea") {
        SwatchValue::Color { color, .. } => assert_eq!(color, InkColor::cmyk(0.92, 0.62, 0.45, 0.38)),
        other => panic!("Deep Sea is {other:?}"),
    }
    assert_eq!(doc.footnote_options.paragraph_style, "[Basic Paragraph]");
    assert!(doc.stories.values().any(|story| story.text.contains("THE TIDELINE")));

    // Saved unchanged, it opens as the same layout.
    let saved = save_file(&session, Some(&base)).unwrap();
    let (again, _) = open_file(&saved.bytes).unwrap_or_else(|error| panic!("the saved file opens: {error}"));
    assert_eq!(serde_json::to_value(&**again.document()).unwrap(), serde_json::to_value(&*doc).unwrap());

    // What an edit writes takes the current form: a swatch's colour, the footnote options.
    let mut session = session;
    let mut edited = (*doc).clone();
    let deep_sea = edited.swatches.iter_mut().find(|s| s.name == "Deep Sea").unwrap();
    deep_sea.value = SwatchValue::Color { color: InkColor::cmyk(0.9, 0.6, 0.4, 0.4), color_type: ColorType::Process };
    edited.footnote_options.separator = " ".into();
    let edited = Arc::new(edited);
    assert_eq!(session.record(&Origin::person("person:a"), &edited).unwrap(), 1);
    let saved = save_file(&session, Some(&base)).unwrap();
    let content: serde_json::Value = serde_json::from_slice(&container::read(&saved.bytes).unwrap().content).unwrap();
    let objects = content["objects"].as_object().unwrap();
    let stored = objects.values().find(|o| o["$type"] == "Swatch" && o["name"] == "Deep Sea").unwrap();
    assert_eq!(stored["value"]["color"], json!({ "cmyk": [0.9, 0.6, 0.4, 0.4] }), "{stored}");
    let layout = objects.values().find(|o| o["$type"] == "Layout").unwrap();
    let footnotes = &layout["settings"]["footnoteOptions"];
    assert!(footnotes["paragraphStyle"] == "[Basic Paragraph]" && footnotes.get("paraStyle").is_none(), "{footnotes}");
    let (again, _) = open_file(&saved.bytes).unwrap_or_else(|error| panic!("the edited file opens: {error}"));
    assert_eq!(serde_json::to_value(&**again.document()).unwrap(), serde_json::to_value(&*edited).unwrap());
}

/// A form field and a live caption as Layout 0.2.7 and before stored them (`textField`, `checkBox`
/// with `"On"`, options as strings, a caption's `template`) read as the current values.
#[test]
fn form_fields_and_live_captions_of_the_previous_release_read() {
    let field = |value: serde_json::Value| serde_json::from_value::<FormField>(value).unwrap();
    let checked = field(json!({ "kind": "checkBox", "name": "Agree", "value": "On", "fontSize": 0 }));
    assert_eq!((checked.kind, checked.checked()), (FieldKind::Checkbox, true));
    let unchecked = field(json!({ "kind": "checkBox", "name": "Agree", "value": "Off", "fontSize": 0 }));
    assert_eq!(unchecked.value, Some(FieldValue::Boolean(false)));
    let text = field(json!({ "kind": "textField", "name": "Name", "value": "On", "fontSize": 0 }));
    assert_eq!((text.kind, text.text()), (FieldKind::Text, "On"));
    let choice = field(json!({ "kind": "comboBox", "name": "Size", "value": "S", "options": ["S", "M"], "fontSize": 0 }));
    let option = |text: &str| FieldOption { value: text.into(), label: text.into() };
    assert_eq!(choice.options, vec![option("S"), option("M")]);
    assert_eq!(
        serde_json::to_value(&checked).unwrap(),
        json!({ "kind": "checkbox", "name": "Agree", "value": true, "fontSize": 0.0 }),
        "written in the current form"
    );

    let caption: LiveCaption = serde_json::from_value(json!({ "source": 3, "template": "{name}" })).unwrap();
    assert_eq!(caption.text, "{name}");
}
