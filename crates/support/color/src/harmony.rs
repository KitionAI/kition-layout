//! Colour harmony rules (the Color Guide panel).

use crate::InkColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harmony {
    Complementary,
    SplitComplementary,
    LeftComplement,
    RightComplement,
    Analogous,
    Triad,
    Tetrad,
    Square,
    Shades,
}

impl Harmony {
    pub const ALL: [Harmony; 9] = [
        Harmony::Complementary,
        Harmony::SplitComplementary,
        Harmony::LeftComplement,
        Harmony::RightComplement,
        Harmony::Analogous,
        Harmony::Triad,
        Harmony::Tetrad,
        Harmony::Square,
        Harmony::Shades,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Harmony::Complementary => "Complementary",
            Harmony::SplitComplementary => "Split Complementary",
            Harmony::LeftComplement => "Left Complement",
            Harmony::RightComplement => "Right Complement",
            Harmony::Analogous => "Analogous",
            Harmony::Triad => "Triad",
            Harmony::Tetrad => "Tetrad",
            Harmony::Square => "Square",
            Harmony::Shades => "Shades",
        }
    }
    /// Colours of the harmony, base colour first.
    pub fn apply(self, base: InkColor) -> Vec<InkColor> {
        let [h, s, v] = base.to_hsb();
        let hue = |d: f32| InkColor::from_hsb(h + d, s, v);
        match self {
            Harmony::Complementary => vec![base, hue(180.0)],
            Harmony::SplitComplementary => vec![base, hue(150.0), hue(210.0)],
            Harmony::LeftComplement => vec![base, hue(150.0)],
            Harmony::RightComplement => vec![base, hue(210.0)],
            Harmony::Analogous => vec![hue(-60.0), hue(-30.0), base, hue(30.0), hue(60.0)],
            Harmony::Triad => vec![base, hue(120.0), hue(240.0)],
            Harmony::Tetrad => vec![base, hue(60.0), hue(180.0), hue(240.0)],
            Harmony::Square => vec![base, hue(90.0), hue(180.0), hue(270.0)],
            Harmony::Shades => (0..5).map(|i| InkColor::from_hsb(h, s, (v * (1.0 - i as f32 * 0.18)).max(0.0))).collect(),
        }
    }
}

/// Tints and shades row for the Color Guide variation grid.
pub fn variations(base: InkColor, steps: usize) -> Vec<InkColor> {
    let n = steps.max(1) as f32;
    (0..steps)
        .map(|i| {
            let t = (i as f32 + 1.0) / (n + 1.0);
            if i < steps / 2 { base.lerp(&InkColor::BLACK, 1.0 - t * 2.0) } else { base.lerp(&InkColor::WHITE, (t - 0.5) * 2.0) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complementary_red() {
        let c = Harmony::Complementary.apply(InkColor::rgb(1.0, 0.0, 0.0));
        assert_eq!(c[1].to_hex(), "#00ffff");
        assert_eq!(Harmony::Triad.apply(InkColor::rgb(1.0, 0.0, 0.0))[1].to_hex(), "#00ff00");
        assert_eq!(variations(InkColor::rgb(1.0, 0.0, 0.0), 6).len(), 6);
    }
}
