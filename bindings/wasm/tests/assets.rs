//! Placed files are references to the host's assets (the kit asset standard; Y2, Y3): the layout,
//! its changes and its `.klayout` file hold `kition-asset:<sha256>` with the reference's properties,
//! never the bytes; the editor hands the engine the bytes the host keeps.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

/// A PNG no other test places (its colour is this test's own), as base64 and bytes.
fn picture(blue: u8) -> (String, Vec<u8>) {
    let picture = image::RgbaImage::from_fn(48, 32, |x, y| image::Rgba([(x * 5) as u8, (y * 7) as u8, blue, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    let bytes = out.into_inner();
    (kition_layout_engine::cmd::base64_encode(&bytes), bytes)
}

fn content(file: &[u8]) -> String {
    String::from_utf8(kition_layout_format::container::read(file).unwrap().content).unwrap()
}

fn sha(bytes: &[u8]) -> String {
    kition_layout_kdm::kition_kit::session::sha256_hex(bytes)
}

fn wanted(doc: &LayoutDocument) -> Vec<String> {
    doc.wanted_assets()
}

#[test]
fn a_placed_picture_is_a_reference_and_its_bytes_come_back_from_the_host() {
    let (base64, bytes) = picture(201);
    let reference = format!("kition-asset:{}", sha(&bytes));
    let file = {
        let mut doc = LayoutDocument::create("Assets.klayout", 612, 792).unwrap();
        doc.execute("file.place", json!({ "base64": base64, "name": "dot.png", "x": 72, "y": 72, "width": 96 })).unwrap();
        assert_eq!(doc.held_assets().unwrap(), vec![(reference.clone(), "image/png".to_owned())], "the editor keeps what the engine holds");
        assert_eq!(doc.asset_bytes_of(&reference).unwrap().unwrap(), bytes);
        assert!(wanted(&doc).is_empty());
        assert!(doc.blobs().unwrap().is_empty(), "no blob bundle travels");
        doc.save(None).unwrap()
    };
    let text = content(&file);
    assert!(text.contains(&reference), "the content refers to the picture: {text}");
    assert!(text.contains("\"mime\":\"image/png\"") && text.contains(&format!("\"size\":{}", bytes.len())), "{text}");

    // Opened where nobody holds the bytes: the engine asks for them, and nothing is missing.
    let mut doc = LayoutDocument::open("Assets.klayout", &file).unwrap();
    assert_eq!(wanted(&doc), vec![reference.clone()]);
    let codes: Vec<String> = doc.check().into_iter().map(|d| d.code).collect();
    assert!(!codes.iter().any(|c| c == "layout.missing-link"), "bytes the host keeps are not missing: {codes:?}");
    assert!(doc.add_asset(&reference, b"other bytes").is_err(), "bytes that do not hash to the reference are refused");
    assert!(!doc.dirty());
    assert!(doc.add_asset(&reference, &bytes).unwrap(), "the engine took them");
    assert!(wanted(&doc).is_empty());
    assert!(!doc.dirty(), "handing the bytes over is not an edit");
    assert_eq!(doc.save(None).unwrap(), file, "and saves the same file");
}

#[test]
fn changes_and_kdm_states_carry_no_bytes() {
    let (base64, _) = picture(202);
    let mut doc = LayoutDocument::create("Bundle.klayout", 612, 792).unwrap();
    doc.execute("file.place", json!({ "base64": base64, "name": "dot.png", "x": 72, "y": 72, "width": 96 })).unwrap();
    assert!(doc.blobs_since(&[]).unwrap().is_empty());
    let mut bundle = Vec::new();
    bundle.extend_from_slice("a".repeat(64).as_bytes());
    bundle.extend_from_slice(&5u64.to_le_bytes());
    bundle.extend_from_slice(b"bytes");
    assert!(doc.add_blobs(&bundle).is_err(), "a bundle with bytes is refused");
    assert!(doc.add_blobs(&[]).is_ok());
    let snapshot = doc.snapshot().unwrap();
    assert!(LayoutDocument::open_with_kdm_state("Bundle.klayout", &[], &snapshot, &bundle).is_err());
    let joined = LayoutDocument::open_with_kdm_state("Bundle.klayout", &[], &snapshot, &[]).unwrap();
    let assets = joined.inspect().unwrap();
    assert!(assets != Value::Null);
}

/// An IDML package opens to be read, its pictures in the engine's memory alone. The layout made of
/// it carries them: opened anywhere, by a process that never saw the package, it has them all.
#[test]
fn a_layout_made_of_an_idml_carries_its_pictures() {
    let (base64, bytes) = picture(203);
    let idml = {
        let mut doc = LayoutDocument::create("Source.klayout", 612, 792).unwrap();
        doc.execute("file.place", json!({ "base64": base64, "name": "dot.png", "x": 72, "y": 72, "width": 96 })).unwrap();
        doc.save(Some("Source.idml")).unwrap()
    };
    let made = {
        let doc = LayoutDocument::open("Source.idml", &idml).unwrap();
        doc.as_layout_file().unwrap()
    };
    // Nothing of this process holds the bytes any more: what comes back is the file's.
    let mut back = LayoutDocument::open("Source.klayout", &made).unwrap();
    assert!(wanted(&back).is_empty(), "nothing to ask the host for: {:?}", wanted(&back));
    assert_eq!(back.asset_bytes_of(&format!("kition-asset:{}", sha(&bytes))).unwrap().unwrap(), bytes);
    // Saved again, it still carries them.
    back.execute("frame.add", json!({"frame": {"x": 10, "y": 10, "width": 50, "height": 50}, "content": "unassigned"})).unwrap();
    let again = back.save(None).unwrap();
    drop(back);
    assert!(wanted(&LayoutDocument::open("Source.klayout", &again).unwrap()).is_empty());
}

/// A picture whose bytes are nowhere to be had stops the making of a self-contained layout, by its
/// name.
#[test]
fn a_layout_file_that_would_lack_a_picture_is_refused() {
    let (base64, _) = picture(204);
    let file = {
        let mut doc = LayoutDocument::create("Lacking.klayout", 612, 792).unwrap();
        doc.execute("file.place", json!({ "base64": base64, "name": "harbour.png", "x": 72, "y": 72, "width": 96 })).unwrap();
        doc.save(None).unwrap()
    };
    let doc = LayoutDocument::open("Lacking.klayout", &file).unwrap();
    assert_eq!(wanted(&doc).len(), 1);
    let error = doc.as_layout_file().unwrap_err();
    assert!(error.contains("harbour.png"), "{error}");
}

/// Pictures of several pages answer what each export says about the pictures it left out.
#[test]
fn pictures_of_several_pages_name_what_they_leave_out() {
    let (base64, _) = picture(205);
    let file = {
        let mut doc = LayoutDocument::create("Pages.klayout", 612, 792).unwrap();
        doc.execute("file.place", json!({ "base64": base64, "name": "pier.png", "x": 72, "y": 72, "width": 96 })).unwrap();
        doc.execute("layout.pages.insert", json!({ "count": 1 })).unwrap();
        doc.save(None).unwrap()
    };
    let mut doc = LayoutDocument::open("Pages.klayout", &file).unwrap();
    let answer = doc.execute("file.export", json!({ "format": "png", "pages": "1-2", "dpi": 18 })).unwrap();
    assert_eq!(answer["outputs"].as_array().unwrap().len(), 2);
    assert!(answer["warnings"].to_string().contains("pier.png"), "{answer}");
    assert!(answer["note"].as_str().unwrap().contains("pier.png"), "{answer}");
}
