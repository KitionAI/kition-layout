//! The one form of each value an agent reads and writes, and its conversion to and from what the
//! editor's commands and the document hold: typed ids (`shape:12`), colours (`kdm.Color`),
//! fills and strokes naming swatches by id, sides, margins and corners.
//!
//! Kit types are marked `layout.<Type>` (never `office.*`): their members are this kit's.

use kition_kit::kdm::{ObjectId, Replica};
use kition_layout_doc::Document;
use serde_json::{Map, Value, json};

pub type Res<T> = Result<T, String>;

/// A refusal naming the parameter, what was given and the one form.
pub fn wrong(param: &str, given: &Value, form: &str) -> String {
    format!("invalid-params: `{param}` is {given}: {form}")
}

/// The kinds of object an agent names by a number-based id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shape,
    Story,
    Page,
    Spread,
    Layer,
    Table,
}

impl Kind {
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Shape => "shape:",
            Kind::Story => "story:",
            Kind::Page => "page:",
            Kind::Spread => "spread:",
            Kind::Layer => "layer:",
            Kind::Table => "table:",
        }
    }
    fn what(self) -> &'static str {
        match self {
            Kind::Shape => "a page item's `shape:…` id",
            Kind::Story => "a story's `story:…` id (a text frame's `story` in layout_inspect)",
            Kind::Page => "a page's `page:…` id",
            Kind::Spread => "a spread's `spread:…` id (a master page's too)",
            Kind::Layer => "a layer's `layer:…` id",
            Kind::Table => "a table's `table:…` id",
        }
    }
}

/// `n` as the id an agent reads.
pub fn typed(kind: Kind, n: u64) -> Value {
    json!(format!("{}{n}", kind.prefix()))
}

/// What kind of object number `n` is in `doc` (numbers are unique across kinds).
pub fn kind_of(doc: &Document, n: u64) -> Option<Kind> {
    use kition_layout_doc::{ItemId, LayerId, StoryId};
    if doc.item(ItemId(n)).is_some() {
        return Some(Kind::Shape);
    }
    if doc.story(StoryId(n)).is_some() {
        return Some(Kind::Story);
    }
    if doc.layer(LayerId(n)).is_some() {
        return Some(Kind::Layer);
    }
    for spread in doc.spreads.iter().chain(&doc.parents) {
        if spread.id.0 == n {
            return Some(Kind::Spread);
        }
        if spread.pages.iter().any(|p| p.id.0 == n) {
            return Some(Kind::Page);
        }
    }
    if doc.stories.values().any(|s| s.tables.contains_key(&n)) {
        return Some(Kind::Table);
    }
    None
}

/// The number of an id of `kind`, refused naming the form when it is another kind, bare or unknown.
pub fn number(doc: &Document, kind: Kind, param: &str, v: &Value) -> Res<u64> {
    let form = || format!("it takes {}, as layout_inspect reads it", kind.what());
    let Some(text) = v.as_str() else { return Err(wrong(param, v, &form())) };
    let Some(n) = text.strip_prefix(kind.prefix()).and_then(|n| n.parse::<u64>().ok()) else {
        if let Some((other, _)) = text.split_once(':') {
            return Err(format!("invalid-params: `{param}` is {v}, a `{other}:` id: {}", form()));
        }
        return Err(wrong(param, v, &form()));
    };
    if kind_of(doc, n) != Some(kind) {
        return Err(format!("not-found: `{param}` is {v}: the document has no such {}", kind.prefix().trim_end_matches(':')));
    }
    Ok(n)
}

/// A list of ids of `kind` (at least one).
pub fn numbers(doc: &Document, kind: Kind, param: &str, v: &Value) -> Res<Vec<u64>> {
    let list =
        v.as_array().filter(|l| !l.is_empty()).ok_or_else(|| wrong(param, v, &format!("a list of {}, as [\"{}12\"]", kind.what(), kind.prefix())))?;
    list.iter().enumerate().map(|(i, v)| number(doc, kind, &format!("{param}[{i}]"), v)).collect()
}

/// Swatches and styles are named by their replica object (`swatch:<identity>`, `style:<identity>`).
pub struct Named<'a> {
    pub replica: Option<&'a Replica>,
}

const ROOT: &str = "layout";
pub const STYLE_FIELDS: [&str; 5] = ["paragraphStyles", "characterStyles", "objectStyles", "tableStyles", "cellStyles"];

