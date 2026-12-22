//! The commands an agent is offered (one way per thing): their descriptions and parameters as an
//! agent reads them in `layout_commands`. Every other command of the editor is a person's
//! (`kit.json`'s `agent.editorOnly`), each family naming the command here it uses instead.

use serde_json::{Value, json};

use super::path::D_FORM;
use super::values::{COLOR_FORM, CORNERS_FORM, FILL_FORM, MARGINS_FORM, SIDES_FORM, STROKE_FORM};

/// One offered command.
pub struct Kept {
    pub id: &'static str,
    pub title: &'static str,
    pub description: String,
    /// The parameters: name to schema node (`required: true` on the required ones).
    pub schema: Value,
    pub mutates: bool,
}

/// Commands an agent runs as the editor has them: no object in them is named another way.
pub const PASSTHROUGH: &[&str] =
    &["edit.undo", "edit.redo", "file.properties", "font.replace", "comment.list", "comment.add", "comment.reply", "comment.edit", "comment.resolve"];

/// The members a call of a command of [`PASSTHROUGH`] is refused without.
pub fn needed_members(command: &str) -> &'static [&'static str] {
    match command {
        "comment.add" => &["anchor", "body"],
        "comment.edit" => &["id", "comment", "body"],
        "comment.reply" => &["id", "body"],
        "comment.resolve" => &["id"],
        "font.replace" => &["fontFamily", "toFontFamily"],
        _ => &[],
    }
}

/// Commands the kits' tools run for an agent themselves (the preview, the export, the read):
/// the SDK keeps them from an agent's steps by default.
pub const SHARED: &[&str] = &["file.inspect", "file.render", "file.export"];

/// Whether an agent's call of `command` may reach the engine: an offered command, one an agent
/// runs as the editor has it, or one the tools run themselves. Everything else is the person's.
pub fn allowed(command: &str) -> bool {
    is_kept(command) || PASSTHROUGH.contains(&command) || SHARED.contains(&command)
}

const UNITS: &str = "Lengths are points, positions in the spread's space (x right, y down from the spread's top-left), angles degrees clockwise.";

fn req(mut node: Value) -> Value {
    node["required"] = json!(true);
    node
}

fn ids(kind: &str, what: &str) -> Value {
    req(
        json!({"type": "array", "items": {"description": format!("a `{kind}:…` id")}, "description": format!("{what}: `{kind}:…` ids, as layout_inspect reads them")}),
    )
}

fn id(kind: &str, what: &str) -> Value {
    req(json!({"description": format!("{what}: a `{kind}:…` id, as layout_inspect reads it")}))
}

fn opt(kind: &str, what: &str) -> Value {
    json!({"description": format!("{what}: a `{kind}:…` id, as layout_inspect reads it")})
}

fn num(what: &str) -> Value {
    json!({"type": "number", "description": what})
}

fn int(what: &str) -> Value {
    json!({"type": "integer", "description": what})
}

fn text(what: &str) -> Value {
    json!({"type": "string", "description": what})
}

fn boolean(what: &str) -> Value {
    json!({"type": "boolean", "description": what})
}

fn obj(what: String) -> Value {
    json!({"type": "object", "description": what})
}

fn words(what: &str, list: &[&str]) -> Value {
    json!({"type": "string", "enum": list, "description": what})
}

pub const FRAME_FORM: &str = "layout.Frame {x, y, width, height, rotation?, flipV?} (pt in the spread's space): x, y the top-left corner of the unturned box, rotation degrees clockwise about its centre (left out: 0), flipV mirrors it top to bottom (left out: false), as layout_inspect reads `frame`";

fn frame(what: &str) -> Value {
    req(json!({"type": "object", "description": format!("{what}: {FRAME_FORM}")}))
}

const RANGE_FORM: &str =
    "{start, end}: characters counted in Unicode scalar values from 0, end excluded, as layout_inspect reads a paragraph's `range`";

fn range() -> Value {
    json!({"type": "object", "description": format!("{RANGE_FORM} (left out: the whole story)")})
}

/// The range of a command that has to be given one.
fn required_range() -> Value {
    req(json!({"type": "object", "description": RANGE_FORM}))
}

