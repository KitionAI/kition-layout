//! The layout as an agent reads it (`layout_inspect`): every object by its typed id, each value in
//! the one form the offered commands write it. Nothing of the editor's state (selection, tool,
//! current layer) is in it.

use kition_layout_doc::{Content, Document, Item};
use kition_layout_geom::{Affine, Point};
use serde_json::{Value, json};

use super::path::d_out;
use super::values::{Kind, Named, STYLE_FIELDS, chars_at, corners_out, fill_out, sides_out, stroke_out, swatch_out, typed};

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// An item's frame `{x, y, width, height, rotation?, flipV?}` in the spread's space, and its
/// `shear` when it is slanted (which a frame does not carry).
pub fn frame_of(it: &Item) -> (Value, Option<f64>) {
    let local = it.path.bounds();
    let Some(local) = local.filter(|_| !matches!(it.content, Content::Group { .. }) || it.path.subpaths.iter().any(|s| !s.anchors.is_empty())) else {
        let b = it.bounds();
        return (json!({"x": round(b.x0), "y": round(b.y0), "width": round(b.width()), "height": round(b.height())}), None);
    };
    let d = kition_layout_geom::decompose::decompose(it.xf);
    let centre = it.xf * Point::new((local.x0 + local.x1) / 2.0, (local.y0 + local.y1) / 2.0);
    let (w, h) = (local.width() * d.scale_x.abs(), local.height() * d.scale_y.abs());
    let mut f = json!({"x": round(centre.x - w / 2.0), "y": round(centre.y - h / 2.0), "width": round(w), "height": round(h)});
    let rotation = round(-d.rotation);
    if rotation.abs() > 1e-6 && (rotation.abs() - 360.0).abs() > 1e-6 {
        f["rotation"] = json!(if rotation <= -180.0 { rotation + 360.0 } else { rotation });
    }
    if d.scale_y < 0.0 {
        f["flipV"] = json!(true);
    }
    let shear = round(d.shear);
    (f, (shear.abs() > 1e-6).then_some(shear))
}

/// Whether the item's frame is turned or mirrored (read with `rotation` or `flipV`).
pub fn turned(it: &Item) -> bool {
    let [a, b, c, d, _, _] = it.xf.as_coeffs();
    !(b.abs() < 1e-9 && c.abs() < 1e-9 && a > 0.0 && d > 0.0)
}

fn item(n: &Named<'_>, it: &Item, parent_xf: Affine) -> Value {
    let (frame, shear) = frame_of(it);
    // `area`: the box the item covers on its spread, turned or not (`frame` is the box it is
    // drawn in, before its rotation); read only.
    let b = it.bounds();
    let mut v = json!({
        "id": typed(Kind::Shape, it.id.0),
        "kind": it.kind(),
        "layer": typed(Kind::Layer, it.layer.0),
        "frame": frame,
        "area": {"x": round(b.x0), "y": round(b.y0), "width": round(b.width()), "height": round(b.height())},
        "fill": fill_out(n, &it.fill),
        "stroke": stroke_out(n, &it.stroke),
        "corners": corners_out(&it.corners),
        "opacity": round(it.opacity.into()),
        "blend": it.blend,
        "hidden": it.hidden,
        "locked": it.locked,
        "nonprinting": it.nonprinting,
    });
    if let Some(shear) = shear {
        v["shear"] = json!(shear);
    }
    if !it.name.is_empty() {
        v["name"] = json!(it.name);
    }
    if !it.alt_text.is_empty() {
        v["altText"] = json!(it.alt_text);
    }
    if it.wrap.mode != kition_layout_doc::WrapMode::None {
        v["wrap"] = json!({"mode": it.wrap.mode, "offset": sides_out(it.wrap.offsets), "invert": it.wrap.invert});
    }
    match &it.content {
        Content::Text(t) => {
            v["story"] = typed(Kind::Story, t.story.0);
            let o = &t.options;
            v["textOptions"] =
                json!({"columns": o.columns, "gutter": o.gutter, "inset": sides_out(o.inset), "verticalJustification": o.vertical_justification});
        }
        Content::Graphic(g) => v["asset"] = json!(g.asset.0),
        Content::Group { items } => {
            let xf = parent_xf * it.xf;
            v["children"] = Value::Array(items.iter().map(|c| item(n, c, xf)).collect());
        }
        Content::Unassigned => {}
    }
    if !matches!(it.content, Content::Group { .. })
        && it.path.subpaths.iter().any(|s| !s.anchors.is_empty())
        && !matches!(it.content, Content::Text(_))
    {
        v["d"] = json!(d_out(&it.path, parent_xf * it.xf));
    }
    v
}

