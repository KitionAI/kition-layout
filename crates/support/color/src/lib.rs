//! Colour, paint and blend-mode types for Kition Layout.
//!
//! Colours keep the model the user picked them in (RGB, CMYK, Gray, HSB is a UI view of RGB), so
//! documents don't drift when converting back and forth. Rendering asks for [`InkColor::to_rgba`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod ase;
pub mod blend;
pub mod cms;
pub mod gradient;
pub mod harmony;
pub mod swatch;

pub use blend::BlendMode;
pub use gradient::{GradientGeom, GradientKind, GradientPaint, GradientStop, InkGradient};
pub use swatch::{ColorType, Swatch, SwatchValue, default_swatches};

use serde::{Deserialize, Serialize};

/// A colour in its authoring model. Components are 0..=1. Stored, taken and read as the shared
/// `kdm.Color` ([`InkColor::to_kdm`], [`InkColor::from_kdm`]); grey is black ink here (`k`, 0 white
/// to 1 black) and a grey level there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InkColor {
    Rgb { r: f32, g: f32, b: f32 },
    Cmyk { c: f32, m: f32, y: f32, k: f32 },
    Gray { k: f32 },
}

impl Default for InkColor {
    fn default() -> Self {
        InkColor::BLACK
    }
}

impl InkColor {
    pub const BLACK: InkColor = InkColor::Rgb { r: 0.0, g: 0.0, b: 0.0 };
    pub const WHITE: InkColor = InkColor::Rgb { r: 1.0, g: 1.0, b: 1.0 };

    pub fn rgb(r: f32, g: f32, b: f32) -> Self {
        InkColor::Rgb { r, g, b }
    }
    pub fn rgb8(r: u8, g: u8, b: u8) -> Self {
        InkColor::Rgb { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0 }
    }
    pub fn cmyk(c: f32, m: f32, y: f32, k: f32) -> Self {
        InkColor::Cmyk { c, m, y, k }
    }
    pub fn gray(k: f32) -> Self {
        InkColor::Gray { k }
    }

