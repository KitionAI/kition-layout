//! The stored form of values whose engine unit is not the unit a layout stores (kition-sdk
//! `KitModel` M29). The engine keeps the units its commands and panels show (a percentage, an
//! angle counter-clockwise, seconds, Unix seconds, a display colour as three bytes); what it
//! writes is the stored unit (a fraction, an angle clockwise, whole milliseconds, an ISO 8601 UTC
//! date, `#RRGGBB`). Each module is a `#[serde(with = "…")]` helper; a value the engine writes
//! reads back as the same engine value.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A number the engine holds in its own unit and stores in another, both ways exactly for the
/// values the engine writes: plain and optional, `f64` and `f32`.
pub trait Stored: Sized {
    /// The stored number from the engine's, through `f` (`None`: not set).
    fn out(&self, f: fn(f64) -> f64) -> Option<f64>;
    /// The engine's value from the stored number, through `f`.
    fn back(stored: Option<f64>, f: fn(f64) -> f64) -> Option<Self>;
}

impl Stored for f64 {
    fn out(&self, f: fn(f64) -> f64) -> Option<f64> {
        Some(f(*self))
    }
    fn back(stored: Option<f64>, f: fn(f64) -> f64) -> Option<Self> {
        stored.map(f)
    }
}

impl Stored for f32 {
    fn out(&self, f: fn(f64) -> f64) -> Option<f64> {
        // The shortest decimal of the `f32`, so 15.0 and 33.3 convert as written.
        let exact: f64 = self.to_string().parse().unwrap_or(f64::from(*self));
        Some(f(exact))
    }
    fn back(stored: Option<f64>, f: fn(f64) -> f64) -> Option<Self> {
        stored.map(|v| f(v) as f32)
    }
}

impl<T: Stored> Stored for Option<T> {
    fn out(&self, f: fn(f64) -> f64) -> Option<f64> {
        self.as_ref().and_then(|v| v.out(f))
    }
    fn back(stored: Option<f64>, f: fn(f64) -> f64) -> Option<Self> {
        Some(stored.and_then(|v| T::back(Some(v), f)))
    }
}

fn write<T: Stored, S: Serializer>(value: &T, f: fn(f64) -> f64, s: S) -> Result<S::Ok, S::Error> {
    match value.out(f) {
        Some(v) => v.serialize(s),
        None => s.serialize_none(),
    }
}

fn read<'de, T: Stored, D: Deserializer<'de>>(f: fn(f64) -> f64, d: D) -> Result<T, D::Error> {
    let stored = Option::<f64>::deserialize(d)?;
    T::back(stored, f).ok_or_else(|| D::Error::custom("a number"))
}

/// Rounds to `places` decimal places: the nearest `f64` to that decimal, as a parser reads it.
fn round_to(v: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    let r = (v * scale).round() / scale;
    if r == 0.0 { 0.0 } else { r }
}

/// A percentage (100 for the whole) stored as a fraction (1 for the whole), to a millionth: 15%
/// stores `0.15`.
pub mod ratio {
    use super::*;

    /// The stored fraction of a percentage.
    pub fn fraction(percent: f64) -> f64 {
        round_to(percent / 100.0, 6)
    }
    /// The percentage of a stored fraction.
    pub fn percent(fraction: f64) -> f64 {
        round_to(fraction * 100.0, 4)
    }
    pub fn serialize<T: Stored, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
        write(value, fraction, s)
    }
    pub fn deserialize<'de, T: Stored, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
        read(percent, d)
    }
}

/// An angle the engine measures counter-clockwise (y up) stored clockwise in the page's y-down
/// space (`KitModel` M29): the same number negated, which is exact.
pub mod clockwise {
    use super::*;

    /// The angle in the other sense (the engine's from the stored or a command's, and back).
    pub fn flip(v: f64) -> f64 {
        if v == 0.0 { 0.0 } else { -v }
    }
    pub fn serialize<T: Stored, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
        write(value, flip, s)
    }
    pub fn deserialize<'de, T: Stored, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
        read(flip, d)
    }
}

/// A duration the engine holds in seconds, stored as whole milliseconds.
pub mod millis {
    use super::*;

    pub fn serialize<S: Serializer>(seconds: &f64, s: S) -> Result<S::Ok, S::Error> {
        let ms = (seconds * 1000.0).round();
        // A duration is never negative; the engine clamps it to a minute.
        (ms.max(0.0) as u64).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(u64::deserialize(d)? as f64 / 1000.0)
    }
}

/// A display colour (`[red, green, blue]`, each 0 to 255) stored as `#RRGGBB`.
pub mod rgb {
    use super::*;

    /// `#RRGGBB` for a display colour.
    pub fn hex(c: [u8; 3]) -> String {
        format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
    }