fn page(n: &Named<'_>, d: &Document, p: &kition_layout_doc::Page, number: Option<String>) -> Value {
    let _ = n;
    let mut v = json!({
        "id": typed(Kind::Page, p.id.0),
        "side": p.side,
        "x": round(p.x), "width": round(p.width), "height": round(p.height),
        "margins": {"top": p.margins.top, "bottom": p.margins.bottom, "inside": p.margins.inside, "outside": p.margins.outside},
        "columns": {"count": p.columns.count, "gutter": p.columns.gutter},
        "masterPage": p.parent.map_or(Value::Null, |s| typed(Kind::Spread, s.0)),
    });
    if let Some(number) = number {
        v["number"] = json!(number);
    }
    let _ = d;
    v
}

/// The agent's read of `doc`, with each story's overset from the editor's own read.
pub fn read(d: &Document, n: &Named<'_>, overset: &dyn Fn(u64) -> Option<bool>) -> Value {
    let mut abs = 0usize;
    let spreads: Vec<Value> = d
        .spreads
        .iter()
        .map(|sp| {
            let pages: Vec<Value> = sp
                .pages
                .iter()
                .map(|p| {
                    let v = page(n, d, p, Some(d.page_name(abs)));
                    abs += 1;
                    v
                })
                .collect();
            json!({"id": typed(Kind::Spread, sp.id.0), "pages": pages, "items": sp.items.iter().map(|i| item(n, i, Affine::IDENTITY)).collect::<Vec<_>>()})
        })
        .collect();
    let masters: Vec<Value> = d
        .parents
        .iter()
        .map(|sp| {
            let info = sp.parent.as_ref();
            json!({
                "id": typed(Kind::Spread, sp.id.0),
                "prefix": info.map(|i| i.prefix.clone()),
                "name": info.map(|i| i.name.clone()),
                "basedOn": info.and_then(|i| i.based_on).map_or(Value::Null, |s| typed(Kind::Spread, s.0)),
                "pages": sp.pages.iter().map(|p| page(n, d, p, None)).collect::<Vec<_>>(),
                "items": sp.items.iter().map(|i| item(n, i, Affine::IDENTITY)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let layers: Vec<Value> = d
        .layers
        .iter()
        .map(|l| {
            json!({"id": typed(Kind::Layer, l.id.0), "name": l.name, "hidden": l.hidden, "locked": l.locked, "printable": l.printable,
                "color": {"rgb": format!("#{:02X}{:02X}{:02X}", l.color[0], l.color[1], l.color[2])}})
        })
        .collect();
    let para_field = STYLE_FIELDS[0];
    let char_field = STYLE_FIELDS[1];
    let stories: Vec<Value> = d
        .stories
        .values()
        .map(|s| {
            let text = &s.text;
            let paragraphs: Vec<Value> = s
                .para_ranges()
                .into_iter()
                .zip(&s.paras)
                .map(|(r, pf)| json!({"range": {"start": chars_at(text, r.start), "end": chars_at(text, r.end)}, "style": n.style_id(para_field, &pf.style)}))
                .collect();
            let mut runs = Vec::new();
            let mut at = 0usize;
            for run in &s.chars {
                let end = (at + run.len).min(text.len());
                if !run.format.style.is_empty() && run.format.style != "[None]" && end > at {
                    runs.push(json!({"range": {"start": chars_at(text, at), "end": chars_at(text, end)}, "style": n.style_id(char_field, &run.format.style)}));
                }
                at = end;
            }
            let tables: Vec<Value> = s
                .tables
                .iter()
                .map(|(id, t)| {
                    let cells: Vec<Vec<String>> =
                        (0..t.nrows()).map(|r| (0..t.ncols()).map(|c| t.cells.get(r * t.ncols() + c).map(|cell| cell.text.text.clone()).unwrap_or_default()).collect()).collect();
                    json!({"id": typed(Kind::Table, *id), "rows": t.nrows(), "columns": t.ncols(), "cells": cells})
                })
                .collect();
            // `preview` (its first 80 characters) and `length` (in characters) are read only.
            let mut v = json!({
                "id": typed(Kind::Story, s.id.0),
                "preview": text.chars().take(80).collect::<String>(),
                "length": text.chars().count(),
                "text": text,
                "frames": s.frames.iter().map(|f| typed(Kind::Shape, f.0)).collect::<Vec<_>>(),
                "paragraphs": paragraphs,
                "characterStyles": runs,
            });
            if let Some(o) = overset(s.id.0) {
                v["overset"] = json!(o);
            }
            if !tables.is_empty() {
                v["tables"] = Value::Array(tables);
            }
            v
        })
        .collect();
    let mut styles = Vec::new();
    for (field, kind) in STYLE_FIELDS.iter().zip(["paragraph", "character", "object", "table", "cell"]) {
        for (id, name) in n.styles(field) {
            styles.push(json!({"id": format!("style:{id}"), "kind": kind, "name": name}));
        }
    }
    let swatches: Vec<Value> = d.swatches.iter().map(|w| swatch_out(n, w)).collect();
    let s = &d.settings;
    json!({
        "document": {"width": s.page_width, "height": s.page_height, "facingPages": s.facing_pages, "pages": d.page_count()},
        "spreads": spreads,
        "masterPages": masters,
        "layers": layers,
        "stories": stories,
        "styles": styles,
        "swatches": swatches,
    })
}
