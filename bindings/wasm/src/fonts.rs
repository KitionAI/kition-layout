//! The fonts a layout is set in that the engine has not got: those installed where the host runs,
//! which it lends (engine contract E9b), and the files of the kit's own package (E9c).

use kition_kit::fonts::{FontFamilyEntry, FontFile, FontUse};
use kition_layout_compose as compose;
use kition_layout_fonts::{DEFAULT_FAMILY, FontDb, base_style, style_italic, style_weight};
use kition_layout_render::images;
use serde_json::Value;

use crate::LayoutDocument;

/// The fonts a document names, found once for each story and picture.
#[derive(Default)]
pub(crate) struct Named {
    text: compose::NamedFonts,
    pictures: images::NamedFonts,
}

fn font_use(family: &str, style: &str) -> FontUse {
    let style = base_style(style);
    FontUse { font_family: family.to_owned(), weight: Some(style_weight(style) as u16), italic: Some(style_italic(style)) }
}

/// The families the text and the pictures of the layout name.
pub(crate) fn font_families(document: &LayoutDocument) -> Vec<FontUse> {
    let Ok(state) = document.active() else { return Vec::new() };
    let mut named = document.named.borrow_mut();
    let mut uses: Vec<FontUse> = named.text.of(&state.doc).iter().map(|(family, style)| font_use(family, style)).collect();
    uses.extend(named.pictures.of(&state.doc).into_iter().map(|family| FontUse { font_family: family, weight: None, italic: None }));
    uses
}

/// Commands whose `text` is set nowhere: what they look for, describe or run.
const NOT_SET: &[&str] = &["edit.find", "file.importXml", "note.edit", "note.new", "object.altText", "script.run", "xml.loadDtd"];

/// The fonts of the text `command` sets, which its answer already depends on (whether the text fits
/// its frame, how wide an equation is): the families it names, for the host, and what the kit's own
/// package has for the text, which [`package_fonts`] names then.
pub(crate) fn command_fonts(command: &str, params: &Value) -> Vec<FontUse> {
    let mut uses = Vec::new();
    // It lists styles and sets nothing.
    if command != "font.families" {
        needed_by(command, params, &mut uses);
    }
    uses
}

fn needed_by(command: &str, params: &Value, uses: &mut Vec<FontUse>) {
    let fonts = FontDb::global();
    match params {
        Value::Object(fields) => {
            let given = |name: &str| fields.get(name).and_then(Value::as_str).filter(|value| !value.is_empty());
            // One of several commands run together.
            if let (Some(step), Some(params)) = (given("command"), fields.get("params")) {
                return needed_by(step, params, uses);
            }
            let family = given("toFontFamily").or(given("fontFamily"));
            let style = given("toFontStyle").or(given("fontStyle")).unwrap_or("Regular");
            if let Some(family) = family {
                uses.push(font_use(family, style));
            }
            // With a family the host has, no stand-in for it is read.
            let shipped = family.filter(|family| !fonts.is_lendable(family));
            if fonts.is_from_package() {
                if let Some(family) = shipped.filter(|family| fonts.has_family(family)) {
                    fonts.face(family, style).need_file();
                }
                if let Some(text) = given("text").filter(|_| !NOT_SET.contains(&command)) {
                    compose::need_fonts_for(shipped.unwrap_or(DEFAULT_FAMILY), style, text);
                }
                if let Some(latex) = given("latex") {
                    // Its size, which is stored with it, is measured in its fonts.
                    kition_layout_engine::math::to_svg(latex, 12.0);
                }
            }
            fields.values().filter(|value| value.is_object() || value.is_array()).for_each(|value| needed_by(command, value, uses));
        }
        Value::Array(values) => values.iter().for_each(|value| needed_by(command, value, uses)),
        _ => {}
    }
}

pub(crate) fn add_fonts(files: Vec<FontFile>) -> usize {
    FontDb::global().add_lent_fonts(files.into_iter().map(|file| (file.bytes, file.indices)).collect())
}

pub(crate) fn set_font_families(families: &[FontFamilyEntry]) {
    FontDb::global().set_lendable(families.iter().map(|entry| (entry.font_family.clone(), entry.local_name.clone())).collect());
}

/// The files of the package's `resources/fonts/` folder the layout needs and the engine has not got: those of
/// its text and its pictures, found before it is laid out, then those laying it out finds.
pub(crate) fn package_fonts(document: &LayoutDocument) -> Vec<String> {
    let fonts = FontDb::global();
    let Ok(state) = document.active() else { return Vec::new() };
    if !fonts.is_from_package() {
        return Vec::new();
    }
    let now = (state.revision, document.follow_fonts());
    let before = document.fonts_sought.replace(Some(now));
    if before != Some(now) {
        // An edit is laid out right away, which finds what it needs.
        if before.is_none_or(|(_, fonts)| fonts != now.1) {
            compose::need_fonts(&state.doc);
            images::need_fonts(&state.doc);
        }
        if fonts.package_wants().is_empty() {
            // Kept for the drawing.
            for id in state.doc.stories.keys() {
                document.session.cache.get(&state.doc, *id, None);
            }
        }
    }
    fonts.package_wants().into_iter().map(str::to_owned).collect()
}

pub(crate) fn add_package_font(file: &str, bytes: Vec<u8>) -> usize {
    FontDb::global().add_package_font(file, bytes)
}