    /// The display colour `#RRGGBB` names (either case); `None` for other text.
    pub fn parse(text: &str) -> Option<[u8; 3]> {
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let byte = |i: usize| digits.get(i..i + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        Some([byte(0)?, byte(2)?, byte(4)?])
    }

    pub fn serialize<S: Serializer>(c: &[u8; 3], s: S) -> Result<S::Ok, S::Error> {
        hex(*c).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 3], D::Error> {
        let text = String::deserialize(d)?;
        parse(&text).ok_or_else(|| D::Error::custom(format!("`{text}` is not a colour as #RRGGBB")))
    }
}

/// A time the engine holds as Unix seconds (UTC), stored as an ISO 8601 UTC date and time
/// (`2026-12-06T10:00:00Z`).
pub mod date {
    use super::*;

    /// Days since 1970-01-01 of a civil date (H. Hinnant's public-domain algorithm).
    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The ISO 8601 UTC text of Unix seconds.
    pub fn iso(secs: i64) -> String {
        let (y, mo, d) = crate::vars::civil(secs.div_euclid(86_400));
        let sod = secs.rem_euclid(86_400);
        format!("{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z", sod / 3600, (sod % 3600) / 60, sod % 60)
    }

    /// Unix seconds of `YYYY-MM-DDTHH:MM:SSZ` (fractions of a second dropped); `None` for other
    /// text.
    pub fn parse(text: &str) -> Option<i64> {
        let text = text.strip_suffix('Z')?;
        let (date, time) = text.split_once('T')?;
        let time = time.split_once('.').map_or(time, |(whole, _)| whole);
        let mut date = date.splitn(3, '-').map(str::parse::<i64>);
        let (y, m, d) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
        let mut time = time.splitn(3, ':').map(str::parse::<i64>);
        let (h, mi, s) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
        let valid = (1..=12).contains(&m) && (1..=31).contains(&d) && (0..24).contains(&h) && (0..60).contains(&mi) && (0..=60).contains(&s);
        valid.then(|| days_from_civil(y, m, d) * 86_400 + h * 3600 + mi * 60 + s)
    }

    pub fn serialize<S: Serializer>(secs: &i64, s: S) -> Result<S::Ok, S::Error> {
        iso(*secs).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        let text = String::deserialize(d)?;
        parse(&text).ok_or_else(|| D::Error::custom(format!("`{text}` is not an ISO 8601 UTC date")))
    }

    /// [`deserialize`], or Unix seconds: a time stored as seconds up to Layout 0.2.6 (a data
    /// source's `mtime`).
    pub fn deserialize_or_seconds<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Time {
            Seconds(i64),
            Date(String),
        }
        match Time::deserialize(d)? {
            Time::Seconds(secs) => Ok(secs),
            Time::Date(text) => parse(&text).ok_or_else(|| D::Error::custom(format!("`{text}` is not an ISO 8601 UTC date"))),
        }
    }
}

/// Four values the engine holds in the order top, left, bottom, right, stored as an object with
/// those members: plain (`[T; 4]`) and optional. A member left out reads as the value's default.
pub mod sides {
    use super::*;

    #[derive(Serialize)]
    struct Out<'a, T> {
        top: &'a T,
        left: &'a T,
        bottom: &'a T,
        right: &'a T,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct In<T: Default> {
        #[serde(default)]
        top: T,
        #[serde(default)]
        left: T,
        #[serde(default)]
        bottom: T,
        #[serde(default)]
        right: T,
    }

    /// A value written as four named sides.
    pub trait Write {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error>;
    }
    /// A value read from four named sides.
    pub trait Read<'de>: Sized {
        fn read<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error>;
    }

    impl<T: Serialize> Write for [T; 4] {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            Out { top: &self[0], left: &self[1], bottom: &self[2], right: &self[3] }.serialize(s)
        }
    }
    impl<T: Serialize> Write for Option<[T; 4]> {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            match self {
                Some(v) => v.write(s),
                None => s.serialize_none(),
            }
        }
    }
    impl<'de, T: Deserialize<'de> + Default> Read<'de> for [T; 4] {
        fn read<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let v = In::<T>::deserialize(d)?;
            Ok([v.top, v.left, v.bottom, v.right])
        }
    }
    impl<'de, T: Deserialize<'de> + Default> Read<'de> for Option<[T; 4]> {
        fn read<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            Ok(Option::<In<T>>::deserialize(d)?.map(|v| [v.top, v.left, v.bottom, v.right]))
        }
    }

    pub fn serialize<V: Write, S: Serializer>(v: &V, s: S) -> Result<S::Ok, S::Error> {
        v.write(s)
    }
    pub fn deserialize<'de, V: Read<'de>, D: Deserializer<'de>>(d: D) -> Result<V, D::Error> {
        V::read(d)
    }

    /// The four values of a command's `{top, left, bottom, right}` object (a side left out keeps
    /// its value in `base`), or the one number every side takes. `None` for any other value.
    pub fn param(v: &serde_json::Value, base: [f64; 4]) -> Option<[f64; 4]> {
        match v {
            serde_json::Value::Object(o) => {
                let mut out = base;
                for (name, value) in o {
                    let i = ["top", "left", "bottom", "right"].iter().position(|n| n == name)?;
                    out[i] = value.as_f64()?;
                }
                Some(out)
            }
            v => v.as_f64().map(|n| [n; 4]),
        }
    }

    /// The `{top, left, bottom, right}` object a command reads out.
    pub fn json<T: Serialize>(v: &[T; 4]) -> serde_json::Value {
        serde_json::to_value(Out { top: &v[0], left: &v[1], bottom: &v[2], right: &v[3] }).unwrap_or_default()
    }
}

