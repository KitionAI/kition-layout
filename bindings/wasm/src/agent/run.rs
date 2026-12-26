//! An offered command as the editor's own commands: each step on the objects, text range or table
//! cells it names, run as one `agent.call` (one undo step), and the answer in typed ids.

use kition_layout_doc::{Content, Document, Item, ItemId};
use kition_layout_engine::is_text_file;
use serde_json::{Value, json};

use super::catalog;
use super::path::d_in;
use super::read::{frame_of, turned};
use super::values::{
    Kind, Named, Res, STYLE_FIELDS, at_in, color_in, corners_in, fill_in, listed, margins_in, number, numbers, range_in, sides_in, stroke_in, typed,
    word, wrong,
};

/// What the call answers, read after it ran.
pub enum Answer {
    Empty,
    /// `{id: shape:…}` from step `k`'s `id`.
    Shape(usize),
    /// frame.add's `{id, story?}` from step `k`.
    Frame(usize),
    /// `{id}` of the frame named in the call.
    Given(u64),
    /// `{ids}` of the items new after the call.
    NewItems,
    /// `{ids}` the members of these groups had before.
    Members(Vec<u64>),
    NewPages,
    NewSpread,
    NewLayer,
    /// `{id: spread:…}` from step `k`'s `id`.
    Master(usize),
    /// `{ids}` from step `k`'s `ids`.
    Items(usize),
    Swatch(usize, String),
    Style(usize, &'static str, String),
    Table(usize),
    /// frame.fitText's stories, typed.
    Fitted(usize),
}

pub struct Plan {
    pub steps: Vec<Value>,
    pub answer: Answer,
}

fn step(command: &str, params: Value) -> Value {
    json!({"command": command, "params": params})
}

fn on(command: &str, mut params: Value, ids: &[Value]) -> Value {
    params["ids"] = json!(ids);
    json!({"command": command, "params": params, "items": ids})
}

fn on_text(command: &str, params: Value, story: u64, start: usize, end: usize) -> Value {
    json!({"command": command, "params": params, "text": {"story": story, "start": start, "end": end}})
}

fn on_cells(command: &str, params: Value, t: &TableAt, r: (usize, usize, usize, usize)) -> Value {
    json!({"command": command, "params": params, "cells": {"story": t.story, "table": t.table, "r0": r.0, "c0": r.1, "r1": r.2, "c1": r.3}})
}

pub struct Ctx<'a> {
    pub doc: &'a Document,
    pub named: Named<'a>,
}

struct TableAt {
    story: u64,
    table: u64,
    rows: usize,
    columns: usize,
}

impl Ctx<'_> {
    fn spread_ref(&self, n: u64) -> Value {
        if let Some(i) = self.doc.spreads.iter().position(|s| s.id.0 == n) {
            return json!({"kind": "doc", "index": i});
        }
        let i = self.doc.parents.iter().position(|s| s.id.0 == n).unwrap_or(0);
        json!({"kind": "parent", "index": i})
    }
    /// Every page of the document's spreads in order (a master's pages are not counted).
    fn page_order(&self) -> Vec<u64> {
        self.doc.spreads.iter().flat_map(|s| s.pages.iter().map(|p| p.id.0)).collect()
    }
    fn page_index(&self, param: &str, v: &Value) -> Res<usize> {
        let n = number(self.doc, Kind::Page, param, v)?;
        self.page_order()
            .iter()
            .position(|p| *p == n)
            .ok_or_else(|| format!("invalid-params: `{param}` is {v}, a master page's page: it takes a document page"))
    }
    fn master(&self, param: &str, v: &Value) -> Res<Value> {
        if v.is_null() {
            return Ok(Value::Null);
        }
        let n = number(self.doc, Kind::Spread, param, v)?;
        let parents = &self.doc.parents;
        let info = parents.iter().find(|s| s.id.0 == n).and_then(|s| s.parent.as_ref()).ok_or_else(|| {
            format!("invalid-params: `{param}` is {v}, a document spread: it takes a master page's `spread:…` id (layout_inspect `masterPages`)")
        })?;
        // The commands name a master by its prefix or its label, and mean the first that has it.
        let meant = |name: &str| parents.iter().find(|s| s.parent.as_ref().is_some_and(|i| i.prefix == name || i.label() == name)).map(|s| s.id.0);
        [info.prefix.clone(), info.label()].into_iter().find(|name| meant(name) == Some(n)).map(Value::from).ok_or_else(|| {
            format!(
                "invalid-params: `{param}` is {v}, the master page `{}`: another master page has the same prefix and name; give that one a name of its own first (masterPage.set)",
                info.label()
            )
        })
    }
    fn table(&self, param: &str, v: &Value) -> Res<TableAt> {
        let n = number(self.doc, Kind::Table, param, v)?;
        for s in self.doc.stories.values() {
            if let Some(t) = s.tables.get(&n) {
                return Ok(TableAt { story: s.id.0, table: n, rows: t.nrows(), columns: t.ncols() });
            }
        }
        Err(format!("not-found: `{param}` is {v}: the document has no such table"))
    }
    /// The story `v` names: a story's `story:…` id, or a text frame's `shape:…` id (its story).
    fn story(&self, param: &str, v: &Value) -> Res<u64> {
        if v.as_str().is_some_and(|t| t.starts_with("shape:")) {
            let n = number(self.doc, Kind::Shape, param, v)?;
            return match self.item(n).map(|it| &it.content) {
                Some(Content::Text(t)) => Ok(t.story.0),
                _ => {
                    Err(format!("invalid-params: `{param}` is {v}, not a text frame: it takes a story's `story:…` id or a text frame's `shape:…` id"))
                }
            };
        }
        number(self.doc, Kind::Story, param, v)
    }
    fn story_text(&self, n: u64) -> &str {
        self.doc.story(kition_layout_doc::StoryId(n)).map_or("", |s| s.text.as_str())
    }
    fn item(&self, n: u64) -> Option<&Item> {
        self.doc.item(ItemId(n))
    }
}

fn get<'a>(p: &'a Value, key: &str) -> Option<&'a Value> {
    p.get(key).filter(|v| !v.is_null())
}

fn need<'a>(command: &str, p: &'a Value, key: &str) -> Res<&'a Value> {
    get(p, key).ok_or_else(|| format!("invalid-params: {command} needs `{key}`"))
}

fn count_of(p: &Value, key: &str) -> Res<usize> {
    match get(p, key) {
        None => Ok(1),
        Some(v) => v.as_u64().filter(|n| *n >= 1).map(|n| n as usize).ok_or_else(|| wrong(key, v, "a count, 1 or more")),
    }
}

fn index(p: &Value, key: &str, below: usize, command: &str) -> Res<usize> {
    let v = need(command, p, key)?;
    v.as_u64().map(|n| n as usize).filter(|n| *n < below).ok_or_else(|| wrong(key, v, &format!("a place counted from 0, below {below}")))
}

fn cell_of(param: &str, v: &Value, t: &TableAt) -> Res<(usize, usize)> {
    let form = format!("{{row, column}}, each counted from 0; the table has {} rows and {} columns", t.rows, t.columns);
    let o = v.as_object().filter(|o| o.len() == 2).ok_or_else(|| wrong(param, v, &form))?;
    let r = o.get("row").and_then(Value::as_u64).map(|n| n as usize).filter(|n| *n < t.rows).ok_or_else(|| wrong(param, v, &form))?;
    let c = o.get("column").and_then(Value::as_u64).map(|n| n as usize).filter(|n| *n < t.columns).ok_or_else(|| wrong(param, v, &form))?;
    Ok((r, c))
}

