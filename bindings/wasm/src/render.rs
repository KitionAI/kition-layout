//! `file.render`, the kit's render command (`kit.json` `agent.render`; Kition platform rule K21,
//! KHP A24, A39): what `layout_inspect` with `preview: true` draws. It never changes the document.
//!
//! - `scale`: device pixels per point, above 0 and at most 2 (default 1);
//! - `maxSize`: at most this many pixels on the longer side, 1 to 4096;
//! - `target`: a diagnostic's target as the check gives it: `{ objectId: "shape:<id>", part:
//!   "page:<id>" }` (as an agent reads the check) or `{ path: "item:<id>", page }` (as the editor's
//!   preflight gives it) draws that object (its bounds with its stroke, on its spread); `{ part }`
//!   or `{ page }` (counted from 1) alone that page, `{ spread }` (counted from 0) that spread. A
//!   member that names nothing drawable, or a member a target does not have, is refused naming it;
//! - `slide`: a page counted from 0, as the host names a part by number, when there is no `target`.
//!
//! Without a target it draws the whole canvas, the spreads on their pasteboard, exactly as
//! [`KitDocument::render`] does (the conformance expected previews). It answers `{ png, width, height }`:
//! `png` is the base64 PNG, at the top of the result.

use kition_kit::{KitCommand, KitDocument, MAX_RENDER_SIDE};
use kition_layout_doc::{Document, ItemId};
use kition_layout_geom::{Affine, Rect};
use serde_json::{Value, json};

use crate::LayoutDocument;

/// The command's id, `agent.render` in `kit.json`.
pub const ID: &str = "file.render";

/// The largest `scale` and `maxSize` the platform asks for (K21).
const MAX_SCALE: f64 = 2.0;
const MAX_SIZE: u64 = 4096;

/// The command as the catalogue offers it; [`crate::describe`] adds its description, output and
/// typed parameters from `commands.json`.
pub fn command() -> KitCommand {
    KitCommand {
        id: ID.to_owned(),
        title: "Render Preview".to_owned(),
        params: Some("{scale?, maxSize?, target?, slide?}".to_owned()),
        mutates: false,
        enabled: true,
        ..Default::default()
    }
    .with_kit_schema()
}

/// An item's area on the canvas: its visible bounds, through the groups it is in.
fn item_area(d: &Document, id: ItemId, on_canvas: &dyn Fn(kition_layout_doc::SpreadRef, Rect) -> Result<Rect, String>) -> Result<Rect, String> {
    let loc = d.find(id).ok_or_else(|| format!("no object has id {} on a spread", id.0))?;
    let spread = d.spread(loc.spread).ok_or("the object's spread is gone")?;
    let mut xf = Affine::IDENTITY;
    let mut items = &spread.items[..];
    let mut item = None;
    for (depth, index) in loc.path.iter().enumerate() {
        let found = items.get(*index).ok_or("the object's group changed")?;
        if depth + 1 < loc.path.len() {
            xf *= found.xf;
            items = found.children();
        }
        item = Some(found);
    }
    let item = item.ok_or("the object's group changed")?;
    on_canvas(loc.spread, xf.transform_rect_bbox(item.visible_bounds()))
}

/// The members a `target` may have: what the kit's check names (`objectId` and `part` as an agent
/// reads it, `path` and `page` as the editor's preflight does) and `spread`.
const TARGET_MEMBERS: [&str; 5] = ["objectId", "part", "path", "page", "spread"];

/// What a `target` names, resolved: an object, a page (its spread and its place on it) or a spread.
enum Named {
    Object(ItemId),
    Page(usize, usize),
    Spread(usize),
}

/// The page whose id is `n`, as its spread and its place on that spread.
fn page_by_id(d: &Document, n: u64) -> Option<(usize, usize)> {
    (0..d.page_count())
        .filter_map(|abs| d.page_loc(abs))
        .find(|(si, pi)| d.spreads.get(*si).and_then(|s| s.pages.get(*pi)).is_some_and(|p| p.id.0 == n))
}

/// A typed id `<kind>:<n>` of one of `kinds`.
fn typed_id<'a>(value: &Value, kinds: &[&'a str]) -> Option<(&'a str, u64)> {
    let (kind, n) = value.as_str()?.split_once(':')?;
    Some((*kinds.iter().find(|k| **k == kind)?, n.parse().ok()?))
}