impl Named<'_> {
    fn list(&self, field: &str) -> Vec<(String, String)> {
        let Some(replica) = self.replica else { return vec![] };
        replica
            .list(&ObjectId::from_string(ROOT), field)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|object| {
                let name = replica.get(&object, "name").ok()?.as_str()?.to_owned();
                Some((object.as_str().to_owned(), name))
            })
            .collect()
    }
    /// Every swatch: (identity, name).
    pub fn swatches(&self) -> Vec<(String, String)> {
        self.list("swatches")
    }
    /// The styles of family `field`: (identity, name).
    pub fn styles(&self, field: &str) -> Vec<(String, String)> {
        self.list(field)
    }
    pub fn swatch_id(&self, name: &str) -> Value {
        self.swatches().into_iter().find(|(_, n)| n == name).map_or(Value::Null, |(id, _)| json!(format!("swatch:{id}")))
    }
    pub fn style_id(&self, field: &str, name: &str) -> Value {
        self.styles(field).into_iter().find(|(_, n)| n == name).map_or(Value::Null, |(id, _)| json!(format!("style:{id}")))
    }
    /// The swatch name a `swatch:…` id names.
    pub fn swatch_name(&self, param: &str, v: &Value) -> Res<String> {
        let form = "it takes a swatch's `swatch:…` id, as layout_inspect reads `swatches`";
        let id = v.as_str().and_then(|t| t.strip_prefix("swatch:")).ok_or_else(|| wrong(param, v, form))?;
        self.swatches()
            .into_iter()
            .find(|(i, _)| i == id)
            .map(|(_, n)| n)
            .ok_or_else(|| format!("not-found: `{param}` is {v}: the document has no such swatch"))
    }
    /// The style name a `style:…` id names, in family `field`.
    pub fn style_name(&self, field: &str, param: &str, v: &Value) -> Res<String> {
        let family = field.trim_end_matches("Styles");
        let form = format!("it takes a {family} style's `style:…` id, as layout_inspect reads `styles`");
        let id = v.as_str().and_then(|t| t.strip_prefix("style:")).ok_or_else(|| wrong(param, v, &form))?;
        if let Some((_, n)) = self.styles(field).into_iter().find(|(i, _)| i == id) {
            return Ok(n);
        }
        if STYLE_FIELDS.iter().any(|f| self.styles(f).iter().any(|(i, _)| i == id)) {
            return Err(format!("invalid-params: `{param}` is {v}, a style of another kind: {form}"));
        }
        Err(format!("not-found: `{param}` is {v}: the document has no such style"))
    }
}

// ---------- colours ----------

pub const COLOR_FORM: &str = "a kdm.Color: {rgb: \"#RRGGBB\"}, {cmyk: [c, m, y, k]} (each 0 to 1), {gray: g} (0 black to 1 white) or {spot: \"<ink>\", fallback: {rgb} | {cmyk}}";

/// A `kdm.Color` as the document's colour (`{kind, …}`, fractions), and the ink's name for a spot colour.
pub fn color_in(param: &str, v: &Value) -> Res<(Value, Option<String>)> {
    let bad = || wrong(param, v, COLOR_FORM);
    let o = v.as_object().filter(|o| o.len() == 1 || (o.len() == 2 && o.contains_key("spot") && o.contains_key("fallback"))).ok_or_else(bad)?;
    let unit = |x: &Value| x.as_f64().filter(|x| (0.0..=1.0).contains(x));
    if let Some(hex) = o.get("rgb") {
        let t = hex.as_str().filter(|t| t.len() == 7 && t.starts_with('#')).ok_or_else(bad)?;
        let c = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).map(|b| f64::from(b) / 255.0).map_err(|_| bad());
        return Ok((json!({"kind": "rgb", "r": c(1)?, "g": c(3)?, "b": c(5)?}), None));
    }
    if let Some(list) = o.get("cmyk") {
        let l = list.as_array().filter(|l| l.len() == 4).ok_or_else(bad)?;
        let c = |i: usize| unit(&l[i]).ok_or_else(bad);
        return Ok((json!({"kind": "cmyk", "c": c(0)?, "m": c(1)?, "y": c(2)?, "k": c(3)?}), None));
    }
    if let Some(g) = o.get("gray") {
        let g = unit(g).ok_or_else(bad)?;
        return Ok((json!({"kind": "gray", "k": 1.0 - g}), None));
    }
    if let Some(ink) = o.get("spot") {
        let ink = ink.as_str().filter(|t| !t.is_empty()).ok_or_else(bad)?;
        let fallback = o.get("fallback").ok_or_else(bad)?;
        if fallback.get("spot").is_some() || fallback.get("gray").is_some() {
            return Err(bad());
        }
        let (color, _) = color_in(&format!("{param}.fallback"), fallback)?;
        return Ok((color, Some(ink.to_owned())));
    }
    Err(bad())
}

