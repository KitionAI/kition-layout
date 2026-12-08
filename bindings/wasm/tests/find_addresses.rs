//! typed layer addresses and names resolve to identical object queries.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::json;

#[test]
fn object_find_resolves_layer_addresses_and_names() {
    let mut doc = LayoutDocument::create("Find.klayout", 612, 792).unwrap();
    let a = doc.execute("frame.add", json!({"frame":{"x": 20, "y": 20, "width": 40, "height": 40}})).unwrap()["id"].clone();
    let layer = doc.execute("layer.new", json!({"name":"Find layer"})).unwrap()["id"].clone();
    doc.execute("frame.add", json!({"frame":{"x": 80, "y": 20, "width": 40, "height": 40}})).unwrap();
    for address in [json!("Layer 1"), json!(1), json!("1")] {
        assert_eq!(doc.execute("edit.findObjects", json!({"layer":address,"select":false})).unwrap()["ids"], json!([a]), "{address}");
    }
    assert_eq!(doc.execute("edit.replaceObjects", json!({"layer":layer,"change":{"opacity":0.25}})).unwrap()["changed"], 1);
}
