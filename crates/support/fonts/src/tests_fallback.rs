//! CJK fallback follows the character's language (and the script where it is unambiguous).

use super::*;
use crate::testing::font_with;

const HAN: char = '直';
const HANGUL: char = '한';
const KANA: char = 'あ';
const BOPOMOFO: char = 'ㄅ';

/// A database of the kit's fonts only, no system fonts, plus `fonts` as (family, chars). Without the
/// kit's Korean face: `fonts` say what Korean text finds.
fn db_with(fonts: &[(&str, &[char])]) -> FontDb {
    let db = FontDb::with_font_dirs(vec![]);
    db.faces.write().unwrap().retain(|face| face.family != "NanumGothic");
    for (family, chars) in fonts {
        assert_eq!(db.add_font(font_with(family, chars).unwrap()), 1, "{family}");
    }
    db
}

fn family(db: &FontDb, c: char, language: Option<&str>) -> Option<String> {
    db.fallback_for(c, 0, language).map(|f| f.family.clone())
}

/// The families the Japanese chain finds, in order: the kit's Japanese faces (none without a
/// kition-resources checkout), then `installed`, the stand-ins for system fonts (in chain order).
fn japanese_chain_with(installed: &[&'static str]) -> Vec<&'static str> {
    let kits = FontDb::with_font_dirs(vec![]);
    JAPANESE_FALLBACKS.iter().filter(|family| kits.has_family(family) || installed.contains(family)).copied().collect()
}

/// What the language-blind search finds first for CJK text when `added` is the first added font
/// covering it: the kit's CJK faces load ahead of added fonts, the Chinese one first.
fn first_loaded(added: &'static str) -> &'static str {
    let read = crate::repository::fonts();
    crate::PACKAGE.iter().find(|font| font.covers(HAN) && read.iter().any(|(file, _)| *file == font.file)).map_or(added, |font| font.family)
}

#[test]
fn ideographs_follow_the_language() {
    let db = db_with(&[("Songti SC", &[HAN]), ("Songti TC", &[HAN]), ("AppleMyungjo", &[HAN]), ("Hiragino Mincho ProN", &[HAN])]);
    assert_eq!(family(&db, HAN, Some("zh-Hans")).as_deref(), Some("Songti SC"));
    assert_eq!(family(&db, HAN, Some("zh")).as_deref(), Some("Songti SC"), "plain Chinese is Simplified");
    assert_eq!(family(&db, HAN, Some("zh-Hant")).as_deref(), Some("Songti TC"));
    assert_eq!(family(&db, HAN, Some("ko")).as_deref(), Some("AppleMyungjo"));
    assert_eq!(family(&db, HAN, Some("ko-KR")).as_deref(), Some("AppleMyungjo"), "the language decides, whatever the region");
    let ja = japanese_chain_with(&["Hiragino Mincho ProN"])[0];
    assert_eq!(family(&db, HAN, Some("ja")).as_deref(), Some(ja), "the kit's faces lead the Japanese chain, then system fonts");
    assert_eq!(family(&db, HAN, Some("ja-JP")).as_deref(), Some(ja));
    // CJK punctuation follows the language too.
    let db = db_with(&[("Other CJK", &['、']), ("Songti SC", &['、'])]);
    assert_eq!(family(&db, '、', Some("zh-Hans")).as_deref(), Some("Songti SC"));
    assert_eq!(family(&db, '、', None).as_deref(), Some(first_loaded("Other CJK")));
}

#[test]
fn ideographs_without_a_cjk_language_fall_back_as_before() {
    let db = db_with(&[("Other CJK", &[HAN]), ("Songti SC", &[HAN]), ("AppleMyungjo", &[HAN])]);
    for language in [None, Some("en-US"), Some("tr"), Some("not a tag")] {
        assert_eq!(family(&db, HAN, language).as_deref(), Some(first_loaded("Other CJK")), "{language:?}");
    }
}

#[test]
fn the_script_decides_where_it_is_unambiguous() {
    // A non-chain font loaded first would win the language-blind search.
    let db = db_with(&[
        ("Other CJK", &[HANGUL, KANA, BOPOMOFO]),
        ("AppleMyungjo", &[HANGUL]),
        ("Songti TC", &[BOPOMOFO]),
        ("Yu Mincho", &[KANA]),
        ("Hiragino Mincho ProN", &[KANA]),
    ]);
    for language in [None, Some("en-US"), Some("ja"), Some("zh-Hans")] {
        assert_eq!(family(&db, HANGUL, language).as_deref(), Some("AppleMyungjo"), "Hangul is Korean: {language:?}");
        assert_eq!(family(&db, BOPOMOFO, language).as_deref(), Some("Songti TC"), "Bopomofo is Traditional Chinese: {language:?}");
    }
    // Hiragino Mincho ProN comes before Yu Mincho in the chain, whatever order they loaded in.
    let chain = japanese_chain_with(&["Hiragino Mincho ProN", "Yu Mincho"]);
    for language in [None, Some("zh-Hans"), Some("ko")] {
        assert_eq!(family(&db, KANA, language).as_deref(), Some(chain[0]), "kana is Japanese: {language:?}");
    }
    // Past the faces the chain can't use (here its first, as the primary font), the next.
    let first = db.face(chain[0], "Regular");
    assert_eq!(db.fallback_for(KANA, first.id(), None).map(|f| f.family.clone()).as_deref(), Some(chain[1]));
}

#[test]
fn without_a_chain_font_the_fallback_is_unchanged() {
    let db = db_with(&[("Other CJK", &[HANGUL])]);
    // Without a kition-resources checkout nothing covers the ideograph; with it, the kit's first CJK face
    // does, in Japanese text its first Japanese one.
    let kits = |found: &'static str| (found != "none").then_some(found);
    for language in ["zh-Hans", "zh-Hant", "ko"] {
        assert_eq!(family(&db, HAN, Some(language)).as_deref(), kits(first_loaded("none")), "{language}");
    }
    assert_eq!(family(&db, HAN, Some("ja")).as_deref(), japanese_chain_with(&[]).first().copied());
    assert_eq!(family(&db, HANGUL, Some("ko")).as_deref(), Some("Other CJK"));
    // Droid Sans Fallback covers Bopomofo too; without it, nothing would.
    let droid = db.has_family("Droid Sans Fallback").then_some("Droid Sans Fallback");
    assert_eq!(family(&db, BOPOMOFO, Some("zh-Hant")).as_deref(), droid);
}

/// Korean text takes the kit's Korean face, and nothing else moves to it: what the CJK face draws
/// (ideographs, its few syllables) stays in that one, which comes first, and kana in the Japanese one.
/// The file of the Korean face is asked for by Korean text, which Latin and Chinese text do not
/// (`package_wants`).
#[test]
fn hangul_takes_the_korean_face_and_what_the_cjk_face_draws_stays_in_it() {
    let bytes = |file: &str| {
        let font = crate::repository::fonts().iter().find(|(name, _)| *name == file);
        font.unwrap_or_else(|| panic!("{file} is in the kition-resources checkout (KITION_RESOURCES_DIR)")).1.to_vec()
    };
    let (droid, nanum) = ("droid-sans-fallback/DroidSansFallbackFull.ttf", "nanum-gothic/NanumGothic-Regular.ttf");
    // As in the page: the face compiled in, the others given when a text needs them.
    let db = FontDb::from_package();
    let set = |c: char, language: Option<&str>| {
        let face = db.fallback_for(c, 0, language).unwrap();
        let glyph = crate::shape(&face, &c.to_string(), &[], |c| c)[0].gid;
        (face.family.clone(), glyph)
    };
    let chinese = [HAN, '中', '。', '가'];
    let korean = "안녕하세요한국어";
    for c in chinese {
        assert_eq!(set(c, None).0, "Droid Sans Fallback", "{c}");
    }
    assert_eq!(db.package_wants(), [droid], "Chinese text asks for no Korean face");
    assert!(db.add_package_font(droid, bytes(droid)) > 0);
    for c in chinese {
        assert!(set(c, None).1 != 0, "{c}");
    }
    assert!(db.package_wants().is_empty(), "no character was missing");
    assert_eq!(set(HANGUL, Some("ko")), ("NanumGothic".to_owned(), 0), "a missing glyph until its file is here");
    assert_eq!(db.package_wants(), [nanum], "a character no face here has");
    assert_eq!(db.package_wants(), [nanum], "until it came");

    assert_eq!(db.add_package_font(nanum, bytes(nanum)), 1);
    for c in korean.chars() {
        let (family, glyph) = set(c, None);
        assert!(family == "NanumGothic" && glyph != 0, "{c}: {family}");
    }
    for language in [None, Some("ko"), Some("zh-Hans")] {
        for c in chinese {
            assert_eq!(set(c, language).0, "Droid Sans Fallback", "{c} {language:?}");
        }
    }
    assert!(db.package_wants().is_empty());
    for language in [None, Some("ko"), Some("zh-Hans")] {
        assert_eq!(set(KANA, language).0, "BIZ UDMincho", "kana is Japanese: {language:?}");
    }
}

/// The process's fonts have the Korean face last: what the others cover stays in them.
#[test]
fn the_process_has_the_korean_face_after_every_other() {
    let nanum = crate::PACKAGE.iter().filter(|font| font.family == "NanumGothic").count();
    assert_eq!(nanum, 1, "one weight");
    let global = FontDb::global();
    let faces = global.faces.read().unwrap();
    let at = |name: &str| faces.iter().position(|f| f.family == name);
    assert!(at("NanumGothic") > at("Droid Sans Fallback") && at("Droid Sans Fallback").is_some());
    assert!(faces[at("NanumGothic").unwrap()].covers(HANGUL));
}

#[test]
fn chain_fonts_load_from_the_font_folders_when_first_needed() {
    let dir = std::env::temp_dir().join(format!("dc-cjk-fallback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("songti.ttf"), font_with("Songti SC", &[HAN]).unwrap()).unwrap();
    std::fs::write(dir.join("myungjo.ttf"), font_with("AppleMyungjo", &[HAN]).unwrap()).unwrap();
    // An added font covers the ideograph, so the language-blind search never scans the folder.
    let other = || font_with("Other CJK", &[HAN]).unwrap();

    let db = FontDb::with_font_dirs(vec![dir.clone()]);
    db.add_font(other());
    assert_eq!(family(&db, HAN, None).as_deref(), Some(first_loaded("Other CJK")));
    assert!(!db.is_loaded("Songti SC"), "no language, no chain font loaded");
    assert_eq!(family(&db, HAN, Some("zh-Hans")).as_deref(), Some("Songti SC"));
    assert!(!db.is_loaded("AppleMyungjo"), "only what the chain needed");
    assert_eq!(family(&db, HAN, None).as_deref(), Some(first_loaded("Other CJK")), "once loaded, still not used without the language");

    // With the system fallback off, installed chain fonts aren't loaded.
    let db = FontDb::with_font_dirs(vec![dir]);
    db.add_font(other());
    db.set_system_fallback(false);
    assert_eq!(family(&db, HAN, Some("ko")).as_deref(), Some(first_loaded("Other CJK")));
    assert!(!db.is_loaded("AppleMyungjo"));
}