fn cell() -> Value {
    req(
        json!({"type": "object", "description": "{row, column}: a cell, each counted from 0 (header rows first), as layout_inspect reads a table's `cells`"}),
    )
}

fn cells() -> Value {
    req(json!({"type": "object", "description": "{from: {row, column}, to: {row, column}}: the cells between two corners, each counted from 0"}))
}

fn k(id: &'static str, title: &'static str, description: impl Into<String>, schema: Value) -> Kept {
    Kept { id, title, description: description.into(), schema, mutates: true }
}

const BLEND: [&str; 16] = [
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "colorDodge",
    "colorBurn",
    "hardLight",
    "softLight",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
];

pub const SET_MEMBERS: [&str; 13] =
    ["name", "hidden", "locked", "nonprinting", "layer", "fill", "stroke", "opacity", "blend", "corners", "wrap", "textOptions", "altText"];

pub const WRAP_FORM: &str =
    "layout.TextWrap {mode: none|boundingBox|contour|jumpObject|jumpToNextColumn, offset?: {left, top, right, bottom} (pt), invert?: bool}";
pub const TEXT_OPTIONS_FORM: &str = "layout.TextOptions {columns?, gutter? (pt), inset?: {left, top, right, bottom} (pt), verticalJustification?: top|center|bottom|justify}; a member left out keeps its value";

fn look(schema: &mut Value) {
    schema["layer"] = opt("layer", "the layer it goes on (left out: the top layer)");
    schema["fill"] = obj(format!("its fill, {FILL_FORM} (left out: as a new frame of its kind has it)"));
    schema["stroke"] = obj(format!("its stroke, {STROKE_FORM}"));
    schema["name"] = text("its name (left out: none)");
}