fn round(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

/// The document's colour as a `kdm.Color`.
pub fn color_out(c: &kition_layout_doc::color::InkColor) -> Value {
    use kition_layout_doc::color::InkColor;
    match *c {
        InkColor::Rgb { r, g, b } => {
            let h = |x: f32| (f64::from(x).clamp(0.0, 1.0) * 255.0).round() as u8;
            json!({"rgb": format!("#{:02X}{:02X}{:02X}", h(r), h(g), h(b))})
        }
        InkColor::Cmyk { c, m, y, k } => json!({"cmyk": [round(c.into()), round(m.into()), round(y.into()), round(k.into())]}),
        InkColor::Gray { k } => json!({"gray": round(1.0 - f64::from(k))}),
    }
}

/// A swatch's value as an agent reads it: `color` (with `spot` for an ink), `tint` of another
/// swatch, or a `gradient`; the four special swatches read their `kind`.
pub fn swatch_out(n: &Named<'_>, w: &kition_layout_doc::color::Swatch) -> Value {
    use kition_layout_doc::color::{ColorType, SwatchValue};
    let mut v = json!({"id": n.swatch_id(&w.name), "name": w.name});
    match &w.value {
        SwatchValue::None => v["kind"] = json!("none"),
        SwatchValue::Paper { color } => {
            v["kind"] = json!("paper");
            v["color"] = color_out(color);
        }
        SwatchValue::Registration => v["kind"] = json!("registration"),
        SwatchValue::Color { color, color_type } => {
            v["color"] = if *color_type == ColorType::Spot { json!({"spot": w.name, "fallback": color_out(color)}) } else { color_out(color) };
        }
        SwatchValue::Tint { base, tint } => {
            v["tintOf"] = n.swatch_id(base);
            v["tint"] = json!(round((*tint).into()));
        }
        SwatchValue::Gradient { gradient } => {
            let stops: Vec<Value> = gradient
                .stops
                .iter()
                .map(|s| json!({"position": round(s.offset.into()), "color": color_out(&s.color), "midpoint": round(s.midpoint.into())}))
                .collect();
            v["gradient"] = json!({"kind": gradient.kind, "stops": stops});
        }
    }
    v
}

// ---------- fills and strokes ----------

pub const FILL_FORM: &str = "layout.SwatchFill {swatch: \"swatch:…\", tint?: 0 to 1 (left out: 1)}; the swatch `[None]` for no fill";
pub const STROKE_FORM: &str = "layout.SwatchStroke {swatch?: \"swatch:…\", tint?: 0 to 1, width? (pt), align?: center|inside|outside, cap?: flat|round|square, join?: miter|round|bevel, miterLimit?, start?, end? (arrowheads: none|simple|simpleWide|triangle|triangleWide|barbed|curved|circle|circleSolid|square|squareSolid|bar)}; a member left out keeps its value";

fn only(param: &str, o: &Map<String, Value>, members: &[&str], form: &str) -> Res<()> {
    if let Some(k) = o.keys().find(|k| !members.contains(&k.as_str())) {
        return Err(format!("invalid-params: `{param}.{k}` is not a member: {param} is {form}"));
    }
    Ok(())
}

fn ratio(param: &str, v: &Value) -> Res<f64> {
    v.as_f64().filter(|x| (0.0..=1.0).contains(x)).ok_or_else(|| wrong(param, v, "a ratio from 0 to 1"))
}

/// A fill as `object.fill`'s parameters.
pub fn fill_in(n: &Named<'_>, param: &str, v: &Value) -> Res<Value> {
    let o = v.as_object().ok_or_else(|| wrong(param, v, FILL_FORM))?;
    only(param, o, &["swatch", "tint"], FILL_FORM)?;
    let swatch = n.swatch_name(&format!("{param}.swatch"), o.get("swatch").ok_or_else(|| wrong(param, v, FILL_FORM))?)?;
    let tint = o.get("tint").map(|t| ratio(&format!("{param}.tint"), t)).transpose()?.unwrap_or(1.0);
    Ok(json!({"swatch": swatch, "tint": tint}))
}

/// A stroke as `object.stroke`'s parameters.
pub fn stroke_in(n: &Named<'_>, param: &str, v: &Value) -> Res<Value> {
    let o = v.as_object().ok_or_else(|| wrong(param, v, STROKE_FORM))?;
    only(param, o, &["swatch", "tint", "width", "align", "cap", "join", "miterLimit", "start", "end"], STROKE_FORM)?;
    let mut p = json!({});
    for (k, val) in o {
        let at = format!("{param}.{k}");
        p[k] = match k.as_str() {
            "swatch" => json!(n.swatch_name(&at, val)?),
            "tint" => json!(ratio(&at, val)?),
            "width" | "miterLimit" => json!(val.as_f64().filter(|x| *x >= 0.0).ok_or_else(|| wrong(&at, val, "a number of points, 0 or more"))?),
            "align" => word(&at, val, &["center", "inside", "outside"])?,
            "cap" => match val.as_str() {
                Some("flat") => json!("butt"),
                Some("square") => json!("projecting"),
                Some("round") => json!("round"),
                _ => return Err(wrong(&at, val, "one of flat, round, square")),
            },
            "join" => word(&at, val, &["miter", "round", "bevel"])?,
            _ => word(&at, val, &ARROWS)?,
        };
    }
    Ok(p)
}

pub const ARROWS: [&str; 12] =
    ["none", "simple", "simpleWide", "triangle", "triangleWide", "barbed", "curved", "circle", "circleSolid", "square", "squareSolid", "bar"];

pub fn word(param: &str, v: &Value, words: &[&str]) -> Res<Value> {
    match v.as_str() {
        Some(w) if words.contains(&w) => Ok(json!(w)),
        _ => Err(wrong(param, v, &format!("one of {}", words.join(", ")))),
    }
}

pub fn fill_out(n: &Named<'_>, f: &kition_layout_doc::SwatchFill) -> Value {
    let mut v = json!({"swatch": n.swatch_id(&f.swatch)});
    if (f.tint - 1.0).abs() > 1e-6 {
        v["tint"] = json!(round(f.tint.into()));
    }
    v
}

pub fn stroke_out(n: &Named<'_>, s: &kition_layout_doc::SwatchStroke) -> Value {
    let stored = serde_json::to_value(s).unwrap_or_default();
    let cap = match stored["cap"].as_str() {
        Some("butt") | None => "flat",
        Some("projecting") => "square",
        Some(other) => other,
    };
    let mut v = json!({"swatch": n.swatch_id(&s.swatch), "width": s.width, "align": stored["align"], "cap": cap, "join": stored["join"], "miterLimit": stored["miterLimit"], "start": stored["start"], "end": stored["end"]});
    if (s.tint - 1.0).abs() > 1e-6 {
        v["tint"] = json!(round(s.tint.into()));
    }
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null());
    }
    v
}

