//! The schema describes every value a layout stores (`KitModel` M31), and what the kit writes has
//! the described shapes (plan 2026-12-05-office-shared-types, step 9): a layout using every stored
//! feature, the same layout after an edit, every committed `.klayout` and the minimal file of
//! `docs/format.md` conform to the schema and the published shared types
//! (`kition_kdm::testing::conformance`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]
// The values below are long `json!` literals.
#![recursion_limit = "512"]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{actor, apply_change, kdm_state_of, linked, linked_story, main_story};
use kition_layout_doc::geom::{Rect, shapes};
use kition_layout_doc::{AnchorPosition, AnchoredObject, Document, Item, ItemId, Kerning, NOTE_MARK, Shape, Table};
use kition_layout_format::container;
use kition_layout_kdm::kition_kit::kdm::KdmState;
use kition_layout_kdm::kition_kit::session::MemoryBlobs;
use kition_layout_kdm::{read_document, schema};
use serde_json::{Value, json};

/// The values the schema leaves undescribed: none. A comment thread's `anchor` is a
/// `kdm.CommentAnchor`, as `kition_kdm::comment::COMMENT_THREAD_TYPE_DESCRIBED_JSON` gives it.
const UNDESCRIBED: &[&str] = &[];

/// Whether `kdm_state` conforms (the schema describes every value but [`UNDESCRIBED`], every type
/// it names resolves, and the content holds what it describes), and the report.
fn conforms(kdm_state: &KdmState) -> (bool, String) {
    let report = kition_layout_kdm::kition_kit::kdm::testing::conformance(kdm_state).unwrap_or_else(|e| panic!("conformance: {e}"));
    let clean = report.undescribed == UNDESCRIBED && report.unresolved.is_empty() && report.violations.is_empty();
    (clean, report.to_string())
}

/// A stroke for a cell edge or a table border.
fn cell_stroke() -> Value {
    json!({ "width": 1, "color": "Brand", "tint": 1, "kind": { "kind": "dashed", "pattern": [3, 1] } })
}

/// Every character attribute, set.
fn every_char_attr() -> Value {
    json!({
        "fontFamily": "Inter", "fontStyle": "Bold", "size": 11, "leading": { "kind": "points", "value": 14 },
        "kerning": { "kind": "manual", "amount": -20 }, "tracking": 25, "leadingAki": 0.25, "trailingAki": 0.25, "tsume": 0.1,
        "jidori": 3, "characterAlignment": "emCenter", "leadingModel": "akiBelow", "kentenCharacter": "*", "hScale": 0.9,
        "vScale": 1.1, "baselineShift": 1.5, "skew": 10, "fill": "Brand", "fillTint": 0.8, "stroke": "Brand 30", "strokeTint": 0.5,
        "strokeWidth": 0.25, "capitalization": "smallCaps", "position": "superscript", "underline": true, "strikethrough": true,
        "underlineStrokeWidth": 1, "underlineOffset": 2, "underlineColor": "Brand", "underlineTint": 1, "strikethroughStrokeWidth": 0.5,
        "strikethroughOffset": 3, "strikethroughColor": "Brand", "strikethroughTint": 0.5, "glyphForm": "jis04", "ligatures": false,
        "noBreak": true, "tateChuYoko": true, "tateChuYokoXOffset": 1, "tateChuYokoYOffset": -1, "ruby": "kana", "kenten": true,
        "warichu": true, "warichuLines": 3, "warichuSize": 0.4, "warichuLineSpacing": 1, "warichuAlignment": "center",
        "warichuCharsBeforeBreak": 2, "warichuCharsAfterBreak": 2, "digits": "native", "characterDirection": "rightToLeft",
        "allowKashidas": false, "diacriticPosition": "loose", "diacriticXOffset": 10, "diacriticYOffset": -10,
        "positionalForm": "initial", "language": "German: 2006 Reform", "otfFeatures": ["ss01", "onum"], "conditions": ["Draft"],
        "change": "inserted", "xmlTag": "Emphasis"
    })
}