fn cells_of(v: &Value, t: &TableAt) -> Res<(usize, usize, usize, usize)> {
    let form = "{from: {row, column}, to: {row, column}}";
    let o = v.as_object().filter(|o| o.len() == 2).ok_or_else(|| wrong("cells", v, form))?;
    let a = cell_of("cells.from", o.get("from").ok_or_else(|| wrong("cells", v, form))?, t)?;
    let b = cell_of("cells.to", o.get("to").ok_or_else(|| wrong("cells", v, form))?, t)?;
    Ok((a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)))
}

/// The steps that give the item `id` (a number, or `"$0"` for a step's new item) the frame `f`;
/// `it` is the item as it is now (none for one the call makes).
fn frame_steps(id: Value, it: Option<&Item>, f: &Value, param: &str) -> Res<Vec<Value>> {
    let form = catalog::FRAME_FORM;
    let o = f.as_object().ok_or_else(|| wrong(param, f, form))?;
    if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "x" | "y" | "width" | "height" | "rotation" | "flipV")) {
        return Err(format!("invalid-params: `{param}.{k}` is not a member of a frame; write {{x, y, width, height, rotation?, flipV?}}"));
    }
    let n = |k: &str| o.get(k).and_then(Value::as_f64).ok_or_else(|| wrong(param, f, form));
    let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
    if w <= 0.0 || h <= 0.0 {
        return Err(wrong(param, f, "a frame's width and height are more than 0"));
    }
    let rotation = match o.get("rotation") {
        None => 0.0,
        Some(v) => v.as_f64().ok_or_else(|| wrong(&format!("{param}.rotation"), v, "degrees clockwise"))?,
    };
    let flip = match o.get("flipV") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| wrong(&format!("{param}.flipV"), v, "true or false"))?,
    };
    let mut steps = Vec::new();
    let ids = [id];
    let (now_turned, now_flip) = match it {
        Some(it) => {
            let (fr, shear) = frame_of(it);
            if shear.is_some() {
                return Err(format!(
                    "invalid-params: the item is slanted (layout_inspect reads its `shear`): a frame does not carry a slant, so `{param}` cannot be written; use dx/dy, rotateBy or scaleX/scaleY"
                ));
            }
            (turned(it) && fr.get("rotation").is_some(), fr.get("flipV").is_some())
        }
        None => (false, false),
    };
    if now_turned {
        steps.push(on("transform.set", json!({"rotation": 0}), &ids));
    }
    if now_flip != flip {
        steps.push(on("transform.flip", json!({"axis": "vertical"}), &ids));
    }
    steps.push(on("transform.set", json!({"frame": {"x": x, "y": y, "width": w, "height": h}}), &ids));
    if rotation.abs() > 1e-9 {
        steps.push(on("transform.set", json!({"rotation": rotation}), &ids));
    }
    Ok(steps)
}

/// The look a new item takes from the call: layer (as the step's), fill, stroke, name.
fn look_steps(c: &Ctx<'_>, p: &Value, made: &str) -> Res<Vec<Value>> {
    let ids = [json!(made)];
    let mut steps = Vec::new();
    if let Some(v) = get(p, "fill") {
        steps.push(on("object.fill", fill_in(&c.named, "fill", v)?, &ids));
    }
    if let Some(v) = get(p, "stroke") {
        steps.push(on("object.stroke", stroke_in(&c.named, "stroke", v)?, &ids));
    }
    if let Some(v) = get(p, "name") {
        let name = v.as_str().ok_or_else(|| wrong("name", v, "a string"))?;
        steps.push(step("object.rename", json!({"id": made, "name": name})));
    }
    Ok(steps)
}

fn layer_of(c: &Ctx<'_>, p: &Value) -> Res<u64> {
    match get(p, "layer") {
        Some(v) => number(c.doc, Kind::Layer, "layer", v),
        None => Ok(c.doc.default_layer().0),
    }
}

fn with_layer(mut s: Value, layer: u64) -> Value {
    s["layer"] = json!(layer);
    s
}

/// Swatch ids in text attributes as the swatch names the engine takes.
fn attrs_in(c: &Ctx<'_>, param: &str, v: &Value, swatches: &[&str]) -> Res<Value> {
    let mut a = v.clone();
    let o = a.as_object_mut().ok_or_else(|| wrong(param, v, "an object of attributes"))?;
    for refused in ["size", "pStyle", "cStyle", "style"] {
        if o.contains_key(refused) {
            let instead = match refused {
                "size" => "fontSize",
                "pStyle" => "style.paragraph.apply {id, range?, style}",
                _ => "style.character.apply {id, range?, style}",
            };
            return Err(format!("invalid-params: `{param}.{refused}` is not an attribute here: use {instead}"));
        }
    }
    for key in swatches {
        let (head, tail) = key.split_once('.').map_or((*key, None), |(h, t)| (h, Some(t)));
        let slot = match tail {
            None => o.get_mut(head),
            Some(t) => o.get_mut(head).and_then(|x| x.get_mut(t)),
        };
        if let Some(slot) = slot.filter(|s| !s.is_null()) {
            *slot = json!(c.named.swatch_name(&format!("{param}.{key}"), slot)?);
        }
    }
    Ok(a)
}

const CHAR_SWATCHES: &[&str] = &["fill", "stroke", "underlineColor", "strikethroughColor"];
const PARA_SWATCHES: &[&str] = &["shadingColor", "borderColor", "ruleAbove.color", "ruleBelow.color"];

fn story_range(c: &Ctx<'_>, p: &Value) -> Res<(u64, usize, usize)> {
    let story = c.story("id", need("", p, "id")?)?;
    let text = c.story_text(story);
    let (a, b) = match get(p, "range") {
        Some(r) => range_in(text, "range", r)?,
        None => (0, text.len()),
    };
    Ok((story, a, b))
}

fn style_ref(c: &Ctx<'_>, field: &str, param: &str, p: &Value) -> Res<Option<Value>> {
    match p.get(param) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(Value::Null)),
        Some(v) => Ok(Some(json!(c.named.style_name(field, param, v)?))),
    }
}

/// Whether the file at `path` can go into the item `into` (else a new frame): text into a text
/// frame or an empty one, a picture, video or sound into a frame with no text. What an item holds
/// that the call does not name is never the price of placing a file.
fn placeable(c: &Ctx<'_>, path: &str, into: Option<u64>) -> Res<()> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".idml") || lower.ends_with(".klayout") {
        return Err(format!("invalid-params: `path` is {path}, a layout file: file.place takes a picture, video, sound or text file"));
    }
    let Some(item) = into.and_then(|n| c.item(n)) else { return Ok(()) };
    let id = typed(Kind::Shape, item.id.0);
    match &item.content {
        Content::Group { .. } => {
            Err(format!("invalid-params: `id` is {id}, a group: a file goes into one frame, or a new one with file.place {{path, spread, frame}}"))
        }
        Content::Graphic(_) if is_text_file(path) => Err(format!(
            "invalid-params: `id` is {id}, a frame with a picture: text goes into a text frame, or a new one with file.place {{path, spread, frame}}"
        )),
        Content::Text(frame) if !is_text_file(path) && !c.story_text(frame.story.0).is_empty() => Err(format!(
            "invalid-params: `id` is {id}, a text frame that holds text, which {path} would take the place of: \
             place it in a new frame with file.place {{path, spread, frame}}, or take the text away first with story.replaceRange"
        )),
        _ => Ok(()),
    }
}

