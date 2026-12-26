//! `file.export` (KitCommon 1.0, CM-F1): the one export command. It answers the document in an
//! export format for the host to write, or writes the native caller's destination before returning.
//! `kit.json` `exports` lists the same
//! formats, which is what lets Kition write them at all. Each parameter applies to the formats
//! its description names (`Formats: …`, CM-F3); one given for another format is refused.

use serde_json::{Map, Value, json};

use super::{CommandSpec, bad, cmd, has_doc, str_param};
use crate::{Result, Session};

const ID: &str = "file.export";

/// The formats, as `kit.json` `exports[].extension` names them.
pub const FORMATS: &[&str] = &["pdf", "png", "jpg", "html", "idml", "epub"];

/// Each format parameter of `file.export` and the formats it applies to (the descriptions'
/// `Formats:` sentences in `bindings/wasm/src/commands.json` say the same).
pub const PARAMETERS: &[(&str, &[&str])] = &[
    ("pages", &["pdf", "png", "jpg"]),
    ("sizes", &["png", "jpg"]),
    ("dpi", &["png", "jpg"]),
    ("quality", &["jpg"]),
    ("background", &["png", "jpg"]),
    ("bleed", &["pdf", "png", "jpg"]),
    ("spreads", &["pdf"]),
    ("cropMarks", &["pdf"]),
    ("bleedMarks", &["pdf"]),
    ("pageInfo", &["pdf"]),
    ("standard", &["pdf"]),
    ("compressImages", &["pdf"]),
    ("tagged", &["pdf"]),
    ("flatten", &["pdf"]),
    ("fullScreen", &["pdf"]),
    ("bookmarksPanel", &["pdf"]),
    ("pageLayout", &["pdf"]),
    ("view", &["pdf"]),
    ("advance", &["pdf"]),
    ("media", &["pdf"]),
    ("title", &["pdf", "epub", "html"]),
    ("author", &["pdf", "epub"]),
    ("language", &["epub", "html"]),
    ("cover", &["epub"]),
    ("fixedLayout", &["epub"]),
    ("embedImages", &["idml"]),
];

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(query "file.export", "Export…", [], None,
        "{format: pdf|png|jpg|html|idml|epub, path?, pages?: \"1-3,5\" | [1,3] (PDF: default all; PNG, JPEG: default the selection's page, else the first), sizes?: bool (PNG, JPEG: the first page of the original and of each alternate layout), dpi?: 72 (PNG, JPEG), background?: \"#ffffff\" | transparent (PNG, JPEG), quality?: 90 (JPEG), bleed?: bool, spreads?: bool, cropMarks?: bool, bleedMarks?: bool, pageInfo?: bool, standard?: none|x4|a2b, compressImages?: bool, tagged?: bool, flatten?: high|medium|low, fullScreen?: bool, bookmarksPanel?: bool, pageLayout?: single|continuous|twoUp|twoUpCover|twoUpContinuous, view?: fitPage|fitWidth|actual, advance?: whole milliseconds, media?: bool (PDF), title?, author?, language?, cover?: bool, fixedLayout?: bool (EPUB), embedImages?: bool (IDML)} — writes a native destination or returns the file → {format, extension, path? (written), data? (base64), bytes, files?: [{page, layout, data, width, height}] (pictures), warnings: [what the file lacks], note? (the warnings in one text)}",
        has_doc, export)]
}

/// Refuses a parameter that does not apply to `format` (CM-F3).
fn check(format: &str, p: &Map<String, Value>) -> Result<()> {
    for (name, value) in p {
        if name == "format" || value.is_null() {
            continue;
        }
        if let Some((_, formats)) = PARAMETERS.iter().find(|(known, _)| known == name)
            && !formats.contains(&format)
        {
            return Err(bad(ID, format!("`{name}` does not apply to {format} (only {})", formats.join(", "))));
        }
    }
    Ok(())
}

/// The page a picture shows when the call names none: the selection's, else the first.
fn current_page(s: &Session) -> usize {
    let Ok(st) = s.doc() else { return 0 };
    let d = &st.doc;
    let selected = st.selection.text.and_then(|text| text.frame).into_iter().chain(st.selection.items.iter().copied());
    selected.filter_map(|id| d.page_of_item(id)).next().unwrap_or(0)
}