    /// Display (sRGB) colour through the active colour settings ([`cms::active`]): RGB is
    /// converted from the working RGB space, CMYK through the working CMYK profile (relative
    /// colorimetric). Grey is ink percentage (0 = white).
    pub fn to_rgb(&self) -> [f32; 3] {
        match *self {
            InkColor::Rgb { r, g, b } if cms::rgb_is_srgb() => [r, g, b],
            InkColor::Cmyk { c, m, y, k } if cms::cmyk_is_device() => cms::naive_cmyk_to_rgb([c, m, y, k]),
            // Gray is ink percentage: 0 = white, 1 = black.
            InkColor::Gray { k } => [1.0 - k; 3],
            _ => cms::active().display_rgb(self),
        }
    }
    /// Profile-free display RGB (`(1−c)(1−k)` …), the pre-colour-management formula.
    pub fn to_rgb_uncalibrated(&self) -> [f32; 3] {
        match *self {
            InkColor::Rgb { r, g, b } => [r, g, b],
            InkColor::Cmyk { c, m, y, k } => cms::naive_cmyk_to_rgb([c, m, y, k]),
            InkColor::Gray { k } => [1.0 - k; 3],
        }
    }
    /// CIE Lab (D50) through the active colour settings.
    pub fn to_lab(&self) -> cms::Lab {
        cms::active().lab(self)
    }
    /// Colour-managed CMYK in the working CMYK space with `intent` (see [`InkColor::to_cmyk`] for the
    /// profile-free formula).
    pub fn to_cmyk_managed(&self, intent: cms::Intent) -> [f32; 4] {
        cms::active().to_cmyk(self, intent)
    }
    /// Gamut warning: true when this colour can't be reproduced in the working CMYK space.
    pub fn out_of_gamut(&self) -> bool {
        cms::active().out_of_gamut(self)
    }
    pub fn to_rgba8(&self, alpha: f32) -> [u8; 4] {
        let [r, g, b] = self.to_rgb();
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(r), q(g), q(b), q(alpha)]
    }
    /// Profile-free CMYK (`k = 1 − max(r, g, b)` …), kept for exact legacy numbers; colour-managed
    /// separations use [`InkColor::to_cmyk_managed`].
    pub fn to_cmyk(&self) -> [f32; 4] {
        match *self {
            InkColor::Cmyk { c, m, y, k } => [c, m, y, k],
            _ => {
                let [r, g, b] = self.to_rgb();
                let k = 1.0 - r.max(g).max(b);
                if k >= 1.0 {
                    return [0.0, 0.0, 0.0, 1.0];
                }
                [(1.0 - r - k) / (1.0 - k), (1.0 - g - k) / (1.0 - k), (1.0 - b - k) / (1.0 - k), k]
            }
        }
    }
    /// HSB with hue in degrees 0..360, saturation and brightness 0..1.
    pub fn to_hsb(&self) -> [f32; 3] {
        let [r, g, b] = self.to_rgb();
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d <= 0.0 {
            0.0
        } else if max == r {
            60.0 * (((g - b) / d).rem_euclid(6.0))
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        let s = if max <= 0.0 { 0.0 } else { d / max };
        [h, s, max]
    }
    pub fn from_hsb(h: f32, s: f32, v: f32) -> Self {
        let h = h.rem_euclid(360.0) / 60.0;
        let c = v * s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        InkColor::Rgb { r: r + m, g: g + m, b: b + m }
    }
    /// `#rrggbb` (display RGB).
    pub fn to_hex(&self) -> String {
        let [r, g, b, _] = self.to_rgba8(1.0);
        format!("#{r:02x}{g:02x}{b:02x}")
    }
    /// Parse `#rgb`, `#rrggbb` or a few CSS names.
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim();
        match s.to_ascii_lowercase().as_str() {
            "black" => return Some(InkColor::BLACK),
            "white" => return Some(InkColor::WHITE),
            "red" => return Some(InkColor::rgb(1.0, 0.0, 0.0)),
            "green" => return Some(InkColor::rgb8(0, 128, 0)),
            "blue" => return Some(InkColor::rgb(0.0, 0.0, 1.0)),
            _ => {}
        }
        let h = s.strip_prefix('#').unwrap_or(s);
        let p = |i: usize, n: usize| u8::from_str_radix(h.get(i..i + n)?, 16).ok();
        match h.len() {
            3 => Some(InkColor::rgb8(p(0, 1)? * 17, p(1, 1)? * 17, p(2, 1)? * 17)),
            6 | 8 => Some(InkColor::rgb8(p(0, 2)?, p(2, 2)?, p(4, 2)?)),
            _ => None,
        }
    }
    /// Complement (not Invert, which is 1 - rgb; this is hue + 180).
    pub fn complement(&self) -> Self {
        let [h, s, v] = self.to_hsb();
        InkColor::from_hsb(h + 180.0, s, v)
    }
    pub fn invert(&self) -> Self {
        let [r, g, b] = self.to_rgb();
        InkColor::rgb(1.0 - r, 1.0 - g, 1.0 - b)
    }
    /// Linear interpolation in display RGB.
    pub fn lerp(&self, other: &InkColor, t: f32) -> InkColor {
        let a = self.to_rgb();
        let b = other.to_rgb();
        InkColor::rgb(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)
    }
    pub fn model_name(&self) -> &'static str {
        match self {
            InkColor::Rgb { .. } => "RGB",
            InkColor::Cmyk { .. } => "CMYK",
            InkColor::Gray { .. } => "Grayscale",
        }
    }
}

/// The forms of the shared `kdm.Color` a layout takes and keeps: what a refused colour is told.
pub const KDM_FORMS: &str = "a kdm.Color a layout prints: {rgb: \"#RRGGBB\"}, {rgbFloat: [r, g, b]}, {cmyk: [c, m, y, k]} (each 0 to 1) or {gray: level} (0 black to 1 white), opaque (no `alpha`) and without `mods`; a spot colour is a swatch whose `colorType` is spot";

/// `v` as the `f64` of its shortest decimal (`0.3f32` is `0.3`, not `0.30000001192092896`), which
/// reads back as the same `f32`.
fn wide(v: f32) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    v.to_string().parse().unwrap_or(f64::from(v))
}

/// The 8-bit step `v` lies on exactly (`n / 255` as the engine computes it), if any.
fn byte_of(v: f32) -> Option<u8> {
    let n = (v * 255.0).round();
    if !(0.0..=255.0).contains(&n) {
        return None;
    }
    let n = n as u8;
    (f32::from(n) / 255.0 == v).then_some(n)
}

/// The shared grey level (0 black, 1 white) of black ink `k` (0 none, 1 full): `1 − k`, as the
/// shortest decimal that reads back as the same ink.
fn level_of(k: f32) -> f64 {
    let k = if k.is_finite() { k.clamp(0.0, 1.0) } else { 0.0 };
    let exact = 1.0 - f64::from(k);
    for digits in 1..=17 {
        let scale = 10f64.powi(digits);
        let level = (exact * scale).round() / scale;
        if (0.0..=1.0).contains(&level) && ink_of(level) == k {
            return level;
        }
    }
    exact
}