/// Every command an agent is offered.
pub fn kept() -> Vec<Kept> {
    let mut list = Vec::new();
    // ---------- page items ----------
    let mut s = json!({
        "spread": id("spread", "the spread it goes on (a master page's spread for an item of the master)"),
        "frame": frame("its box"),
        "shape": words("its outline (left out: rectangle)", &["rectangle", "ellipse", "polygon"]),
        "content": words("what it holds (left out: text when `text` is given, else graphic): a text frame starts a story, a graphic frame takes a placed file", &["text", "graphic", "unassigned"]),
        "sides": int("a polygon's sides, 3 to 100 (left out: 6)"),
        "text": text("a text frame's text (left out: empty); paragraphs end with \\n"),
    });
    look(&mut s);
    list.push(k("frame.add", "Create Frame", format!("Makes a frame on `spread`. {UNITS} The person's current layer, colours and preferences play no part. Answers {{id}}, and {{id, story}} for a text frame."), s));
    let mut s = json!({"spread": id("spread", "the spread it goes on"), "d": req(text(&format!("its outline: {D_FORM}")))});
    look(&mut s);
    list.push(k(
        "path.add",
        "Create Path",
        "Draws a line or a free path from `d`, with a 1 pt black stroke unless `stroke` says otherwise. Answers {id}.",
        s,
    ));
    list.push(k(
        "file.place",
        "Place",
        "Places a picture, video, sound or text file of the workspace: into the frame `id` (a graphic frame for a picture, video or sound, a text frame for text), or in a new frame at `frame` on `spread`. Give `id`, or `spread` and `frame`. Answers {id} (the frame).",
        json!({"path": req(text("the file's path in the workspace")), "id": opt("shape", "the frame it goes into"), "spread": opt("spread", "the spread of a new frame"), "frame": {"type": "object", "description": format!("a new frame's box: {FRAME_FORM}")}, "layer": opt("layer", "a new frame's layer (left out: the top layer)")}),
    ));
    list.push(k(
        "object.set",
        "Set Object",
        format!("Changes members of the items `ids`; a member left out keeps its value. Each member reads back as layout_inspect reads it. {UNITS}"),
        json!({
            "ids": ids("shape", "the items"),
            "name": text("its name (\"\" for none)"),
            "hidden": boolean("hidden"),
            "locked": boolean("locked"),
            "nonprinting": boolean("left out of print and export"),
            "layer": opt("layer", "the layer it moves to"),
            "fill": obj(FILL_FORM.to_string()),
            "stroke": obj(STROKE_FORM.to_string()),
            "opacity": num("0 to 1"),
            "blend": words("blend mode", &BLEND),
            "corners": obj(CORNERS_FORM.to_string()),
            "wrap": obj(format!("text wrap around it: {WRAP_FORM}")),
            "textOptions": obj(format!("a text frame's {TEXT_OPTIONS_FORM}")),
            "altText": text("alternative text for tagged PDF and EPUB"),
        }),
    ));
    list.push(k(
        "object.transform",
        "Transform",
        format!("Makes one change per call to the items `ids`: `frame` (one item: its whole box), `dx`/`dy` (move by), `rotateBy` (each turns about its own centre) or `scaleX`/`scaleY` (the box they cover together scales about its centre; factors > 0, left out: 1). {UNITS} A slanted item (layout_inspect reads its `shear`) takes no `frame`."),
        json!({
            "ids": ids("shape", "the items"),
            "frame": {"type": "object", "description": format!("the item's whole box, {FRAME_FORM}; with one id only")},
            "dx": num("move right by, pt"), "dy": num("move down by, pt"),
            "rotateBy": num("degrees clockwise"),
            "scaleX": num("horizontal factor"), "scaleY": num("vertical factor"),
        }),
    ));
    for (id, title, what) in [
        ("arrange.bringToFront", "Bring to Front", "in front of everything on their layer"),
        ("arrange.bringForward", "Bring Forward", "one step forward on their layer"),
        ("arrange.sendBackward", "Send Backward", "one step back on their layer"),
        ("arrange.sendToBack", "Send to Back", "behind everything on their layer"),
    ] {
        list.push(k(id, title, format!("Puts the items `ids` {what}."), json!({"ids": ids("shape", "the items")})));
    }
    list.push(k(
        "object.reparent",
        "Move to Layer",
        "Moves the items `ids` onto the layer `parent`, in front of its other items on their spread.",
        json!({"ids": ids("shape", "the items"), "parent": id("layer", "the layer")}),
    ));
    list.push(k(
        "arrange.group",
        "Group",
        "Groups the items `ids` (two or more, top-level items of one spread). Answers {id}, the group.",
        json!({"ids": ids("shape", "the items")}),
    ));
    list.push(k(
        "arrange.ungroup",
        "Ungroup",
        "Ungroups the groups `ids`. Answers {ids}, their members.",
        json!({"ids": ids("shape", "the groups")}),
    ));
    list.push(k(
        "edit.delete",
        "Delete",
        "Deletes the items `ids`; a text frame's text stays in its story while another frame of the story is left.",
        json!({"ids": ids("shape", "the items")}),
    ));
    list.push(k(
        "edit.duplicate",
        "Duplicate",
        "Copies the items `ids`, moved by `offset`. Answers {ids}, the copies.",
        json!({"ids": ids("shape", "the items"), "offset": {"type": "array", "items": {"type": "number"}, "description": "[dx, dy] in pt (left out: [0, 0], the copies on the originals)"}}),
    ));
    list.push(k(
        "arrange.align",
        "Align",
        "Aligns the items `ids` (two or more) to the box they cover together.",
        json!({"ids": ids("shape", "the items"), "edge": req(words("across: left, center, right; down: top, middle, bottom", &["left", "center", "right", "top", "middle", "bottom"]))}),
    ));
    list.push(k(
        "arrange.distribute",
        "Distribute",
        "Spaces the centres of the items `ids` (three or more) evenly along `axis`.",
        json!({"ids": ids("shape", "the items"), "axis": req(words("the direction", &["horizontal", "vertical"]))}),
    ));
    list.push(k(
        "object.fit",
        "Fit",
        "Fits each graphic frame's picture to its frame, or the frame to its picture.",
        json!({"ids": ids("shape", "the frames"), "fit": req(words("how", &["fillProportionally", "fitProportionally", "fitContentToFrame", "centerContent", "fitFrameToContent"]))}),
    ));
    list.push(k(
        "object.combine",
        "Combine Shapes",
        "Combines the items `ids` (two or more) into one path item, which keeps the look of the backmost (the frontmost for subtractBack). Answers {id}.",
        json!({"ids": ids("shape", "the items"), "operation": req(words("union, subtract (the front ones cut from the backmost), intersect, exclude, subtractBack (the back ones cut from the frontmost)", &["union", "subtract", "intersect", "exclude", "subtractBack"]))}),
    ));
    list.push(k(
        "frame.fitText",
        "Fit Text",
        "Scales every point size (and fixed leading) of each text frame's story by one factor, the largest at which it fits its frames without breaking a word. Answers {stories: [{story, scale, fontSize}]}.",
        json!({"ids": ids("shape", "text frames"), "min": num("the smallest point size (left out: 1)"), "max": num("the largest point size (left out: 1296)")}),
    ));
    // ---------- text ----------
    let story = || {
        req(json!({"description": "the story: a story's `story:…` id, or the `shape:…` id of one of its text frames, as layout_inspect reads them"}))
    };
    list.push(k(
        "story.replaceRange",
        "Replace Text",
        "Replaces the characters in `range` of the story `id` with `text`, which takes the formatting of the first character replaced (of the one before, at an insertion). The one way to write text: the whole story is the range {start: 0, end: <its length>}.",
        json!({"id": story(), "range": required_range(), "text": req(text("the new text; paragraphs end with \\n"))}),
    ));
    list.push(k(
        "text.char",
        "Character Formatting",
        "Sets character attributes on `range` of the story `id`. `attrs` uses the stored names: fontFamily, fontStyle, fontSize (pt), leading ({kind: auto} | {kind: points, value}), tracking (1/1000 em), kerning, hScale, vScale, baselineShift (pt), fill and stroke (`swatch:…` ids), fillTint, strokeTint, strokeWeight, underline, strikethrough, capitalization, position, ligatures, noBreak, language; a member set to null is no longer set.",
        json!({"id": story(), "range": range(), "attrs": req(obj("the attributes".to_owned()))}),
    ));
    list.push(k(
        "text.para",
        "Paragraph Formatting",
        "Sets paragraph attributes on the paragraphs `range` of the story `id` touches. `attrs` uses the stored names: align (left|center|right|justify|justifyAll|…), leftIndent, rightIndent, firstLineIndent, spaceBefore, spaceAfter (pt), dropCapLines, dropCapChars, hyphenate, keepWithNext, keepLinesTogether, ruleAbove and ruleBelow ({on?, width?, color? (`swatch:…`), tint?, offset?, leftIndent?, rightIndent?}), shadingColor and borderColor (`swatch:…`), tabs, direction; a member set to null is no longer set.",
        json!({"id": story(), "range": range(), "attrs": req(obj("the attributes".to_owned()))}),
    ));
    list.push(k(
        "style.paragraph.apply",
        "Apply Paragraph Style",
        "Applies the paragraph style `style` to the paragraphs `range` of the story `id` touches; `clearOverrides` also takes away their own formatting.",
        json!({"id": story(), "range": range(), "style": id("style", "a paragraph style"), "clearOverrides": boolean("left out: false")}),
    ));
    list.push(k(
        "style.character.apply",
        "Apply Character Style",
        "Applies the character style `style` to `range` of the story `id`.",
        json!({"id": story(), "range": range(), "style": id("style", "a character style")}),
    ));
    list.push(k(
        "text.insertSpecial",
        "Insert Special Character",
        "Inserts a marker or break at `at` in the story `id`.",
        json!({"id": story(), "at": req(int("the place: a count of Unicode scalar values from 0")), "character": req(words("what", &["currentPageNumber", "nextPageNumber", "previousPageNumber", "sectionMarker", "columnBreak", "frameBreak", "pageBreak", "oddPageBreak", "evenPageBreak", "forcedLineBreak", "indentToHere", "rightIndentTab"]))}),
    ));
    list.push(k(
        "footnote.insert",
        "Insert Footnote",
        "Inserts a footnote reference at `at` in the story `id`, the footnote holding `text`.",
        json!({"id": story(), "at": req(int("the place: a count of Unicode scalar values from 0")), "text": text("the footnote's text")}),
    ));
    list.push(k(
        "frame.thread",
        "Thread Frames",
        "Threads the text frame `from` to the frame `to` (an empty frame, or a text frame whose story then follows): the story flows on from `from` into `to`.",
        json!({"from": id("shape", "a text frame"), "to": id("shape", "the next frame")}),
    ));
    list.push(k(
        "frame.unthread",
        "Unthread Frame",
        "Breaks the thread after the text frame `id`: the frames after it hold a new empty story; the text stays in `id`'s story and may overset.",
        json!({"id": id("shape", "a text frame")}),
    ));
    // ---------- styles ----------
    for (family, title, attrs) in [("paragraph", "Paragraph", true), ("character", "Character", false)] {
        let field = format!("{family} style");
        let mut add = json!({"name": req(text("its name")), "basedOn": opt("style", &format!("the {field} it is based on")), "chars": obj("character attributes, as text.char's `attrs`".to_owned())});
        if attrs {
            add["nextStyle"] = opt("style", "the paragraph style the next paragraph takes");
            add["para"] = obj("paragraph attributes, as text.para's `attrs`".to_owned());
        }
        let mut edit = add.clone();
        edit["name"] = text("its new name");
        edit["id"] = id("style", &format!("the {field}"));
        let add_id: &'static str = if attrs { "style.paragraph.add" } else { "style.character.add" };
        let edit_id: &'static str = if attrs { "style.paragraph.edit" } else { "style.character.edit" };
        let delete_id: &'static str = if attrs { "style.paragraph.delete" } else { "style.character.delete" };
        list.push(k(add_id, Box::leak(format!("New {title} Style").into_boxed_str()), format!("Makes a {field}. Answers {{id}}."), add));
        list.push(k(
            edit_id,
            Box::leak(format!("Edit {title} Style").into_boxed_str()),
            format!("Changes the {field} `id`; a member left out keeps its value, an attribute set to null is no longer set."),
            edit,
        ));
        list.push(k(
            delete_id,
            Box::leak(format!("Delete {title} Style").into_boxed_str()),
            format!("Deletes the {field} `id`; text that used it takes `replaceWith`."),
            json!({"id": id("style", &format!("the {field}")), "replaceWith": opt("style", "the style that takes its place (left out: the default)")}),
        ));
    }
    let object_members = || {
        json!({
            "basedOn": opt("style", "the object style it is based on"),
            "fill": obj(FILL_FORM.to_string()),
            "stroke": obj("{swatch?: \"swatch:…\", tint?: 0 to 1, width? (pt)}".to_owned()),
            "paragraphStyle": opt("style", "the paragraph style a text frame's text takes"),
        })
    };
    let mut add = object_members();
    add["name"] = req(text("its name"));
    list.push(k("style.object.add", "New Object Style", "Makes an object style. Answers {id}.", add));
    let mut edit = object_members();
    edit["id"] = id("style", "the object style");
    edit["name"] = text("its new name");
    list.push(k("style.object.edit", "Edit Object Style", "Changes the object style `id`; a member left out keeps its value.", edit));
    list.push(k(
        "style.object.delete",
        "Delete Object Style",
        "Deletes the object style `id`; items that used it keep their look and take `replaceWith`.",
        json!({"id": id("style", "the object style"), "replaceWith": opt("style", "the style that takes its place (left out: none)")}),
    ));
    list.push(k(
        "style.object.apply",
        "Apply Object Style",
        "Applies the object style `style` to the items `ids`.",
        json!({"ids": ids("shape", "the items"), "style": id("style", "an object style")}),
    ));
    // ---------- swatches ----------
    list.push(k(
        "swatch.add",
        "New Swatch",
        "Makes a colour swatch. A spot colour's swatch is named by its ink. Answers {id}. A fill or stroke names the swatch by this id.".to_string(),
        json!({"name": text("its name (left out: from its colour values; not given for a spot colour)"), "color": req(obj(format!("its colour, {COLOR_FORM}")))}),
    ));
    list.push(k(
        "swatch.set",
        "Edit Swatch",
        "Changes the colour swatch `id`; everything using it follows.",
        json!({"id": id("swatch", "the swatch"), "name": text("its new name"), "color": obj(format!("its colour, {COLOR_FORM}"))}),
    ));
    list.push(k(
        "swatch.delete",
        "Delete Swatch",
        "Deletes the swatch `id`; what used it takes `replaceWith`.",
        json!({"id": id("swatch", "the swatch"), "replaceWith": opt("swatch", "the swatch that takes its place (left out: [None])")}),
    ));
    // ---------- pages, spreads, master pages ----------
    list.push(k(
        "page.add",
        "Insert Pages",
        "Inserts `count` pages before the page `before` (left out: after the last page). Answers {ids}, the new pages in order.",
        json!({"before": opt("page", "the page they go before"), "count": int("how many (left out: 1)"), "masterPage": {"description": "the master page they take: a master's `spread:…` id, or null for none (left out: the first master page)"}}),
    ));
    list.push(k("page.delete", "Delete Pages", "Deletes the pages `ids` and the items on them.", json!({"ids": ids("page", "the pages")})));
    list.push(k(
        "page.move",
        "Move Pages",
        "Moves the pages `ids`, in the order given, before the page `before` (left out: after the last page).",
        json!({"ids": ids("page", "the pages"), "before": opt("page", "the page they go before")}),
    ));
    list.push(k(
        "page.set",
        "Set Pages",
        "Changes the pages `ids`; a member left out keeps its value.".to_string(),
        json!({
            "ids": ids("page", "the pages"),
            "masterPage": {"description": "a master's `spread:…` id, or null for none"},
            "size": obj("{width, height} in pt: the pages' own size".to_owned()),
            "margins": obj(MARGINS_FORM.to_string()),
            "columns": obj("{count, gutter (pt)}".to_owned()),
        }),
    ));
    list.push(k(
        "spread.duplicate",
        "Duplicate Spread",
        "Copies the spread `id` with its items after it. Answers {id}, the copy.",
        json!({"id": id("spread", "the spread")}),
    ));
    list.push(k(
        "file.setup",
        "Document Setup",
        "Changes the document's page size and whether pages face each other; a member left out keeps its value.",
        json!({"width": num("page width, pt"), "height": num("page height, pt"), "facingPages": boolean("left and right pages in spreads"), "startPage": int("the first page's number")}),
    ));
    list.push(k(
        "masterPage.add",
        "New Master Page",
        "Makes a master page (a master spread). Answers {id}, its `spread:…` id. Items go on it with frame.add {spread: <its id>}.",
        json!({"prefix": text("its prefix, as \"B\" (left out: the next free one)"), "name": text("its name (left out: Parent)")}),
    ));
    list.push(k(
        "masterPage.set",
        "Master Page Options",
        "Changes the master page `id`; a member left out keeps its value.",
        json!({"id": id("spread", "the master page"), "prefix": text("its prefix"), "name": text("its name"), "basedOn": {"description": "the master it is based on (its items show under its own): a `spread:…` id, or null for none"}}),
    ));
    list.push(k(
        "masterPage.delete",
        "Delete Master Page",
        "Deletes the master page `id` and its items; pages using it take `replaceWith`.",
        json!({"id": id("spread", "the master page"), "replaceWith": opt("spread", "the master that takes its place (left out: none)")}),
    ));
    list.push(k(
        "page.overrideMasterItems",
        "Override Master Items",
        "Makes editable copies on the page `id` of its master's items `ids` (left out: all of them). Answers {ids}, the copies.",
        json!({"id": id("page", "the page"), "ids": {"type": "array", "description": "the master's items: `shape:…` ids"}}),
    ));
    // ---------- layers ----------
    list.push(k("layer.new", "New Layer", "Adds a layer on top. Answers {id}.", json!({"name": text("its name (left out: Layer <n>)")})));
    list.push(k(
        "layer.set",
        "Layer Options",
        "Changes the layer `id`; a member left out keeps its value.",
        json!({"id": id("layer", "the layer"), "name": text("its name"), "hidden": boolean("hidden"), "locked": boolean("locked"), "printable": boolean("printed and exported"), "color": obj("its colour in the editor, {rgb: \"#RRGGBB\"}".to_owned())}),
    ));
    list.push(k("layer.delete", "Delete Layer", "Deletes the layer `id` and its items.", json!({"id": id("layer", "the layer")})));
    list.push(k(
        "layer.move",
        "Move Layer",
        "Moves the layer `id` just behind the layer `before` (left out: on top of all).",
        json!({"id": id("layer", "the layer"), "before": opt("layer", "the layer it goes behind")}),
    ));
    // ---------- tables ----------
    let table = || id("table", "the table");
    list.push(k(
        "table.insert",
        "Insert Table",
        "Inserts a table at `at` in the story `id`. Answers {id}, the table.",
        json!({"id": story(), "at": req(int("the place: a count of Unicode scalar values from 0")), "rows": int("body rows (left out: 4)"), "columns": int("left out: 4"), "headerRows": int("left out: 0")}),
    ));
    list.push(k(
        "table.insertRow",
        "Insert Rows",
        "Inserts `count` rows so the first new one is row `at`.",
        json!({"id": table(), "at": req(int("from 0 to the row count")), "count": int("left out: 1")}),
    ));
    list.push(k(
        "table.insertColumn",
        "Insert Columns",
        "Inserts `count` columns so the first new one is column `at`.",
        json!({"id": table(), "at": req(int("from 0 to the column count")), "count": int("left out: 1")}),
    ));
    list.push(k(
        "table.deleteRow",
        "Delete Rows",
        "Deletes `count` rows from row `row`.",
        json!({"id": table(), "row": req(int("counted from 0")), "count": int("left out: 1")}),
    ));
    list.push(k(
        "table.deleteColumn",
        "Delete Columns",
        "Deletes `count` columns from column `column`.",
        json!({"id": table(), "column": req(int("counted from 0")), "count": int("left out: 1")}),
    ));
    list.push(k("table.merge", "Merge Cells", "Merges the cells `cells` into one.", json!({"id": table(), "cells": cells()})));
    list.push(k("table.unmerge", "Unmerge Cells", "Splits the merged cell `cell` back into its cells.", json!({"id": table(), "cell": cell()})));
    list.push(k(
        "table.setRowHeight",
        "Row Height",
        "Sets row `row`'s height.",
        json!({"id": table(), "row": req(int("counted from 0")), "height": req(num("pt")), "mode": words("left out: atLeast", &["atLeast", "exactly"])}),
    ));
    list.push(k(
        "table.setColumnWidth",
        "Column Width",
        "Sets column `column`'s width.",
        json!({"id": table(), "column": req(int("counted from 0")), "width": req(num("pt"))}),
    ));
    list.push(k(
        "table.setCell",
        "Cell Options",
        "Changes the cells `cells`; a member left out keeps its value.",
        json!({"id": table(), "cells": cells(), "text": text("each cell's whole text"), "fill": obj(FILL_FORM.to_string()), "insets": obj(SIDES_FORM.to_string()), "verticalJustification": words("", &["top", "center", "bottom", "justify"])}),
    ));
    list.push(k("table.delete", "Delete Table", "Deletes the table `id` from its story.", json!({"id": table()})));
    list
}

