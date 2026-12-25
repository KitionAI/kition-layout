//! Fonts that are not here until a text needs them: a text gets the face it would get with every
//! one here, and only what it is shaped, measured or drawn with is asked for.

use std::path::Path;

use kition_fontbook::packaged::describe;
use kition_fontbook::testing::TestFont;

use super::*;
use crate::{FontDb, FontFace, FontSource, shape};

const FAMILIES: &[&str] = &[
    "Source Sans 3",
    "Source Serif 4",
    "source serif 4",
    "Source Serif 4 (OTF)",
    "Inter",
    "JetBrains Mono",
    "Lora",
    "Bricolage Grotesque",
    "Droid Sans Fallback",
    "BIZ UDMincho",
    "BIZ UDPゴシック",
    "Shippori Mincho",
    "NanumGothic",
    "나눔고딕",
    "No Such Font",
];
const STYLES: &[&str] = &["Regular", "Bold", "Italic", "Bold Italic", "Semibold", "SemiBold", "Light", "Black"];
/// Latin, Greek, Cyrillic, Hebrew, Chinese, Japanese, Korean, a sign, an arrow, Thai, a picture.
const CHARACTERS: &str = "Aé…αЖשﬁ中文の한안→■☑ก😀";

/// The files of the kit: Kition Layout's own fonts, and those of the kition-fonts checkout next to the
/// repository. `None` (and a note) without one.
fn files() -> Option<Vec<(&'static str, Vec<u8>)>> {
    let found = crate::repository::fonts();
    if found.len() < PACKAGE.len() {
        eprintln!("skipped: no kition-fonts checkout next to the repository");
        return None;
    }
    Some(found.iter().map(|(file, data)| (*file, data.to_vec())).collect())
}

/// What a face is, whether its file is here or not.
fn said(face: &FontFace) -> (String, String, i32, bool, bool) {
    (face.family.clone(), face.style.clone(), face.weight.round() as i32, face.italic, face.is_variable())
}

/// Every answer the database gives to the lookups above.
fn answers(db: &FontDb) -> Vec<String> {
    let mut infos = db.scoped(0).family_infos();
    crate::sort_for_menu(&mut infos, true);
    let mut all = vec![format!("{:?}", db.families()), format!("{infos:?}")];
    for family in FAMILIES {
        all.push(format!("{family}: {} {:?}", db.has_family(family), db.styles(family)));
        for style in STYLES {
            let face = db.face(family, style);
            all.push(format!("{family} {style}: {:?}", said(&face)));
            for c in CHARACTERS.chars() {
                for language in [None, Some("zh-Hans"), Some("ja")] {
                    let instead = db.fallback_for(c, face.id(), language).map(|face| said(&face));
                    all.push(format!("{family} {style} {c} {language:?}: {} {instead:?}", face.covers(c)));
                }
            }
        }
    }
    all
}

/// The first answer that differs, with what was expected.
fn first_difference(found: &[String], expected: &[String]) -> Option<String> {
    let other = found.iter().zip(expected).find(|(found, expected)| found != expected);
    other
        .map(|(found, expected)| format!("{found}\nexpected {expected}"))
        .or_else(|| (found.len() != expected.len()).then(|| "more answers".to_owned()))
}

#[test]
fn the_package_is_described_as_its_files_are() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/fonts");
    for font in own::ALL {
        let data = std::fs::read(assets.join(font.file)).unwrap();
        assert!(describe(font.file, &data).is_some_and(|description| description == **font), "{}", font.file);
    }
    for (file, data) in files().unwrap_or_default() {
        let font = PACKAGE.iter().find(|font| font.file == file).unwrap();
        assert!(describe(file, &data).is_some_and(|description| description == **font), "{file}");
    }
}

/// The page is built with every file the engine may ask for: those the kit's lock lists.
#[test]
fn the_page_is_built_with_the_whole_package() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let listed = kition_resources::Lock::beside(&root).unwrap().unwrap();
    for font in PACKAGE {
        assert!(listed.file(&format!("fonts/{}", font.file)).is_some(), "{}", font.file);
    }
    let script = std::fs::read_to_string(root.join("web/scripts/build-engine.sh")).unwrap();
    assert!(script.contains("tools/resources.mjs\" folder"));
    assert!(PACKAGE.iter().all(|font| font.file != own::SOURCE_SANS3_REGULAR.file), "the font compiled in");
}

/// Whichever files are here, and in whatever order they came, a lookup answers as with all of them.
#[test]
fn a_lookup_answers_as_with_every_file_here() {
    let Some(files) = files() else { return };
    let db = FontDb::from_package();
    let expected = answers(&db);
    for (at, (file, data)) in files.iter().enumerate().rev() {
        assert!(db.add_package_font(file, data.clone()) > 0, "{file}");
        if at % 5 == 0 {
            assert_eq!(first_difference(&answers(&db), &expected), None, "after {file}");
        }
    }
    assert_eq!(first_difference(&answers(&db), &expected), None, "with every file here");
    assert!(db.package_wants().is_empty());

    // The same fonts, in memory from the start.
    let every = FontDb::with_font_dirs(Vec::new());
    every.set_system_fallback(false);
    assert_eq!(first_difference(&answers(&every), &expected), None, "as with every font in memory");

    // The same fonts added one after another.
    let before = FontDb::from_package();
    for font in PACKAGE {
        before.add_package_font(font.file, Vec::new());
    }
    assert_eq!(before.families(), ["Source Sans 3"]);
    for (_, data) in &files {
        assert!(before.add_font(data.clone()) > 0);
    }
    assert_eq!(first_difference(&answers(&before), &expected), None, "as with every font in memory");
}