/// The black ink (0 none, 1 full) of the shared grey level `level` (0 black, 1 white).
#[allow(clippy::cast_possible_truncation)]
fn ink_of(level: f64) -> f32 {
    (1.0 - level) as f32
}

impl InkColor {
    /// This colour as the shared `kdm.Color`, the form a layout stores, takes and reads its colours
    /// in. An RGB colour on the 8 bits of `#RRGGBB` is `rgb`, any other `rgbFloat` (the engine's
    /// number as it is); CMYK is `cmyk`, each amount clamped to 0 to 1; grey, which the engine keeps
    /// as black ink (`k`), is the shared grey level `1 − k` (0 black, 1 white). Each number is the
    /// shortest decimal that reads back as the engine's, so a colour written and read is the same.
    pub fn to_kdm(&self) -> kition_kdm::color::Color {
        use kition_kdm::color::{Color as Kdm, Rgb};
        let unit = |v: f32| wide(if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
        match *self {
            InkColor::Rgb { r, g, b } => match (byte_of(r), byte_of(g), byte_of(b)) {
                (Some(r), Some(g), Some(b)) => Kdm::rgb(Rgb(r, g, b)),
                _ => Kdm::rgb_float(wide(r), wide(g), wide(b)),
            },
            InkColor::Cmyk { c, m, y, k } => Kdm::cmyk(unit(c), unit(m), unit(y), unit(k)),
            InkColor::Gray { k } => Kdm::gray(level_of(k)),
        }
    }

    /// The colour a `kdm.Color` names, or why a layout cannot keep it ([`KDM_FORMS`]): a layout's
    /// colour is RGB, CMYK or grey, opaque (the opacity is the object's, a gradient stop's or an
    /// effect's) and without transforms (a tint is a swatch's).
    pub fn from_kdm(c: &kition_kdm::color::Color) -> Result<InkColor, String> {
        use kition_kdm::color::{ColorBase, Rgb};
        #[allow(clippy::cast_possible_truncation)]
        let narrow = |v: f64| v as f32;
        if c.alpha.is_some() {
            return Err(format!(
                "a layout's colour is opaque: give the opacity to the object, the gradient stop or the effect, not the colour's `alpha`; {KDM_FORMS}"
            ));
        }
        if !c.mods.is_empty() {
            return Err(format!("a layout's colour has no `mods` (a tint is a tint swatch's); {KDM_FORMS}"));
        }
        match &c.base {
            ColorBase::Rgb(Rgb(r, g, b)) => Ok(InkColor::rgb8(*r, *g, *b)),
            ColorBase::RgbFloat([r, g, b]) => Ok(InkColor::rgb(narrow(*r), narrow(*g), narrow(*b))),
            ColorBase::Cmyk([cyan, m, y, k]) => Ok(InkColor::cmyk(narrow(*cyan), narrow(*m), narrow(*y), narrow(*k))),
            ColorBase::Gray(level) => Ok(InkColor::gray(ink_of(*level))),
            ColorBase::Spot { .. } => {
                Err(format!("a spot colour in a layout is a swatch: its ink's name, its colour and `colorType` spot; {KDM_FORMS}"))
            }
            _ => Err(format!("a layout prints RGB, CMYK and grey colours; {KDM_FORMS}")),
        }
    }
}

/// Written as the shared `kdm.Color` ([`InkColor::to_kdm`]).
impl Serialize for InkColor {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_kdm().serialize(s)
    }
}

/// The form layouts stored their colours in up to Layout 0.2.6 (Kition Desktop 0.2.5): tagged by
/// `kind`, every component a fraction, grey as black ink. Read, never written.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum PreviousColor {
    Rgb { r: f32, g: f32, b: f32 },
    Cmyk { c: f32, m: f32, y: f32, k: f32 },
    Gray { k: f32 },
}

/// Read from the shared `kdm.Color` by its own reader, then the forms a layout keeps
/// ([`InkColor::from_kdm`]); a colour in the previous stored form (a `kind` member,
/// [`PreviousColor`]) reads as the same colour.
impl<'de> Deserialize<'de> for InkColor {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        if value.get("kind").is_some() {
            return Ok(match serde_json::from_value(value).map_err(serde::de::Error::custom)? {
                PreviousColor::Rgb { r, g, b } => InkColor::rgb(r, g, b),
                PreviousColor::Cmyk { c, m, y, k } => InkColor::cmyk(c, m, y, k),
                PreviousColor::Gray { k } => InkColor::gray(k),
            });
        }
        let c = kition_kdm::color::Color::deserialize(value).map_err(serde::de::Error::custom)?;
        InkColor::from_kdm(&c).map_err(serde::de::Error::custom)
    }
}

