//! Regression (cases/regressions/issue-draft-kdm-state-blobs): `kition-layout` opens a layout from its
//! KDM state (`model.open`, which `kit.json` lists) with the media its changes reference. An agent's
//! headless draft is such a KDM state (KHP A12): `model.export` answered the changes without the
//! placed images' blobs (`KdmStatePort` kept the defaults of `model_blobs_since` and
//! `model_add_blobs`), so a draft of a layout with an image lost the image, and `model.import` of
//! changes with blobs was refused. Now the KDM state opens as the same layout, ids included (KHP
//! A57), and edits apart from the file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit::KitDocument;
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use kition_layout_kit::LayoutDocument;
use serde_json::{Map, Value, json};

/// A 1x1 PNG.
const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The layout as an agent reads it (`file.inspect`), without what belongs to the session.
fn layout(kit: &mut Headless<LayoutDocument>, id: &str) -> Value {
    let mut inspected = kit.execute(id, "file.inspect", Map::new(), Origin::Agent).unwrap().result.unwrap_or_default();
    for key in ["path", "dirty", "selection", "tool", "title"] {
        inspected.as_object_mut().map(|object| object.remove(key));
    }
    inspected
}

fn graphics(layout: &Value) -> Vec<Value> {
    layout["spreads"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|spread| spread["items"].as_array().cloned().unwrap_or_default())
        .filter(|item| item.get("asset").is_some())
        .collect()
}

#[test]
fn a_layout_opens_from_its_exported_kdm_state_with_its_images() {
    let root = std::env::temp_dir().join(format!("kition-layout-kdm-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let mut poster = LayoutDocument::create("Poster.klayout", 612, 792).unwrap();
    poster.execute("file.place", json!({ "base64": PICTURE, "name": "dot.png", "x": 72, "y": 72, "width": 100 })).unwrap();
    // The spread as an agent names it (`spread:<n>`): the agent's frame.add names its spread.
    let spread = poster.agent_inspect().unwrap()["spreads"][0]["id"].clone();
    std::fs::write(root.join("Poster.klayout"), poster.save(None).unwrap()).unwrap();

    let mut kit = Headless::<LayoutDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_layout_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let file = kit.open(OpenRequest { file: &folder.file("Poster.klayout").unwrap(), read_only: false, create: None }).unwrap().id;
    kit.execute(
        &file,
        "frame.add",
        params(json!({ "spread": spread, "frame": {"x": 72, "y": 300, "width": 228, "height": 100}, "content": "text", "text": "Spring" })),
        Origin::Agent,
    )
    .unwrap();
    let before = layout(&mut kit, &file);
    assert_eq!(graphics(&before).len(), 1, "{before}");

    let exported = kit.model("model.export", json!({ "documentId": file })).unwrap();
    // Y2: the image travels as its kition-asset reference; the changes carry no bytes.
    assert!(exported["blobs"].as_str().is_none_or(str::is_empty), "the changes carry no image bytes: {exported}");
    let opened = kit
        .model("model.open", json!({ "name": "Poster.klayout", "snapshot": exported["changes"], "blobs": exported["blobs"] }))
        .unwrap_or_else(|error| panic!("model.open: {}", error.message));
    let kdm_state = opened["documentId"].as_str().unwrap().to_owned();
    assert_ne!(kdm_state, file);
    assert_eq!(layout(&mut kit, &kdm_state), before, "the KDM state is the layout, ids included");
    let again = kit.model("model.export", json!({ "documentId": kdm_state })).unwrap();
    assert_eq!(again["blobs"], exported["blobs"], "the KDM state holds the image");

    // The KDM state takes edits of its own and leaves the file's document alone.
    kit.execute(
        &kdm_state,
        "frame.add",
        params(json!({ "spread": spread, "frame": {"x": 300, "y": 500, "width": 100, "height": 100}, "content": "unassigned" })),
        Origin::Agent,
    )
    .unwrap();
    assert_eq!(layout(&mut kit, &file), before);
    assert_ne!(layout(&mut kit, &kdm_state), before);
    // What the KDM state made goes back to the file's document with its media.
    let since = kit.model("model.export", json!({ "documentId": kdm_state })).unwrap();
    kit.model("model.import", json!({ "documentId": file, "changes": since["changes"], "blobs": since["blobs"] })).unwrap();
    assert_eq!(layout(&mut kit, &file), layout(&mut kit, &kdm_state));
    let saved = kit.model("model.save", json!({ "documentId": kdm_state })).unwrap();
    assert!(saved["data"].as_str().is_some_and(|data| !data.is_empty()), "{saved}");
    let _ = std::fs::remove_dir_all(root);
}