// ---------- sides, margins, corners ----------

pub const SIDES_FORM: &str = "{left, top, right, bottom} in points, all four";
pub const MARGINS_FORM: &str = "layout.Margins {top, bottom, inside, outside} in points, all four (inside and outside mirror on facing pages)";
pub const CORNERS_FORM: &str =
    "layout.Corners {topLeft, topRight, bottomRight, bottomLeft}, each {shape: none|rounded|inverseRounded|inset|bevel|fancy, size (pt)}, all four";

fn four(param: &str, v: &Value, names: [&str; 4], form: &str) -> Res<[f64; 4]> {
    let o = v.as_object().ok_or_else(|| wrong(param, v, form))?;
    only(param, o, &names, form)?;
    let mut out = [0.0; 4];
    for (i, k) in names.iter().enumerate() {
        out[i] = o.get(*k).and_then(Value::as_f64).ok_or_else(|| wrong(param, v, form))?;
    }
    Ok(out)
}

/// `{left, top, right, bottom}`, all four, as the engine's parameter of the same members.
pub fn sides_in(param: &str, v: &Value) -> Res<Value> {
    let [l, t, r, b] = four(param, v, ["left", "top", "right", "bottom"], SIDES_FORM)?;
    Ok(json!({"top": t, "left": l, "bottom": b, "right": r}))
}

