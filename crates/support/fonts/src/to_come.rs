//! The fonts the kit brings that are not here until a text needs them (engine contract E9c): files
//! `resources.lock.json` lists, known by their descriptions.
//!
//! A face to come answers a lookup by what its description says: its names, its style and the
//! characters it has. So a text gets the face it would get with every file here, and a layout in
//! English reads no Chinese font. Its file is asked for once a text is shaped, measured or drawn
//! with it ([`crate::FontFace::need_file`]); a lookup alone asks for nothing.

use std::sync::{Arc, Mutex, MutexGuard};

use kition_fontbook::{Package, PackagedFont, kition_fonts};

use crate::group::FontGroup;

/// Kition Layout's own fonts, described (`cargo run -p kition-fontbook --example catalogue` of
/// kition-sdk writes this over `assets/fonts`). The one compiled in is described with them and is
/// no file to ask for; the tests hold the descriptions against the files.
pub(crate) mod own {
    use kition_fontbook::PackagedFont;

    include!("own_fonts.rs");
}

/// The fonts the kit brings (`kit.json` `resources`), in the order a character is looked for in them:
/// the kit's own, Chinese, the families a layout can be set in besides, the Japanese faces Japanese
/// text is drawn in (`JAPANESE_FALLBACKS`), Korean.
pub static PACKAGE: &[&PackagedFont] = &[
    &own::SOURCE_SANS3_SEMIBOLD,
    &own::SOURCE_SANS3_BOLD,
    &own::SOURCE_SANS3_IT,
    &own::SOURCE_SERIF4_REGULAR,
    &own::SOURCE_SERIF4_IT,
    &own::SOURCE_SERIF4_SEMIBOLD,
    &own::SOURCE_SERIF4_BOLD,
    &own::SOURCE_SERIF4_BOLD_IT,
    &kition_fonts::INTER_REGULAR,
    &kition_fonts::INTER_MEDIUM,
    &kition_fonts::INTER_SEMI_BOLD,
    &kition_fonts::JET_BRAINS_MONO_REGULAR,
    &kition_fonts::DROID_SANS_FALLBACK_FULL,
    &kition_fonts::INTER_VARIABLE,
    &kition_fonts::LORA_VARIABLE,
    &kition_fonts::JET_BRAINS_MONO_VARIABLE,
    &kition_fonts::BRICOLAGE_GROTESQUE_VARIABLE,
    &kition_fonts::BIZUD_MINCHO_REGULAR,
    &kition_fonts::SHIPPORI_MINCHO_REGULAR,
    &kition_fonts::BIZUDP_GOTHIC_REGULAR,
    &kition_fonts::NANUM_GOTHIC_REGULAR,
];

/// The fonts the text of a picture (SVG) is set in when it names none of its own: serif, sans-serif
/// and monospace, in the order they are tried.
pub(crate) static PICTURE_FONTS: &[&PackagedFont] = &[
    &own::SOURCE_SANS3_REGULAR,
    &own::SOURCE_SANS3_SEMIBOLD,
    &own::SOURCE_SANS3_BOLD,
    &own::SOURCE_SANS3_IT,
    &own::SOURCE_SERIF4_REGULAR,
    &own::SOURCE_SERIF4_IT,
    &own::SOURCE_SERIF4_SEMIBOLD,
    &own::SOURCE_SERIF4_BOLD,
    &own::SOURCE_SERIF4_BOLD_IT,
    &kition_fonts::INTER_REGULAR,
    &kition_fonts::INTER_MEDIUM,
    &kition_fonts::INTER_SEMI_BOLD,
    &kition_fonts::JET_BRAINS_MONO_REGULAR,
];

/// The font menu group of the files that are not for Western text, and their family's name in the
/// group's language, as the files say ([`crate::group::classify`]; the tests hold them against it).
const MENU_GROUPS: &[(&PackagedFont, FontGroup, Option<&str>)] = &[
    (&kition_fonts::DROID_SANS_FALLBACK_FULL, FontGroup::Japanese, None),
    (&kition_fonts::BIZUD_MINCHO_REGULAR, FontGroup::Japanese, Some("BIZ UD明朝")),
    (&kition_fonts::SHIPPORI_MINCHO_REGULAR, FontGroup::Japanese, Some("しっぽり明朝")),
    (&kition_fonts::BIZUDP_GOTHIC_REGULAR, FontGroup::Japanese, Some("BIZ UDPゴシック")),
    (&kition_fonts::NANUM_GOTHIC_REGULAR, FontGroup::Korean, Some("나눔고딕")),
];

pub(crate) fn lock(package: &Mutex<Package>) -> MutexGuard<'_, Package> {
    package.lock().unwrap_or_else(|e| e.into_inner())
}

/// The part of a [`crate::FontFace`] whose file is not here.
pub(crate) struct ToCome {
    /// Its place in the package.
    at: usize,
    pub font: &'static PackagedFont,
    wants: Arc<Mutex<Package>>,
}

impl ToCome {
    /// A text needs the face's file.
    pub fn want(&self) {
        lock(&self.wants).want(self.at);
    }

    /// Whether it is a face of the package's file at `at`.
    pub fn is_file(&self, at: usize) -> bool {
        self.at == at
    }

    /// The room, in thousandths of an em, a character of East Asian text takes in the file before it
    /// is here.
    pub fn room(&self, c: char) -> Option<u16> {
        is_east_asian(u32::from(c)).then(|| self.font.room_for(u32::from(c)))
    }

    /// The font menu group its file is for, and its family's name in that language.
    pub fn menu_group(&self) -> (FontGroup, Option<&'static str>) {
        MENU_GROUPS.iter().find(|(font, ..)| font.file == self.font.file).map_or_else(Default::default, |(_, group, native)| (*group, *native))
    }
}

/// Every style of every file of the package `wants`, to come, in its order: the style's name and
/// weight, and what its face is to be read from.
pub(crate) fn package_styles(wants: &Arc<Mutex<Package>>) -> Vec<(&'static str, u16, ToCome)> {
    let fonts: Vec<(usize, &'static PackagedFont)> = lock(wants).fonts().map(|(at, font, _)| (at, font)).collect();
    fonts
        .into_iter()
        .flat_map(|(at, font)| {
            let styles = if font.instances.is_empty() { vec![(font.style, font.weight)] } else { font.instances.to_vec() };
            styles.into_iter().map(move |(style, weight)| (style, weight, ToCome { at, font, wants: Arc::clone(wants) }))
        })
        .collect()
}

/// Whether the character `code` is of Chinese, Japanese or Korean text, half-width forms included.
fn is_east_asian(code: u32) -> bool {
    matches!(code, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
#[path = "tests_to_come.rs"]
mod tests;