/// `file.export`: `warnings` says what the file lacks (a picture whose bytes are not there), and
/// `note` the same in one text, which is what an agent's export tool passes on.
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let mut answer = write(s, p)?;
    let warnings: Vec<&str> = answer["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !warnings.is_empty() {
        answer["note"] = json!(warnings.join("; "));
    }
    Ok(answer)
}

fn write(s: &mut Session, p: &Value) -> Result<Value> {
    let format = str_param(p, "format").map(str::to_ascii_lowercase).ok_or_else(|| bad(ID, format!("`format` is one of {}", FORMATS.join(", "))))?;
    if !FORMATS.contains(&format.as_str()) {
        return Err(bad(ID, format!("unknown format `{format}` ({})", FORMATS.join(", "))));
    }
    let mut params = p.as_object().cloned().unwrap_or_default();
    let path = super::file::output_path(s, p, ID)?;
    check(&format, &params)?;
    params.remove("format");
    // The flat printer's marks are the PDF export's `marks`.
    let mark = |params: &Map<String, Value>, key: &str| params.get(key).and_then(Value::as_bool).unwrap_or(false);
    let marks = json!({ "crop": mark(&params, "cropMarks"), "bleed": mark(&params, "bleedMarks"), "pageInfo": mark(&params, "pageInfo") });
    for key in ["cropMarks", "bleedMarks", "pageInfo"] {
        params.remove(key);
    }
    let (answer, field) = match format.as_str() {
        "pdf" => {
            params.insert("marks".into(), marks);
            (super::export::export_pdf(s, &Value::Object(params))?, "base64")
        }
        "html" => (super::export::export_html(s, &Value::Object(params))?, "text"),
        "epub" => (super::export::export_epub(s, &Value::Object(params))?, "base64"),
        "idml" => (super::interchange::export_idml(s, &Value::Object(params))?, "base64"),
        _ => {
            if !params.contains_key("pages") && !params.get("sizes").and_then(Value::as_bool).unwrap_or(false) {
                params.insert("pages".into(), json!([current_page(s) + 1]));
            }
            params.insert("format".into(), json!(format));
            return pictures(s, &format, &Value::Object(params));
        }
    };
    let mut out = answer;
    out["format"] = json!(format);
    out["extension"] = json!(format);
    if path.is_none() {
        let value =
            out.as_object_mut().and_then(|result| result.remove(field)).ok_or_else(|| bad(ID, format!("the {format} export answered no file")))?;
        out["data"] = if field == "text" {
            let html = value.as_str().ok_or_else(|| bad(ID, "the HTML export answered no text"))?;
            json!(super::base64_encode(html.as_bytes()))
        } else {
            value
        };
    }
    Ok(out)
}