#[test]
fn only_what_a_text_is_set_with_is_asked_for() {
    let db = FontDb::from_package();
    answers(&db);
    assert!(db.axes("Source Serif 4", "Regular").is_empty());
    assert!(db.package_wants().is_empty(), "a lookup asks for nothing");
    assert!(shape(&db.face("Source Sans 3", "Regular"), "Report", &[], |c| c).iter().all(|glyph| glyph.gid != 0));
    assert!(db.package_wants().is_empty(), "the face everything falls back to is always here");

    shape(&db.face("Lora", "Bold"), "Report", &[], |c| c);
    assert_eq!(db.package_wants(), ["lora/Lora-Variable.ttf"]);
    let latin = db.face("Lora", "Regular");
    let chinese = db.fallback_for('中', latin.id(), None).unwrap();
    assert_eq!(db.package_wants(), ["lora/Lora-Variable.ttf"]);
    chinese.vertical_metrics();
    assert_eq!(db.package_wants(), ["droid-sans-fallback/DroidSansFallbackFull.ttf", "lora/Lora-Variable.ttf"], "in the package's order");
    assert!(db.outline(&chinese, 0).elements().is_empty() && db.missing_box(&chinese).is_none(), "no box while the font is on its way");
}

#[test]
fn a_file_brings_its_faces_and_is_asked_for_no_more() {
    let Some(files) = files() else { return };
    let give = |db: &FontDb, file: &str| db.add_package_font(file, files.iter().find(|(name, _)| *name == file).unwrap().1.clone());
    let db = FontDb::from_package();
    let to_come = db.face("Lora", "Bold");
    shape(&to_come, "Report", &[], |c| c);
    let revision = db.revision();
    assert_eq!(give(&db, "lora/Lora-Variable.ttf"), 4, "every style the variable font names");
    assert!(db.revision() > revision, "layouts are made again");
    assert!(db.package_wants().is_empty());
    let bold = db.face("Lora", "Bold");
    assert!(bold.is_variable() && !bold.is_to_come() && bold.id() != to_come.id());
    let advance = |face: &FontFace| shape(face, "Report", &[], |c| c).iter().map(|glyph| glyph.x_advance).sum::<i32>();
    assert!(advance(&bold) > advance(&db.face("Lora", "Regular")), "at its own weight");
    assert_eq!(db.axes("Lora", "Regular").len(), 1);
    assert_eq!(give(&db, "lora/Lora-Variable.ttf"), 0, "a file comes once");
    // A style with axis settings is made of the font's file.
    assert_eq!(db.face("Lora", "Bold {wght:650}").weight, 650.0);
    let black = db.face("Inter", "Black {wght:850}");
    assert!(db.package_wants().is_empty());
    shape(&black, "Report", &[], |c| c);
    assert_eq!(db.package_wants(), ["inter/Inter-Variable.ttf"]);
    // The kit's own Regular, Medium and SemiBold stay before the variable font's.
    assert_eq!(give(&db, "inter/Inter-Variable.ttf"), 6);
    assert!(db.face("Inter", "Medium").is_to_come());
    assert_eq!(db.face("Inter", "Black {wght:850}").weight, 850.0);
    assert_eq!(db.add_package_font("lora/Arial.ttf", Vec::new()), 0, "and only one of the package");
}

/// Chinese, Japanese and Korean text takes, before its font came, the room it takes in it: its lines
/// and frames stay when it comes.
#[test]
fn east_asian_text_keeps_its_width_when_its_font_comes() {
    let Some(files) = files() else { return };
    let db = FontDb::from_package();
    for (family, text) in [("Droid Sans Fallback", "中文字体，"), ("BIZ UDMincho", "日本語の文書"), ("NanumGothic", "한국어문서")] {
        let width = || {
            let face = db.face(family, "Regular");
            let ems = shape(&face, text, &[], |c| c).iter().map(|glyph| f64::from(glyph.x_advance)).sum::<f64>() / face.units_per_em();
            (ems * 1000.0).round()
        };
        let before = width();
        let wanted = db.package_wants();
        assert_eq!(wanted.len(), 1, "{family}: {wanted:?}");
        let (file, data) = files.iter().find(|(file, _)| *file == wanted[0]).unwrap();
        assert!(db.add_package_font(file, data.clone()) > 0);
        assert_eq!(width(), before, "{family}");
    }
}

