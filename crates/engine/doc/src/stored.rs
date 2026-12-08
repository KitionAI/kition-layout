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