/// The offered command `id`.
pub fn find(id: &str) -> Option<Kept> {
    kept().into_iter().find(|k| k.id == id)
}

pub fn is_kept(id: &str) -> bool {
    static IDS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    IDS.get_or_init(|| kept().into_iter().map(|k| k.id).collect()).contains(&id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The allow-list: every engine command is in exactly one of the agent's set (offered or run
    /// as the editor has it), the tools' shared list, or `kit.json`'s `agent.editorOnly`.
    #[test]
    fn every_engine_command_is_in_exactly_one_list() {
        let manifest: Value = serde_json::from_str(include_str!("../../../../kit.json")).unwrap_or_default();
        let closed: BTreeSet<&str> =
            manifest["agent"]["editorOnly"].as_object().into_iter().flatten().map(|(k, _)| k.as_str()).filter(|k| !k.contains('#')).collect();
        let mut engine: BTreeSet<&str> = kition_layout_engine::cmd::command_specs().iter().map(|spec| spec.id).collect();
        engine.insert(crate::render::ID);
        engine.extend(kition_kit::comments::NAVIGATION);
        for id in &engine {
            let lists = [is_kept(id) || PASSTHROUGH.contains(id), SHARED.contains(id), closed.contains(id)];
            assert_eq!(lists.iter().filter(|x| **x).count(), 1, "{id} is in {lists:?} (offered, shared, editorOnly)");
        }
        for id in &closed {
            assert!(engine.contains(id), "editorOnly names {id}, which the engine does not have");
            assert!(!allowed(id), "{id} is closed and allowed");
        }
    }
}