/// What `target` names, each member checked: `objectId` (`shape:…`) or `path` names an object,
/// `part` (`page:…`) or `page` a page, `spread` a spread. An object and a page together must agree
/// (the object is on that page's spread), and the object is drawn. A member that names nothing
/// drawable is refused, naming the member.
fn named(d: &Document, target: &Value) -> Result<Named, String> {
    let members = target.as_object().ok_or_else(|| format!("`target` is {target}: give an object such as {{\"objectId\": \"shape:…\"}}"))?;
    if let Some(other) = members.keys().find(|key| !TARGET_MEMBERS.contains(&key.as_str())) {
        return Err(format!("`target.{other}` is not a member of `target`: its members are objectId, part, path, page and spread"));
    }
    let given = |key: &str| members.get(key).filter(|v| !v.is_null());
    let face = crate::agent::face();
    let mut object = None;
    let mut page = None;
    let mut spread = None;
    if let Some(value) = given("objectId") {
        let (_, n) = typed_id(value, &["shape"])
            .ok_or_else(|| format!("`target.objectId` is {value}: give a `shape:…` id, as the check and the inspect read it"))?;
        d.find(ItemId(n)).ok_or_else(|| format!("`target.objectId` is {value}: no object has that id"))?;
        object = Some(ItemId(n));
    }
    if let Some(value) = given("part") {
        let (_, n) = typed_id(value, &["page"]).ok_or_else(|| format!("`target.part` is {value}: give a `page:…` id, as the check reads it"))?;
        page = Some(page_by_id(d, n).ok_or_else(|| format!("`target.part` is {value}: the layout has no page with that id"))?);
    }
    if let Some(value) = given("path") {
        if object.is_some() || page.is_some() {
            return Err(format!("`target.path` is {value}: name the object with `objectId` and the page with `part`, not with `path` as well"));
        }
        if face {
            // An agent names what it looks at by its typed id: an item, a page or a spread.
            let wrong = || format!("`target.path` is {value}: give a `shape:…`, `page:…` or `spread:…` id, as layout_inspect reads it");
            match typed_id(value, &["shape", "page", "spread"]).ok_or_else(wrong)? {
                ("page", n) => page = Some(page_by_id(d, n).ok_or_else(wrong)?),
                ("spread", n) => spread = Some(d.spreads.iter().position(|s| s.id.0 == n).ok_or_else(wrong)?),
                (_, n) => {
                    d.find(ItemId(n)).ok_or_else(wrong)?;
                    object = Some(ItemId(n));
                }
            }
        } else {
            let path = value.as_str().ok_or_else(|| format!("`target.path` is {value}: give a string, `item:<id>`"))?;
            let id = path
                .strip_prefix("item:")
                .and_then(|id| id.parse::<u64>().ok())
                .ok_or_else(|| format!("`target.path` {path:?} names no object: give `item:<id>`, an id layout_inspect lists"))?;
            d.find(ItemId(id)).ok_or_else(|| format!("`target.path` {path:?}: no object has id {id} on a spread"))?;
            object = Some(ItemId(id));
        }
    }
    for key in ["page", "spread"] {
        if let Some(value) = given(key)
            && face
        {
            return Err(format!(
                "`target.{key}` is {value}: name a page or a spread by its id, as layout_inspect reads it (`part: \"page:…\"` or `path: \"spread:…\"`)"
            ));
        }
    }
    if let Some(value) = given("page") {
        if page.is_some() {
            return Err(format!("`target.page` is {value}: the page is named twice; give `part` or `page`, not both"));
        }
        let n = value.as_u64().ok_or_else(|| format!("`target.page` is {value}: give a whole number, counted from 1"))?;
        let abs = n.checked_sub(1).ok_or("`target.page` counts from 1")?;
        let abs = usize::try_from(abs).map_err(|_| "no such page")?;
        page = Some(d.page_loc(abs).ok_or_else(|| format!("`target.page` is {value}: the layout has {} pages", d.page_count()))?);
    }
    if let Some(value) = given("spread") {
        let n = value.as_u64().ok_or_else(|| format!("`target.spread` is {value}: give a whole number, counted from 0"))?;
        let si = usize::try_from(n).ok().filter(|si| *si < d.spreads.len());
        spread = Some(si.ok_or_else(|| format!("`target.spread` is {value}: the layout has {} spreads, counted from 0", d.spreads.len()))?);
    }
    match (object, page, spread) {
        (Some(id), page, spread) => {
            let on = d.find(id).map(|loc| loc.spread);
            if let Some((si, _)) = page
                && on != Some(kition_layout_doc::SpreadRef::Doc(si))
            {
                return Err(format!("`target.objectId`: object {} is not on the page `target.part` names", id.0));
            }
            if let Some(si) = spread
                && on != Some(kition_layout_doc::SpreadRef::Doc(si))
            {
                return Err(format!("`target.spread`: object {} is not on that spread", id.0));
            }
            Ok(Named::Object(id))
        }
        (None, Some((si, pi)), None) => Ok(Named::Page(si, pi)),
        (None, Some(_), Some(_)) => Err("`target` names a page and a spread: give one".into()),
        (None, None, Some(si)) => Ok(Named::Spread(si)),
        (None, None, None) => Err(if face {
            "`target` names nothing: give `objectId: \"shape:…\"`, `part: \"page:…\"` or `path: \"shape:…\" | \"page:…\" | \"spread:…\"`, as layout_check and layout_inspect read them".into()
        } else {
            "`target` names an object (`objectId: \"shape:…\"` or `path: \"item:<id>\"`), a page (`part: \"page:…\"` or `page`, counted from 1) or a `spread` (counted from 0)".into()
        }),
    }
}