/// A file that cannot be read leaves its text to the next font that would do.
#[test]
fn a_file_that_cannot_be_read_is_done_without() {
    let db = FontDb::from_package();
    let latin = db.face("Source Sans 3", "Regular");
    let said = |db: &FontDb, c: char| db.fallback_for(c, latin.id(), None).map(|face| face.family.clone());
    assert_eq!(said(&db, '가').as_deref(), Some("Droid Sans Fallback"));
    assert_eq!(db.add_package_font("droid-sans-fallback/DroidSansFallbackFull.ttf", Vec::new()), 0);
    assert_eq!(said(&db, '가').as_deref(), Some("NanumGothic"));
    assert_eq!(said(&db, '中').as_deref(), Some("BIZ UDMincho"), "the next that has it");
    for japanese in ["biz-udmincho/BIZUDMincho-Regular.ttf", "shippori-mincho/ShipporiMincho-Regular.ttf", "biz-udpgothic/BIZUDPGothic-Regular.ttf"] {
        assert_eq!(db.add_package_font(japanese, Vec::new()), 0);
    }
    assert_eq!(said(&db, '中'), None, "nothing else has it");
    assert_eq!(db.add_package_font("source-serif-4/SourceSerif4-BoldIt.ttf", b"not a font".to_vec()), 0);
    assert_eq!(db.face("Source Serif 4", "Bold Italic").style, "Italic", "the family's nearest face");
}

fn lend(db: &FontDb, fonts: &[TestFont]) -> usize {
    db.add_lent_fonts(fonts.iter().map(|font| (font.build(), Vec::new())).collect())
}

/// A lent face draws text that names its family, by any of its names and before a face shipped, and
/// no other text: what a layout looks like does not depend on what was open before.
#[test]
fn a_lent_face_draws_the_text_that_names_it_and_no_other() {
    let db = FontDb::from_package();
    let expected = answers(&db);
    let song = TestFont::new("Test Song").named("测试宋体").chars("中ก");
    assert_eq!(lend(&db, std::slice::from_ref(&song)), 1);
    assert_eq!(lend(&db, &[song]), 0, "once");
    for name in ["Test Song", "test song", "测试宋体"] {
        let face = db.face(name, "Regular");
        assert!(face.is_lent() && face.source == FontSource::Lent && db.has_family(name), "{name}");
    }
    let now: Vec<String> = answers(&db).into_iter().skip(2).collect();
    assert_eq!(first_difference(&now, &expected[2..]), None, "no other text changes");
    assert!(db.fallback_for('ก', 0, None).is_none(), "a character no shipped font has");

    assert_eq!(lend(&db, &[TestFont::new("Lora")]), 1, "the host's own Lora");
    assert!(db.face("Lora", "Regular").is_lent() && db.lent_face("lora", "Regular").is_some());
    assert!(!db.face("Lora", "Bold").is_lent(), "a style it did not lend is the shipped one");
    assert!(db.lent_face("Inter", "Regular").is_none());
}

/// The lists offer the families the host can lend, with the styles a text can ask for.
#[test]
fn the_font_lists_offer_what_the_host_can_lend() {
    let db = FontDb::from_package();
    db.set_lendable(vec![("Test Song".into(), Some("测试宋体".into())), ("Test Sans".into(), None), ("Lora".into(), None)]);
    let families = db.families();
    assert!(families.iter().any(|f| f == "Test Song") && families.iter().any(|f| f == "Test Sans"), "{families:?}");
    assert_eq!(families.iter().filter(|f| *f == "Lora").count(), 1);
    let infos = db.scoped(0).family_infos();
    let song = infos.iter().find(|info| info.family == "Test Song").unwrap();
    assert_eq!((song.group, song.native.as_deref()), (FontGroup::ChineseSimplified, Some("测试宋体")));
    for name in ["Test Song", "测试宋体", "Test Sans"] {
        assert_eq!(db.scoped(0).offered_styles(name), ["Regular", "Bold", "Italic", "Bold Italic"], "{name}");
        assert!(!db.has_family(name) && db.styles(name).is_empty(), "not here before a text names it");
    }
    assert_eq!(lend(&db, &[TestFont::new("Test Sans").style("Light", 300, false)]), 1);
    assert_eq!(db.scoped(0).offered_styles("Test Sans"), ["Light", "Regular", "Bold", "Italic", "Bold Italic"]);
    assert_eq!(db.styles("Test Sans"), ["Light"]);
    assert_eq!(db.scoped(0).offered_styles("Inter"), db.styles("Inter"));
    assert!(db.package_wants().is_empty());
}

/// Which of two lent faces as near a text gets does not depend on which was lent first.
#[test]
fn lent_faces_answer_the_same_in_any_order() {
    let face = |style: &str, weight: u16| TestFont::new("Test Sans").style(style, weight, false);
    let (light, medium) = (face("Light", 300), face("Medium", 500));
    let first = |fonts: [&TestFont; 2]| {
        let db = FontDb::from_package();
        for font in fonts {
            lend(&db, std::slice::from_ref(font));
        }
        db.face("Test Sans", "Regular").style.clone()
    };
    assert_eq!(first([&light, &medium]), "Light");
    assert_eq!(first([&medium, &light]), "Light");
}