/// A page's bleed or slug, held as top, bottom, inside, outside (left and right on a single
/// page) and stored as an object with those members.
pub mod page_edges {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Edges {
        #[serde(default)]
        top: f64,
        #[serde(default)]
        bottom: f64,
        #[serde(default)]
        inside: f64,
        #[serde(default)]
        outside: f64,
    }

    pub fn serialize<S: Serializer>(v: &[f64; 4], s: S) -> Result<S::Ok, S::Error> {
        Edges { top: v[0], bottom: v[1], inside: v[2], outside: v[3] }.serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 4], D::Error> {
        let e = Edges::deserialize(d)?;
        Ok([e.top, e.bottom, e.inside, e.outside])
    }

    /// The four values of a command's `{top, bottom, inside, outside}` object (an edge left out
    /// keeps its value in `base`), or the one number every edge takes.
    pub fn param(v: &serde_json::Value, base: [f64; 4]) -> Option<[f64; 4]> {
        match v {
            serde_json::Value::Object(o) => {
                let mut out = base;
                for (name, value) in o {
                    let i = ["top", "bottom", "inside", "outside"].iter().position(|n| n == name)?;
                    out[i] = value.as_f64()?;
                }
                Some(out)
            }
            v => v.as_f64().map(|n| [n; 4]),
        }
    }

    /// The `{top, bottom, inside, outside}` object a command reads out.
    pub fn json(v: &[f64; 4]) -> serde_json::Value {
        serde_json::json!({ "top": v[0], "bottom": v[1], "inside": v[2], "outside": v[3] })
    }
}