/// The steps an offered command runs as, and what it answers.
pub fn plan(c: &Ctx<'_>, command: &str, p: &Value) -> Res<Plan> {
    let kept = catalog::find(command).ok_or_else(|| format!("unknown-command: `{command}` is not a command an agent runs"))?;
    let members: Vec<&str> = kept.schema.as_object().map(|o| o.keys().map(String::as_str).collect()).unwrap_or_default();
    listed(command, p, &members)?;
    for (key, node) in kept.schema.as_object().into_iter().flatten() {
        if node["required"] == true && get(p, key).is_none() {
            return Err(format!("invalid-params: {command} needs `{key}`: {}", node["description"].as_str().unwrap_or_default()));
        }
    }
    let d = c.doc;
    let shape_ids =
        |key: &str| -> Res<Vec<Value>> { Ok(numbers(d, Kind::Shape, key, need(command, p, key)?)?.into_iter().map(Value::from).collect()) };
    let plain = |steps: Vec<Value>| Ok(Plan { steps, answer: Answer::Empty });
    match command {
        "frame.add" => {
            let spread = number(d, Kind::Spread, "spread", need(command, p, "spread")?)?;
            let frame = need(command, p, "frame")?;
            let fo = frame.as_object().ok_or_else(|| wrong("frame", frame, catalog::FRAME_FORM))?;
            frame_steps(json!(0), None, frame, "frame")?;
            let mut params = json!({"spread": c.spread_ref(spread), "frame": {"x": fo["x"], "y": fo["y"], "width": fo["width"], "height": fo["height"]}, "caret": false});
            for key in ["shape", "content", "sides", "text"] {
                if let Some(v) = get(p, key) {
                    params[key] = v.clone();
                }
            }
            let mut steps = vec![with_layer(step("frame.add", params), layer_of(c, p)?)];
            steps.extend(frame_steps(json!("$0"), None, frame, "frame")?.into_iter().filter(|s| s["params"].get("frame").is_none()));
            steps.extend(look_steps(c, p, "$0")?);
            Ok(Plan { steps, answer: Answer::Frame(0) })
        }
        "path.add" => {
            let spread = number(d, Kind::Spread, "spread", need(command, p, "spread")?)?;
            let (anchors, closed) = d_in("d", need(command, p, "d")?)?;
            let mut steps =
                vec![with_layer(step("path.add", json!({"spread": c.spread_ref(spread), "anchors": anchors, "closed": closed})), layer_of(c, p)?)];
            steps.extend(look_steps(c, p, "$0")?);
            Ok(Plan { steps, answer: Answer::Shape(0) })
        }
        "file.place" => {
            let path = need(command, p, "path")?.as_str().ok_or_else(|| wrong("path", &p["path"], "a path in the workspace"))?.to_owned();
            if let Some(v) = get(p, "id") {
                if get(p, "spread").is_some() || get(p, "frame").is_some() || get(p, "layer").is_some() {
                    return Err(
                        "invalid-params: file.place takes `id` (a frame it goes into) or `spread` and `frame` (a new frame), not both".to_owned()
                    );
                }
                let n = number(d, Kind::Shape, "id", v)?;
                placeable(c, &path, Some(n))?;
                return Ok(Plan { steps: vec![on("file.place", json!({"path": path, "id": n}), &[json!(n)])], answer: Answer::Given(n) });
            }
            let spread = number(d, Kind::Spread, "spread", need(command, p, "spread")?)?;
            let frame = need(command, p, "frame")?;
            let fo = frame.as_object().ok_or_else(|| wrong("frame", frame, catalog::FRAME_FORM))?;
            frame_steps(json!(0), None, frame, "frame")?;
            let rect = json!({"x": fo["x"], "y": fo["y"], "width": fo["width"], "height": fo["height"]});
            placeable(c, &path, None)?;
            let content = if is_text_file(&path) { "text" } else { "graphic" };
            let mut steps = vec![with_layer(
                step("frame.add", json!({"spread": c.spread_ref(spread), "frame": rect, "content": content, "caret": false})),
                layer_of(c, p)?,
            )];
            steps.extend(frame_steps(json!("$0"), None, frame, "frame")?.into_iter().filter(|s| s["params"].get("frame").is_none()));
            steps.push(on("file.place", json!({"path": path, "id": "$0"}), &[json!("$0")]));
            Ok(Plan { steps, answer: Answer::Shape(0) })
        }
        "object.set" => {
            let ids = shape_ids("ids")?;
            let mut steps = Vec::new();
            if let Some(v) = get(p, "name") {
                let name = v.as_str().ok_or_else(|| wrong("name", v, "a string"))?;
                for id in &ids {
                    steps.push(step("object.rename", json!({"id": id, "name": name})));
                }
            }
            let mut flags = json!({});
            for key in ["hidden", "locked"] {
                if let Some(v) = get(p, key) {
                    flags[key] = json!(v.as_bool().ok_or_else(|| wrong(key, v, "true or false"))?);
                }
            }
            if flags.as_object().is_some_and(|o| !o.is_empty()) {
                steps.push(on("object.setFlags", flags, &ids));
            }
            if let Some(v) = get(p, "nonprinting") {
                steps.push(on(
                    "object.attributes",
                    json!({"nonprinting": v.as_bool().ok_or_else(|| wrong("nonprinting", v, "true or false"))?}),
                    &ids,
                ));
            }
            if let Some(v) = get(p, "layer") {
                steps.push(on("object.setLayer", json!({"layer": number(d, Kind::Layer, "layer", v)?}), &ids));
            }
            if let Some(v) = get(p, "fill") {
                steps.push(on("object.fill", fill_in(&c.named, "fill", v)?, &ids));
            }
            if let Some(v) = get(p, "stroke") {
                steps.push(on("object.stroke", stroke_in(&c.named, "stroke", v)?, &ids));
            }
            let blend = get(p, "blend")
                .map(|v| {
                    word(
                        "blend",
                        v,
                        &kept.schema["blend"]["enum"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default(),
                    )
                })
                .transpose()?;
            match (get(p, "opacity"), blend) {
                (Some(v), blend) => {
                    let o = v.as_f64().filter(|x| (0.0..=1.0).contains(x)).ok_or_else(|| wrong("opacity", v, "a ratio from 0 to 1"))?;
                    let mut params = json!({"opacity": o});
                    if let Some(b) = blend {
                        params["blend"] = b;
                    }
                    steps.push(on("object.opacity", params, &ids));
                }
                (None, Some(b)) => {
                    for id in &ids {
                        let o = id.as_u64().and_then(|n| c.item(n)).map_or(1.0, |it| f64::from(it.opacity));
                        steps.push(on("object.opacity", json!({"opacity": o, "blend": b}), std::slice::from_ref(id)));
                    }
                }
                (None, None) => {}
            }
            if let Some(v) = get(p, "corners") {
                steps.push(on("object.cornerOptions", json!({"corners": corners_in("corners", v)?}), &ids));
            }
            if let Some(v) = get(p, "wrap") {
                let o = v.as_object().ok_or_else(|| wrong("wrap", v, catalog::WRAP_FORM))?;
                if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "mode" | "offset" | "invert")) {
                    return Err(format!("invalid-params: `wrap.{k}` is not a member: wrap is {}", catalog::WRAP_FORM));
                }
                let mode =
                    word("wrap.mode", o.get("mode").unwrap_or(&Value::Null), &["none", "boundingBox", "contour", "jumpObject", "jumpToNextColumn"])?;
                let mut params = json!({"mode": mode});
                if let Some(off) = o.get("offset") {
                    params["offset"] = sides_in("wrap.offset", off)?;
                }
                if let Some(inv) = o.get("invert") {
                    params["invert"] = json!(inv.as_bool().ok_or_else(|| wrong("wrap.invert", inv, "true or false"))?);
                }
                steps.push(on("object.textWrap", params, &ids));
            }
            if let Some(v) = get(p, "textOptions") {
                let o = v.as_object().ok_or_else(|| wrong("textOptions", v, catalog::TEXT_OPTIONS_FORM))?;
                if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "columns" | "gutter" | "inset" | "verticalJustification")) {
                    return Err(format!("invalid-params: `textOptions.{k}` is not a member: textOptions is {}", catalog::TEXT_OPTIONS_FORM));
                }
                for id in &ids {
                    if !id.as_u64().and_then(|n| c.item(n)).is_some_and(|it| matches!(it.content, Content::Text(_))) {
                        return Err(format!(
                            "invalid-params: `textOptions` is a text frame's, and {} is not a text frame",
                            typed(Kind::Shape, id.as_u64().unwrap_or(0))
                        ));
                    }
                }
                let mut params = json!({});
                if let Some(x) = o.get("columns") {
                    params["columns"] = json!(x.as_u64().filter(|n| *n >= 1).ok_or_else(|| wrong("textOptions.columns", x, "a count, 1 or more"))?);
                }
                if let Some(x) = o.get("gutter") {
                    params["gutter"] = json!(x.as_f64().ok_or_else(|| wrong("textOptions.gutter", x, "points"))?);
                }
                if let Some(x) = o.get("inset") {
                    params["inset"] = sides_in("textOptions.inset", x)?;
                }
                if let Some(x) = o.get("verticalJustification") {
                    params["verticalJustification"] = word("textOptions.verticalJustification", x, &["top", "center", "bottom", "justify"])?;
                }
                steps.push(on("object.textFrameOptions", params, &ids));
            }
            if let Some(v) = get(p, "altText") {
                steps.push(on("object.altText", json!({"text": v.as_str().ok_or_else(|| wrong("altText", v, "a string"))?}), &ids));
            }
            plain(steps)
        }
        "object.transform" => {
            let ids = shape_ids("ids")?;
            let groups: Vec<&str> =
                [("frame", &["frame"][..]), ("dx/dy", &["dx", "dy"]), ("rotateBy", &["rotateBy"]), ("scaleX/scaleY", &["scaleX", "scaleY"])]
                    .iter()
                    .filter(|(_, keys)| keys.iter().any(|k| get(p, k).is_some()))
                    .map(|(name, _)| *name)
                    .collect();
            if groups.len() != 1 {
                return Err(
                    "invalid-params: object.transform makes one change per call: `frame` (one item), `dx`/`dy`, `rotateBy`, or `scaleX`/`scaleY`"
                        .to_owned(),
                );
            }
            let n = |k: &str, default: f64| -> Res<f64> {
                match get(p, k) {
                    None => Ok(default),
                    Some(v) => v.as_f64().ok_or_else(|| wrong(k, v, "a number")),
                }
            };
            match groups[0] {
                "frame" => {
                    if ids.len() != 1 {
                        return Err("invalid-params: object.transform's `frame` is one item's box: give {ids: [one id], frame}".to_owned());
                    }
                    let it = ids[0].as_u64().and_then(|n| c.item(n));
                    plain(frame_steps(ids[0].clone(), it, &p["frame"], "frame")?)
                }
                "dx/dy" => plain(vec![on("transform.move", json!({"dx": n("dx", 0.0)?, "dy": n("dy", 0.0)?}), &ids)]),
                "rotateBy" => plain(
                    ids.iter()
                        .map(|id| on("transform.rotate", json!({"angle": n("rotateBy", 0.0).unwrap_or(0.0)}), std::slice::from_ref(id)))
                        .collect(),
                ),
                _ => {
                    let (sx, sy) = (n("scaleX", 1.0)?, n("scaleY", 1.0)?);
                    if sx <= 0.0 || sy <= 0.0 {
                        return Err("invalid-params: `scaleX` and `scaleY` are factors more than 0".to_owned());
                    }
                    plain(vec![on("transform.scale", json!({"sx": sx, "sy": sy}), &ids)])
                }
            }
        }
        "arrange.bringToFront" | "arrange.bringForward" | "arrange.sendBackward" | "arrange.sendToBack" => {
            let to = match command {
                "arrange.bringToFront" => "front",
                "arrange.bringForward" => "forward",
                "arrange.sendBackward" => "backward",
                _ => "back",
            };
            plain(vec![on("object.arrange", json!({"to": to}), &shape_ids("ids")?)])
        }
        "object.reparent" => {
            let layer = number(d, Kind::Layer, "parent", need(command, p, "parent")?)?;
            plain(vec![on("object.setLayer", json!({"layer": layer}), &shape_ids("ids")?)])
        }
        "arrange.group" => Ok(Plan { steps: vec![on("arrange.group", json!({}), &shape_ids("ids")?)], answer: Answer::Shape(0) }),
        "arrange.ungroup" => {
            let ids = shape_ids("ids")?;
            for id in &ids {
                if !id.as_u64().and_then(|n| c.item(n)).is_some_and(|it| it.shape == kition_layout_doc::Shape::Group) {
                    return Err(format!("invalid-params: {} is not a group", typed(Kind::Shape, id.as_u64().unwrap_or(0))));
                }
            }
            let groups = ids.iter().filter_map(Value::as_u64).collect();
            Ok(Plan { steps: vec![on("arrange.ungroup", json!({}), &ids)], answer: Answer::Members(groups) })
        }
        "edit.delete" => plain(vec![on("edit.delete", json!({}), &shape_ids("ids")?)]),
        "edit.duplicate" => {
            let (dx, dy) = match get(p, "offset") {
                None => (0.0, 0.0),
                Some(v) => {
                    let l = v.as_array().filter(|l| l.len() == 2).ok_or_else(|| wrong("offset", v, "[dx, dy] in points"))?;
                    (
                        l[0].as_f64().ok_or_else(|| wrong("offset", v, "[dx, dy] in points"))?,
                        l[1].as_f64().ok_or_else(|| wrong("offset", v, "[dx, dy] in points"))?,
                    )
                }
            };
            Ok(Plan { steps: vec![on("transform.move", json!({"dx": dx, "dy": dy, "copy": true}), &shape_ids("ids")?)], answer: Answer::NewItems })
        }
        "arrange.align" => {
            let edge = match need(command, p, "edge")?.as_str() {
                Some("center") => "hcenter",
                Some("middle") => "vcenter",
                Some(e @ ("left" | "right" | "top" | "bottom")) => e,
                _ => return Err(wrong("edge", &p["edge"], "one of left, center, right, top, middle, bottom")),
            };
            plain(vec![on("object.align", json!({"edge": edge, "to": "selection"}), &shape_ids("ids")?)])
        }
        "arrange.distribute" => {
            let axis = word("axis", need(command, p, "axis")?, &["horizontal", "vertical"])?;
            plain(vec![on("object.distribute", json!({"axis": axis, "by": "centers"}), &shape_ids("ids")?)])
        }
        "object.fit" => {
            let fit = word(
                "fit",
                need(command, p, "fit")?,
                &["fillProportionally", "fitProportionally", "fitContentToFrame", "centerContent", "fitFrameToContent"],
            )?;
            plain(vec![on("object.fit", json!({"mode": fit}), &shape_ids("ids")?)])
        }
        "object.combine" => {
            let op = match need(command, p, "operation")?.as_str() {
                Some("union") => "add",
                Some("subtractBack") => "minusBack",
                Some(o @ ("subtract" | "intersect" | "exclude")) => o,
                _ => return Err(wrong("operation", &p["operation"], "one of union, subtract, intersect, exclude, subtractBack")),
            };
            Ok(Plan { steps: vec![on("object.pathfinder", json!({"op": op}), &shape_ids("ids")?)], answer: Answer::Shape(0) })
        }
        "frame.fitText" => {
            let mut params = json!({});
            for key in ["min", "max"] {
                if let Some(v) = get(p, key) {
                    params[key] = json!(v.as_f64().ok_or_else(|| wrong(key, v, "points"))?);
                }
            }
            Ok(Plan { steps: vec![on("frame.fitText", params, &shape_ids("ids")?)], answer: Answer::Fitted(0) })
        }
        // ---------- text ----------
        "story.replaceRange" => {
            let story = c.story("id", need(command, p, "id")?)?;
            let (a, b) = range_in(c.story_text(story), "range", need(command, p, "range")?)?;
            let text = need(command, p, "text")?.as_str().ok_or_else(|| wrong("text", &p["text"], "a string"))?;
            plain(vec![step("story.replaceRange", json!({"story": story, "start": a, "end": b, "text": text}))])
        }
        "text.char" | "text.para" => {
            let (story, a, b) = story_range(c, p)?;
            let swatches = if command == "text.char" { CHAR_SWATCHES } else { PARA_SWATCHES };
            let attrs = attrs_in(c, "attrs", need(command, p, "attrs")?, swatches)?;
            plain(vec![on_text(command, json!({"attrs": attrs}), story, a, b)])
        }
        "style.paragraph.apply" | "style.character.apply" => {
            let (story, a, b) = story_range(c, p)?;
            let field = if command == "style.paragraph.apply" { STYLE_FIELDS[0] } else { STYLE_FIELDS[1] };
            let mut params = json!({"name": c.named.style_name(field, "style", need(command, p, "style")?)?});
            if let Some(v) = get(p, "clearOverrides") {
                params["clearOverrides"] = json!(v.as_bool().ok_or_else(|| wrong("clearOverrides", v, "true or false"))?);
            }
            plain(vec![on_text(command, params, story, a, b)])
        }
        "text.insertSpecial" | "footnote.insert" => {
            let story = c.story("id", need(command, p, "id")?)?;
            let at = at_in(c.story_text(story), "at", need(command, p, "at")?)?;
            let mut params = json!({});
            for key in ["character", "text"] {
                if let Some(v) = get(p, key) {
                    params[key] = v.clone();
                }
            }
            plain(vec![on_text(command, params, story, at, at)])
        }
        "frame.thread" => {
            let from = number(d, Kind::Shape, "from", need(command, p, "from")?)?;
            let to = number(d, Kind::Shape, "to", need(command, p, "to")?)?;
            plain(vec![step("frame.thread", json!({"from": from, "to": to}))])
        }
        "frame.unthread" => plain(vec![step("frame.unthread", json!({"id": number(d, Kind::Shape, "id", need(command, p, "id")?)?}))]),
        // ---------- styles ----------
        "style.paragraph.add" | "style.character.add" | "style.paragraph.edit" | "style.character.edit" => {
            let field = if command.starts_with("style.paragraph") { STYLE_FIELDS[0] } else { STYLE_FIELDS[1] };
            let edit = command.ends_with(".edit");
            let mut params = json!({});
            if edit {
                params["name"] = json!(c.named.style_name(field, "id", need(command, p, "id")?)?);
                if let Some(v) = get(p, "name") {
                    params["rename"] = v.clone();
                }
            } else {
                params["name"] = need(command, p, "name")?.clone();
            }
            for key in ["basedOn", "nextStyle"] {
                if let Some(v) = style_ref(c, field, key, p)? {
                    params[key] = if v.is_null() && key == "basedOn" && field == STYLE_FIELDS[1] { json!("[None]") } else { v };
                }
            }
            if let Some(v) = p.get("chars") {
                params["chars"] = attrs_in(c, "chars", v, CHAR_SWATCHES)?;
            }
            if let Some(v) = p.get("para") {
                params["para"] = attrs_in(c, "para", v, PARA_SWATCHES)?;
            }
            let name = params["rename"].as_str().or(params["name"].as_str()).unwrap_or_default().to_owned();
            Ok(Plan { steps: vec![step(command, params)], answer: if edit { Answer::Empty } else { Answer::Style(0, field, name) } })
        }
        "style.paragraph.delete" | "style.character.delete" | "style.object.delete" => {
            let field = match command {
                "style.paragraph.delete" => STYLE_FIELDS[0],
                "style.character.delete" => STYLE_FIELDS[1],
                _ => STYLE_FIELDS[2],
            };
            let mut params = json!({"name": c.named.style_name(field, "id", need(command, p, "id")?)?});
            if let Some(v) = style_ref(c, field, "replaceWith", p)? {
                params["replaceWith"] = v;
            }
            plain(vec![step(command, params)])
        }
        "style.object.add" | "style.object.edit" => {
            let field = STYLE_FIELDS[2];
            let edit = command.ends_with(".edit");
            let name = if edit {
                c.named.style_name(field, "id", need(command, p, "id")?)?
            } else {
                need(command, p, "name")?.as_str().ok_or_else(|| wrong("name", &p["name"], "a string"))?.to_owned()
            };
            let mut params = json!({"name": name});
            if edit && let Some(v) = get(p, "name") {
                params["rename"] = v.clone();
            }
            if let Some(v) = style_ref(c, field, "basedOn", p)? {
                params["basedOn"] = v;
            }
            if let Some(v) = style_ref(c, STYLE_FIELDS[0], "paragraphStyle", p)? {
                params["paragraphStyle"] = v;
            }
            if let Some(v) = get(p, "fill") {
                let f = fill_in(&c.named, "fill", v)?;
                params["fill"] = f["swatch"].clone();
                params["fillTint"] = f["tint"].clone();
            }
            if let Some(v) = get(p, "stroke") {
                let o = v.as_object().ok_or_else(|| wrong("stroke", v, "{swatch?, tint?, width?}"))?;
                if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "swatch" | "tint" | "width")) {
                    return Err(format!("invalid-params: `stroke.{k}` is not a member: an object style's stroke is {{swatch?, tint?, width?}}"));
                }
                if let Some(s) = o.get("swatch") {
                    params["stroke"] = json!(c.named.swatch_name("stroke.swatch", s)?);
                }
                if let Some(t) = o.get("tint") {
                    params["strokeTint"] = t.clone();
                }
                if let Some(w) = o.get("width") {
                    params["strokeWidth"] = w.clone();
                }
            }
            if edit {
                return plain(vec![step("style.object.edit", params)]);
            }
            // A new style takes the members by an edit of it, as Object Style Options does.
            let mut steps = vec![step("style.object.add", json!({"name": name}))];
            if params.as_object().is_some_and(|o| o.len() > 1) {
                params["name"] = json!("$0.name");
                steps.push(step("style.object.edit", params));
            }
            Ok(Plan { steps, answer: Answer::Style(0, field, name) })
        }
        "style.object.apply" => {
            let name = c.named.style_name(STYLE_FIELDS[2], "style", need(command, p, "style")?)?;
            plain(vec![on("style.object.apply", json!({"name": name}), &shape_ids("ids")?)])
        }
        // ---------- swatches ----------
        "swatch.add" => {
            let (color, ink) = color_in("color", need(command, p, "color")?)?;
            let mut params = json!({"color": color, "spot": ink.is_some()});
            match (&ink, get(p, "name")) {
                (Some(_), Some(_)) => return Err("invalid-params: a spot colour's swatch is named by its ink: leave `name` out".to_owned()),
                (Some(ink), None) => params["name"] = json!(ink),
                (None, Some(v)) => params["name"] = json!(v.as_str().ok_or_else(|| wrong("name", v, "a string"))?),
                (None, None) => {}
            }
            let name = params["name"].as_str().unwrap_or_default().to_owned();
            Ok(Plan { steps: vec![step("swatch.add", params)], answer: Answer::Swatch(0, name) })
        }
        "swatch.set" => {
            let name = c.named.swatch_name("id", need(command, p, "id")?)?;
            let mut params = json!({"name": name});
            if let Some(v) = get(p, "name") {
                params["rename"] = v.clone();
            }
            if let Some(v) = get(p, "color") {
                let (color, ink) = color_in("color", v)?;
                params["color"] = color;
                params["spot"] = json!(ink.is_some());
                if let Some(ink) = ink
                    && ink != name
                {
                    params["rename"] = json!(ink);
                }
            }
            plain(vec![step("swatch.set", params)])
        }
        "swatch.delete" => {
            let mut params = json!({"name": c.named.swatch_name("id", need(command, p, "id")?)?});
            // What used it takes the replacement, or no paint at all: never the name of nothing.
            params["replaceWith"] = match get(p, "replaceWith") {
                Some(v) => json!(c.named.swatch_name("replaceWith", v)?),
                None => json!("[None]"),
            };
            plain(vec![step("swatch.delete", params)])
        }
        // ---------- pages ----------
        "page.add" => {
            let count = count_of(p, "count")?;
            let total = c.page_order().len();
            let mut params = json!({"count": count});
            if let Some(v) = p.get("masterPage") {
                params["parent"] = c.master("masterPage", v)?;
            }
            let before = get(p, "before").map(|v| c.page_index("before", v)).transpose()?;
            let mut steps = Vec::new();
            match before {
                None => {
                    params["after"] = json!(total - 1);
                    steps.push(step("layout.pages.insert", params));
                }
                Some(0) => {
                    params["after"] = json!(0);
                    steps.push(step("layout.pages.insert", params));
                    steps.push(step("layout.pages.move", json!({"from": 0, "to": count})));
                }
                Some(i) => {
                    params["after"] = json!(i - 1);
                    steps.push(step("layout.pages.insert", params));
                }
            }
            Ok(Plan { steps, answer: Answer::NewPages })
        }
        "page.delete" => {
            let pages = need(command, p, "ids")?.as_array().cloned().unwrap_or_default();
            let mut list = Vec::new();
            for (i, v) in pages.iter().enumerate() {
                list.push(c.page_index(&format!("ids[{i}]"), v)?);
            }
            if pages.is_empty() {
                return Err(wrong("ids", &p["ids"], "a list of pages' `page:…` ids"));
            }
            plain(vec![step("layout.pages.delete", json!({"pages": list}))])
        }
        "page.move" => {
            let ids = numbers(d, Kind::Page, "ids", need(command, p, "ids")?)?;
            for (i, v) in p["ids"].as_array().into_iter().flatten().enumerate() {
                c.page_index(&format!("ids[{i}]"), v)?;
            }
            let mut order = c.page_order();
            let before = get(p, "before").map(|v| number(d, Kind::Page, "before", v)).transpose()?;
            if before.is_some_and(|b| ids.contains(&b)) {
                return Err("invalid-params: `before` is one of the pages moved".to_owned());
            }
            let mut target: Vec<u64> = order.iter().copied().filter(|x| !ids.contains(x)).collect();
            let at = before.and_then(|b| target.iter().position(|x| *x == b)).unwrap_or(target.len());
            for (k, id) in ids.iter().enumerate() {
                target.insert(at + k, *id);
            }
            let mut steps = Vec::new();
            for (k, id) in target.iter().enumerate() {
                let from = order.iter().position(|x| x == id).unwrap_or(k);
                if from != k {
                    steps.push(step("layout.pages.move", json!({"from": from, "to": k})));
                    let moved = order.remove(from);
                    order.insert(k, moved);
                }
            }
            plain(steps)
        }
        "page.set" => {
            let list = need(command, p, "ids")?.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                return Err(wrong("ids", &p["ids"], "a list of pages' `page:…` ids"));
            }
            let mut index = Vec::new();
            for (i, v) in list.iter().enumerate() {
                index.push(c.page_index(&format!("ids[{i}]"), v)?);
            }
            let numbered: Vec<usize> = index.iter().map(|i| i + 1).collect();
            let mut steps = Vec::new();
            if let Some(v) = p.get("masterPage") {
                steps.push(step("layout.pages.applyParent", json!({"pages": numbered, "parent": c.master("masterPage", v)?})));
            }
            if let Some(v) = get(p, "size") {
                let o = v.as_object().filter(|o| o.len() == 2).ok_or_else(|| wrong("size", v, "{width, height} in pt"))?;
                let (w, h) = (o.get("width").and_then(Value::as_f64), o.get("height").and_then(Value::as_f64));
                let (Some(w), Some(h)) = (w, h) else { return Err(wrong("size", v, "{width, height} in pt")) };
                steps.push(step("layout.pageSize", json!({"pages": numbered, "width": w, "height": h})));
            }
            let mut mc = json!({"pages": index});
            if let Some(v) = get(p, "margins") {
                mc["margins"] = margins_in("margins", v)?;
            }
            if let Some(v) = get(p, "columns") {
                let o = v.as_object().ok_or_else(|| wrong("columns", v, "{count, gutter}"))?;
                if let Some(k) = o.keys().find(|k| !matches!(k.as_str(), "count" | "gutter")) {
                    return Err(format!("invalid-params: `columns.{k}` is not a member: columns is {{count, gutter}}"));
                }
                if let Some(n) = o.get("count") {
                    mc["columns"] = n.clone();
                }
                if let Some(g) = o.get("gutter") {
                    mc["gutter"] = g.clone();
                }
            }
            if mc.as_object().is_some_and(|o| o.len() > 1) {
                steps.push(step("layout.marginsAndColumns", mc));
            }
            plain(steps)
        }
        "spread.duplicate" => {
            let n = number(d, Kind::Spread, "id", need(command, p, "id")?)?;
            let i = d
                .spreads
                .iter()
                .position(|s| s.id.0 == n)
                .ok_or_else(|| "invalid-params: `id` is a master page's spread; spread.duplicate copies a document spread".to_owned())?;
            Ok(Plan { steps: vec![step("layout.pages.duplicateSpread", json!({"spread": i}))], answer: Answer::NewSpread })
        }
        "file.setup" => {
            let mut params = json!({});
            for key in ["width", "height", "facingPages", "startPage"] {
                if let Some(v) = get(p, key) {
                    params[key] = v.clone();
                }
            }
            plain(vec![step("layout.documentSetup", params)])
        }
        "masterPage.add" => {
            let mut params = json!({});
            for key in ["prefix", "name"] {
                if let Some(v) = get(p, key) {
                    params[key] = v.clone();
                }
            }
            Ok(Plan { steps: vec![step("layout.parents.new", params)], answer: Answer::Master(0) })
        }
        "masterPage.set" => {
            let mut params = json!({"parent": c.master("id", need(command, p, "id")?)?});
            for key in ["prefix", "name"] {
                if let Some(v) = get(p, key) {
                    params[key] = v.clone();
                }
            }
            if let Some(v) = p.get("basedOn") {
                params["basedOn"] = c.master("basedOn", v)?;
            }
            plain(vec![step("layout.parents.set", params)])
        }
        "masterPage.delete" => {
            let mut params = json!({"parent": c.master("id", need(command, p, "id")?)?});
            if let Some(v) = get(p, "replaceWith") {
                params["replaceWith"] = c.master("replaceWith", v)?;
            }
            plain(vec![step("layout.parents.delete", params)])
        }
        "page.overrideMasterItems" => {
            let page = c.page_index("id", need(command, p, "id")?)?;
            let mut params = json!({"page": page});
            if let Some(v) = get(p, "ids") {
                params["ids"] = json!(numbers(d, Kind::Shape, "ids", v)?);
            }
            Ok(Plan { steps: vec![step("layout.overrideParentItems", params)], answer: Answer::Items(0) })
        }
        // ---------- layers ----------
        "layer.new" => {
            let mut params = json!({});
            if let Some(v) = get(p, "name") {
                params["name"] = v.clone();
            }
            Ok(Plan { steps: vec![step("layer.new", params)], answer: Answer::NewLayer })
        }
        "layer.set" => {
            let mut params = json!({"id": number(d, Kind::Layer, "id", need(command, p, "id")?)?});
            for key in ["name", "hidden", "locked", "printable"] {
                if let Some(v) = get(p, key) {
                    params[key] = v.clone();
                }
            }
            if let Some(v) = get(p, "color") {
                // A layer's colour is shown on screen only: an opaque `{rgb}` kdm.Color.
                let color = serde_json::from_value::<kition_kit::kdm::color::Color>(v.clone())
                    .ok()
                    .filter(|c| c.alpha.is_none() && c.mods.is_empty())
                    .and_then(|c| match c.base {
                        kition_kit::kdm::color::ColorBase::Rgb(rgb) => Some(rgb),
                        _ => None,
                    })
                    .ok_or_else(|| wrong("color", v, "{rgb: \"#RRGGBB\"}"))?;
                params["color"] = json!([color.0, color.1, color.2]);
            }
            plain(vec![step("layer.set", params)])
        }
        "layer.delete" => plain(vec![step("layer.delete", json!({"id": number(d, Kind::Layer, "id", need(command, p, "id")?)?}))]),
        "layer.move" => {
            let id = number(d, Kind::Layer, "id", need(command, p, "id")?)?;
            let order: Vec<u64> = d.layers.iter().map(|l| l.id.0).filter(|l| *l != id).collect();
            let to = match get(p, "before") {
                None => 0,
                Some(v) => {
                    let b = number(d, Kind::Layer, "before", v)?;
                    if b == id {
                        return Err("invalid-params: `before` is the layer moved".to_owned());
                    }
                    order.iter().position(|l| *l == b).map_or(0, |i| i + 1)
                }
            };
            plain(vec![step("layer.move", json!({"id": id, "to": to}))])
        }
        // ---------- tables ----------
        "table.insert" => {
            let story = c.story("id", need(command, p, "id")?)?;
            let at = at_in(c.story_text(story), "at", need(command, p, "at")?)?;
            let mut params = json!({});
            for key in ["rows", "columns", "headerRows"] {
                if let Some(v) = get(p, key) {
                    params[key] = json!(v.as_u64().ok_or_else(|| wrong(key, v, "a count"))?);
                }
            }
            Ok(Plan { steps: vec![on_text("table.insert", params, story, at, at)], answer: Answer::Table(0) })
        }
        "table.insertRow" | "table.insertColumn" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let row = command == "table.insertRow";
            let size = if row { t.rows } else { t.columns };
            let at = need(command, p, "at")?;
            let at = at.as_u64().map(|n| n as usize).filter(|n| *n <= size).ok_or_else(|| wrong("at", at, &format!("a place from 0 to {size}")))?;
            let count = count_of(p, "count")?;
            let (target, where_) = if at < size { (at, if row { "above" } else { "left" }) } else { (size - 1, if row { "below" } else { "right" }) };
            let r = if row { (target, 0, target, 0) } else { (0, target, 0, target) };
            plain(vec![on_cells(command, json!({"where": where_, "count": count}), &t, r)])
        }
        "table.deleteRow" | "table.deleteColumn" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let row = command == "table.deleteRow";
            let key = if row { "row" } else { "column" };
            let size = if row { t.rows } else { t.columns };
            let first = index(p, key, size, command)?;
            let count = count_of(p, "count")?;
            let last = first + count - 1;
            if last >= size {
                return Err(format!("invalid-params: `{key}` {first} and `count` {count} go past the table's {size}"));
            }
            let r = if row { (first, 0, last, t.columns - 1) } else { (0, first, t.rows - 1, last) };
            plain(vec![on_cells(command, json!({}), &t, r)])
        }
        "table.merge" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let r = cells_of(need(command, p, "cells")?, &t)?;
            plain(vec![on_cells(command, json!({}), &t, r)])
        }
        "table.unmerge" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let (row, col) = cell_of("cell", need(command, p, "cell")?, &t)?;
            plain(vec![on_cells(command, json!({}), &t, (row, col, row, col))])
        }
        "table.setRowHeight" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let row = index(p, "row", t.rows, command)?;
            let mut params = json!({"height": need(command, p, "height")?.as_f64().ok_or_else(|| wrong("height", &p["height"], "points"))?});
            if let Some(v) = get(p, "mode") {
                params["mode"] = word("mode", v, &["atLeast", "exactly"])?;
            }
            plain(vec![on_cells(command, params, &t, (row, 0, row, 0))])
        }
        "table.setColumnWidth" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let col = index(p, "column", t.columns, command)?;
            let params = json!({"width": need(command, p, "width")?.as_f64().ok_or_else(|| wrong("width", &p["width"], "points"))?});
            plain(vec![on_cells(command, params, &t, (0, col, 0, col))])
        }
        "table.setCell" => {
            let t = c.table("id", need(command, p, "id")?)?;
            let r = cells_of(need(command, p, "cells")?, &t)?;
            let mut params = json!({});
            if let Some(v) = get(p, "text") {
                params["text"] = json!(v.as_str().ok_or_else(|| wrong("text", v, "a string"))?);
            }
            if let Some(v) = get(p, "fill") {
                let f = fill_in(&c.named, "fill", v)?;
                params["fill"] = f["swatch"].clone();
                params["tint"] = f["tint"].clone();
            }
            if let Some(v) = get(p, "insets") {
                params["insets"] = sides_in("insets", v)?;
            }
            if let Some(v) = get(p, "verticalJustification") {
                params["vj"] = word("verticalJustification", v, &["top", "center", "bottom", "justify"])?;
            }
            plain(vec![on_cells(command, params, &t, r)])
        }
        "table.delete" => {
            let t = c.table("id", need(command, p, "id")?)?;
            plain(vec![on_cells(command, json!({}), &t, (0, 0, 0, 0))])
        }
        _ => Err(format!("unknown-command: `{command}` is not a command an agent runs")),
    }
}