/// The part to draw, in document pixels (the canvas the editor shows, its origin at the top left
/// of the pasteboard); `None`: the whole canvas.
fn area(doc: &LayoutDocument, params: &Value) -> Result<Option<Rect>, String> {
    let target = params.get("target").filter(|t| !t.is_null());
    let slide = params.get("slide").filter(|s| !s.is_null());
    if target.is_none() && slide.is_none() {
        return Ok(None);
    }
    let state = doc.active()?;
    let d: &Document = &state.doc;
    let layout = doc.session.layout();
    let origin = doc.origin();
    let on_canvas = |spread: kition_layout_doc::SpreadRef, rect: Rect| -> Result<Rect, String> {
        let slot = layout.slots.iter().find(|slot| slot.spread == spread).ok_or("that spread is not on the canvas (a parent spread)")?;
        let placed = slot.xf.transform_rect_bbox(rect);
        Ok(Rect::new(placed.x0 - origin.x, placed.y0 - origin.y, placed.x1 - origin.x, placed.y1 - origin.y))
    };
    let page_area = |si: usize, pi: usize| -> Result<Rect, String> {
        let page = d.spreads.get(si).and_then(|s| s.pages.get(pi)).ok_or("no such page")?;
        on_canvas(kition_layout_doc::SpreadRef::Doc(si), page.bounds())
    };
    let rect = match (target, slide) {
        (Some(target), _) => match named(d, target)? {
            Named::Object(id) => item_area(d, id, &on_canvas)?,
            Named::Page(si, pi) => page_area(si, pi)?,
            Named::Spread(si) => on_canvas(kition_layout_doc::SpreadRef::Doc(si), d.spreads.get(si).ok_or("no such spread")?.bounds())?,
        },
        (None, Some(_)) if crate::agent::face() => {
            return Err("`target` is {objectId: \"shape:…\"}, {part: \"page:…\"} or {path: \"shape:…\" | \"page:…\" | \"spread:…\"}, as layout_check and layout_inspect read them".into());
        }
        (None, Some(slide)) => {
            let n = slide.as_u64().ok_or_else(|| format!("`slide` is {slide}: give a whole number, a page counted from 0"))?;
            let abs = usize::try_from(n).map_err(|_| "no such page")?;
            let (si, pi) = d.page_loc(abs).ok_or_else(|| format!("`slide` is {slide}: the layout has {} pages", d.page_count()))?;
            page_area(si, pi)?
        }
        (None, None) => return Ok(None),
    };
    Ok(Some(rect))
}

/// Runs `file.render` (see the module docs).
pub fn run(doc: &LayoutDocument, params: &Value) -> Result<Value, String> {
    let scale = match params.get("scale").filter(|s| !s.is_null()) {
        None => 1.0,
        Some(v) => v.as_f64().filter(|s| s.is_finite() && *s > 0.0 && *s <= MAX_SCALE).ok_or("`scale` is a number above 0, at most 2")?,
    };
    let max_size = match params.get("maxSize").filter(|s| !s.is_null()) {
        None => u64::from(MAX_RENDER_SIDE),
        Some(v) => v.as_u64().filter(|n| (1..=MAX_SIZE).contains(n)).ok_or("`maxSize` is a whole number from 1 to 4096")?,
    };
    let max_size = max_size.min(u64::from(MAX_RENDER_SIDE)) as f64;
    let part = area(doc, params)?;
    let whole = part.is_none();
    let rect = part.unwrap_or_else(|| Rect::new(0.0, 0.0, f64::from(doc.width()), f64::from(doc.height())));
    let (w, h) = (rect.width().max(1.0), rect.height().max(1.0));
    let scale = scale.min(max_size / w.max(h));
    // The whole canvas is sized as the expected previews are (truncated); a part covers all of its area.
    let side = |units: f64| -> u32 {
        let px = if whole { (units * scale).floor() } else { (units * scale).ceil() };
        px.clamp(1.0, max_size) as u32
    };
    let (width, height) = (side(w), side(h));
    let rgba = doc.render(rect.x0, rect.y0, scale, width, height)?;
    let picture = image::RgbaImage::from_raw(width, height, rgba).ok_or("the renderer answered a short image")?;
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).map_err(|error| format!("cannot encode the PNG: {error}"))?;
    Ok(json!({ "png": kition_layout_engine::cmd::base64_encode(&png.into_inner()), "width": width, "height": height }))
}
