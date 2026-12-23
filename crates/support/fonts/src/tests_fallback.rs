//! CJK fallback follows the character's language (and the script where it is unambiguous).

use super::*;
use crate::testing::font_with;

const HAN: char = '直';
const HANGUL: char = '한';
const KANA: char = 'あ';
const BOPOMOFO: char = 'ㄅ';

/// A database of the bundled fonts (and the kition-fonts Japanese faces, when built with them)
/// only, no system fonts, plus `fonts` as (family, chars).
fn db_with(fonts: &[(&str, &[char])]) -> FontDb {
    let db = FontDb::with_font_dirs(vec![]);
    for (family, chars) in fonts {
        assert_eq!(db.add_font(font_with(family, chars).unwrap()), 1, "{family}");
    }
    db
}

fn family(db: &FontDb, c: char, language: Option<&str>) -> Option<String> {
    db.fallback_for(c, 0, language).map(|f| f.family.clone())
}

/// The families the Japanese chain finds, in order: the kition-fonts Japanese faces (none without
/// kition-fonts), then `installed`, the stand-ins for system fonts (in chain order).
fn japanese_chain_with(installed: &[&'static str]) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for f in crate::japanese_document_fonts() {
        if !v.contains(&f.family) {
            v.push(f.family);
        }
    }
    v.extend_from_slice(installed);
    v
}

/// What the language-blind search finds first for CJK text when `added` is the first added font
/// covering it: the kition-fonts Japanese faces load ahead of added fonts.
fn first_loaded(added: &'static str) -> &'static str {
    japanese_chain_with(&[added])[0]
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
    assert_eq!(family(&db, HAN, Some("ja")).as_deref(), Some(ja), "the kition-fonts faces lead the Japanese chain, then system fonts");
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
    // Without kition-fonts nothing covers the ideograph; with it, its first Japanese face does.
    let kition_fonts = japanese_chain_with(&[]).first().copied();
    for language in ["zh-Hans", "zh-Hant", "ko", "ja"] {
        assert_eq!(family(&db, HAN, Some(language)).as_deref(), kition_fonts, "{language}");
    }
    assert_eq!(family(&db, HANGUL, Some("ko")).as_deref(), Some("Other CJK"));
    // kition-fonts' Droid Sans Fallback covers Bopomofo too (its Japanese faces ahead of it do
    // not); without it, nothing would.
    let droid = crate::KITION_FONTS.iter().any(|f| f.family == "Droid Sans Fallback").then_some("Droid Sans Fallback");
    assert_eq!(family(&db, BOPOMOFO, Some("zh-Hant")).as_deref(), droid);
}

/// Korean text takes the kition-fonts Korean face, and nothing else moves to it: what the CJK face
/// draws (ideographs, kana, its few syllables) stays in that one, which is given first. Until the
/// Korean face is there the text asks for it (`wantsFonts`), which Latin and Chinese text do not.
#[test]
fn hangul_takes_the_korean_face_and_what_the_cjk_face_draws_stays_in_it() {
    let bytes = |family: &str| {
        let font = crate::KITION_FONTS.iter().find(|f| f.family == family);
        font.unwrap_or_else(|| panic!("{family} is embedded from the kition-fonts checkout (KITION_FONTS_DIR)")).bytes.to_vec()
    };
    let db = FontDb::with_font_dirs(vec![]);
    db.set_system_fallback(false);
    // As in the page: the engine's own faces, then those it is given.
    db.faces.write().unwrap().retain(|face| face.family.starts_with("Source S"));
    db.add_font(bytes("Droid Sans Fallback"));
    let chinese = [HAN, '中', '。', KANA, '가'];
    let korean = "안녕하세요한국어";
    for c in chinese {
        assert_eq!(family(&db, c, None).as_deref(), Some("Droid Sans Fallback"), "{c}");
    }
    assert!(!db.take_wanted(), "no character was missing");
    assert_eq!(family(&db, HANGUL, Some("ko")), None, "the missing-glyph box");
    assert!(db.take_wanted(), "a character no face has");
    assert!(!db.take_wanted(), "asking clears it");

    assert_eq!(db.add_font(bytes("NanumGothic")), 1);
    for c in korean.chars() {
        assert_eq!(family(&db, c, None).as_deref(), Some("NanumGothic"), "{c}");
    }
    for language in [None, Some("ko"), Some("zh-Hans")] {
        for c in chinese {
            assert_eq!(family(&db, c, language).as_deref(), Some("Droid Sans Fallback"), "{c} {language:?}");
        }
    }
    assert!(!db.take_wanted());
}

/// The headless kit draws the page's Korean face too (KHP A26): the process's fonts have it, last.
#[test]
fn the_process_has_the_korean_face_after_every_other() {
    let nanum = crate::korean_fonts().map(|f| f.family).collect::<Vec<_>>();
    assert_eq!(nanum, ["NanumGothic"], "one weight, from the kition-fonts checkout (KITION_FONTS_DIR)");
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