/// PNG and JPEG: a picture per page; `data` is the first, `files` every one.
fn pictures(s: &mut Session, format: &str, p: &Value) -> Result<Value> {
    let answer = super::export_image::export_image(s, p)?;
    if answer.get("path").is_some() {
        return Ok(answer);
    }
    let files: Vec<Value> = answer["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|file| json!({ "page": file["page"], "layout": file["layout"], "data": file["base64"], "width": file["width"], "height": file["height"] }))
        .collect();
    let first = files.first().and_then(|file| file["data"].as_str()).ok_or_else(|| bad(ID, "no page to export"))?;
    let size = super::base64_decode(first).len();
    Ok(json!({
        "format": format, "extension": format, "data": first, "bytes": size,
        "width": files[0]["width"], "height": files[0]["height"], "files": files, "warnings": answer["warnings"]
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn sample() -> Session {
        let mut s = Session::new();
        s.execute("file.newSample", &json!({})).unwrap();
        s
    }

    fn bytes(s: &mut Session, params: serde_json::Value) -> Vec<u8> {
        let answer = s.execute("file.export", &params).unwrap();
        assert_eq!(answer["extension"], params["format"]);
        let data = crate::cmd::base64_decode(answer["data"].as_str().unwrap());
        assert_eq!(answer["bytes"].as_u64().unwrap() as usize, data.len());
        data
    }

    /// The first local entry of a ZIP: its name, compression method, extra field length, and data.
    fn first_entry(zip: &[u8]) -> (String, u16, u16, Vec<u8>) {
        assert_eq!(&zip[..4], b"PK\x03\x04", "a ZIP package");
        let u16_at = |at: usize| u16::from_le_bytes([zip[at], zip[at + 1]]);
        let size = u32::from_le_bytes([zip[18], zip[19], zip[20], zip[21]]) as usize;
        let (name_len, extra) = (u16_at(26) as usize, u16_at(28));
        let name = String::from_utf8(zip[30..30 + name_len].to_vec()).unwrap();
        let start = 30 + name_len + extra as usize;
        (name, u16_at(8), extra, zip[start..start + size].to_vec())
    }

    #[test]
    fn idml_is_a_package_that_opens_again() {
        let mut s = sample();
        let idml = bytes(&mut s, json!({ "format": "idml" }));
        let (name, method, _, data) = first_entry(&idml);
        assert_eq!((name.as_str(), method), ("mimetype", 0), "the stored mimetype comes first");
        assert_eq!(data, b"application/vnd.adobe.indesign-idml-package");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(idml.clone())).unwrap();
        assert!(zip.by_name("designmap.xml").is_ok());
        let back = kition_layout_idml::import_idml(&idml).unwrap();
        assert_eq!(back.page_count(), s.doc().unwrap().doc.page_count());
    }

    #[test]
    fn epub_starts_with_its_uncompressed_mimetype() {
        let mut s = sample();
        for params in [json!({ "format": "epub" }), json!({ "format": "epub", "fixedLayout": true })] {
            let epub = bytes(&mut s, params.clone());
            let (name, method, extra, data) = first_entry(&epub);
            assert_eq!((name.as_str(), method, extra), ("mimetype", 0, 0), "{params}: stored, no extra field (OCF)");
            assert_eq!(data, b"application/epub+zip");
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(epub)).unwrap();
            let mut container = String::new();
            std::io::Read::read_to_string(&mut zip.by_name("META-INF/container.xml").unwrap(), &mut container).unwrap();
            assert!(container.contains("full-path=\"OEBPS/content.opf\""), "{container}");
            assert!(zip.by_name("OEBPS/content.opf").is_ok());
        }
    }

    #[test]
    fn every_declared_format_answers_its_file() {
        let mut s = sample();
        assert!(bytes(&mut s, json!({ "format": "pdf" })).starts_with(b"%PDF-"));
        assert!(bytes(&mut s, json!({ "format": "png" })).starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(bytes(&mut s, json!({ "format": "jpg" })).starts_with(&[0xff, 0xd8]));
        let html = String::from_utf8(bytes(&mut s, json!({ "format": "html" }))).unwrap();
        assert!(html.to_ascii_lowercase().starts_with("<!doctype html"), "{}", &html[..40.min(html.len())]);
        // Pictures of several pages answer each.
        let answer = s.execute("file.export", &json!({ "format": "png", "pages": "1-2" })).unwrap();
        assert_eq!(answer["files"].as_array().unwrap().len(), 2);
        assert_eq!(answer["format"], "png");
        // The formats are the ones kit.json declares.
        let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../../../kit.json")).unwrap();
        let declared: Vec<&str> = manifest["exports"].as_array().unwrap().iter().map(|e| e["extension"].as_str().unwrap()).collect();
        assert_eq!(declared, super::FORMATS);
    }

    #[test]
    fn without_a_path_returns_bytes_and_refuses_unknown_formats() {
        let mut s = sample();
        let answer = s.execute("file.export", &json!({ "format": "epub" })).unwrap();
        assert!(answer["data"].is_string());
        assert!(s.execute("file.export", &json!({ "format": "docx" })).unwrap_err().to_string().contains("unknown format"));
        assert!(s.execute("file.export", &json!({})).is_err());
    }

    #[test]
    fn a_parameter_of_another_format_is_refused() {
        let mut s = sample();
        for params in [
            json!({ "format": "pdf", "quality": 80 }),
            json!({ "format": "png", "tagged": true }),
            json!({ "format": "html", "pages": "1" }),
            json!({ "format": "idml", "cover": true }),
            json!({ "format": "epub", "dpi": 144 }),
        ] {
            let error = s.execute("file.export", &params).unwrap_err().to_string();
            assert!(error.contains("does not apply"), "{params}: {error}");
        }
        // The same parameters, for their own formats.
        assert!(s.execute("file.export", &json!({ "format": "jpg", "quality": 80, "dpi": 36 })).is_ok());
        assert!(s.execute("file.export", &json!({ "format": "pdf", "tagged": true, "cropMarks": true, "pages": "1" })).is_ok());
    }

    /// Two pages, each with a picture (`one.png`, `two.png`), opened where nobody has their bytes
    /// but `one.png`'s.
    fn half_there() -> Session {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 2, "facingPages": false})).unwrap();
        let png = |shade: u8| kition_layout_render::Rendered { width: 2, height: 2, pixels: vec![shade; 16] }.to_png();
        for (n, name) in ["one.png", "two.png"].into_iter().enumerate() {
            s.execute(
                "file.place",
                &json!({"base64": crate::cmd::base64_encode(&png(41 + n as u8)), "name": name, "spread": n, "x": 72, "y": 72, "width": 100}),
            )
            .unwrap();
        }
        // As the host's KDM state gives it: a reference to bytes nobody has handed over yet.
        s.edit(|d, _| {
            for asset in d.assets.values_mut().filter(|asset| asset.name == "two.png") {
                let asset = std::sync::Arc::make_mut(asset);
                asset.stored = Some(kition_layout_doc::StoredAsset { asset: format!("kition-asset:{}", "2".repeat(64)), size: 70 });
                asset.data = Default::default();
            }
            Ok(())
        })
        .unwrap();
        s
    }

    /// An export names each picture it had to leave out, in every format, once; one that shows
    /// them all says nothing.
    #[test]
    fn an_export_names_the_pictures_it_leaves_out() {
        let mut s = half_there();
        for params in [
            json!({"format": "pdf"}),
            json!({"format": "png", "pages": "1-2"}),
            json!({"format": "jpg", "pages": [2]}),
            json!({"format": "html"}),
            json!({"format": "idml"}),
            json!({"format": "epub"}),
            json!({"format": "epub", "fixedLayout": true}),
        ] {
            let answer = s.execute("file.export", &params).unwrap();
            let named: Vec<&str> =
                answer["warnings"].as_array().into_iter().flatten().filter_map(|w| w.as_str()).filter(|w| w.contains("two.png")).collect();
            assert_eq!(named.len(), 1, "{params}: {}", answer["warnings"]);
            assert!(!answer["warnings"].to_string().contains("one.png"), "{params}: {}", answer["warnings"]);
            let note = answer["note"].as_str().unwrap_or_else(|| panic!("{params}: no note"));
            assert!(note.contains("two.png"), "what an agent's export tool passes on: {note}");
        }
        for params in [json!({"format": "pdf", "pages": [1]}), json!({"format": "png", "pages": [1]})] {
            let answer = s.execute("file.export", &params).unwrap();
            assert_eq!(answer["warnings"], json!([]), "{params}: its page shows all its pictures");
            assert!(answer.get("note").is_none(), "{params}");
        }
    }

    #[test]
    fn a_picture_without_pages_is_the_selections_page() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 3, "facingPages": false})).unwrap();
        let first = s.execute("file.export", &json!({"format": "png", "dpi": 9})).unwrap();
        assert_eq!(first["files"].as_array().unwrap().len(), 1);
        assert_eq!(first["files"][0]["page"], 1, "nothing selected: the first page");
        let d = s.doc().unwrap().doc.clone();
        let (si, pi) = d.page_loc(1).unwrap();
        let b = d.spreads[si].pages[pi].bounds();
        let id = s
            .execute("frame.add", &json!({"spread": si, "frame": {"x": b.x0 + 10.0, "y": b.y0 + 10.0, "width": 40.0, "height": 40.0}}))
            .unwrap()["id"]
            .clone();
        s.execute("select.set", &json!({"ids": [id]})).unwrap();
        let second = s.execute("file.export", &json!({"format": "png", "dpi": 9})).unwrap();
        assert_eq!(second["files"][0]["page"], 2, "the selected frame's page");
    }
}