/// Every paragraph attribute, set.
fn every_para_attr() -> Value {
    let rule = json!({ "on": true, "width": 1, "color": "Brand", "tint": 1, "columnWidth": false, "offset": 2, "leftIndent": 1, "rightIndent": 1 });
    json!({
        "align": "towardsSpine", "direction": "rightToLeft", "leftIndent": 12, "rightIndent": 6, "firstLineIndent": -6,
        "lastLineIndent": 3, "spaceBefore": 4, "spaceAfter": 8, "dropCapLines": 2, "dropCapChars": 1,
        "nestedStyles": [
            { "style": "Emphasis", "through": true, "count": 1, "until": { "kind": "chars", "chars": ":" } },
            { "style": "Emphasis", "through": false, "count": 2, "until": { "kind": "words" } }
        ],
        "grepStyles": [{ "style": "Emphasis", "pattern": "\\d+" }], "nestedLineStyles": [{ "style": "Emphasis", "lines": 1 }],
        "gridAlign": "allLines", "composer": "singleLine", "hyphenate": false, "hyphMinWord": 6, "hyphAfterFirst": 3,
        "hyphBeforeLast": 3, "hyphLimit": 2, "hyphZone": 24, "hyphCapitalized": false, "hyphLastWord": false, "hyphAcrossColumn": false,
        "hyphWeight": 0.3, "wordSpaceMin": 0.75, "wordSpaceDesired": 1, "wordSpaceMax": 1.5, "letterSpaceMin": -0.05,
        "letterSpaceDesired": 0, "letterSpaceMax": 0.1, "glyphScaleMin": 0.97, "glyphScaleDesired": 1, "glyphScaleMax": 1.03,
        "autoLeading": 1.25, "singleWordJustify": "center", "kashidas": false, "arabicJustification": "naskh",
        "paragraphKashidaWidth": 2, "koreanCharBreaks": true, "keepWithNext": 2, "keepLinesTogether": true, "keepAllLines": false,
        "keepFirst": 3, "keepLast": 3, "startParagraph": "nextPage", "spanColumns": { "kind": "split", "columns": 2 },
        "splitInsideGutter": 6, "splitOutsideGutter": 2, "ruleAbove": rule.clone(), "ruleBelow": rule,
        "tabs": [{ "position": 72, "align": "char", "leader": ".", "alignOn": "," }, { "position": 144, "align": "right" }],
        "listType": "numbers", "listName": "Figures", "startAt": 3, "bulletChar": "*", "numberStyle": "upperRoman",
        "numberExpression": "^#.^t", "listSeparator": "\t", "balanceRagged": true, "opticalMargin": true,
        "kinsoku": { "name": "Hard", "noStart": ",.", "noEnd": "(", "inseparable": "-", "hanging": "," },
        "mojikumi": "Tight", "kinsokuType": "pushInFirst", "kinsokuHang": "regular", "bunriKinshi": true, "rensuuji": false,
        "treatIdeographicSpaceAsSpace": true, "shadingOn": true, "shadingColor": "Brand", "shadingTint": 0.2,
        "shadingOffsets": { "top": 1, "left": 2, "bottom": 3, "right": 4 }, "borderOn": true, "borderWeights": { "top": 1, "left": 1, "bottom": 1, "right": 1 }, "borderColor": "Brand 30", "borderTint": 1,
        "borderOffsets": { "top": 2, "left": 2, "bottom": 2, "right": 2 }
    })
}

/// A text frame's options, every one set.
fn every_frame_option() -> Value {
    json!({
        "columns": 2, "columnsKind": "flexibleWidth", "gutter": 12, "columnWidth": 100, "balanceColumns": true, "inset": { "top": 4, "left": 4, "bottom": 4, "right": 4 },
        "verticalJustification": "justify", "vjParagraphSpacingLimit": 10, "firstBaseline": "capHeight", "firstBaselineMin": 2,
        "ignoreWrap": true, "autoSize": "heightOnly", "autoSizeRef": 1, "columnRule": true, "columnRuleStrokeWidth": 0.5,
        "columnRuleColor": "Brand", "columnRuleTint": 1, "columnRuleOffset": 0, "columnRuleTopInset": 2, "columnRuleBottomInset": 2,
        "baselineGrid": { "start": 0, "increment": 12 }, "path": { "start": 5, "flip": true, "align": "center" }
    })
}

/// An item using every member an item stores.
fn every_item_member(id: u64, layer: u64, caption_of: u64, poster: u64) -> Value {
    let color = |c: &str| json!(c);
    json!({
        "id": id, "name": "Everything", "layer": layer, "shape": "polygon",
        "path": { "subpaths": [{ "anchors": [
            { "p": [0, 0] }, { "p": [100, 0], "in": [90, 0], "out": [110, 0], "kind": "smooth" }, { "p": [100, 100] }, { "p": [0, 100] }
        ], "closed": true }] },
        "xf": { "a": 1, "b": 0, "c": 0, "d": 1, "e": 50, "f": 600 },
        "fill": { "swatch": "Sunset", "tint": 0.8, "gradientAngle": 45, "gradientVector": { "from": [0, 0], "to": [100, 100] }, "overprint": true },
        "stroke": {
            "swatch": "Brand", "tint": 1, "width": 2, "type": { "kind": "stripes", "bands": [{ "start": 0, "width": 0.3 }, { "start": 0.6, "width": 1 }] }, "align": "inside",
            "cap": "round", "join": "bevel", "miterLimit": 4, "start": "triangle", "end": "circleSolid", "gapSwatch": "Paper",
            "gapTint": 0.5, "overprint": false, "gapOverprint": true
        },
        "corners": { "corners": {
            "topLeft": { "shape": "rounded", "size": 6 }, "topRight": { "shape": "bevel", "size": 4 }, "bottomRight": { "shape": "inset", "size": 2 },
            "bottomLeft": { "shape": "fancy", "size": 8 }
        } },
        "opacity": 0.9, "blend": "multiply",
        "effects": {
            "dropShadow": { "on": true, "color": color("Brand"), "opacity": 0.5, "angle": 120, "globalLight": true, "distance": 3, "size": 4, "spread": 0.1 },
            "feather": 2,
            "innerShadow": { "on": true, "color": color("Brand"), "opacity": 0.5, "angle": 45, "distance": 2, "size": 3, "choke": 0.05 },
            "outerGlow": { "on": true, "color": color("Brand 30"), "opacity": 0.6, "size": 5, "spread": 0.1 },
            "gradientFeather": { "on": true, "radial": true, "angle": 30, "start": 0.1, "end": 0.9, "vector": { "from": [0, 0], "to": [1, 1] } },
            "innerGlow": { "on": true, "color": color("Brand"), "opacity": 0.4, "size": 2, "choke": 0, "center": true },
            "bevel": { "on": true, "size": 3, "depth": 1, "angle": 120, "globalLight": true, "highlight": "Paper", "highlightOpacity": 0.75, "shadow": "Black", "shadowOpacity": 0.75 },
            "satin": { "on": true, "color": color("Brand"), "opacity": 0.5, "angle": 45, "distance": 3, "size": 5, "invert": true },
            "directionalFeather": { "on": true, "widths": { "top": 1, "left": 2, "bottom": 3, "right": 4 } }
        },
        "wrap": { "mode": "contour", "offsets": { "top": 1, "left": 2, "bottom": 3, "right": 4 }, "invert": true, "side": "largestArea" },
        "locked": false, "hidden": false, "nonprinting": true, "objectStyle": "Every object",
        "content": { "kind": "unassigned" },
        "label": "everything", "altText": "A box",
        "liquid": { "resizeWidth": true, "resizeHeight": false, "pinTop": true, "pinBottom": false, "pinLeft": true, "pinRight": false },
        "exportOptions": { "artifact": true, "rasterize": false, "align": "center", "pageBreakBefore": true },
        "formField": { "kind": "comboBox", "name": "Choice", "value": "A", "options": [{ "value": "A", "label": "Option A" }, { "value": "B", "label": "Option B" }], "multiline": true, "required": true, "fontSize": 10 },
        "liveCaption": { "source": caption_of, "text": "<name>" },
        "pdfHiddenLayers": ["Notes"],
        "media": { "playOnPageLoad": true, "loop": true, "controls": false, "poster": poster },
        "button": { "kind": "goToPage", "page": 1 },
        "states": ["Off", "On"], "activeState": 1, "xmlTag": "Figure", "isolate": true, "knockout": true
    })
}

