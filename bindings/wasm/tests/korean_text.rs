//! Korean text of a layout draws with the kit's own fonts, as the headless kit draws previews and
//! exports: this machine's fonts are never read (regressions/issue-korean-text). A test binary of its
//! own: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::json;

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

#[test]
fn korean_text_draws_with_the_kits_own_fonts() {
    kition_layout_fonts::no_system_fonts();
    let empty = drawn(&layout(" "));
    let latin = layout("Quarterly report 中文");
    let _ = drawn(&latin);
    assert!(!kition_layout_kit::wants_fonts(), "Latin and Chinese text have their faces");
    // Two syllables that differ: missing glyphs would be the same box twice.
    let (an, nyeong) = (drawn(&layout("안")), drawn(&layout("녕")));
    assert!(!kition_layout_kit::wants_fonts(), "every character has a face");
    assert!(an != empty, "the syllable leaves ink");
    assert!(an != nyeong, "each syllable is its own glyph");
    // A character no face has (a private one) asks for more fonts, once.
    let private = layout("\u{F8F0}");
    let boxed = drawn(&private);
    assert!(kition_layout_kit::wants_fonts());
    assert!(!kition_layout_kit::wants_fonts(), "the call clears it");
    // A face with it, added while the layout is open: the text is laid out again.
    let face = kition_layout_fonts::testing::font_with("Late Test Face", &['\u{F8F0}']).unwrap();
    assert_eq!(kition_layout_kit::add_font(&face), 1);
    assert!(drawn(&private) != boxed, "the open layout draws it in the face added");
    assert!(!kition_layout_kit::wants_fonts());
}
