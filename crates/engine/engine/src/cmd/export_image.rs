//! File › Export to PNG / JPEG: pages as pictures, for screen designs (posters, social sizes).
//! `file.export` runs it for `png` and `jpg`.

use kition_layout_doc::{PageSide, SpreadRef};
use kition_layout_geom::{Affine, Rect, Vec2};
use kition_layout_render::{Placed, RenderOptions, Renderer};
use serde_json::{Value, json};

use super::{bad, str_param};
use crate::{Result, Session};

/// The largest image side and area exported (a poster at 300 ppi fits).
const MAX_SIDE: f64 = 16_384.0;
const MAX_PIXELS: f64 = 100_000_000.0;

/// `background`: `transparent`, or a colour `#rrggbb` (white, the paper, by default).
fn background(p: &Value, jpeg: bool) -> Result<Option<[u8; 4]>> {
    const ID: &str = "file.export";
    match str_param(p, "background") {
        None => Ok(Some([255, 255, 255, 255])),
        Some("transparent") if jpeg => Err(bad(ID, "JPEG has no transparency; give `background` a colour")),
        Some("transparent") => Ok(None),
        Some(color) => {
            let hex = color.strip_prefix('#').filter(|hex| hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()));
            let channel = |at: usize| hex.and_then(|hex| u8::from_str_radix(&hex[at..at + 2], 16).ok());
            match (channel(0), channel(2), channel(4)) {
                (Some(r), Some(g), Some(b)) => Ok(Some([r, g, b, 255])),
                _ => Err(bad(ID, format!("unknown background `{color}` (transparent, or a colour such as #ffffff)"))),
            }
        }
    }
}

