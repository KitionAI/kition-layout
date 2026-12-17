//! regressions/issue-refused-param-forms: a command never answers as if it did what it did not.
//! A parameter given in a form the command does not take (a list for `{top, left, bottom,
//! right}`, a word that is not one of its choices, a member a value does not have) is refused
//! before anything changes, and the refusal names the parameter, what was given and the form to
//! write (command model K12). Before, the person's editor (and its agent) answered `changed` and
//! stored nothing, or stored the default. A parameter left out still takes its default.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

/// A letter page with a text frame and a graphic frame: their ids.
fn layout() -> (LayoutDocument, Value, Value) {
    let mut doc = LayoutDocument::create("Forms.klayout", 612, 792).unwrap();
    let text =
        doc.execute("frame.add", json!({ "frame": { "x": 40, "y": 40, "width": 200, "height": 100 }, "content": "text", "text": "Hello" })).unwrap();
    let graphic = doc.execute("frame.add", json!({ "frame": { "x": 300, "y": 40, "width": 100, "height": 100 }, "content": "graphic" })).unwrap();
    (doc, text["id"].clone(), graphic["id"].clone())
}

#[test]
fn a_value_in_a_form_the_command_does_not_take_is_refused_and_changes_nothing() {
    let (mut doc, text, graphic) = layout();
    let before = doc.save(None).unwrap();
    let rgb = json!({ "kind": "rgb", "r": 1, "g": 0, "b": 0 });
    let calls = [
        ("object.textWrap", json!({ "ids": [graphic], "mode": "boundingBox", "offset": [12, 0, 12, 0] }), "offset", "[12,0,12,0]"),
        ("object.textWrap", json!({ "ids": [graphic], "mode": "bounds" }), "mode", "\"bounds\""),
        ("object.textWrap", json!({ "ids": [graphic], "offset": { "top": 12, "lft": 3 } }), "lft", "top"),
        ("object.textFrameOptions", json!({ "ids": [text], "inset": [1, 2, 3, 4] }), "inset", "[1,2,3,4]"),
        ("object.textFrameOptions", json!({ "ids": [text], "inset": { "top": 5, "lft": 2 } }), "lft", "top"),
        ("object.textFrameOptions", json!({ "ids": [text], "verticalJustification": "middle" }), "verticalJustification", "\"middle\""),
        ("object.textFrameOptions", json!({ "ids": [text], "firstBaseline": "bogus" }), "firstBaseline", "\"bogus\""),
        ("object.textFrameOptions", json!({ "ids": [text], "autoSize": true }), "autoSize", "true"),
        ("object.directionalFeather", json!({ "ids": [graphic], "on": true, "widths": [0, 40, 0, 0] }), "widths", "[0,40,0,0]"),
        ("object.cornerOptions", json!({ "ids": [graphic], "shape": "roundy", "size": 7 }), "shape", "\"roundy\""),
        ("object.fittingOptions", json!({ "ids": [graphic], "crop": [1, 2, 3, 4] }), "crop", "[1,2,3,4]"),
        ("layout.documentSetup", json!({ "bleed": [9, 9, 9, 9] }), "bleed", "[9,9,9,9]"),
        ("layout.documentSetup", json!({ "intent": "printer" }), "intent", "\"printer\""),
        ("layout.documentSetup", json!({ "binding": "rtl" }), "binding", "\"rtl\""),
        ("layout.marginsAndColumns", json!({ "margins": [10, 20, 30, 40] }), "margins", "[10,20,30,40]"),
        ("color.convert", json!({ "color": { "kind": "rgb", "r": 1, "g": 0, "b": 0, "alpha": 0.5 }, "to": "cmyk" }), "alpha", "kind"),
        ("color.convert", json!({ "color": rgb, "to": "hsv" }), "to", "\"hsv\""),
        ("data.options", json!({ "insets": [1, 2, 3, 4] }), "insets", "[1,2,3,4]"),
    ];
    let mut problems = Vec::new();
    for (command, params, path, given) in calls {
        match doc.execute(command, params.clone()) {
            Ok(answer) => problems.push(format!("{command} {params} answered {answer}")),
            Err(error) => {
                let text = error.split('\u{1e}').next().unwrap_or_default();
                if !text.contains(path) || !text.contains(given) {
                    problems.push(format!("{command} {params}: the refusal names `{path}` and {given}: {text}"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    assert_eq!(doc.save(None).unwrap(), before, "nothing changed");
}

/// The engine's own commands refuse the same forms when nothing checked them before: a script
/// runs its steps in the engine, past the editor's check.
#[test]
fn a_script_step_in_a_wrong_form_is_refused() {
    let (mut doc, text, graphic) = layout();
    let before = doc.save(None).unwrap();
    for (step, path, given) in [
        (format!("object.textWrap {{\"ids\": [{graphic}], \"offset\": [12, 0, 12, 0]}}"), "offset", "[12,0,12,0]"),
        (format!("object.textWrap {{\"ids\": [{graphic}], \"mode\": \"bounds\"}}"), "mode", "\"bounds\""),
        (format!("object.textFrameOptions {{\"ids\": [{text}], \"firstBaseline\": \"bogus\"}}"), "firstBaseline", "\"bogus\""),
        (format!("object.directionalFeather {{\"ids\": [{graphic}], \"on\": true, \"widths\": [0, 40, 0, 0]}}"), "widths", "[0,40,0,0]"),
        ("layout.documentSetup {\"intent\": \"printer\"}".to_owned(), "intent", "\"printer\""),
        ("layout.documentSetup {\"bleed\": [9, 9, 9, 9]}".to_owned(), "bleed", "[9,9,9,9]"),
        (
            "color.convert {\"color\": {\"kind\": \"rgb\", \"r\": 1, \"g\": 0, \"b\": 0, \"alpha\": 0.5}, \"to\": \"cmyk\"}".to_owned(),
            "alpha",
            "color",
        ),
    ] {
        let error = doc.execute("script.run", json!({ "text": step })).unwrap_err();
        assert!(error.contains(path) && error.contains(given), "{step}: {error}");
    }
    assert_eq!(doc.save(None).unwrap(), before, "nothing changed");
}

/// A parameter left out keeps its default, and each form a command declares still works.
#[test]
fn a_parameter_left_out_keeps_its_default_and_the_declared_forms_work() {
    let (mut doc, text, graphic) = layout();
    for (command, params) in [
        ("object.textWrap", json!({ "ids": [graphic], "mode": "contour" })),
        ("object.textWrap", json!({ "ids": [graphic], "mode": "boundingBox", "offset": { "top": 12 } })),
        ("object.textWrap", json!({ "ids": [graphic], "offset": 4 })),
        ("object.cornerOptions", json!({ "ids": [graphic], "size": 6 })),
        (
            "object.textFrameOptions",
            json!({ "ids": [text], "inset": 3, "verticalJustification": "center", "firstBaseline": "capHeight", "autoSize": "heightOnly" }),
        ),
        ("object.directionalFeather", json!({ "ids": [graphic], "on": true, "widths": { "left": 40 } })),
        ("layout.documentSetup", json!({ "bleed": { "top": 9 }, "intent": "web", "binding": "rightToLeft" })),
        ("layout.marginsAndColumns", json!({ "margins": { "top": 50 } })),
        ("color.convert", json!({ "color": { "kind": "gray", "k": 0.5 } })),
    ] {
        doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"));
    }
    let setup = doc.execute("layout.documentSetup", json!({})).unwrap();
    assert_eq!(setup["bleed"]["top"], 9.0, "{setup}");
    assert_eq!(setup["intent"], "web", "{setup}");
    assert_eq!(setup["binding"], "rightToLeft", "{setup}");
}
