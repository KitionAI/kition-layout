//! Korean text of a layout draws with the kit's own fonts, as the headless kit draws previews and
//! exports: this machine's fonts are never read (regressions/issue-korean-text). A test binary of its
//! own: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::json;

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for LayoutDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// A layout with `text` in a frame.
fn layout(text: &str) -> LayoutDocument {
    let mut doc = LayoutDocument::create("Korean.klayout", 612, 792).unwrap();
    let frame = json!({ "x": 72, "y": 72, "width": 400, "height": 120 });
    doc.execute("frame.add", json!({ "frame": frame, "content": "text", "text": text })).unwrap();
    doc.execute("edit.deselectAll", json!({})).unwrap();
    doc
}

/// The page's top as the editor draws it.
fn drawn(doc: &LayoutDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 2.0, 800, 500).unwrap()
}

/// Whether every character of `text` has a face, its own or another font's: one that has none
/// draws as a missing glyph.
fn every_character_has_a_face(text: &str) -> bool {
    let fonts = kition_layout_fonts::FontDb::global();
    let own = fonts.face(kition_layout_fonts::DEFAULT_FAMILY, "Regular");
    text.chars().all(|c| own.covers(c) || fonts.fallback_for(c, own.id(), None).is_some_and(|face| face.glyph_for(c) != 0))
}

#[test]
fn korean_text_draws_with_the_kits_own_fonts() {
    kition_layout_fonts::no_system_fonts();
    let empty = drawn(&layout(" "));
    let latin = layout("Quarterly report 中文");
    let _ = drawn(&latin);
    assert!(every_character_has_a_face("Quarterlyreport中文"), "Latin and Chinese text have their faces");
    // Two syllables that differ: missing glyphs would be the same box twice.
    let (an, nyeong) = (drawn(&layout("안")), drawn(&layout("녕")));
    assert!(every_character_has_a_face("안녕"), "every character has a face");
    assert!(an != empty, "the syllable leaves ink");
    assert!(an != nyeong, "each syllable is its own glyph");
    // A character no face has (a private one) is a box, and no file of the package is asked for it.
    let mut private = layout("\u{F8F0}");
    let boxed = drawn(&private);
    assert!(!every_character_has_a_face("\u{F8F0}"));
    assert!(private.fonts_wanted().is_empty(), "none has it");
    // A face with it, added while the layout is open: the text is laid out again.
    let face = kition_layout_fonts::testing::font_with("Late Test Face", &['\u{F8F0}']).unwrap();
    assert_eq!(private.add_font_file(&face), 1);
    assert!(drawn(&private) != boxed, "the open layout draws it in the face added");
    assert!(every_character_has_a_face("\u{F8F0}"));
}