/// The engine's four sides (top, left, bottom, right) as `{left, top, right, bottom}`.
pub fn sides_out(tlbr: [f64; 4]) -> Value {
    json!({"left": tlbr[1], "top": tlbr[0], "right": tlbr[3], "bottom": tlbr[2]})
}

pub fn margins_in(param: &str, v: &Value) -> Res<Value> {
    let [t, b, i, o] = four(param, v, ["top", "bottom", "inside", "outside"], MARGINS_FORM)?;
    Ok(json!({"top": t, "bottom": b, "inside": i, "outside": o}))
}

const CORNER_NAMES: [&str; 4] = ["topLeft", "topRight", "bottomRight", "bottomLeft"];

pub fn corners_in(param: &str, v: &Value) -> Res<Value> {
    let o = v.as_object().ok_or_else(|| wrong(param, v, CORNERS_FORM))?;
    only(param, o, &CORNER_NAMES, CORNERS_FORM)?;
    let mut out = Map::new();
    for k in CORNER_NAMES {
        let at = format!("{param}.{k}");
        let c = o.get(k).and_then(Value::as_object).ok_or_else(|| wrong(param, v, CORNERS_FORM))?;
        only(&at, c, &["shape", "size"], CORNERS_FORM)?;
        let shape =
            word(&format!("{at}.shape"), c.get("shape").unwrap_or(&Value::Null), &["none", "rounded", "inverseRounded", "inset", "bevel", "fancy"])?;
        let size = c
            .get("size")
            .and_then(Value::as_f64)
            .filter(|s| *s >= 0.0)
            .ok_or_else(|| wrong(&format!("{at}.size"), c.get("size").unwrap_or(&Value::Null), "a size in points, 0 or more"))?;
        out.insert(k.to_owned(), json!({"shape": shape, "size": size}));
    }
    Ok(Value::Object(out))
}

pub fn corners_out(c: &kition_layout_geom::corners::CornerOptions) -> Value {
    let mut v = json!({});
    for (k, corner) in CORNER_NAMES.iter().zip(c.corners.iter()) {
        v[*k] = json!({"shape": corner.shape, "size": corner.size});
    }
    v
}

/// Refuses a member `params` has that `listed` does not name.
pub fn listed(command: &str, params: &Value, listed: &[&str]) -> Res<()> {
    let Some(o) = params.as_object() else { return Err(format!("invalid-params: {command} takes an object of parameters")) };
    if let Some(k) = o.keys().find(|k| !listed.contains(&k.as_str())) {
        return Err(format!("invalid-params: {command} has no parameter `{k}`; it takes {}", listed.join(", ")));
    }
    Ok(())
}

/// A text range in Unicode scalar values as the story's byte offsets.
pub fn range_in(text: &str, param: &str, v: &Value) -> Res<(usize, usize)> {
    let form = "{start, end}: characters counted in Unicode scalar values from 0, end excluded";
    let o = v.as_object().ok_or_else(|| wrong(param, v, form))?;
    only(param, o, &["start", "end"], form)?;
    let get = |k: &str| o.get(k).and_then(Value::as_u64).map(|x| x as usize).ok_or_else(|| wrong(param, v, form));
    let (start, end) = (get("start")?, get("end")?);
    let count = text.chars().count();
    if start > end || end > count {
        return Err(format!("invalid-params: `{param}` is {v}: the story has {count} characters, and start ≤ end ≤ {count}"));
    }
    Ok((byte_at(text, start), byte_at(text, end)))
}

pub fn byte_at(text: &str, chars: usize) -> usize {
    text.char_indices().nth(chars).map_or(text.len(), |(b, _)| b)
}

pub fn chars_at(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].chars().count()
}

pub fn at_in(text: &str, param: &str, v: &Value) -> Res<usize> {
    let count = text.chars().count();
    let at = v
        .as_u64()
        .map(|x| x as usize)
        .filter(|x| *x <= count)
        .ok_or_else(|| wrong(param, v, &format!("a place in the story: a count of Unicode scalar values from 0 to {count}")))?;
    Ok(byte_at(text, at))
}
