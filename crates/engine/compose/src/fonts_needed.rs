//! The fonts a document's text needs, found before it is laid out: the ones it names, which a host
//! may lend (engine contract E9b), and those of the kit's package it is set in, where they are files
//! read once a text needs them (E9c). A document is so laid out once, with its fonts, and not a first
//! time to find out which they are.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use kition_layout_doc::{CharProps, Document, ListType, ParaFormat, Story, StoryId, Styles};
use kition_layout_fonts::{FontDb, FontFace, ScopedFonts};

use crate::shape;

/// Asks for the file of every font the text of `doc` is set in ([`FontDb::package_wants`]): of each
/// run its own font, and the ones that draw the characters it lacks. What only a layout shows (a
/// style on the first lines of a paragraph, a page's number) asks when it is laid out.
pub fn need_fonts(doc: &Document) {
    let db = FontDb::global();
    if !db.is_from_package() {
        return;
    }
    let mut needs = Needs { fonts: db.scoped(doc.font_scope), fallback: doc.settings.glyph_fallback, faces: HashMap::new(), instead: HashSet::new() };
    let mut placed = doc.stories.values().filter(|story| !story.frames.is_empty()).peekable();
    if placed.peek().is_none() {
        // A layout without text: the font the first words typed into it are set in.
        let (_, base) = doc.styles.resolve_para(&ParaFormat::default());
        needs.fonts.face(&base.font_family, &base.font_style).need_file();
    }
    for story in placed {
        needs.story(&doc.styles, story);
    }
}

/// Asks for the fonts `text` is set in, in the font `family` and `style` and those that draw what
/// it lacks.
pub fn need_fonts_for(family: &str, style: &str, text: &str) {
    let mut needs = Needs { fonts: FontDb::global().scoped(0), fallback: true, faces: HashMap::new(), instead: HashSet::new() };
    needs.text(&CharProps { font_family: family.to_owned(), font_style: style.to_owned(), ..Default::default() }, text);
}

/// The families and styles the text of a document names, kept for the stories an edit leaves as they
/// were.
#[derive(Default)]
pub struct NamedFonts(HashMap<StoryId, Named>);

struct Named {
    story: Arc<Story>,
    styles: Arc<Styles>,
    fonts: BTreeSet<(String, String)>,
}

impl NamedFonts {
    /// Each family with each style text of `doc` asks for, in order.
    pub fn of(&mut self, doc: &Document) -> BTreeSet<(String, String)> {
        self.0.retain(|id, _| doc.stories.contains_key(id));
        let fonts = FontDb::global().scoped(doc.font_scope);
        let mut all = BTreeSet::new();
        for (id, story) in doc.stories.iter().filter(|(_, story)| !story.frames.is_empty()) {
            let known = self.0.get(id).is_some_and(|named| Arc::ptr_eq(&named.story, story) && Arc::ptr_eq(&named.styles, &doc.styles));
            if !known {
                let mut named = Named { story: story.clone(), styles: doc.styles.clone(), fonts: BTreeSet::new() };
                name_fonts(&fonts, &doc.styles, story, &mut named.fonts);
                self.0.insert(*id, named);
            }
            all.extend(self.0.get(id).into_iter().flat_map(|named| named.fonts.iter().cloned()));
        }
        all
    }
}

fn name_fonts(fonts: &ScopedFonts<'_>, styles: &Styles, story: &Story, named: &mut BTreeSet<(String, String)>) {
    let mut add = |props: &CharProps| {
        // A composite font is none of the host's: its entries name theirs.
        let composite = props.font_family.starts_with("CompositeFont/") || styles.composite_fonts.iter().any(|f| f.name == props.font_family);
        if !props.font_family.is_empty() && !composite {
            let style = kition_layout_fonts::base_style(&props.font_style);
            named.insert((props.font_family.clone(), style.to_owned()));
        }
    };
    for (pi, range) in story.para_ranges().into_iter().enumerate() {
        let Some(para) = story.paras.get(pi) else { break };
        let (props, base) = styles.resolve_para(para);
        if range.is_empty() || props.list_type != ListType::None {
            add(&base);
        }
        for (_, _, props, ..) in shape::resolved_runs(fonts, styles, story, range, &base, &props.nested_styles, &props.grep_styles, &[]) {
            add(&props);
        }
    }
    for cell in story.tables.values().flat_map(|table| &table.cells) {
        name_fonts(fonts, styles, &cell.text, named);
    }
    for note in story.notes.iter().chain(&story.endnotes) {
        name_fonts(fonts, styles, &note.text, named);
    }
}

struct Needs<'a> {
    fonts: ScopedFonts<'a>,
    /// Whether other fonts draw the characters any font lacks; they do for one that is missing.
    fallback: bool,
    /// The face of each family and style, and whether other fonts draw the characters it lacks.
    faces: HashMap<(String, String), (Arc<FontFace>, bool)>,
    /// The characters looked for in other fonts: the face that lacks them and the language.
    instead: HashSet<(u32, Option<&'static str>, char)>,
}

impl Needs<'_> {
    fn story(&mut self, styles: &Styles, story: &Story) {
        for (pi, range) in story.para_ranges().into_iter().enumerate() {
            let Some(para) = story.paras.get(pi) else { break };
            let (props, base) = styles.resolve_para(para);
            if range.is_empty() {
                self.fonts.face(&base.font_family, &base.font_style).need_file();
                continue;
            }
            match props.list_type {
                ListType::Bullets => self.text(&base, &props.bullet_label()),
                ListType::Numbers => self.text(&base, &props.number_label(1)),
                ListType::None => {}
            }
            let runs = shape::resolved_runs(&self.fonts, styles, story, range, &base, &props.nested_styles, &props.grep_styles, &[]);
            for (start, end, props, ..) in runs {
                self.text(&props, story.text.get(start..end).unwrap_or_default());
                self.text(&props, &props.ruby);
            }
        }
        for cell in story.tables.values().flat_map(|table| &table.cells) {
            self.story(styles, &cell.text);
        }
        for note in story.notes.iter().chain(&story.endnotes) {
            self.story(styles, &note.text);
        }
    }

    /// As [`shape`] chooses the faces of a run.
    fn text(&mut self, props: &CharProps, text: &str) {
        if text.is_empty() {
            return;
        }
        let key = (props.font_family.clone(), props.font_style.clone());
        let (face, fallback) = self
            .faces
            .entry(key)
            .or_insert_with(|| {
                let missing = !props.font_family.is_empty() && !self.fonts.has_family(&props.font_family);
                (self.fonts.face(&props.font_family, &props.font_style), self.fallback || missing)
            })
            .clone();
        let language = kition_layout_doc::language_tag(&props.language);
        let mut needed = false;
        for c in text.chars() {
            if !fallback || c.is_whitespace() || c.is_control() || c == shape::SOFT_HYPHEN || shape::is_special(c) || face.covers(c) {
                if !needed {
                    face.need_file();
                    needed = true;
                }
            } else if !shape::is_mark(c) && self.instead.insert((face.id(), language, c)) {
                self.fonts.fallback_for(c, face.id(), language).as_ref().unwrap_or(&face).need_file();
            }
        }
    }
}