/// [`linked`] and what it leaves out: every document setting and setting entry, every style family
/// with every attribute, gradient, spot and grey swatches, every kind of text variable, a page with
/// a liquid rule, a transition, a guide and uneven columns, a layer's guide settings, an item with
/// every member, a text frame with every option, every character and paragraph attribute on the
/// text, an anchored object placed by custom position, an editorial note, an index entry with a
/// range, a vertical linked story, a table with every option (borders on two sides) and a cell with
/// every member, and a footnote holding an anchored object and a table (stories kept as data).
fn every_stored_value() -> Document {
    let mut d = linked();
    let layer = d.default_layer();
    let sid = main_story(&d);
    let nested_item = ItemId(d.alloc());
    let everything = d.alloc();
    let unstyled = d.alloc();
    {
        let story = d.story_mut(sid).unwrap();
        let note = Arc::make_mut(&mut story.notes[0]);
        let oval = Item::new(nested_item, layer, Shape::Oval, shapes::ellipse(Rect::new(0.0, 0.0, 10.0, 10.0)));
        note.text.insert_object(1, AnchoredObject::new(oval, AnchorPosition::default()));
        let mut table = Table::new(5, 1, 2, 0, 0, 100.0);
        table.cell_mut(0, 0).unwrap().text.insert(0, "Nested");
        note.text.insert_table(0, table);
        let end = story.len();
        story.insert(end, &NOTE_MARK.to_string());
        story.fix_marks();
    }
    let assets: Vec<u64> = d.assets.keys().map(|a| a.0).collect();
    let asset = assets[0];
    let original_assets = d.assets.clone();
    let mut v = serde_json::to_value(&d).unwrap();
    let oval =
        v["spreads"].as_array().unwrap().iter().flat_map(|s| s["items"].as_array().unwrap()).find(|i| i["shape"] == "oval").unwrap()["id"].clone();
    let s = sid.0.to_string();
    let linked_sid = linked_story(&d).0.to_string();

    // The setup and the settings.
    v["settings"]["rightToLeftBinding"] = json!(true);
    v["settings"]["lists"] = json!([{ "name": "Figures", "continueAcrossStories": true }]);
    v["settings"]["primaryStory"] = json!(sid.0);
    v["colorGroups"] = json!([{ "name": "Brand colours", "swatches": ["Brand", "Brand 30"] }]);
    v["xml"] = json!({ "root": "Root", "tags": [{ "name": "Story", "color": "#0080FF" }], "styleMap": [{ "style": "Story", "tag": "[Basic Paragraph]" }], "dtd": "<!ELEMENT Root ANY>" });
    v["articles"] = json!([{ "name": "Main", "items": [oval], "export": true }]);
    v["strokeStyles"] = json!([{ "name": "Dashes", "kind": { "kind": "dashed", "pattern": [4, 2] } }]);
    v["inks"] = json!({ "allToProcess": false, "toProcess": ["Spot Red"], "aliases": [{ "ink": "Spot Blue", "alias": "Process Cyan" }] });
    v["endnoteStory"] = json!(sid.0);
    v["dataMerge"]["sources"] = json!([{
        "id": 0, "path": "data.csv", "relativePath": "data.csv", "name": "data.csv", "delimiter": "semicolon", "sheet": "Sheet1",
        "fields": [{ "name": "Name", "kind": "text" }, { "name": "Photo", "kind": "image" }], "rows": [["Ada", "ada.png"]],
        "fingerprint": { "size": 20, "modified": "2023-11-14T22:13:20Z" }, "status": "modified", "warnings": ["Row 2 is short"]
    }]);
    v["dataMerge"]["options"] = json!({
        "records": "range", "one": 1, "range": "1-3", "perPage": "multiple", "arrange": "columns", "insets": { "top": 1, "left": 4, "bottom": 3, "right": 2 },
        "columnSpacing": 6, "rowSpacing": 6, "fitting": "fitContentToFrame", "center": true, "linkImages": false, "limit": 10
    });
    v["userWords"] = json!(["Kition"]);
    v["hyphenationExceptions"] = json!(["hy~phen~ation"]);
    v["toc"] = json!({ "story": sid.0, "title": "Contents", "entries": [{ "style": "[Basic Paragraph]", "level": 1 }], "pageNumbers": true });
    v["index"] = json!({
        "story": sid.0, "title": "Index", "sectionHeadings": true, "runIn": false, "followingTopic": " ", "betweenPages": ", ",
        "pageRange": "-", "betweenEntries": "; ", "beforeCrossRef": ". "
    });
    v["created"] = json!("2025-12-06T00:00:00Z");
    v["footnoteOptions"]["rule"]["color"] = json!("Brand");

    // Styles: every family with every attribute.
    let styles = &mut v["styles"];
    styles["compositeFonts"] = json!([{ "name": "CJK Mix", "entries": [{
        "name": "Kanji", "characters": "kanji", "fontFamily": "Noto Serif CJK JP", "fontStyle": "Regular", "relativeSize": 1,
        "horizontalScale": 1, "verticalScale": 1, "baselineShift": 0, "scaleOption": false
    }] }]);
    styles["mojikumiTables"] = json!([{ "name": "Tight", "basedOn": "", "overrides": [{
        "targetClass": 1, "sideClass": 2, "after": true, "minimum": 0, "desired": 0.25, "maximum": 0.5, "priority": 1, "doesNotFloat": false
    }] }]);
    styles["exportTags"] = json!({ "Every": { "tag": "h1", "class": "title" } });
    styles["paragraph"].as_array_mut().unwrap().push(json!({
        "name": "Every", "basedOn": "[Basic Paragraph]", "nextStyle": "Gone", "para": every_para_attr(), "chars": every_char_attr(), "shortcut": "Ctrl+1"
    }));
    styles["character"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Every character", "basedOn": "Gone", "chars": every_char_attr(), "shortcut": "Ctrl+2" }));
    styles["object"].as_array_mut().unwrap().push(json!({
        "name": "Every object", "fill": { "swatch": "Brand", "tint": 1, "overprint": false }, "stroke": { "swatch": "Brand", "width": 1 },
        "paragraphStyle": "Every", "textFrame": every_frame_option()
    }));
    styles["table"].as_array_mut().unwrap().push(json!({
        "name": "Every table", "headerSameAsBody": false, "footerSameAsBody": true, "leftColumnSameAsBody": true, "rightColumnSameAsBody": false,
        "header": "Every cell", "body": "Every cell", "footer": "Every cell", "leftColumn": "Every cell", "rightColumn": "Every cell",
        "border": cell_stroke(), "borders": { "top": { "width": 2 }, "left": {}, "bottom": { "color": "Brand" }, "right": { "kind": { "kind": "dotted" } } },
        "alternateRows": { "first": 1, "firstColor": "Brand", "firstTint": 0.2, "next": 1, "nextColor": "Brand 30", "nextTint": 0.1, "skipFirst": 1, "skipLast": 0 },
        "rowFills": { "first": 2, "firstColor": "Brand" }, "columnFills": { "next": 1 },
        "rowStrokes": { "first": 1, "firstStroke": { "width": 1 } }, "columnStrokes": { "next": 1, "nextStroke": { "tint": 0.5 } },
        "spaceBefore": 3, "spaceAfter": 3
    }));
    styles["cell"].as_array_mut().unwrap().push(json!({
        "name": "Every cell", "fill": "Brand", "fillTint": 0.3, "insets": { "top": 2, "left": 2, "bottom": 2, "right": 2 }, "insetOverrides": { "top": 1, "right": 5 },
        "vj": "center", "stroke": cell_stroke(), "strokes": { "top": { "width": 1 }, "left": {}, "bottom": {}, "right": { "color": "Brand" } }, "paragraphStyle": "Every"
    }));

    // Swatches: a gradient, a spot colour and a grey.
    let swatches = v["swatches"].as_array_mut().unwrap();
    swatches.push(json!({ "name": "Sunset", "value": { "kind": "gradient", "gradient": { "kind": "linear", "stops": [
        { "position": 0, "color": { "rgbFloat": [1, 0.5, 0] }, "opacity": 1, "midpoint": 0.5 },
        { "position": 1, "color": { "cmyk": [0, 1, 0, 0] }, "opacity": 0.5, "midpoint": 0.4 }
    ] } }, "locked": false, "named": true }));
    swatches.push(json!({ "name": "Spot Red", "value": { "kind": "color", "color": { "cmyk": [0, 1, 1, 0] }, "colorType": "spot" }, "locked": false, "named": true, "hidden": true }));
    swatches.push(
        json!({ "name": "Grey", "value": { "kind": "color", "color": { "gray": 0.3 }, "colorType": "process" }, "locked": true, "named": true }),
    );

    // Text variables of every kind.
    let variables = v["textVariables"].as_array_mut().unwrap();
    for (name, kind) in [
        ("Last page", json!({ "kind": "lastPageNumber", "section": true })),
        ("File", json!({ "kind": "fileName", "extension": true })),
        ("Made", json!({ "kind": "creationDate", "format": "d MMMM yyyy" })),
        ("Changed", json!({ "kind": "modificationDate", "format": "yyyy-MM-dd" })),
        ("Printed", json!({ "kind": "outputDate", "format": "yyyy" })),
        ("Header", json!({ "kind": "runningHeader", "style": "Every", "use": "lastOnPage", "character": false })),
    ] {
        let mut entry = kind;
        entry["name"] = json!(name);
        entry["before"] = json!("[");
        entry["after"] = json!("]");
        variables.push(entry);
    }

    // A page, a layer, a section.
    let page = &mut v["spreads"][0]["pages"][0];
    page["liquid"] = json!("scale");
    page["transition"] = json!({ "kind": "wipe", "duration": 1500, "horizontal": true });
    page["guides"] = json!([{ "orientation": "vertical", "position": 100, "spread": false, "locked": true, "layer": layer.0, "liquid": true }]);
    page["columns"] = json!({ "count": 2, "gutter": 12, "positions": [0, 200, 212, 400] });
    v["layers"][0]["showGuides"] = json!(false);
    v["layers"][0]["suppressWrapWhenHidden"] = json!(true);
    v["sections"][0]["marker"] = json!("A");

    // Items: one with every member, one naming an object style no object has; a text frame with
    // every option; a fitted, cropped graphic.
    let items = v["spreads"][0]["items"].as_array_mut().unwrap();
    items.push(every_item_member(everything, layer.0, oval.as_u64().unwrap(), asset));
    let mut plain = every_item_member(unstyled, layer.0, oval.as_u64().unwrap(), asset);
    plain["objectStyle"] = json!("Gone");
    plain["button"] = json!({ "kind": "goToUrl", "url": "https://example.com" });
    for key in ["formField", "media", "states", "activeState", "liveCaption"] {
        plain.as_object_mut().unwrap().remove(key);
    }
    plain["name"] = json!("Unstyled");
    items.push(plain);
    for item in items.iter_mut() {
        if item["content"]["kind"] == "text" {
            item["content"]["options"] = every_frame_option();
        }
        if item["content"]["kind"] == "graphic" {
            item["content"]["autoFit"] = json!("fillProportionally");
            item["content"]["fitAlign"] = json!(0);
            item["content"]["crop"] = json!({ "top": 1, "left": 2, "bottom": 3, "right": 4 });
        }
    }

    // The main story: every attribute, an anchored object placed by custom position, an editorial
    // note, an index entry's range, a table with every option and a cell with every member.
    let story = &mut v["stories"][&s];
    story["chars"][0]["over"] = every_char_attr();
    story["paragraphs"][0]["paragraph"] = every_para_attr();
    story["objects"][0]["position"] = json!({
        "kind": "custom", "xRelative": "pageMargin", "yRelative": "anchor", "xOffset": -6, "yOffset": 2, "objectPoint": 2, "refPoint": 0,
        "keepWithinColumn": true
    });
    story["notes"][0]["text"]["objects"][0]["position"] = json!({ "kind": "aboveLine", "align": "center", "spaceBefore": 2, "spaceAfter": 2 });
    let last = story["editorial"].as_array().unwrap().len() - 1;
    story["editorial"][last]["author"] = json!("Editor");
    story["editorial"][last]["text"] = json!("Check the figure.");
    story["indexRefs"][0]["sort"] = json!(["typography", "kerning"]);
    story["indexRefs"][0]["range"] = json!({ "kind": "see", "value": "Kerning" });
    let table = &mut story["tables"]["77"];
    table["style"] = json!("Every table");
    table["options"] = json!({
        "direction": "rightToLeft", "border": cell_stroke(), "borders": { "top": cell_stroke(), "right": cell_stroke() }, "spaceBefore": 4,
        "spaceAfter": 4, "repeatHeader": true, "repeatFooter": true,
        "alternateRows": { "first": 1, "firstColor": "Brand", "firstTint": 0.2, "next": 1, "nextColor": "Brand 30", "nextTint": 0.1, "skipFirst": 0, "skipLast": 0 },
        "alternateColumns": { "first": 1, "firstColor": "Brand", "firstTint": 0.2, "next": 2, "nextColor": "Paper", "nextTint": 1, "skipFirst": 1, "skipLast": 1 },
        "rowStrokes": { "first": 1, "next": 1, "firstStroke": cell_stroke(), "nextStroke": cell_stroke(), "skipFirst": 0, "skipLast": 0 },
        "columnStrokes": { "first": 2, "next": 1, "firstStroke": cell_stroke(), "nextStroke": cell_stroke(), "skipFirst": 1, "skipLast": 0 }
    });
    table["rows"][0] = json!({ "height": 20, "mode": "exactly", "kind": "header" });
    let cell = &mut table["cells"][1];
    cell["insets"] = json!({ "top": 1, "left": 2, "bottom": 3, "right": 4 });
    cell["vj"] = json!("bottom");
    cell["rotation"] = json!(90);
    cell["strokes"] = json!({ "top": cell_stroke(), "left": cell_stroke(), "bottom": cell_stroke(), "right": cell_stroke() });
    cell["borderOverrides"] = json!({ "top": true, "left": false, "bottom": false, "right": false });
    cell["strokeDefined"] = json!({ "top": true, "left": true, "bottom": false, "right": false });
    cell["strokePriorities"] = json!({ "top": 1, "left": 0, "bottom": 0, "right": 2 });
    cell["style"] = json!("Every cell");
    cell["graphic"] = json!({ "asset": asset, "size": { "width": 1, "height": 1 }, "xf": { "a": 10, "b": 0, "c": 0, "d": 10, "e": 0, "f": 0 }, "autoFit": "fitProportionally", "fitAlign": 4, "crop": { "top": 0, "left": 0, "bottom": 0, "right": 0 } });
    table["cells"][2]["style"] = json!("Gone");
    let linked_story = &mut v["stories"][&linked_sid];
    linked_story["vertical"] = json!(true);
    linked_story["link"] = json!({ "story": sid.0, "revision": 3 });

    let mut e: Document = serde_json::from_value(v).unwrap_or_else(|error| panic!("the document's JSON: {error}"));
    e.assets = original_assets;
    e.check().unwrap_or_else(|error| panic!("{error:?}"));
    e
}

/// A layout using every stored feature conforms to the schema, so does the same layout after an
/// edit (written by `write_changes`), and it reads back as it was written.
#[test]
fn a_layout_using_every_feature_conforms_to_the_schema() {
    let doc = every_stored_value();
    let (mut kdm_state, mut blobs, mut ids) = kdm_state_of(&doc);
    let (clean, report) = conforms(&kdm_state);
    assert!(clean, "{report}");
    common::assert_same("every stored value read back", &doc, &common::read(&kdm_state, &blobs));

    let mut after = doc.clone();
    let sid = main_story(&after);
    after.title = "Edited".into();
    after.story_mut(sid).unwrap().format_chars(0..3, |f| f.over.kerning = Some(Kerning::Optical));
    assert!(apply_change(&mut kdm_state, &mut blobs, &doc, &after, &mut ids));
    let (clean, report) = conforms(&kdm_state);
    assert!(clean, "after an edit:\n{report}");
}

/// A table's per-side borders and a cell style's per-side insets store only the sides that are
/// set, as an object (`KitModel` M28 d: no `null`), and an anchored object's custom position names
/// its members in lower camel case (M28 a).
#[test]
fn sides_and_anchor_positions_are_stored_without_null_in_camel_case() {
    let doc = every_stored_value();
    let (kdm_state, _, _) = kdm_state_of(&doc);
    let content: Value = serde_json::from_slice(&kdm_state.content_snapshot().unwrap()).unwrap();
    let objects: Vec<&Value> = content["objects"].as_object().unwrap().values().collect();
    let table = objects.iter().find(|o| o["$type"] == "Table" && o["options"]["borders"].is_object()).unwrap();
    let borders = table["options"]["borders"].as_object().unwrap();
    assert_eq!(borders.keys().collect::<Vec<_>>(), ["right", "top"], "{borders:?}");
    let style = objects.iter().find(|o| o["$type"] == "Style" && o["name"] == "Every cell").unwrap();
    assert_eq!(style["attrs"]["insetOverrides"], json!({ "top": 1, "right": 5 }));
    let custom = objects.iter().find(|o| o["$type"] == "Inline" && o["data"]["position"]["kind"] == "custom").unwrap();
    assert_eq!(custom["data"]["position"]["xRelative"], json!("pageMargin"), "{custom}");
    assert_eq!(custom["data"]["position"]["keepWithinColumn"], json!(true), "{custom}");
}

/// Every member name and every tag of what the kit stores, with the key path it sits at.
fn members<'a>(v: &'a Value, path: &str, out: &mut Vec<(String, &'a str, &'a Value)>) {
    match v {
        Value::Object(map) => {
            for (key, item) in map {
                out.push((path.to_owned(), key.as_str(), item));
                members(item, &format!("{path}.{key}"), out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| members(item, &format!("{path}[]"), out)),
        _ => {}
    }
}

/// What a layout stores follows the value rules (`KitModel` M28, M29): member names are lower camel
/// case, a value of several shapes is told apart by `kind` (never `type`), a word is lower camel
/// case, no `null` is written; a display colour is `#RRGGBB`, the document's date ISO 8601 UTC, a
/// ratio a fraction, an angle clockwise and a duration whole milliseconds.
#[test]
fn stored_values_take_the_forms_of_the_value_rules() {
    let doc = every_stored_value();
    let (kdm_state, _, _) = kdm_state_of(&doc);
    let content: Value = serde_json::from_slice(&kdm_state.content_snapshot().unwrap()).unwrap();
    let objects = content["objects"].as_object().unwrap();
    let camel = |word: &str| word.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && word.chars().all(|c| c.is_ascii_alphanumeric());
    let mut found = Vec::new();
    for object in objects.values() {
        members(object, object["$type"].as_str().unwrap(), &mut found);
    }
    for (path, key, value) in &found {
        // Keys of maps of data: style names (export tags), cells by their address (`<row>/<column>`,
        // object ids in the 22-character compact form), the engine's numbers.
        let data = path.ends_with(".exportTags") || path.ends_with(".cells") || key.parse::<u64>().is_ok();
        assert!(data || *key == "$type" || camel(key), "{path}.{key}: a member name in lower camel case");
        assert!(!value.is_null(), "{path}.{key}: null is never written");
        if *key == "type" {
            assert!(!value.is_string(), "{path}.type = {value}: a value of several shapes is told apart by `kind`");
        }
        if ["kind", "blend", "model"].contains(key)
            && let Some(word) = value.as_str()
        {
            assert!(camel(word), "{path}.{key} = {word}: a word in lower camel case");
        }
    }
    let of = |ty: &'static str| objects.values().filter(move |o| o["$type"] == ty);
    let item = of("Item").find(|o| o["name"] == "Everything").unwrap();
    assert_eq!(item["blend"], json!("multiply"));
    assert_eq!(item["effects"]["dropShadow"]["spread"], json!(0.1), "10% as a fraction");
    assert_eq!(item["effects"]["dropShadow"]["angle"].as_f64(), Some(120.0), "clockwise, as written");
    assert_eq!(item["effects"]["bevel"]["depth"].as_f64(), Some(1.0));
    assert_eq!(item["path"]["subpaths"][0]["anchors"][1]["kind"], json!("smooth"));
    let layout = of("Layout").next().unwrap();
    assert_eq!(layout["settings"]["created"], json!("2025-12-06T00:00:00Z"));
    assert!(layout["settings"].get("modified").is_none());
    assert_eq!(layout["settings"]["xml"]["tags"][0]["color"], json!("#0080FF"));
    assert_eq!(layout["setup"]["marginColor"], json!("#FF38FF"));
    assert_eq!(layout["setup"]["advancedType"]["superscriptSize"], json!(0.583));
    assert_eq!(layout["setup"]["globalLight"].as_f64(), Some(-120.0), "the default light, 120° counter-clockwise, stored clockwise");
    assert!(of("Layer").all(|layer| layer["color"].as_str().is_some_and(|c| c.len() == 7 && c.starts_with('#'))));
    let page = of("Page").find(|p| p["props"]["transition"].is_object()).unwrap();
    assert_eq!(page["props"]["transition"]["duration"], json!(1500));
    let spot = of("Swatch").find(|w| w["name"] == "Spot Red").unwrap();
    assert_eq!(spot["value"]["colorType"], json!("spot"));
    // A colour is the shared kdm.Color (vocab-1218): CMYK fractions, a grey level (0 black, 1
    // white) for the engine's black ink, RGB off the 8-bit grid as rgbFloat.
    let numbers = |v: &Value| v.as_array().map(|list| list.iter().map(Value::as_f64).collect::<Vec<_>>());
    assert_eq!(spot["value"]["color"].as_object().map(|o| o.len()), Some(1), "{spot}");
    assert_eq!(numbers(&spot["value"]["color"]["cmyk"]), Some(vec![Some(0.0), Some(1.0), Some(1.0), Some(0.0)]), "{spot}");
    let grey = of("Swatch").find(|w| w["name"] == "Grey").unwrap();
    assert_eq!(grey["value"]["color"].as_object().map(|o| o.len()), Some(1), "{grey}");
    assert_eq!(grey["value"]["color"]["gray"].as_f64(), Some(0.3), "{grey}");
    let grey_ink = doc.swatches.iter().find(|w| w.name == "Grey").map(|w| w.value.clone());
    assert!(
        matches!(grey_ink, Some(kition_layout_doc::color::SwatchValue::Color { color: kition_layout_doc::color::InkColor::Gray { k }, .. }) if k == 0.7),
        "the grey level 0.3 is 70% black ink: {grey_ink:?}"
    );
    let sunset = of("Swatch").find(|w| w["name"] == "Sunset").unwrap();
    assert_eq!(numbers(&sunset["value"]["gradient"]["stops"][0]["color"]["rgbFloat"]), Some(vec![Some(1.0), Some(0.5), Some(0.0)]), "{sunset}");
    let variable = of("TextVariable").find(|v| v["name"] == "Last page").unwrap();
    assert_eq!(variable["value"]["kind"], json!("lastPageNumber"));
    assert_eq!(doc.settings.global_light, 120.0, "the engine's own angle stays counter-clockwise");
    assert_eq!(doc.created, 1_764_979_200);
}

/// Stored names are whole words and a file's time is a date (vocab-1218): a story's
/// `paragraphs` (each with its `paragraph` attributes) and `revision`, the notes' `paragraphStyle`,
/// a table's `alternateRows` and `alternateColumns`, a data source's `modified` as ISO 8601 UTC.
/// What is written reads back the same; the abbreviated names are not written and not read.
#[test]
fn stored_names_are_whole_words_and_a_file_time_is_a_date() {
    let doc = every_stored_value();
    let v = serde_json::to_value(&doc).unwrap();
    let s = main_story(&doc).0.to_string();
    let story = &v["stories"][&s];
    assert!(story["paragraphs"][0]["paragraph"].is_object() && story["revision"].is_u64(), "{story}");
    for old in ["paras", "rev"] {
        assert!(story.get(old).is_none(), "the story has no `{old}`");
    }
    assert!(story["paragraphs"][0].get("para").is_none());
    for options in ["footnoteOptions", "endnoteOptions"] {
        assert!(v[options]["paragraphStyle"].is_string() && v[options].get("paraStyle").is_none(), "{options}: {}", v[options]);
    }
    let table = &story["tables"]["77"]["options"];
    assert_eq!(table["alternateColumns"]["next"], json!(2));
    assert_eq!(table["alternateRows"]["nextColor"], json!("Brand 30"));
    assert!(table.get("altRows").is_none() && table.get("altCols").is_none());
    let table_style = v["styles"]["table"].as_array().unwrap().iter().find(|t| t["name"] == "Every table").unwrap();
    assert_eq!(table_style["alternateRows"]["first"], json!(1));
    assert!(table_style.get("altRows").is_none());
    assert_eq!(v["dataMerge"]["sources"][0]["fingerprint"], json!({ "size": 20, "modified": "2023-11-14T22:13:20Z" }));
    assert_eq!(doc.data_merge.sources[0].fingerprint.map(|f| f.modified), Some(1_700_000_000));

    // The KDM state holds the same names.
    let (kdm_state, _, _) = kdm_state_of(&doc);
    let content: Value = serde_json::from_slice(&kdm_state.content_snapshot().unwrap()).unwrap();
    let objects: Vec<&Value> = content["objects"].as_object().unwrap().values().collect();
    let layout = objects.iter().find(|o| o["$type"] == "Layout").unwrap();
    assert!(layout["settings"]["footnoteOptions"]["paragraphStyle"].is_string(), "{}", layout["settings"]);
    assert_eq!(layout["settings"]["dataMerge"]["sources"][0]["fingerprint"]["modified"], json!("2023-11-14T22:13:20Z"), "{}", layout["settings"]);
    assert!(objects.iter().any(|o| o["$type"] == "Table" && o["options"]["alternateColumns"].is_object()));

    // An abbreviated name or a time in seconds does not read.
    let mut old = v.clone();
    let paragraphs = old["stories"][&s].as_object_mut().unwrap().remove("paragraphs").unwrap();
    old["stories"][&s]["paras"] = paragraphs;
    assert!(serde_json::from_value::<Document>(old).is_err(), "`paras` is not a story's member");
    let mut old = v.clone();
    old["dataMerge"]["sources"][0]["fingerprint"] = json!({ "size": 20, "mtime": 1_700_000_000 });
    assert!(serde_json::from_value::<Document>(old).is_err(), "a fingerprint's time is `modified`, a date");

    // A gradient stop's place is its `position`, and manual kerning has an `amount`.
    let swatch = v["swatches"].as_array().unwrap().iter().position(|w| w["name"] == "Sunset").unwrap();
    let stop = &v["swatches"][swatch]["value"]["gradient"]["stops"][1];
    assert_eq!(stop["position"], json!(1.0), "{stop}");
    assert!(stop.get("offset").is_none(), "{stop}");
    let mut old = v.clone();
    let stop = old["swatches"][swatch]["value"]["gradient"]["stops"][1].as_object_mut().unwrap();
    let place = stop.remove("position").unwrap();
    stop.insert("offset".into(), place);
    assert!(serde_json::from_value::<Document>(old).is_err(), "`offset` is not a gradient stop's member");
    assert_eq!(serde_json::to_value(Kerning::Manual(-20.0)).unwrap(), json!({ "kind": "manual", "amount": -20.0 }));
    assert!(serde_json::from_value::<Kerning>(json!({ "kind": "manual", "value": -20.0 })).is_err(), "`value` is not manual kerning's member");
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Every committed `.klayout` (`conformance/`, `cases/`, `web/public/`) conforms to the schema.
#[test]
fn every_committed_klayout_conforms_to_the_schema() {
    let mut files = Vec::new();
    let mut folders: Vec<PathBuf> = ["conformance", "cases", "web/public"].iter().map(|dir| repo().join(dir)).collect();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "klayout") {
                files.push(path);
            }
        }
    }
    assert!(files.len() >= 19, "the committed files: {files:?}");
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        let parts = container::read(&bytes).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let kdm_state = KdmState::load(schema(), &parts.content, actor(3)).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let (clean, report) = conforms(&kdm_state);
        assert!(clean, "{}:\n{report}", file.display());
    }
}

/// The minimal file `docs/format.md` shows loads, conforms to the schema and reads as a layout of
/// one page holding one rectangle.
#[test]
fn the_format_pages_minimal_file_conforms() {
    let page = std::fs::read_to_string(repo().join("docs/format.md")).unwrap();
    let section = &page[page.find("## A minimal file").unwrap()..];
    let start = section.find("```json\n").unwrap() + "```json\n".len();
    let text = &section[start..start + section[start..].find("```").unwrap()];
    let kdm_state = KdmState::load(schema(), text.as_bytes(), actor(4)).unwrap_or_else(|error| panic!("the minimal file: {error}"));
    let (clean, report) = conforms(&kdm_state);
    assert!(clean, "{report}");
    let (doc, _) = read_document(&kdm_state, &MemoryBlobs::default()).unwrap_or_else(|error| panic!("the minimal file reads: {error}"));
    assert_eq!((doc.title.as_str(), doc.page_count(), doc.spreads[0].items.len()), ("Flyer", 1, 1));
}