/// Declares a `#[serde(with = "…")]` module storing a pair `(A, B)` as an object with two named
/// members.
macro_rules! named_pair {
    ($(#[$doc:meta])* $module:ident, $a:ident: $ta:ty, $b:ident: $tb:ty) => {
        $(#[$doc])*
        pub mod $module {
            use super::*;

            #[derive(Serialize, Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            pub(crate) struct Pair {
                pub(crate) $a: $ta,
                pub(crate) $b: $tb,
            }

            pub fn serialize<S: Serializer>(v: &($ta, $tb), s: S) -> Result<S::Ok, S::Error> {
                Pair { $a: v.0.clone(), $b: v.1.clone() }.serialize(s)
            }
            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<($ta, $tb), D::Error> {
                let p = Pair::deserialize(d)?;
                Ok((p.$a, p.$b))
            }

            /// An optional pair (`None` is not written).
            pub mod option {
                use super::*;

                pub fn serialize<S: Serializer>(v: &Option<($ta, $tb)>, s: S) -> Result<S::Ok, S::Error> {
                    match v {
                        Some(v) => super::serialize(v, s),
                        None => s.serialize_none(),
                    }
                }
                pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<($ta, $tb)>, D::Error> {
                    Ok(Option::<Pair>::deserialize(d)?.map(|p| (p.$a, p.$b)))
                }
            }

            /// A list of pairs.
            pub mod list {
                use super::*;

                pub fn serialize<S: Serializer>(v: &[($ta, $tb)], s: S) -> Result<S::Ok, S::Error> {
                    s.collect_seq(v.iter().map(|(a, b)| Pair { $a: a.clone(), $b: b.clone() }))
                }
                pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<($ta, $tb)>, D::Error> {
                    Ok(Vec::<Pair>::deserialize(d)?.into_iter().map(|p| (p.$a, p.$b)).collect())
                }
            }
        }
    };
}

named_pair!(
    /// A size `(width, height)` stored as `{width, height}`.
    size, width: f64, height: f64
);
named_pair!(
    /// A raster image's size in pixels `(width, height)` stored as `{width, height}`.
    pixels, width: u32, height: u32
);
named_pair!(
    /// The pasteboard's extent around spreads `(horizontal, vertical)` stored by name.
    extent, horizontal: f64, vertical: f64
);
named_pair!(
    /// A frame's own baseline grid `(start, increment)` stored by name.
    grid, start: f64, increment: f64
);
named_pair!(
    /// A stripe of a striped stroke `(start, width)`, fractions of the stroke's width, stored by name.
    band, start: f64, width: f64
);
named_pair!(
    /// An ink alias `(ink, the ink it prints on)` stored by name.
    ink_alias, ink: String, alias: String
);
named_pair!(
    /// A paragraph style mapped to an XML tag `(style, tag)` stored by name.
    style_tag, style: String, tag: String
);
named_pair!(
    /// The story a story copies and that story's revision when copied, stored by name.
    story_link, story: crate::ids::StoryId, revision: u64
);

/// A gradient's vector `[x0, y0, x1, y1]` stored as its two points, `{from: [x, y], to: [x, y]}`.
pub mod vector {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Vector {
        from: [f64; 2],
        to: [f64; 2],
    }

    pub fn serialize<S: Serializer>(v: &Option<[f64; 4]>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some([x0, y0, x1, y1]) => Vector { from: [*x0, *y0], to: [*x1, *y1] }.serialize(s),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[f64; 4]>, D::Error> {
        Ok(Option::<Vector>::deserialize(d)?.map(|v| [v.from[0], v.from[1], v.to[0], v.to[1]]))
    }
}

/// A 2-D transform stored by its coefficients' names, `{a, b, c, d, e, f}`: (x, y) maps to
/// (a·x + c·y + e, b·x + d·y + f).
pub mod affine {
    use super::*;
    use kition_layout_geom::Affine;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Coefficients {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f: f64,
    }

    pub fn serialize<S: Serializer>(m: &Affine, s: S) -> Result<S::Ok, S::Error> {
        let [a, b, c, d, e, f] = m.as_coeffs();
        Coefficients { a, b, c, d, e, f }.serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Affine, D::Error> {
        let m = Coefficients::deserialize(d)?;
        Ok(Affine::new([m.a, m.b, m.c, m.d, m.e, m.f]))
    }

    /// The `{a, b, c, d, e, f}` object a command reads out.
    pub fn json(m: &Affine) -> serde_json::Value {
        let [a, b, c, d, e, f] = m.as_coeffs();
        serde_json::json!({ "a": a, "b": b, "c": c, "d": d, "e": e, "f": f })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Values {
        #[serde(with = "super::ratio")]
        percent: f64,
        #[serde(with = "super::ratio", default, skip_serializing_if = "Option::is_none")]
        small: Option<f32>,
        #[serde(with = "super::clockwise")]
        angle: f64,
        #[serde(with = "super::millis")]
        seconds: f64,
        #[serde(with = "super::rgb")]
        color: [u8; 3],
        #[serde(with = "super::date")]
        created: i64,
    }

    #[test]
    fn each_value_stores_in_its_stored_unit_and_reads_back_the_same() {
        let values = Values { percent: 15.0, small: Some(33.3), angle: 120.0, seconds: 1.5, color: [43, 155, 255], created: 1_764_979_200 };
        let stored = serde_json::to_value(&values).unwrap();
        assert_eq!(
            stored,
            json!({ "percent": 0.15, "small": 0.333, "angle": -120.0, "seconds": 1500, "color": "#2B9BFF", "created": "2025-12-06T00:00:00Z" })
        );
        assert_eq!(serde_json::from_value::<Values>(stored).unwrap(), values);
    }

    #[test]
    fn percentages_of_a_few_decimals_round_trip_exactly() {
        for percent in [0.0, 58.3, 33.3, 100.0, 12.5, 0.01, 250.0, 7.1234] {
            let values = Values { percent, small: None, angle: 0.0, seconds: 0.0, color: [0, 0, 0], created: 0 };
            let stored = serde_json::to_value(&values).unwrap();
            assert_eq!(serde_json::from_value::<Values>(stored.clone()).unwrap().percent, percent, "{stored}");
            assert!(stored.get("small").is_none());
            assert_eq!(stored["angle"], json!(0.0), "zero is never written as -0");
        }
    }

    #[test]
    fn dates_and_colours_refuse_other_text() {
        assert_eq!(super::date::parse("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(super::date::parse("2026-12-06T10:30:15.250Z"), Some(1_796_553_015));
        assert_eq!(super::date::iso(1_796_553_015), "2026-12-06T10:30:15Z");
        assert_eq!(super::date::parse("1796553015"), None);
        assert_eq!(super::rgb::parse("#2b9bff"), Some([43, 155, 255]));
        assert_eq!(super::rgb::parse("2B9BFF"), None);
    }
}