/// What fills or strokes an object.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Paint {
    #[default]
    None,
    Solid {
        color: InkColor,
        /// Name of the global swatch this colour is linked to (edits to the swatch update it).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        swatch: Option<String>,
    },
    Gradient(Box<GradientPaint>),
    Pattern {
        pattern: String,
        /// Pattern space → document placement (Transform Patterns edits it; identity = tiles
        /// anchored at the document origin).
        #[serde(default, skip_serializing_if = "is_identity")]
        xf: kurbo::Affine,
    },
}

fn is_identity(a: &kurbo::Affine) -> bool {
    *a == kurbo::Affine::IDENTITY
}

impl Paint {
    pub fn solid(c: InkColor) -> Self {
        Paint::Solid { color: c, swatch: None }
    }
    pub fn is_none(&self) -> bool {
        matches!(self, Paint::None)
    }
    pub fn color(&self) -> Option<InkColor> {
        match self {
            Paint::Solid { color, .. } => Some(*color),
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Paint::None => "None".into(),
            Paint::Solid { color, swatch: Some(n) } => format!("{n} ({})", color.to_hex()),
            Paint::Solid { color, .. } => color.to_hex(),
            Paint::Gradient(g) => format!("{} gradient", g.gradient.kind.label()),
            Paint::Pattern { pattern, .. } => format!("pattern {pattern}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A colour stored by Layout 0.2.6 and before (`kind` with fractions, grey as black ink) reads
    /// as the same colour and is written in the shared form.
    #[test]
    fn the_previous_stored_form_reads_as_the_same_colour() {
        let read = |text: &str| serde_json::from_str::<InkColor>(text).unwrap();
        assert_eq!(read(r#"{"kind":"rgb","r":1,"g":0.5,"b":0}"#), InkColor::rgb(1.0, 0.5, 0.0));
        assert_eq!(read(r#"{"kind":"cmyk","c":0.1,"m":0.2,"y":0.3,"k":0.4}"#), InkColor::cmyk(0.1, 0.2, 0.3, 0.4));
        assert_eq!(read(r#"{"kind":"gray","k":0.3}"#), InkColor::gray(0.3));
        assert_eq!(serde_json::to_value(read(r#"{"kind":"rgb","r":1,"g":1,"b":1}"#)).unwrap(), serde_json::json!({"rgb": "#FFFFFF"}));
        assert!(serde_json::from_str::<InkColor>(r#"{"kind":"rgb","r":1,"g":1,"b":1,"a":1}"#).is_err());
    }

    #[test]
    fn hex_roundtrip() {
        let c = InkColor::from_hex("#ff8000").unwrap();
        assert_eq!(c.to_hex(), "#ff8000");
        assert_eq!(InkColor::from_hex("#fff").unwrap().to_hex(), "#ffffff");
        assert_eq!(InkColor::from_hex("zz"), None);
    }

    #[test]
    fn hsb_roundtrip() {
        for hex in ["#ff0000", "#00ff00", "#0000ff", "#336699", "#ffffff", "#000000", "#c0ffee"] {
            let c = InkColor::from_hex(hex).unwrap();
            let [h, s, v] = c.to_hsb();
            assert_eq!(InkColor::from_hsb(h, s, v).to_hex(), hex, "{hex}");
        }
    }

    #[test]
    fn cmyk_conversions() {
        assert_eq!(InkColor::cmyk(0.0, 0.0, 0.0, 1.0).to_rgb_uncalibrated(), [0.0, 0.0, 0.0]);
        assert_eq!(InkColor::cmyk(1.0, 0.0, 0.0, 0.0).to_rgb_uncalibrated(), [0.0, 1.0, 1.0]);
        // Managed display: paper is white, 100% cyan is a press cyan (not #00ffff).
        assert_eq!(InkColor::cmyk(0.0, 0.0, 0.0, 0.0).to_hex(), "#ffffff");
        let [r, g, b] = InkColor::cmyk(1.0, 0.0, 0.0, 0.0).to_rgb();
        assert!(r < 0.2 && g > 0.5 && b > 0.8, "{r} {g} {b}");
        let k = InkColor::rgb(1.0, 0.0, 0.0).to_cmyk();
        assert_eq!(k, [0.0, 1.0, 1.0, 0.0]);
    }

    #[test]
    fn gray_is_ink() {
        assert_eq!(InkColor::gray(0.0).to_hex(), "#ffffff");
        assert_eq!(InkColor::gray(1.0).to_hex(), "#000000");
    }

    #[test]
    fn complement_and_invert() {
        assert_eq!(InkColor::rgb(1.0, 0.0, 0.0).complement().to_hex(), "#00ffff");
        assert_eq!(InkColor::rgb(1.0, 0.0, 0.0).invert().to_hex(), "#00ffff");
    }

    /// A layout's colour is written as the shared `kdm.Color` and reads back as the same engine
    /// numbers (vocab-1218): RGB on the 8-bit grid as `rgb`, off it as `rgbFloat`, CMYK as `cmyk`,
    /// and the engine's black ink as the shared grey level.
    #[test]
    fn colours_are_written_as_the_shared_type_and_read_back_the_same() {
        let same = |c: InkColor, text: &str| {
            assert_eq!(serde_json::to_string(&c).unwrap(), text, "{c:?}");
            assert_eq!(serde_json::from_str::<InkColor>(text).unwrap(), c, "{text}");
        };
        same(InkColor::rgb8(0x2E, 0x6F, 0xD8), r##"{"rgb":"#2E6FD8"}"##);
        same(InkColor::BLACK, r##"{"rgb":"#000000"}"##);
        same(InkColor::rgb(0.123, 0.5, 1.0), r#"{"rgbFloat":[0.123,0.5,1.0]}"#);
        same(InkColor::cmyk(0.1, 0.2, 0.3, 0.4), r#"{"cmyk":[0.1,0.2,0.3,0.4]}"#);
        same(InkColor::cmyk(0.0, 1.0, 1.0, 0.0), r#"{"cmyk":[0.0,1.0,1.0,0.0]}"#);
        // 30% black ink is the grey level 0.7 (0 black, 1 white); no ink is white.
        same(InkColor::gray(0.3), r#"{"gray":0.7}"#);
        same(InkColor::gray(0.0), r#"{"gray":1.0}"#);
        same(InkColor::gray(1.0), r#"{"gray":0.0}"#);
        // Every ink a grey can hold reads back exactly, however many digits it needs.
        for k in [0.05f32, 0.15, 0.333_333_34, 1e-5, 0.999_99, 0.123_456_79] {
            let back: InkColor = serde_json::from_value(serde_json::to_value(InkColor::gray(k)).unwrap()).unwrap();
            assert_eq!(back, InkColor::gray(k), "{k}");
        }
        // A colour another kit writes in the same form reads the same.
        assert_eq!(serde_json::from_str::<InkColor>(r##"{"rgb":"#ff8000"}"##).unwrap(), InkColor::from_hex("#ff8000").unwrap());
    }

    /// What a layout cannot print or keep is refused, naming the forms it takes: an opacity,
    /// transforms, the bases it does not draw (theme, auto, Lab, an index, by layer), a spot colour
    /// (a swatch of its own), and other kits' spellings (`"#rrggbb"`, CMYK in percent). The `{kind, …}`
    /// form layouts stored up to Layout 0.2.6 reads (`the_previous_stored_form_reads_as_the_same_colour`).
    #[test]
    fn a_colour_a_layout_does_not_keep_is_refused_naming_its_forms() {
        for text in [
            r##"{"rgb":"#FF0000","alpha":0.5}"##,
            r##"{"rgb":"#FF0000","mods":[{"kind":"tint","amount":0.5}]}"##,
            r#"{"theme":"accent1"}"#,
            r#"{"auto":true}"#,
            r#"{"lab":[50,0,0]}"#,
            r#"{"index":1}"#,
            r#"{"byLayer":true}"#,
            r#"{"spot":"Ink","fallback":{"cmyk":[1,0,0,0]}}"#,
        ] {
            let error = serde_json::from_str::<InkColor>(text).unwrap_err().to_string();
            assert!(error.contains("{cmyk: [c, m, y, k]}"), "{text}: {error}");
        }
        for text in [r##""#ff0000""##, r#"{"cmyk":[10,20,30,40]}"#] {
            assert!(serde_json::from_str::<InkColor>(text).is_err(), "{text}");
        }
    }

    #[test]
    fn paint_serde() {
        let p = Paint::solid(InkColor::rgb8(10, 20, 30));
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains("\"type\":\"solid\""));
        assert_eq!(serde_json::from_str::<Paint>(&s).unwrap(), p);
    }
}
