//! `template.instantiate` (`KitTemplates 1.0`) on the Layout kit, checked by the SDK's template
//! conformance check (`kition_headless::template_ready`) against the backend the executable serves:
//! a `.klayout` embeds its KDM state, so a layout made from a template is a new document (TI1)
//! with none of the template author's comment threads unless the caller keeps them (TI5), and a
//! template package carries the pictures the layout places (TI3). The page's fork
//! (`LayoutDocument::fork_file`, the engine's static `forkFile`) runs the same code as headless.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::sync::Arc;

use kition_headless::FileIdentity;
use kition_headless::template_ready::{self, Template, TemplateProbe};
use kition_kit::KitDocument;
use kition_kit::template::{InstantiateFormatParams, TemplateComments};
use kition_layout::{LayoutFiles, MANIFEST};
use kition_layout_kit::LayoutDocument;
use kition_package::Object;
use serde_json::{Value, json};

/// A 1x1 PNG.
const PICTURE: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x05, 0x02, 0x00, 0x5f, 0xc8, 0xf1, 0xd2, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn run(doc: &mut LayoutDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// A layout's comments are the `Comment` objects of its KDM state; a `.klayout` keeps no past.
struct LayoutProbe;

impl TemplateProbe for LayoutProbe {
    fn comments(&self, file: &[u8], _format: &str) -> Result<usize, String> {
        template_ready::kdm_comments(&LayoutFiles, file)
    }
}

/// A flyer with a headline frame and one comment thread at a point of its page.
fn reviewed() -> Vec<u8> {
    let mut doc = LayoutDocument::create("Flyer.klayout", 612, 792).unwrap();
    run(&mut doc, "frame.add", json!({ "frame": {"x": 72, "y": 72, "width": 400, "height": 128}, "content": "text", "text": "Headline" }));
    let scene = doc.collaboration_scene().unwrap();
    let page = scene["rows"].as_array().unwrap().iter().find(|row| row["kind"] == "page").unwrap()["id"].clone();
    run(&mut doc, "comment.add", json!({ "anchor": { "page": page, "point": {"x": 80, "y": 80} }, "body": "The client's name goes here" }));
    doc.save(None).unwrap()
}

/// A letterhead with a placed picture: the file refers to its bytes by their hash.
fn letterhead() -> (Vec<u8>, String) {
    let mut doc = LayoutDocument::create("Letterhead.klayout", 612, 792).unwrap();
    let base64 = kition_layout_engine::cmd::base64_encode(&PICTURE);
    run(&mut doc, "file.place", json!({ "base64": base64, "name": "logo.png", "x": 72, "y": 72, "width": 96 }));
    let bytes = doc.save(None).unwrap();
    let hash = kition_kit::kdm::asset::sha256_hex(&PICTURE);
    let mut referred = BTreeSet::new();
    kition_package::scan_document(&bytes, &mut referred);
    assert_eq!(referred, BTreeSet::from([hash.clone()]), "the layout refers to the picture by its hash");
    (bytes, hash)
}

/// One test: the backend makes every document of this process hosted, so the page's side runs first.
#[test]
fn layouts_instantiate_from_templates_by_the_rules() {
    let reviewed = reviewed();
    let (letterhead, hash) = letterhead();

    // The page's fork and format function, as headless runs them.
    let identity = FileIdentity::Embedded(Arc::new(LayoutFiles));
    let id = |file: &[u8]| identity.identity(file).unwrap().map(|id| id.to_string());
    let forked = LayoutDocument::fork_file(&reviewed, "layout").unwrap();
    assert!(id(&forked).is_some() && id(&forked) != id(&reviewed), "the page's fork is a new document");
    assert_eq!(template_ready::kdm_comments(&LayoutFiles, &forked).unwrap(), 1, "a fork keeps the comments; instantiating decides");
    let params = |comments| InstantiateFormatParams { comments, now: "2026-12-19T09:30:00Z".into(), ..InstantiateFormatParams::default() };
    let dropped = LayoutDocument::instantiate_format(&forked, "layout", &params(TemplateComments::Drop)).unwrap();
    assert_eq!((dropped.format.as_str(), dropped.lossy.len()), ("layout", 0));
    assert_eq!(template_ready::kdm_comments(&LayoutFiles, &dropped.bytes).unwrap(), 0);
    assert_eq!(id(&dropped.bytes), id(&forked), "leaving the comments out keeps the document");
    LayoutDocument::open("New.klayout", &dropped.bytes).unwrap();
    let kept = LayoutDocument::instantiate_format(&forked, "layout", &params(TemplateComments::Keep)).unwrap();
    assert_eq!(kept.bytes, forked, "with keep the layout is the fork");

    // The conformance check, on the backend the executable serves.
    let templates = [
        Template::new("flyer.klayout", reviewed).comments(1),
        Template::new("letterhead.klayout", letterhead).objects([(hash, Object { bytes: PICTURE.to_vec(), mime: "image/png".into() })]),
    ];
    let backend = || kition_layout::backend(&kition_layout::kit().unwrap());
    if let Err(failures) = template_ready::check(MANIFEST, &templates, &LayoutProbe, backend) {
        panic!("{failures:#?}");
    }
}