fn all_items(d: &Document) -> Vec<u64> {
    d.all_items().into_iter().map(|i| i.0).collect()
}

/// The call's answer in typed ids, read from what the steps answered and the document after.
pub fn answer(answer: &Answer, results: &[Value], before: &Document, after: &Document, named: &Named<'_>) -> Value {
    let id_of = |k: usize| results.get(k).and_then(|r| r["id"].as_u64());
    match answer {
        Answer::Empty => json!({}),
        Answer::Shape(k) => id_of(*k).map_or(json!({}), |n| json!({"id": typed(Kind::Shape, n)})),
        Answer::Frame(k) => {
            let mut v = id_of(*k).map_or(json!({}), |n| json!({"id": typed(Kind::Shape, n)}));
            if let Some(s) = results.get(*k).and_then(|r| r["story"].as_u64()) {
                v["story"] = typed(Kind::Story, s);
            }
            v
        }
        Answer::Given(n) => json!({"id": typed(Kind::Shape, *n)}),
        Answer::NewItems => {
            let was = all_items(before);
            let made: Vec<Value> = after
                .spreads
                .iter()
                .chain(&after.parents)
                .flat_map(|s| s.items.iter().map(|i| i.id.0))
                .filter(|i| !was.contains(i))
                .map(|i| typed(Kind::Shape, i))
                .collect();
            json!({"ids": made})
        }
        Answer::Members(groups) => {
            let mut ids = Vec::new();
            for g in groups {
                if let Some(Content::Group { items }) = before.item(ItemId(*g)).map(|it| &it.content) {
                    ids.extend(items.iter().map(|i| typed(Kind::Shape, i.id.0)));
                }
            }
            json!({"ids": ids})
        }
        Answer::NewPages => {
            let was: Vec<u64> = before.spreads.iter().flat_map(|s| s.pages.iter().map(|p| p.id.0)).collect();
            json!({"ids": after.spreads.iter().flat_map(|s| s.pages.iter().map(|p| p.id.0)).filter(|p| !was.contains(p)).map(|p| typed(Kind::Page, p)).collect::<Vec<_>>()})
        }
        Answer::NewSpread => {
            let was: Vec<u64> = before.spreads.iter().map(|s| s.id.0).collect();
            after.spreads.iter().map(|s| s.id.0).find(|s| !was.contains(s)).map_or(json!({}), |s| json!({"id": typed(Kind::Spread, s)}))
        }
        Answer::NewLayer => {
            let was: Vec<u64> = before.layers.iter().map(|l| l.id.0).collect();
            after.layers.iter().map(|l| l.id.0).find(|l| !was.contains(l)).map_or(json!({}), |l| json!({"id": typed(Kind::Layer, l)}))
        }
        Answer::Master(k) => {
            let was: Vec<u64> = before.parents.iter().map(|s| s.id.0).collect();
            let made = after.parents.iter().map(|s| s.id.0).find(|s| !was.contains(s)).or_else(|| id_of(*k));
            made.map_or(json!({}), |s| json!({"id": typed(Kind::Spread, s)}))
        }
        Answer::Items(k) => {
            let list = results.get(*k).and_then(|r| r["ids"].as_array()).cloned().unwrap_or_default();
            json!({"ids": list.iter().filter_map(Value::as_u64).map(|n| typed(Kind::Shape, n)).collect::<Vec<_>>()})
        }
        Answer::Swatch(k, given) => {
            let was: Vec<&str> = before.swatches.iter().map(|w| w.name.as_str()).collect();
            let name = results
                .get(*k)
                .and_then(|r| r["name"].as_str())
                .map(str::to_owned)
                .or_else(|| after.swatches.iter().map(|w| w.name.clone()).find(|n| !was.contains(&n.as_str())))
                .unwrap_or_else(|| given.clone());
            json!({"id": named.swatch_id(&name)})
        }
        Answer::Style(k, field, given) => {
            let name = results.get(*k).and_then(|r| r["name"].as_str()).unwrap_or(given);
            json!({"id": named.style_id(field, name)})
        }
        Answer::Fitted(k) => {
            let mut v = results.get(*k).cloned().unwrap_or_else(|| json!({}));
            for s in v["stories"].as_array_mut().into_iter().flatten() {
                if let Some(n) = s["story"].as_u64() {
                    s["story"] = typed(Kind::Story, n);
                }
            }
            v
        }
        Answer::Table(k) => results.get(*k).and_then(|r| r["table"].as_u64()).map_or(json!({}), |t| json!({"id": typed(Kind::Table, t)})),
    }
}