pub(super) fn export_image(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "file.export";
    let jpeg = match str_param(p, "format").unwrap_or("png") {
        "png" => false,
        "jpeg" | "jpg" => true,
        f => return Err(bad(ID, format!("unknown format `{f}` (png, jpeg)"))),
    };
    let fill = background(p, jpeg)?;
    let ppi = p.get("dpi").and_then(Value::as_f64).unwrap_or(72.0);
    if !(ppi.is_finite() && (1.0..=2400.0).contains(&ppi)) {
        return Err(bad(ID, "`dpi` must be 1 to 2400"));
    }
    let quality = p.get("quality").and_then(Value::as_u64).unwrap_or(90).clamp(1, 100) as u8;
    let bleed = p.get("bleed").and_then(Value::as_bool).unwrap_or(false);
    let st = s.doc()?;
    let d = &st.doc;
    let layouts = super::liquid::layouts(d);
    let pages = if p.get("sizes").and_then(Value::as_bool).unwrap_or(false) {
        layouts.iter().map(|(_, range)| range.start).collect()
    } else {
        match super::export::options(p, d.page_count())?.pages {
            Some(pages) => pages,
            None => (0..d.page_count()).collect(),
        }
    };
    let path = str_param(p, "path");
    if path.is_some() && pages.len() != 1 {
        return Err(bad(ID, "a picture path takes one page; omit `path` to receive all the pictures"));
    }
    let scale = ppi / 72.0;
    let mut renderer = Renderer::new();
    let mut files = Vec::new();
    for abs in pages {
        let (si, pi) = d.page_loc(abs).ok_or_else(|| bad(ID, format!("no page {}", abs + 1)))?;
        let page = d.spreads.get(si).and_then(|sp| sp.pages.get(pi)).ok_or_else(|| bad(ID, format!("no page {}", abs + 1)))?;
        let mut r = page.bounds();
        if bleed {
            let b = d.settings.bleed;
            let (l, rr) = if page.side == PageSide::Left { (b[3], b[2]) } else { (b[2], b[3]) };
            r = Rect::new(r.x0 - l, r.y0 - b[0], r.x1 + rr, r.y1 + b[1]);
        }
        let (w, h) = ((r.width() * scale).round().max(1.0), (r.height() * scale).round().max(1.0));
        if w > MAX_SIDE || h > MAX_SIDE || w * h > MAX_PIXELS {
            return Err(bad(ID, format!("page {} at {ppi} ppi would be {w} × {h} pixels; use a lower dpi", abs + 1)));
        }
        let view = Affine::scale(scale) * Affine::translate(-r.origin().to_vec2());
        // White is the paper; another colour replaces it.
        let options = RenderOptions { background: fill, paper: fill == Some([255, 255, 255, 255]), printing_only: true, ..Default::default() };
        let placed = [Placed { spread: SpreadRef::Doc(si), xf: Affine::translate(Vec2::ZERO) }];
        let img = renderer.render(d, &s.cache, &placed, w as u32, h as u32, view, &options);
        let bytes = if jpeg { img.to_jpeg(quality) } else { img.to_png() };
        let layout = layouts.iter().find(|(_, range)| range.contains(&abs)).and_then(|(name, _)| name.clone());
        if let Some(path) = path {
            crate::disk::write(path, &bytes).map_err(|e| crate::EngineError::Other(format!("{path}: {e}")))?;
            let format = if jpeg { "jpg" } else { "png" };
            return Ok(json!({
                "path": path, "format": format, "extension": format, "bytes": bytes.len(),
                "page": abs + 1, "layout": layout, "width": img.width, "height": img.height,
                "warnings": super::export::left_out(d, &renderer.missing)
            }));
        }
        files.push(json!({ "page": abs + 1, "layout": layout, "base64": super::base64_encode(&bytes), "width": img.width, "height": img.height }));
    }
    let warnings = super::export::left_out(d, &renderer.missing);
    Ok(json!({ "format": if jpeg { "jpeg" } else { "png" }, "files": files, "warnings": warnings }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn decode(v: &serde_json::Value) -> Vec<u8> {
        crate::cmd::base64_decode(v.as_str().unwrap())
    }

    #[test]
    fn exports_pages_as_png_and_jpeg() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 2, "facingPages": false, "width": 200, "height": 100})).unwrap();
        let id = s.execute("frame.add", &json!({"frame": {"x": 0, "y": 0, "width": 100, "height": 100}, "content": "graphic"})).unwrap()["id"]
            .as_u64()
            .unwrap();
        s.execute("object.fill", &json!({"ids": [id], "swatch": "[Black]"})).unwrap();
        let r = s.execute("file.export", &json!({"format": "png", "pages": [1], "dpi": 144})).unwrap();
        let files = r["files"].as_array().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0]["width"].as_u64(), files[0]["height"].as_u64()), (Some(400), Some(200)));
        let png = kition_layout_images::decode_rgba(&decode(&files[0]["data"])).unwrap();
        assert!(png.get_pixel(50, 50)[0] < 60, "the black frame");
        assert_eq!(png.get_pixel(350, 150).0, [255, 255, 255, 255], "paper");
        // Transparent: no paper behind the page.
        let r = s.execute("file.export", &json!({"format": "png", "pages": "1", "background": "transparent"})).unwrap();
        let png = kition_layout_images::decode_rgba(&decode(&r["files"][0]["data"])).unwrap();
        assert_eq!(png.get_pixel(150, 50)[3], 0, "transparent");
        assert_eq!(png.get_pixel(50, 50)[3], 255);
        // A colour instead of the paper.
        let r = s.execute("file.export", &json!({"format": "png", "pages": "1", "background": "#ff0000"})).unwrap();
        let png = kition_layout_images::decode_rgba(&decode(&r["files"][0]["data"])).unwrap();
        assert_eq!(png.get_pixel(150, 50).0, [255, 0, 0, 255], "the background colour");
        // JPEG, every page (a picture without `pages` is one page: file.export names them all).
        let r = s.execute("file.export", &json!({"format": "jpg", "quality": 80, "pages": "1-2"})).unwrap();
        assert_eq!(r["files"].as_array().unwrap().len(), 2);
        let jpeg = decode(&r["files"][1]["data"]);
        assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
    }

    #[test]
    fn bad_parameters_are_errors() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 1})).unwrap();
        for p in [
            json!({"format": "gif"}),
            json!({"format": "jpg", "background": "transparent"}),
            json!({"format": "png", "dpi": 0}),
            json!({"format": "png", "dpi": 1e9}),
            json!({"format": "png", "pages": [5]}),
            json!({"format": "png", "pages": "x"}),
            json!({"format": "png", "background": "blue"}),
        ] {
            assert!(s.execute("file.export", &p).is_err(), "{p}");
        }
        assert!(s.execute("file.export", &json!({"format": "png", "dpi": 2400})).is_err(), "too large");
        assert!(s.execute("file.export", &json!({"format": "png"})).is_ok(), "defaults");
    }
}