#[cfg(test)]
mod tests {
    use kition_layout_engine::Session;
    use kition_layout_engine::doc::Margins;

    use super::*;

    /// Masters may have one prefix between them (an IDML file's have none at all): the id an agent
    /// gives still names its own master, not the first with that prefix.
    #[test]
    fn masters_with_one_prefix_are_told_apart() {
        let mut session = Session::new();
        session.execute("file.new", &json!({"pages": 1})).unwrap();
        let mut made = Vec::new();
        for name in ["First", "Second", "Twin", "Twin"] {
            let doc = std::sync::Arc::make_mut(&mut session.doc_mut().unwrap().doc);
            made.push(doc.add_parent("", name, 1, 12.0, Margins::uniform(36.0)).0);
        }
        let doc = session.doc().unwrap().doc.clone();
        let ctx = Ctx { doc: &doc, named: Named { kdm_state: None } };
        let rename = |n: u64| plan(&ctx, "masterPage.set", &json!({"id": typed(Kind::Spread, n), "name": "Renamed"}));
        session.execute(super::super::CALL, &json!({"steps": rename(made[1]).unwrap().steps})).unwrap();
        let after = session.doc().unwrap().doc.clone();
        let names: Vec<&str> =
            made.iter().map(|n| after.parents.iter().find(|s| s.id.0 == *n).unwrap().parent.as_ref().unwrap().name.as_str()).collect();
        assert_eq!(names, ["First", "Renamed", "Twin", "Twin"]);
        assert!(rename(made[2]).is_ok(), "the first of two alike is the one that name means");
        let refused = rename(made[3]).err().unwrap();
        assert!(refused.contains("Twin"), "{refused}");
    }
}
