//! Command-level round trips: a realistic edit made only with commands survives saving the
//! `.klayout` file and opening it again, both as the web app saves (`file.serialize`, then
//! `file.openBytes`) and as the desktop does (`file.saveAs`, then `file.open`). The whole document
//! model is compared (id-blind), so any field the file drops fails the test.

use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"pages": 2})).unwrap();
    s
}

fn norm(s: &Session) -> Value {
    kition_layout_kdm::compare::normalize(&s.doc().unwrap().doc)
}

fn id(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

/// The first JSON pointer at which two documents differ, for a readable failure.
fn first_difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                let (u, v) = (x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null));
                if let Some(d) = first_difference(u, v, &format!("{at}/{k}")) {
                    return Some(d);
                }
            }
            None
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().find_map(|(i, (u, v))| first_difference(u, v, &format!("{at}/{i}")))
        }
        _ if a == b => None,
        _ => Some(format!("{at}: {a} != {b}")),
    }
}

/// Reading a file mints new local ids, so documents are compared in the kit's id-blind form
/// ([`kition_layout_kdm::compare::normalize`]), which renumbers every id by position and leaves out
/// only what the file does not store (the id counter, assets' disk paths, pages' view rotation).
fn assert_same(before: &Document, after: &Document, how: &str) {
    let (a, b) = (kition_layout_kdm::compare::normalize(before), kition_layout_kdm::compare::normalize(after));
    if a != b {
        panic!("{how} changed the document at {}", first_difference(&a, &b, "").unwrap_or_default());
    }
}

/// Save and reopen both ways; each reopened document must equal the edited one.
fn survives_save_and_reopen(s: &mut Session, name: &str) {
    s.doc().unwrap().doc.check().unwrap();
    let before = (*s.doc().unwrap().doc).clone();

    let r = s.execute("file.serialize", &json!({})).unwrap();
    s.execute("file.openBytes", &json!({"name": name, "base64": r["base64"]})).unwrap();
    assert_same(&before, &s.doc().unwrap().doc, "file.serialize then file.openBytes");

    let dir = std::env::temp_dir().join(format!("kition-layout-roundtrip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.klayout"));
    let path = path.to_str().unwrap();
    s.execute("file.saveAs", &json!({"path": path})).unwrap();
    s.execute("file.open", &json!({"path": path})).unwrap();
    assert_same(&before, &s.doc().unwrap().doc, "file.saveAs then file.open");
    std::fs::remove_file(path).ok();
}

#[test]
fn threaded_text_frames_survive_save_and_reopen() {
    let mut s = session();
    let a = s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 164}, "content": "text"})).unwrap();
    let story = a["story"].as_u64().unwrap();
    s.execute("text.insert", &json!({"text": "A story that runs from the first frame into the second one."})).unwrap();
    let b = s.execute("frame.add", &json!({"frame": {"x": 36, "y": 260, "width": 264, "height": 160}, "content": "text", "caret": false})).unwrap();
    s.execute("frame.thread", &json!({"from": id(&a), "to": id(&b)})).unwrap();
    s.execute("object.textFrameOptions", &json!({"ids": [id(&a)], "columns": 2, "gutter": 12})).unwrap();
    assert_eq!(s.execute("story.get", &json!({"story": story})).unwrap()["text"], "A story that runs from the first frame into the second one.");
    let d = norm(&s);
    let stories: Vec<&Value> = d["stories"].as_object().unwrap().values().collect();
    assert_eq!(stories.len(), 1, "two threaded frames share one story");
    assert_eq!(stories[0]["frames"].as_array().unwrap().len(), 2);
    survives_save_and_reopen(&mut s, "threaded-text");
}

#[test]
fn paragraph_and_character_styles_survive_save_and_reopen() {
    let mut s = session();
    let f = s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 364, "height": 264}, "content": "text"})).unwrap();
    let story = f["story"].as_u64().unwrap();
    s.execute("text.insert", &json!({"text": "Heading\nBody text with emphasis"})).unwrap();
    s.execute("style.paragraph.add", &json!({"name": "Head", "chars": {"fontSize": 24}})).unwrap();
    s.execute("text.select", &json!({"story": story, "anchor": 0, "focus": 7})).unwrap();
    s.execute("style.paragraph.apply", &json!({"name": "Head"})).unwrap();
    s.execute("style.character.add", &json!({"name": "Emphasis", "chars": {"fontStyle": "Italic"}})).unwrap();
    s.execute("text.select", &json!({"story": story, "anchor": 23, "focus": 31})).unwrap();
    s.execute("style.character.apply", &json!({"name": "Emphasis"})).unwrap();
    s.execute("text.para", &json!({"attrs": {"listType": "numbers", "listName": "Steps"}})).unwrap();
    let d = norm(&s);
    let story = d["stories"].as_object().unwrap().values().next().unwrap().clone();
    assert_eq!(story["paras"][0]["style"], "Head");
    assert_eq!(story["paras"][1]["para"]["listType"], "numbers");
    assert_eq!(story["chars"][1], json!({"len": 8, "style": "Emphasis"}));
    assert!(d["styles"]["character"].as_array().unwrap().iter().any(|c| c["name"] == "Emphasis" && c["chars"]["fontStyle"] == "Italic"));
    survives_save_and_reopen(&mut s, "text-styles");
}

#[test]
fn paths_fills_strokes_and_effects_survive_save_and_reopen() {
    let mut s = session();
    s.execute("swatch.add", &json!({"name": "Brand Teal", "color": "#108080"})).unwrap();
    let shape = s
        .execute(
            "path.add",
            &json!({"anchors": [{"p": [100, 100]}, {"p": [300, 100], "in": [260, 60], "out": [340, 140]}, {"p": [200, 300]}], "closed": true}),
        )
        .unwrap();
    let frame = s.execute("frame.add", &json!({"frame": {"x": 320, "y": 320, "width": 160, "height": 160}, "content": "graphic"})).unwrap();
    s.execute("object.fill", &json!({"ids": [id(&shape)], "swatch": "Brand Teal"})).unwrap();
    s.execute("object.stroke", &json!({"ids": [id(&shape)], "width": 4, "swatch": "[Black]"})).unwrap();
    s.execute("object.opacity", &json!({"ids": [id(&frame)], "opacity": 0.5})).unwrap();
    s.execute("object.dropShadow", &json!({"on": true, "angle": 45, "ids": [id(&frame)]})).unwrap();
    s.execute("select.set", &json!({"ids": [id(&frame)]})).unwrap();
    s.execute("object.gradient", &json!({"from": [320, 400], "to": [480, 400]})).unwrap();
    let d = norm(&s);
    let (path, framed) = (&d["spreads"][0]["items"][0], &d["spreads"][0]["items"][1]);
    assert_eq!(path["shape"], "path");
    assert_eq!(path["path"]["subpaths"][0]["anchors"][1]["out"], json!([340, 140]));
    assert_eq!((path["fill"]["swatch"].clone(), path["stroke"]["width"].clone()), (json!("Brand Teal"), json!(4)));
    assert_eq!((framed["opacity"].clone(), framed["effects"]["dropShadow"]["on"].clone()), (json!(0.5), json!(true)));
    survives_save_and_reopen(&mut s, "paths-and-effects");
}

#[test]
fn layers_groups_and_transforms_survive_save_and_reopen() {
    let mut s = session();
    s.execute("layer.new", &json!({"name": "Art"})).unwrap();
    let a = s.execute("frame.add", &json!({"frame": {"x": 100, "y": 100, "width": 100, "height": 100}})).unwrap();
    let b = s.execute("frame.add", &json!({"frame": {"x": 220, "y": 100, "width": 100, "height": 100}})).unwrap();
    let g = s.execute("arrange.group", &json!({"ids": [id(&a), id(&b)]})).unwrap();
    let g = g["id"].as_u64().or_else(|| g["group"].as_u64()).unwrap_or_else(|| panic!("arrange.group answered {g}"));
    s.execute("transform.rotate", &json!({"angle": 10, "ids": [g]})).unwrap();
    s.execute("select.set", &json!({"ids": [g]})).unwrap();
    s.execute("transform.move", &json!({"dx": 24, "dy": 12})).unwrap();
    s.execute("object.arrange", &json!({"to": "back"})).unwrap();
    let layers = s.execute("file.inspect", &json!({})).unwrap()["layers"].clone();
    let art = layers.as_array().unwrap().iter().find(|l| l["name"] == "Art").unwrap()["id"].clone();
    s.execute("layer.set", &json!({"id": art, "locked": true})).unwrap();
    let d = norm(&s);
    assert!(d["layers"].as_array().unwrap().iter().any(|l| l["name"] == "Art" && l["locked"] == true));
    let group = &d["spreads"][0]["items"][0];
    assert_eq!(group["content"]["items"].as_array().unwrap().len(), 2, "the group is sent to the back with both frames");
    assert_ne!(group["xf"], json!({"a": 1, "b": 0, "c": 0, "d": 1, "e": 0, "f": 0}), "rotated and moved");
    survives_save_and_reopen(&mut s, "layers-groups-transforms");
}

#[test]
fn pages_guides_and_backgrounds_survive_save_and_reopen() {
    let mut s = session();
    s.execute("layout.pages.insert", &json!({"count": 2})).unwrap();
    s.execute("guide.add", &json!({"orientation": "vertical", "position": 200, "page": 0})).unwrap();
    s.execute("layout.addGuides", &json!({"spread": 0, "columns": 3, "rows": 2, "rowGutter": 0.0})).unwrap();
    s.execute("page.background", &json!({"color": "#f8f5e8"})).unwrap();
    assert_eq!(s.doc().unwrap().doc.page_count(), 4);
    let d = norm(&s);
    assert!(d["spreads"][0]["pages"][0]["guides"].as_array().unwrap().len() > 1, "the added guide and the grid's");
    let parent_items = d["parents"].as_array().unwrap().iter().flat_map(|p| p["items"].as_array().unwrap().clone()).collect::<Vec<_>>();
    assert!(parent_items.iter().any(|it| it["label"] == "kition.background" && it["locked"] == true));
    survives_save_and_reopen(&mut s, "pages-and-guides");
}

#[test]
fn tables_survive_save_and_reopen() {
    let mut s = session();
    s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 464, "height": 364}, "content": "text"})).unwrap();
    s.execute("table.insert", &json!({"rows": 3, "columns": 3, "headerRows": 1})).unwrap();
    for (row, text) in ["Name", "Alpha", "Beta"].iter().enumerate() {
        s.execute("table.setCell", &json!({"row": row, "column": 0, "text": text})).unwrap();
    }
    s.execute("table.setCell", &json!({"row": 1, "column": 1, "text": "12"})).unwrap();
    s.execute("table.merge", &json!({"rows": [2, 2], "columns": [1, 2]})).unwrap();
    let d = norm(&s);
    let story = d["stories"].as_object().unwrap().values().find(|st| st.get("tables").is_some()).unwrap().clone();
    let table = story["tables"].as_object().unwrap().values().next().unwrap().clone();
    let cells = table["cells"].as_array().unwrap();
    let texts: Vec<&str> = cells.iter().map(|c| c["text"]["text"].as_str().unwrap()).collect();
    assert!(["Name", "Alpha", "Beta", "12"].iter().all(|t| texts.contains(t)), "{texts:?}");
    assert!(cells.iter().any(|c| c["columnSpan"] == 2), "the merged cell");
    survives_save_and_reopen(&mut s, "tables");
}

/// An object of the open document.
fn item(s: &Session, id: u64) -> doc::Item {
    s.doc().unwrap().doc.item(doc::ItemId(id)).unwrap().clone()
}

/// The ids of the first spread's top-level objects, back to front.
fn stack(s: &Session) -> Vec<u64> {
    s.doc().unwrap().doc.spreads[0].items.iter().map(|i| i.id.0).collect()
}

/// A new graphic frame (spread coordinates): its id.
fn frame(s: &mut Session, x: f64, y: f64, width: f64, height: f64) -> u64 {
    id(&s.execute("frame.add", &json!({"frame": {"x": x, "y": y, "width": width, "height": height}})).unwrap())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn stacking_order_and_groups_survive_save_and_reopen() {
    let mut s = session();
    let [a, b, c, d] = [100.0, 200.0, 300.0, 400.0].map(|x| frame(&mut s, x, 100.0, 80.0, 80.0));
    assert_eq!(stack(&s), [a, b, c, d]);
    for (target, command, order) in [
        (a, "arrange.bringToFront", [b, c, d, a]),
        (d, "arrange.sendToBack", [d, b, c, a]),
        (b, "arrange.bringForward", [d, c, b, a]),
        (a, "arrange.sendBackward", [d, c, a, b]),
    ] {
        s.execute("select.set", &json!({"ids": [target]})).unwrap();
        s.execute(command, &json!({})).unwrap();
        assert_eq!(stack(&s), order, "{command}");
    }
    s.execute("object.arrange", &json!({"to": "front", "ids": [c]})).unwrap();
    assert_eq!(stack(&s), [d, a, b, c]);
    let g = id(&s.execute("arrange.group", &json!({"ids": [a, b]})).unwrap());
    assert_eq!(stack(&s), [d, g, c]);
    let doc::Content::Group { items } = item(&s, g).content else { panic!("a group") };
    assert_eq!(items.iter().map(|i| i.id.0).collect::<Vec<_>>(), [a, b]);
    // A second group, moved and taken apart again: its objects keep the move.
    let h = id(&s.execute("arrange.group", &json!({"ids": [c, d]})).unwrap());
    s.execute("transform.move", &json!({"ids": [h], "dx": 0, "dy": 120})).unwrap();
    s.execute("arrange.ungroup", &json!({"ids": [h]})).unwrap();
    assert_eq!(stack(&s), [g, d, c]);
    assert!(near(item(&s, c).bounds().y0, 220.0) && near(item(&s, d).bounds().y0, 220.0));
    survives_save_and_reopen(&mut s, "stacking-and-groups");
}

#[test]
fn locks_visibility_alignment_and_object_layers_survive_save_and_reopen() {
    let mut s = session();
    let a = frame(&mut s, 100.0, 100.0, 80.0, 80.0);
    let b = frame(&mut s, 200.0, 140.0, 40.0, 60.0);
    let c = frame(&mut s, 300.0, 120.0, 100.0, 40.0);
    s.execute("object.align", &json!({"ids": [a, b, c], "edge": "top"})).unwrap();
    assert!([a, b, c].iter().all(|i| near(item(&s, *i).bounds().y0, 100.0)));
    s.execute("object.distribute", &json!({"ids": [a, b, c], "axis": "horizontal", "by": "spacing"})).unwrap();
    assert!(near(item(&s, b).bounds().x0, 220.0), "two equal gaps of 40 pt");
    s.execute("object.lock", &json!({"ids": [a, c]})).unwrap();
    assert!(item(&s, a).locked && item(&s, c).locked);
    s.execute("object.unlockAll", &json!({})).unwrap();
    assert!(!item(&s, a).locked && !item(&s, c).locked);
    s.execute("object.lock", &json!({"ids": [c]})).unwrap();
    s.execute("object.hide", &json!({"ids": [a, b]})).unwrap();
    assert!(item(&s, a).hidden && item(&s, b).hidden);
    s.execute("object.showAll", &json!({})).unwrap();
    assert!(!item(&s, a).hidden && !item(&s, b).hidden);
    s.execute("object.hide", &json!({"ids": [b]})).unwrap();
    let front = id(&s.execute("layer.new", &json!({"name": "Front"})).unwrap());
    s.execute("object.setLayer", &json!({"layer": front, "ids": [a]})).unwrap();
    let (ia, ib, ic) = (item(&s, a), item(&s, b), item(&s, c));
    assert_eq!(ia.layer.0, front);
    assert!(!ia.locked && !ia.hidden, "unlocked and shown again");
    assert!(ib.hidden && !ib.locked && ic.locked && !ic.hidden);
    survives_save_and_reopen(&mut s, "locks-and-layers");
}

#[test]
fn path_anchor_edits_survive_save_and_reopen() {
    let mut s = session();
    // The Pen: an open path continued at both ends, one anchor dragged, then closed.
    let p = id(&s.execute("path.add", &json!({"anchors": [{"p": [100, 100]}, {"p": [200, 100]}]})).unwrap());
    assert_eq!(item(&s, p).shape, doc::Shape::GraphicLine);
    s.execute("path.appendAnchor", &json!({"id": p, "anchor": {"p": [300, 150]}})).unwrap();
    s.execute("path.appendAnchor", &json!({"id": p, "at": "start", "anchor": {"p": [50, 150]}})).unwrap();
    s.execute("path.moveAnchors", &json!({"id": p, "anchors": [[0, 3]], "dx": 0, "dy": 50})).unwrap();
    s.execute("path.close", &json!({"id": p})).unwrap();
    let it = item(&s, p);
    let points: Vec<(f64, f64)> = it.path.subpaths[0].anchors.iter().map(|a| (a.p.x, a.p.y)).collect();
    assert_eq!(points, [(50.0, 150.0), (100.0, 100.0), (200.0, 100.0), (300.0, 200.0)]);
    assert!(it.path.subpaths[0].closed && it.shape == doc::Shape::Path);
    // Scissors: a line cut in two.
    let line = id(&s.execute("line.add", &json!({"a": [100, 400], "b": [300, 400]})).unwrap());
    s.execute("select.set", &json!({"ids": [line]})).unwrap();
    let halves = s.execute("path.split", &json!({"id": line, "at": [200, 401]})).unwrap()["ids"].clone();
    let halves: Vec<u64> = halves.as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
    assert_eq!(halves.len(), 2);
    assert!(halves.iter().all(|h| (item(&s, *h).bounds().width() - 100.0).abs() < 0.5));
    // Add an anchor point, drag handles out of it, delete another.
    let rect = frame(&mut s, 100.0, 500.0, 100.0, 100.0);
    let added = s.execute("path.addAnchor", &json!({"id": rect, "at": [150, 501]})).unwrap()["anchor"].as_u64().unwrap() as usize;
    assert_eq!(item(&s, rect).path.subpaths[0].anchors.len(), 5);
    s.execute("path.convertAnchor", &json!({"id": rect, "subpath": 0, "anchor": added, "to": [170, 490]})).unwrap();
    let (gone, smooth) = if added > 0 { (0, added - 1) } else { (4, 0) };
    s.execute("path.deleteAnchor", &json!({"id": rect, "subpath": 0, "anchor": gone})).unwrap();
    let anchors = item(&s, rect).path.subpaths[0].anchors.clone();
    assert_eq!(anchors.len(), 4);
    assert_eq!(anchors[smooth].kind, kition_layout_geom::AnchorKind::Smooth);
    // Smooth, then Erase a stretch of a zigzag.
    let zigzag: Vec<Value> = (0..=20).map(|i| json!({"p": [100.0 + i as f64 * 20.0, if i % 2 == 0 { 650.0 } else { 656.0 }]})).collect();
    let z = id(&s.execute("path.add", &json!({ "anchors": zigzag })).unwrap());
    let drag: Vec<Value> = (0..=12).map(|i| json!([150.0 + i as f64 * 20.0, 653.0])).collect();
    s.execute("path.smooth", &json!({"id": z, "points": drag})).unwrap();
    assert!(item(&s, z).path.anchor_count() < 21, "fewer, smoother anchors");
    let drag: Vec<Value> = (0..=5).map(|i| json!([200.0 + i as f64 * 20.0, 653.0])).collect();
    assert_eq!(s.execute("path.erase", &json!({"id": z, "points": drag})).unwrap()["subpaths"], 2);
    assert_eq!(item(&s, z).path.subpaths.len(), 2, "a gap in the middle");
    survives_save_and_reopen(&mut s, "path-anchors");
}

#[test]
fn compound_paths_pathfinder_corners_and_shapes_survive_save_and_reopen() {
    let mut s = session();
    let gone = |s: &Session, id: u64| s.doc().unwrap().doc.item(doc::ItemId(id)).is_none();
    // A ring: the inner square becomes a hole in the outer one.
    let ring = frame(&mut s, 100.0, 100.0, 200.0, 200.0);
    let hole = frame(&mut s, 150.0, 150.0, 100.0, 100.0);
    s.execute("object.fill", &json!({"ids": [ring], "swatch": "[Black]"})).unwrap();
    assert_eq!(id(&s.execute("object.makeCompoundPath", &json!({"ids": [ring, hole]})).unwrap()), ring);
    assert!(item(&s, ring).path.subpaths.len() == 2 && gone(&s, hole));
    // Another compound path, released again into one object per subpath.
    let outer = frame(&mut s, 400.0, 100.0, 100.0, 100.0);
    let inner = frame(&mut s, 420.0, 120.0, 40.0, 40.0);
    s.execute("object.makeCompoundPath", &json!({"ids": [outer, inner]})).unwrap();
    let parts = s.execute("object.releaseCompoundPath", &json!({"ids": [outer]})).unwrap()["ids"].clone();
    let parts: Vec<u64> = parts.as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|p| item(&s, *p).path.subpaths.len() == 1));
    // Pathfinder: the ellipse in front is cut out of the square behind.
    let back = frame(&mut s, 100.0, 400.0, 200.0, 200.0);
    let front = id(&s.execute("frame.add", &json!({"frame": {"x": 200, "y": 400, "width": 200, "height": 200}, "shape": "ellipse"})).unwrap());
    assert_eq!(id(&s.execute("object.pathfinder", &json!({"op": "subtract", "ids": [back, front]})).unwrap()), back);
    let b = item(&s, back).bounds();
    assert!((b.x0 - 100.0).abs() < 0.5 && (b.x1 - 300.0).abs() < 0.5 && gone(&s, front), "{b:?}");
    // Corner options and Convert Shape.
    let rounded = frame(&mut s, 400.0, 400.0, 100.0, 100.0);
    s.execute("object.cornerOptions", &json!({"ids": [rounded], "shape": "rounded", "size": 12})).unwrap();
    use kition_layout_geom::corners::{CornerOptions, CornerShape};
    assert_eq!(item(&s, rounded).corners, CornerOptions::uniform(CornerShape::Rounded, 12.0));
    for (k, (to, shape)) in
        [("ellipse", doc::Shape::Oval), ("triangle", doc::Shape::Polygon), ("orthogonalLine", doc::Shape::GraphicLine)].into_iter().enumerate()
    {
        let f = frame(&mut s, 100.0 + 150.0 * k as f64, 650.0, 100.0, 60.0);
        s.execute("object.convertShape", &json!({"to": to, "ids": [f]})).unwrap();
        assert_eq!(item(&s, f).shape, shape, "{to}");
    }
    survives_save_and_reopen(&mut s, "compound-and-shapes");
}

#[test]
fn stroke_styles_survive_save_and_reopen() {
    let mut s = session();
    s.execute(
        "strokeStyle.new",
        &json!({"name": "Rails", "kind": "stripes", "bands": [{"start": 0, "width": 0.25}, {"start": 0.75, "width": 0.25}]}),
    )
    .unwrap();
    s.execute("strokeStyle.new", &json!({"name": "Long Dash", "kind": "dash", "pattern": [12, 4]})).unwrap();
    s.execute("strokeStyle.new", &json!({"name": "Dots", "kind": "dot"})).unwrap();
    s.execute("strokeStyle.delete", &json!({"name": "Dots"})).unwrap();
    let f = frame(&mut s, 100.0, 100.0, 200.0, 200.0);
    s.execute("object.stroke", &json!({"ids": [f], "width": 20, "swatch": "[Black]", "type": {"kind": "style", "name": "Rails"}})).unwrap();
    assert_eq!(item(&s, f).stroke.kind, doc::StrokeType::Style { name: "Rails".into() });
    let styles = s.execute("strokeStyle.list", &json!({})).unwrap();
    let names: Vec<&str> = styles.as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Rails") && names.contains(&"Long Dash") && !names.contains(&"Dots"), "{names:?}");
    survives_save_and_reopen(&mut s, "stroke-styles");
    assert_eq!(s.execute("strokeStyle.list", &json!({})).unwrap(), styles, "the list reads the same after reopening");
}

#[test]
fn clipping_paths_survive_save_and_reopen() {
    let mut s = session();
    // A 40 × 40 picture made here: an opaque disc on transparency.
    let mut pixels = vec![0u8; 40 * 40 * 4];
    for y in 0..40 {
        for x in 0..40 {
            if (x as f64 + 0.5 - 20.0).hypot(y as f64 + 0.5 - 20.0) < 15.0 {
                pixels[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4].copy_from_slice(&[200, 0, 0, 255]);
            }
        }
    }
    let png = kition_layout_render::Rendered { width: 40, height: 40, pixels }.to_png();
    let f = frame(&mut s, 100.0, 100.0, 40.0, 40.0);
    s.execute("file.place", &json!({"base64": cmd::base64_encode(&png), "name": "disc.png", "id": f})).unwrap();
    s.execute("object.clippingPath", &json!({"ids": [f], "tolerance": 0.5})).unwrap();
    let it = item(&s, f);
    let b = it.bounds();
    assert_eq!(it.shape, doc::Shape::Path);
    assert!((b.x0 - 105.0).abs() < 1.5 && (b.x1 - 135.0).abs() < 1.5, "the frame follows the disc: {b:?}");
    survives_save_and_reopen(&mut s, "clipping-path");
}

#[test]
fn object_names_labels_flags_and_captions_survive_save_and_reopen() {
    let mut s = session();
    let a = frame(&mut s, 72.0, 72.0, 200.0, 100.0);
    let b = frame(&mut s, 300.0, 72.0, 100.0, 100.0);
    let c = frame(&mut s, 72.0, 300.0, 100.0, 100.0);
    let d = frame(&mut s, 300.0, 300.0, 100.0, 100.0);
    s.execute("object.rename", &json!({"id": a, "name": "Harbour photo"})).unwrap();
    s.execute("object.label", &json!({"label": "fig", "ids": [a, b]})).unwrap();
    s.execute("object.altText", &json!({"text": "Harbour at dawn", "ids": [a]})).unwrap();
    s.execute(
        "object.exportOptions",
        &json!({"ids": [b], "artifact": true, "rasterize": true, "align": "center", "pageBreakBefore": true, "altText": "A rule"}),
    )
    .unwrap();
    s.execute("object.setFlags", &json!({"ids": [c], "hidden": true, "locked": true})).unwrap();
    s.execute("object.fill", &json!({"ids": [a], "swatch": "[Black]"})).unwrap();
    s.execute("object.opacity", &json!({"ids": [a], "opacity": 0.5})).unwrap();
    s.execute("object.attributes", &json!({"ids": [a], "overprintFill": true, "nonprinting": true})).unwrap();
    s.execute("object.matchAttributes", &json!({"from": a, "ids": [d]})).unwrap();
    let caption = s.execute("object.caption", &json!({"ids": [a], "text": "{label}: {altText}", "offset": 6})).unwrap()["ids"][0].as_u64().unwrap();
    let live =
        s.execute("object.caption", &json!({"ids": [b], "text": "{label}", "position": "right", "live": true})).unwrap()["ids"][0].as_u64().unwrap();
    let qr = id(&s
        .execute("object.qrCode", &json!({"content": "https://example.com", "frame": {"x": 72, "y": 500, "width": 144, "height": 144}}))
        .unwrap());
    assert_eq!(s.execute("object.findByLabel", &json!({"label": "fig"})).unwrap()["ids"], json!([a, b]));
    let (ia, ib, ic, id_) = (item(&s, a), item(&s, b), item(&s, c), item(&s, d));
    assert_eq!((ia.name.as_str(), ia.label.as_str(), ia.alt_text.as_str()), ("Harbour photo", "fig", "Harbour at dawn"));
    assert!(ia.fill.overprint && ia.nonprinting);
    let e = &ib.export_options;
    assert_eq!((e.artifact, e.rasterize, e.align.as_str(), e.page_break_before, ib.alt_text.as_str()), (true, true, "center", true, "A rule"));
    assert!(ic.hidden && ic.locked);
    assert_eq!((id_.fill.swatch.as_str(), id_.opacity), ("[Black]", 0.5), "the attributes of the first frame");
    let text = |s: &Session, f: u64| {
        let story = item(s, f).text_frame().unwrap().story;
        s.doc().unwrap().doc.stories[&story].text.clone()
    };
    assert_eq!(text(&s, caption), "fig: Harbour at dawn");
    assert_eq!(text(&s, live), "fig");
    assert!(item(&s, live).live_caption.is_some());
    let code = item(&s, qr);
    assert!(code.alt_text.contains("example.com") && code.path.subpaths.len() > 20);
    survives_save_and_reopen(&mut s, "names-labels-captions");
    // Find by Script Label finds the same objects after reopening (under new ids).
    let found = s.execute("object.findByLabel", &json!({"label": "fig"})).unwrap()["ids"].clone();
    let names: Vec<String> = found.as_array().unwrap().iter().map(|i| item(&s, i.as_u64().unwrap()).name).collect();
    assert_eq!(names, ["Harbour photo", ""]);
}

#[test]
fn text_frame_options_wrap_and_content_survive_save_and_reopen() {
    let mut s = session();
    let r = s
        .execute(
            "frame.add",
            &json!({"frame": {"x": 36, "y": 36, "width": 364, "height": 264}, "content": "text", "text": "Columns of text", "caret": false}),
        )
        .unwrap();
    let (t, story) = (id(&r), r["story"].as_u64().unwrap());
    s.execute(
        "object.textFrameOptions",
        &json!({"ids": [t], "columns": 2, "gutter": 18, "inset": 6, "verticalJustification": "center", "columnRule": true, "columnRuleStrokeWidth": 1}),
    )
    .unwrap();
    s.execute("object.primaryTextFrame", &json!({"ids": [t], "on": true})).unwrap();
    let pic = frame(&mut s, 120.0, 120.0, 100.0, 100.0);
    s.execute("object.textWrap", &json!({"ids": [pic], "mode": "boundingBox", "offset": {"top": 4, "left": 8, "bottom": 4, "right": 8}})).unwrap();
    let empty = frame(&mut s, 36.0, 400.0, 200.0, 100.0);
    s.execute("object.content", &json!({"kind": "text", "ids": [empty]})).unwrap();
    let o = item(&s, t).text_frame().unwrap().options.clone();
    assert_eq!((o.columns, o.gutter, o.inset, o.vertical_justification), (2, 18.0, [6.0; 4], doc::VerticalJustification::Center));
    assert!(o.column_rule && near(o.column_rule_stroke_width, 1.0));
    assert_eq!(s.doc().unwrap().doc.settings.primary_story, Some(doc::StoryId(story)));
    let wrap = item(&s, pic).wrap;
    assert_eq!((wrap.mode, wrap.offsets), (doc::WrapMode::BoundingBox, [4.0, 8.0, 4.0, 8.0]));
    assert!(item(&s, empty).is_text_frame());
    survives_save_and_reopen(&mut s, "text-frame-options");
}

/// A one-page PDF (100 × 100 pt) with two layers, "Blue" and "Red".
fn two_layer_pdf() -> Vec<u8> {
    let content = "/OC /a BDC 0 0 1 rg 0 0 50 100 re f EMC /OC /b BDC 1 0 0 rg 50 0 50 100 re f EMC";
    let objs = [
        "<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[5 0 R 6 0 R]/D<</Order[5 0 R 6 0 R]>>>>>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Resources<</Properties<</a 5 0 R/b 6 0 R>>>>/Contents 4 0 R>>".to_string(),
        format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()),
        "<</Type/OCG/Name(Blue)>>".to_string(),
        "<</Type/OCG/Name(Red)>>".to_string(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    let mut t = format!("xref\n0 {}\n0000000000 65535 f\r\n", objs.len() + 1);
    for o in offsets {
        t.push_str(&format!("{o:010} 00000 n\r\n"));
    }
    t.push_str(&format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1));
    out.extend_from_slice(t.as_bytes());
    out
}

#[test]
fn graphic_fitting_and_pdf_layers_survive_save_and_reopen() {
    let mut s = session();
    // A 200 × 100 picture made here, placed into two square frames.
    let png = kition_layout_render::Rendered { width: 200, height: 100, pixels: [255u8, 0, 0, 255].repeat(200 * 100) }.to_png();
    let base64 = cmd::base64_encode(&png);
    let fitted = frame(&mut s, 100.0, 100.0, 100.0, 100.0);
    let options = frame(&mut s, 300.0, 100.0, 100.0, 100.0);
    for f in [fitted, options] {
        s.execute("file.place", &json!({"base64": base64, "name": "pic.png", "id": f})).unwrap();
    }
    s.execute("object.fit", &json!({"mode": "fitProportionally", "ids": [fitted]})).unwrap();
    s.execute("object.fittingOptions", &json!({"ids": [options], "autoFit": true, "fitting": "fillProportionally", "align": 0})).unwrap();
    // The graphic's box on the spread, and the graphic.
    let graphic = |s: &Session, f: u64| {
        let it = item(s, f);
        let doc::Content::Graphic(g) = it.content.clone() else { panic!("a graphic frame") };
        ((it.xf * g.xf).transform_rect_bbox(kition_layout_geom::Rect::new(0.0, 0.0, g.size.0, g.size.1)), g)
    };
    let (b, _) = graphic(&s, fitted);
    assert!(near(b.width(), 100.0) && near(b.height(), 50.0), "fitted inside the frame: {b:?}");
    let (b, g) = graphic(&s, options);
    assert_eq!((g.auto_fit, g.fit_align), (doc::Fitting::FillProportionally, 0));
    assert!(near(b.x0, 300.0) && near(b.y0, 100.0) && near(b.height(), 100.0), "fills the frame from its top-left corner: {b:?}");
    // A placed PDF with one of its two layers hidden.
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let art = id(&s
        .execute("file.place", &json!({"base64": cmd::base64_encode(&two_layer_pdf()), "name": "art.pdf", "x": 100, "y": 300, "width": 100}))
        .unwrap());
    s.execute("object.label", &json!({"ids": [art], "label": "art"})).unwrap();
    s.execute("select.set", &json!({"ids": [art]})).unwrap();
    assert_eq!(s.execute("object.pdfLayers", &json!({})).unwrap().as_array().unwrap().len(), 2);
    s.execute("object.layerOptions", &json!({"ids": [art], "hidden": ["Red"]})).unwrap();
    assert_eq!(item(&s, art).pdf_hidden_layers, ["Red"]);
    let layers = s.execute("object.pdfLayers", &json!({"id": art})).unwrap();
    assert_eq!((layers[0]["name"].clone(), layers[0]["hidden"].clone(), layers[1]["hidden"].clone()), (json!("Blue"), json!(false), json!(true)));
    survives_save_and_reopen(&mut s, "fitting-and-pdf-layers");
    // The PDF's layers read the same after reopening.
    let art = s.execute("object.findByLabel", &json!({"label": "art"})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": [art]})).unwrap();
    assert_eq!(s.execute("object.pdfLayers", &json!({"id": art})).unwrap(), layers);
}

#[test]
fn fills_strokes_colors_and_gradients_survive_save_and_reopen() {
    let mut s = session();
    s.execute("swatch.add", &json!({"name": "Brand Teal", "color": "#108080"})).unwrap();
    let a = frame(&mut s, 100.0, 100.0, 200.0, 100.0);
    s.execute("object.fill", &json!({"ids": [a], "swatch": "Brand Teal", "tint": 0.5})).unwrap();
    s.execute(
        "object.stroke",
        &json!({"ids": [a], "swatch": "[Black]", "width": 4, "align": "inside", "type": {"kind": "dashed", "pattern": [6, 3]}, "cap": "round", "join": "bevel", "end": "triangle"}),
    )
    .unwrap();
    let it = item(&s, a);
    assert_eq!((it.fill.swatch.as_str(), it.fill.tint), ("Brand Teal", 0.5));
    let st = &it.stroke;
    assert_eq!(
        (st.swatch.as_str(), st.width, st.align, st.cap, st.join, st.end),
        ("[Black]", 4.0, doc::StrokeAlign::Inside, doc::Cap::Round, doc::Join::Bevel, doc::Arrowhead::Triangle)
    );
    assert_eq!(st.kind, doc::StrokeType::Dashed { pattern: vec![6.0, 3.0] });
    // Unnamed colours on a fill and a stroke.
    let b = frame(&mut s, 350.0, 100.0, 100.0, 100.0);
    let fill = s.execute("object.color", &json!({"ids": [b], "color": "#ff8000"})).unwrap()["swatch"].clone();
    let stroke = s.execute("object.color", &json!({"ids": [b], "color": [0, 0, 255], "target": "stroke"})).unwrap()["swatch"].clone();
    let it = item(&s, b);
    assert_eq!((json!(it.fill.swatch), json!(it.stroke.swatch)), (fill, stroke));
    // A gradient with its own stops, dragged across the frame.
    let c = frame(&mut s, 100.0, 300.0, 200.0, 100.0);
    s.execute("select.set", &json!({"ids": [c]})).unwrap();
    let r = s.execute("object.gradient", &json!({"stops": [{"location": 0, "color": "#ff0000"}, {"location": 1, "color": "#0000ff"}]})).unwrap();
    assert_eq!((r["kind"].clone(), r["stops"][1]["color"].clone()), (json!("linear"), json!("#0000ff")));
    s.execute("object.gradient", &json!({"from": [100, 350], "to": [300, 350]})).unwrap();
    assert_eq!(item(&s, c).fill.gradient_vector, Some([100.0, 350.0, 300.0, 350.0]));
    survives_save_and_reopen(&mut s, "fills-strokes-gradients");
}

#[test]
fn transparency_effects_survive_save_and_reopen() {
    let mut s = session();
    let [a, b, c] = [100.0, 250.0, 400.0].map(|x| frame(&mut s, x, 100.0, 100.0, 100.0));
    let [d, e, f] = [100.0, 250.0, 400.0].map(|x| frame(&mut s, x, 250.0, 100.0, 100.0));
    let [g, h] = [100.0, 250.0].map(|x| frame(&mut s, x, 400.0, 100.0, 100.0));
    s.execute("object.globalLight", &json!({"angle": 30})).unwrap();
    s.execute("object.opacity", &json!({"ids": [a], "opacity": 0.5, "blend": "multiply"})).unwrap();
    s.execute("object.dropShadow", &json!({"ids": [a], "on": true, "distance": 5, "size": 4, "opacity": 0.5, "globalLight": true})).unwrap();
    s.execute("object.innerShadow", &json!({"ids": [a], "on": true, "distance": 3, "size": 6, "angle": 45})).unwrap();
    s.execute("object.outerGlow", &json!({"ids": [b], "on": true, "size": 9, "opacity": 0.5})).unwrap();
    s.execute("object.innerGlow", &json!({"ids": [b], "on": true, "size": 5, "center": true})).unwrap();
    s.execute("object.bevel", &json!({"ids": [c], "on": true, "size": 6, "angle": 60})).unwrap();
    s.execute("object.satin", &json!({"ids": [c], "on": true, "distance": 10, "size": 12, "invert": true})).unwrap();
    s.execute("object.directionalFeather", &json!({"ids": [d], "on": true, "widths": {"top": 4, "left": 8, "bottom": 0, "right": 2}})).unwrap();
    s.execute("object.feather", &json!({"ids": [e], "width": 6})).unwrap();
    s.execute("object.gradientFeather", &json!({"ids": [f], "from": [400, 300], "to": [500, 300]})).unwrap();
    let group = id(&s.execute("arrange.group", &json!({"ids": [g, h]})).unwrap());
    s.execute("object.transparencyGroup", &json!({"ids": [group], "isolate": true, "knockout": true})).unwrap();
    assert_eq!(s.doc().unwrap().doc.settings.global_light, doc::stored::clockwise::flip(30.0));
    let ia = item(&s, a);
    assert_eq!((ia.opacity, ia.blend), (0.5, kition_layout_color::BlendMode::Multiply));
    let (shadow, inner) = (&ia.effects.drop_shadow, &ia.effects.inner_shadow);
    assert!(shadow.on && shadow.global_light && shadow.distance == 5.0 && shadow.size == 4.0 && shadow.opacity == 0.5);
    assert!(inner.on && inner.distance == 3.0 && inner.size == 6.0);
    let fx = item(&s, b).effects;
    assert!(fx.outer_glow.on && fx.outer_glow.size == 9.0 && fx.inner_glow.on && fx.inner_glow.center && fx.inner_glow.size == 5.0);
    let fx = item(&s, c).effects;
    assert!(fx.bevel.on && fx.bevel.size == 6.0 && fx.satin.on && fx.satin.invert && fx.satin.distance == 10.0);
    let fx = item(&s, d).effects;
    assert_eq!((fx.directional_feather.on, fx.directional_feather.widths), (true, [4.0, 8.0, 0.0, 2.0]));
    assert_eq!(item(&s, e).effects.feather, 6.0);
    let fade = item(&s, f).effects.gradient_feather;
    assert_eq!((fade.on, fade.vector), (true, Some([400.0, 300.0, 500.0, 300.0])));
    let ig = item(&s, group);
    assert!(ig.isolate && ig.knockout);
    survives_save_and_reopen(&mut s, "transparency-effects");
}

#[test]
fn object_transforms_survive_save_and_reopen() {
    let mut s = session();
    let [moved, rotated, scaled, sheared] =
        [(100.0, 100.0), (300.0, 100.0), (100.0, 250.0), (300.0, 250.0)].map(|(x, y)| frame(&mut s, x, y, 100.0, 50.0));
    let [flipped, cleared, resized, set] =
        [(100.0, 400.0), (300.0, 400.0), (100.0, 550.0), (300.0, 550.0)].map(|(x, y)| frame(&mut s, x, y, 100.0, 50.0));
    // A move, then Transform Again repeats it.
    s.execute("select.set", &json!({"ids": [moved]})).unwrap();
    s.execute("transform.move", &json!({"dx": 10, "dy": 0})).unwrap();
    s.execute("transform.again", &json!({})).unwrap();
    assert!(near(item(&s, moved).bounds().x0, 120.0));
    s.execute("transform.rotate", &json!({"ids": [rotated], "angle": 30})).unwrap();
    s.execute("transform.scale", &json!({"ids": [scaled], "sx": 2, "sy": 1.5})).unwrap();
    let b = item(&s, scaled).bounds();
    assert!(near(b.width(), 200.0) && near(b.height(), 75.0), "{b:?}");
    s.execute("transform.shear", &json!({"ids": [sheared], "angle": 20})).unwrap();
    assert!(near(item(&s, sheared).xf.as_coeffs()[2], 20f64.to_radians().tan()));
    s.execute("transform.flip", &json!({"ids": [flipped], "axis": "horizontal"})).unwrap();
    assert_eq!(item(&s, flipped).xf.as_coeffs()[0], -1.0);
    s.execute("transform.rotate", &json!({"ids": [cleared], "angle": 45})).unwrap();
    s.execute("transform.clear", &json!({"ids": [cleared]})).unwrap();
    assert_eq!(item(&s, cleared).xf.as_coeffs()[..4], [1.0, 0.0, 0.0, 1.0]);
    s.execute(
        "transform.resize",
        &json!({"ids": [resized], "from": {"x": 100, "y": 550, "width": 100, "height": 50}, "to": {"x": 100, "y": 550, "width": 150, "height": 100}}),
    )
    .unwrap();
    let b = item(&s, resized).bounds();
    assert!(near(b.width(), 150.0) && near(b.height(), 100.0), "{b:?}");
    s.execute("transform.set", &json!({"ids": [set], "width": 120, "height": 60})).unwrap();
    let b = item(&s, set).bounds();
    assert!(near(b.width(), 120.0) && near(b.height(), 60.0), "{b:?}");
    // Transform Values reads the same rotation, scale, shear and box after reopening.
    let info = |s: &mut Session, k: usize| {
        let id = stack(s)[k];
        s.execute("transform.info", &json!({"ids": [id]})).unwrap()
    };
    let before: Vec<Value> = (0..8).map(|k| info(&mut s, k)).collect();
    assert!(near(before[1]["rotation"].as_f64().unwrap().abs(), 30.0), "{}", before[1]);
    survives_save_and_reopen(&mut s, "transforms");
    assert_eq!((0..8).map(|k| info(&mut s, k)).collect::<Vec<_>>(), before);
}

#[test]
fn layer_changes_survive_save_and_reopen() {
    let mut s = session();
    let layer = |s: &mut Session, name: &str| id(&s.execute("layer.new", &json!({ "name": name })).unwrap());
    let first = s.doc().unwrap().doc.layers[0].id.0;
    let a = frame(&mut s, 100.0, 100.0, 80.0, 80.0);
    let art = layer(&mut s, "Art");
    let b = frame(&mut s, 200.0, 100.0, 80.0, 80.0);
    let notes = layer(&mut s, "Notes");
    let c = frame(&mut s, 300.0, 100.0, 80.0, 80.0);
    layer(&mut s, "Scratch");
    let old = layer(&mut s, "Old");
    let dropped = frame(&mut s, 400.0, 100.0, 80.0, 80.0);
    layer(&mut s, "Spare");
    assert_eq!([b, c, dropped].map(|i| item(&s, i).layer.0), [art, notes, old]);
    s.execute("layer.delete", &json!({"id": old})).unwrap();
    assert!(s.doc().unwrap().doc.item(doc::ItemId(dropped)).is_none(), "the layer's objects go with it");
    assert_eq!(s.execute("layer.merge", &json!({"ids": [art, notes], "into": art})).unwrap()["merged"], 1);
    assert_eq!(s.execute("layer.deleteUnused", &json!({})).unwrap()["deleted"], 2, "Scratch and Spare");
    s.execute("layer.set", &json!({"id": art, "name": "Artwork", "color": [200, 40, 40], "printable": false})).unwrap();
    s.execute("layer.move", &json!({"id": art, "to": 1})).unwrap();
    s.execute("layer.others", &json!({"id": first, "locked": true})).unwrap();
    // The active layer belongs to the session; an object drawn after choosing it keeps the layer.
    s.execute("layer.activate", &json!({"id": first})).unwrap();
    let e = frame(&mut s, 100.0, 300.0, 80.0, 80.0);
    let d = s.doc().unwrap().doc.clone();
    assert_eq!(d.layers.iter().map(|l| l.id.0).collect::<Vec<_>>(), [first, art], "Artwork moved below the first layer");
    let artwork = d.layer(doc::LayerId(art)).unwrap();
    assert_eq!((artwork.name.as_str(), artwork.color, artwork.printable, artwork.locked), ("Artwork", [200, 40, 40], false, true));
    assert!(!d.layer(doc::LayerId(first)).unwrap().locked);
    assert_eq!([a, b, c, e].map(|i| item(&s, i).layer.0), [first, art, art, first]);
    survives_save_and_reopen(&mut s, "layers");
}

/// A graphic frame on page `page` (0-based) of the document, 50 pt in from its top-left corner: its id.
fn frame_on_page(s: &mut Session, page: usize) -> u64 {
    let (spread, x) = {
        let d = &s.doc().unwrap().doc;
        let (si, pi) = d.page_loc(page).unwrap();
        (si, d.spreads[si].pages[pi].x)
    };
    id(&s.execute("frame.add", &json!({"spread": spread, "frame": {"x": x + 50.0, "y": 50, "width": 100, "height": 100}})).unwrap())
}

fn page_of(s: &Session, id: u64) -> Option<usize> {
    s.doc().unwrap().doc.page_of_item(doc::ItemId(id))
}

/// The text of a story.
fn story_text(s: &Session, story: u64) -> String {
    s.doc().unwrap().doc.stories[&doc::StoryId(story)].text.clone()
}

/// The story of a text frame.
fn frame_story(s: &Session, frame: u64) -> u64 {
    item(s, frame).text_frame().unwrap().story.0
}

fn select(s: &mut Session, story: u64, anchor: usize, focus: usize) {
    s.execute("text.select", &json!({"story": story, "anchor": anchor, "focus": focus})).unwrap();
}

/// The character style and local character formatting of the character that ends at byte `at`.
fn chars_at(s: &Session, story: u64, at: usize) -> Value {
    let f = s.doc().unwrap().doc.stories[&doc::StoryId(story)].char_format_at(at).clone();
    json!({"style": f.style, "over": f.over})
}

/// The paragraph at byte `at` of a story: its style, and its local paragraph and character formatting.
fn paragraph_at(s: &Session, story: u64, at: usize) -> Value {
    let st = &s.doc().unwrap().doc.stories[&doc::StoryId(story)];
    let p = &st.paras[st.para_at(at)];
    json!({"style": p.style, "para": p.para, "chars": p.chars})
}

/// A read's answer without the members that hold ids (reopening a file gives new ids).
fn without(v: &Value, keys: &[&str]) -> Value {
    match v {
        Value::Object(o) => {
            Value::Object(o.iter().filter(|(k, _)| !keys.contains(&k.as_str())).map(|(k, v)| (k.clone(), without(v, keys))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(|v| without(v, keys)).collect()),
        _ => v.clone(),
    }
}

#[test]
fn pages_spreads_sizes_and_sections_survive_save_and_reopen() {
    let mut s = session();
    s.execute("layout.pages.insert", &json!({"count": 4})).unwrap();
    assert_eq!(s.doc().unwrap().doc.page_count(), 6);
    let marks: Vec<u64> = (0..6).map(|p| frame_on_page(&mut s, p)).collect();
    // Move Pages: the sixth page becomes the second, with its object.
    s.execute("layout.pages.move", &json!({"from": 5, "to": 1})).unwrap();
    assert_eq!(page_of(&s, marks[5]), Some(1));
    // Duplicate Spread: pages 2–3 and their objects again after them.
    s.execute("layout.pages.duplicateSpread", &json!({"spread": 1})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert_eq!(d.page_count(), 8);
    assert_eq!((d.spreads[1].items.len(), d.spreads[2].items.len()), (2, 2), "the copies of the spread's objects");
    s.execute("layout.pages.delete", &json!({"pages": [7]})).unwrap();
    assert_eq!(s.doc().unwrap().doc.page_count(), 7);
    // Page 4 joins the second spread, which stops shuffling; the first spread stops shuffling too.
    s.execute("layout.pages.toSpread", &json!({"page": 4, "spread": 1})).unwrap();
    s.execute("layout.spreadShuffle", &json!({"spread": 0, "allow": false})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert_eq!((d.spreads[1].pages.len(), d.spreads[1].allow_shuffle, d.spreads[0].allow_shuffle), (3, false, false));
    s.execute("layout.documentSetup", &json!({"bleed": 9, "slug": 18})).unwrap();
    s.execute("layout.pageSize", &json!({"pages": [1], "width": 400, "height": 500})).unwrap();
    s.execute(
        "layout.section",
        &json!({"page": 3, "startNumber": 1, "style": "lowerRoman", "prefix": "A-", "includePrefix": true, "marker": "Intro"}),
    )
    .unwrap();
    s.execute(
        "layout.marginsAndColumns",
        &json!({"pages": [1], "margins": {"top": 48, "bottom": 60, "inside": 30, "outside": 24}, "columns": 3, "gutter": 18}),
    )
    .unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert_eq!((d.settings.bleed, d.settings.slug), ([9.0; 4], [18.0; 4]));
    let first = d.page(0).unwrap();
    assert_eq!((first.width, first.height), (400.0, 500.0));
    assert_eq!((d.page_name(2), d.page_name(3)), ("A-i".to_string(), "A-ii".to_string()));
    let second = d.page(1).unwrap();
    let m = &second.margins;
    assert_eq!((m.top, m.bottom, m.inside, m.outside), (48.0, 60.0, 30.0, 24.0));
    assert_eq!((second.columns.count, second.columns.gutter), (3, 18.0));
    // Document Setup with no parameters reads the setup: the same after reopening.
    let setup = s.execute("layout.documentSetup", &json!({})).unwrap();
    survives_save_and_reopen(&mut s, "pages-spreads-sections");
    assert_eq!(s.execute("layout.documentSetup", &json!({})).unwrap(), setup);
}

#[test]
fn parents_and_parent_item_overrides_survive_save_and_reopen() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"pages": 3, "facingPages": false})).unwrap();
    let folio = id(&s
        .execute(
            "frame.add",
            &json!({"spread": {"kind": "parent", "index": 0}, "frame": {"x": 72, "y": 720, "width": 228, "height": 30}, "content": "text", "text": "Folio", "caret": false}),
        )
        .unwrap());
    let b = s.execute("layout.parents.new", &json!({"name": "Chapter"})).unwrap();
    assert_eq!(b["prefix"], "B");
    s.execute("frame.add", &json!({"spread": "B", "frame": {"x": 72, "y": 72, "width": 100, "height": 40}})).unwrap();
    s.execute("layout.pages.applyParent", &json!({"pages": [3], "parent": "B"})).unwrap();
    s.execute("page.background", &json!({"color": "#f8f5e8", "pages": [1, 2]})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert_eq!([0, 1, 2].map(|p| d.parent_page_for(p).map(|(pi, _)| pi)), [Some(0), Some(0), Some(1)]);
    let background: Vec<u64> = d.parents[0].items.iter().filter(|it| it.label == "kition.background").map(|it| it.id.0).collect();
    assert_eq!(background.len(), 1);
    // Page 1: its parent's objects overridden, then detached into ordinary objects.
    let copies = s.execute("layout.overrideParentItems", &json!({"page": 0})).unwrap()["ids"].clone();
    let copies: Vec<u64> = copies.as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
    assert_eq!(copies.len(), 2, "the folio and the background");
    assert!(copies.iter().all(|c| item(&s, *c).overrides.is_some()));
    assert_eq!(s.execute("layout.detachAll", &json!({"page": 0})).unwrap()["detached"], 2);
    assert!(copies.iter().all(|c| item(&s, *c).overrides.is_none() && page_of(&s, *c) == Some(0)));
    // Page 2: overrides removed again, then only the folio overridden.
    s.execute("layout.overrideParentItems", &json!({"page": 1})).unwrap();
    assert_eq!(s.execute("layout.removeOverrides", &json!({"page": 1})).unwrap()["removed"], 2);
    let copy = s.execute("layout.overrideParentItems", &json!({"page": 1, "ids": [folio]})).unwrap()["ids"][0].as_u64().unwrap();
    assert_eq!(item(&s, copy).overrides, Some(doc::ItemId(folio)));
    let d = s.doc().unwrap().doc.clone();
    let (si, pi) = d.page_loc(1).unwrap();
    assert_eq!(d.spreads[si].pages[pi].overridden, [doc::ItemId(folio)]);
    survives_save_and_reopen(&mut s, "parents-overrides");
}

#[test]
fn guides_liquid_layout_alternate_layouts_and_transitions_survive_save_and_reopen() {
    let mut s = session();
    // Gap tool: the 20 pt gap between two frames moves right by 30 pt.
    let a = frame(&mut s, 100.0, 100.0, 200.0, 100.0);
    let c = frame(&mut s, 320.0, 100.0, 100.0, 100.0);
    assert_eq!(s.execute("gap.move", &json!({"at": [310, 150], "delta": 30})).unwrap()["changed"], 2);
    assert!(near(item(&s, a).bounds().x1, 330.0) && near(item(&s, c).bounds().x0, 350.0) && near(item(&s, c).bounds().x1, 420.0));
    // Page 1: three guides, one moved and one deleted; the first becomes a liquid guide.
    for (orientation, position) in [("vertical", 200), ("horizontal", 300), ("vertical", 500)] {
        s.execute("guide.add", &json!({"orientation": orientation, "position": position, "page": 0})).unwrap();
    }
    s.execute("guide.move", &json!({"page": 0, "index": 1, "position": 320})).unwrap();
    s.execute("guide.delete", &json!({"page": 0, "index": 2})).unwrap();
    s.execute("guide.liquid", &json!({"page": 0, "index": 0})).unwrap();
    // Page 2: a guide, Delete All Guides on Spread, then a grid of guides.
    s.execute("guide.add", &json!({"spread": 1, "orientation": "vertical", "position": 100, "page": 0})).unwrap();
    assert_eq!(s.execute("guide.deleteAll", &json!({"spread": 1})).unwrap()["deleted"], 1);
    assert_eq!(s.execute("layout.addGuides", &json!({"spread": 1, "columns": 3, "rows": 2, "rowGutter": 0})).unwrap()["guides"], 5);
    let guides = [0, 1].map(|spread| s.execute("guide.list", &json!({ "spread": spread })).unwrap());
    let first: Vec<(Value, Value)> = guides[0].as_array().unwrap().iter().map(|g| (g["orientation"].clone(), g["position"].clone())).collect();
    assert_eq!(first, [(json!("vertical"), json!(200.0)), (json!("horizontal"), json!(320.0))]);
    assert_eq!(guides[1].as_array().unwrap().len(), 5);
    assert!(s.doc().unwrap().doc.spreads[0].pages[0].guides[0].liquid);
    // Liquid rules: guide-based on page 1, object-based on page 2 with a pinned object.
    s.execute("liquid.pageRule", &json!({"rule": "guideBased", "pages": [1]})).unwrap();
    s.execute("liquid.pageRule", &json!({"rule": "objectBased", "pages": [2]})).unwrap();
    let pinned = id(&s.execute("frame.add", &json!({"spread": 1, "frame": {"x": 100, "y": 300, "width": 200, "height": 100}})).unwrap());
    s.execute("select.set", &json!({"ids": [pinned]})).unwrap();
    s.execute("liquid.object", &json!({"ids": [pinned], "pinLeft": true, "pinRight": true, "resizeHeight": false})).unwrap();
    let l = item(&s, pinned).liquid.unwrap();
    assert!(l.pin_left && l.pin_right && l.resize_width && !l.resize_height && !l.pin_top);
    assert!(s.doc().unwrap().doc.spreads.iter().take(2).all(|sp| !sp.pages[0].liquid.is_off()));
    // Alternate layouts: Wide stays, Tall is deleted again.
    let wide = s.execute("layout.addAlternate", &json!({"name": "Wide", "width": 1000, "height": 800})).unwrap();
    assert_eq!((wide["firstPage"].clone(), wide["pages"].clone()), (json!(3), json!(2)));
    s.execute("layout.addAlternate", &json!({"name": "Tall", "width": 600, "height": 1200})).unwrap();
    s.execute("layout.deleteAlternate", &json!({"name": "Tall"})).unwrap();
    let layouts = s.execute("layout.list", &json!({})).unwrap();
    let names: Vec<Value> = layouts.as_array().unwrap().iter().map(|l| l["name"].clone()).collect();
    assert_eq!(names, [json!(null), json!("Wide")]);
    assert_eq!(s.doc().unwrap().doc.page_count(), 4);
    // Page transitions for interactive PDF.
    s.execute("page.transition", &json!({"pages": [1], "kind": "wipe", "duration": 2000})).unwrap();
    s.execute("page.transition", &json!({"pages": [2], "kind": "push", "horizontal": true})).unwrap();
    let transitions = s.execute("page.transitions", &json!({})).unwrap();
    assert_eq!(
        transitions,
        json!([{"spread": 0, "kind": "wipe", "duration": 2000, "horizontal": false}, {"spread": 1, "kind": "push", "duration": 1000, "horizontal": true}])
    );
    let guides = [0, 1].map(|spread| s.execute("guide.list", &json!({ "spread": spread })).unwrap());
    survives_save_and_reopen(&mut s, "guides-liquid-alternates");
    // The reads answer the same after reopening.
    assert_eq!([0, 1].map(|spread| s.execute("guide.list", &json!({ "spread": spread })).unwrap()), guides);
    assert_eq!(s.execute("layout.list", &json!({})).unwrap(), layouts);
    assert_eq!(s.execute("page.transitions", &json!({})).unwrap(), transitions);
}

#[test]
fn threads_grids_fitted_text_and_linked_stories_survive_save_and_reopen() {
    let mut s = session();
    let long = "Text that runs on from one frame into the next one. ".repeat(12);
    let r = s
        .execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 200, "height": 100}, "content": "text", "text": long, "caret": false}))
        .unwrap();
    let (a, story) = (id(&r), r["story"].as_u64().unwrap());
    let b = id(&s.execute("frame.thread", &json!({"from": a, "frame": {"x": 36, "y": 160, "width": 200, "height": 100}})).unwrap());
    let c = id(&s.execute("frame.thread", &json!({"from": b, "frame": {"x": 36, "y": 300, "width": 200, "height": 100}})).unwrap());
    // Break the thread before the third frame: it holds an empty story of its own.
    assert_eq!(s.execute("frame.unthread", &json!({"id": c, "side": "in"})).unwrap()["unthreaded"], true);
    let frames = |s: &Session, story: u64| s.doc().unwrap().doc.stories[&doc::StoryId(story)].frames.iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(frames(&s, story), [a, b]);
    assert_eq!((frame_story(&s, c) != story, story_text(&s, frame_story(&s, c))), (true, String::new()));
    // Gridify: a 2 × 2 grid of text frames.
    let grid = s
        .execute(
            "frame.grid",
            &json!({"frame": {"x": 300, "y": 36, "width": 250, "height": 210}, "columns": 2, "rows": 2, "gutter": 10, "content": "text"}),
        )
        .unwrap()["ids"]
        .clone();
    let grid: Vec<u64> = grid.as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
    assert_eq!(grid.len(), 4);
    assert!(grid.iter().all(|g| item(&s, *g).is_text_frame() && near(item(&s, *g).bounds().width(), 120.0)));
    let stories: Vec<u64> = grid.iter().map(|g| frame_story(&s, *g)).collect();
    // Set Story Text, then Fit Text to Frame scales it up.
    s.execute("story.setText", &json!({"story": stories[0], "text": "Fit"})).unwrap();
    let fit = s.execute("frame.fitText", &json!({"ids": [grid[0]]})).unwrap();
    let size = chars_at(&s, stories[0], 1)["over"]["fontSize"].as_f64().unwrap_or(0.0);
    assert!(size > 12.0, "{fit}");
    s.execute("story.setDirection", &json!({"story": stories[1], "direction": "rightToLeft"})).unwrap();
    assert_eq!(s.execute("story.get", &json!({"story": stories[1]})).unwrap()["direction"], "rightToLeft");
    s.execute("story.setText", &json!({"story": stories[2], "text": "Hello world"})).unwrap();
    assert_eq!(s.execute("story.replaceRange", &json!({"story": stories[2], "start": 6, "end": 11, "text": "there"})).unwrap()["length"], 11);
    assert_eq!(story_text(&s, stories[2]), "Hello there");
    // Place and Link: linked copies of two stories on page 2; the second is unlinked again.
    s.execute("story.setText", &json!({"story": story, "text": "Revised text"})).unwrap();
    s.execute("story.setText", &json!({"story": stories[3], "text": "Kept as it was"})).unwrap();
    let linked =
        s.execute("story.placeAndLink", &json!({"story": story, "frame": {"x": 36, "y": 36, "width": 200, "height": 300}, "spread": 1})).unwrap();
    let unlinked = s
        .execute("story.placeAndLink", &json!({"story": stories[3], "frame": {"x": 300, "y": 36, "width": 200, "height": 100}, "spread": 1}))
        .unwrap();
    let (linked, unlinked) = (linked["story"].as_u64().unwrap(), unlinked["story"].as_u64().unwrap());
    s.execute("story.unlink", &json!({ "story": unlinked })).unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert_eq!(
        (d.stories[&doc::StoryId(linked)].text.as_str(), d.stories[&doc::StoryId(unlinked)].text.as_str()),
        ("Revised text", "Kept as it was")
    );
    assert_eq!(d.stories[&doc::StoryId(linked)].link.map(|(parent, _)| parent.0), Some(story));
    assert!(d.stories[&doc::StoryId(unlinked)].link.is_none());
    let summary = s.execute("story.get", &json!({ "id": a })).unwrap();
    assert_eq!(summary["text"], "Revised text");
    survives_save_and_reopen(&mut s, "threads-linked-stories");
    // Get Story reads the same after reopening (ids aside); the first frame is still the first object.
    let a = stack(&s)[0];
    assert_eq!(without(&s.execute("story.get", &json!({ "id": a })).unwrap(), &["id", "frames"]), without(&summary, &["id", "frames"]));
}

#[test]
fn typed_text_math_and_anchored_objects_survive_save_and_reopen() {
    let mut s = session();
    let r = s
        .execute(
            "frame.add",
            &json!({"frame": {"x": 72, "y": 72, "width": 428, "height": 200}, "content": "text", "text": "Hello brave world", "caret": false}),
        )
        .unwrap();
    let (t, story) = (id(&r), r["story"].as_u64().unwrap());
    select(&mut s, story, 6, 12);
    s.execute("text.delete", &json!({})).unwrap();
    assert_eq!(story_text(&s, story), "Hello world");
    select(&mut s, story, 11, 11);
    s.execute("text.insert", &json!({"text": " again"})).unwrap();
    assert_eq!(story_text(&s, story), "Hello world again");
    // Drag "Hello " to the end of the line: a press in the selected text, then a release there.
    let line = |s: &Session| {
        let d = &s.doc().unwrap().doc;
        kition_layout_compose::compose_story(d, doc::StoryId(story), &Default::default()).frames[0].lines[0].clone()
    };
    let l = line(&s);
    let g = l.glyphs.iter().find(|g| g.byte == 2).unwrap();
    select(&mut s, story, 0, 6);
    assert_eq!(s.execute("text.placeCaret", &json!({"id": t, "point": [g.x + g.adv * 0.25, l.baseline - 3.0]})).unwrap()["dragging"], true);
    s.execute("text.release", &json!({"id": t, "point": [l.end_x + 2.0, l.baseline - 3.0], "moved": true})).unwrap();
    assert_eq!(story_text(&s, story), "world againHello ");
    // A forced line break and a page number marker.
    let n = story_text(&s, story).len();
    select(&mut s, story, n, n);
    s.execute("text.insertSpecial", &json!({"character": "forcedLineBreak"})).unwrap();
    s.execute("text.insert", &json!({"text": "Page "})).unwrap();
    s.execute("text.insertSpecial", &json!({"character": "currentPageNumber"})).unwrap();
    assert_eq!(story_text(&s, story), format!("world againHello {}Page {}", doc::story::FORCED_LINE_BREAK, doc::story::PAGE_NUMBER));
    // Math: one expression inline at the end of the text, one as a frame of its own.
    let n = story_text(&s, story).len();
    select(&mut s, story, n, n);
    assert_eq!(s.execute("math.insert", &json!({"latex": "\\pi r^2"})).unwrap()["inline"], true);
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let formula = id(&s.execute("math.insert", &json!({"latex": "\\frac{a}{b}", "x": 100, "y": 400})).unwrap());
    assert_eq!(item(&s, formula).alt_text, "\\frac{a}{b}");
    let svg = s.execute("math.svg", &json!({"latex": "x^2"})).unwrap();
    // An empty frame anchored at the start of the text, set above its line; the inline formula is released onto the page.
    let boxed = id(&s.execute("frame.add", &json!({"frame": {"x": 0, "y": 0, "width": 30, "height": 20}, "content": "unassigned"})).unwrap());
    s.execute("anchored.insert", &json!({"ids": [boxed], "story": story, "pos": 0})).unwrap();
    assert_eq!(s.doc().unwrap().doc.stories[&doc::StoryId(story)].objects.len(), 2);
    s.execute("anchored.options", &json!({"story": story, "index": 0, "position": "aboveLine", "align": "center", "spaceAfter": 4})).unwrap();
    let on_page = stack(&s).len();
    s.execute("anchored.release", &json!({"story": story, "index": 1})).unwrap();
    assert_eq!(stack(&s).len(), on_page + 1, "the formula is on the page again");
    let st = s.doc().unwrap().doc.stories[&doc::StoryId(story)].clone();
    assert_eq!(st.objects.len(), 1);
    assert!(
        matches!(st.objects[0].position, doc::AnchorPosition::AboveLine { space_after, .. } if space_after == 4.0),
        "{:?}",
        st.objects[0].position
    );
    let anchored = s.execute("anchored.list", &json!({})).unwrap();
    survives_save_and_reopen(&mut s, "typed-text-anchored");
    assert_eq!(without(&s.execute("anchored.list", &json!({})).unwrap(), &["story"]), without(&anchored, &["story"]));
    assert_eq!(s.execute("math.svg", &json!({"latex": "x^2"})).unwrap(), svg);
}

#[test]
fn character_and_paragraph_formats_survive_save_and_reopen() {
    let mut s = session();
    let text = "First paragraph here\nSecond line of text\nThird one\nfourth words\nFifth 1/2 bit";
    let r = s
        .execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 400, "height": 300}, "content": "text", "text": text, "caret": false}))
        .unwrap();
    let story = r["story"].as_u64().unwrap();
    let at = |word: &str| text.find(word).unwrap();
    // Paragraph alignment: one command per paragraph.
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let aligns = [
        ("text.align", json!({"align": "fullyJustified"})),
        ("format.alignLeft", json!({})),
        ("format.alignCenter", json!({})),
        ("format.alignRight", json!({})),
        ("format.justify", json!({})),
    ];
    for ((command, params), start) in aligns.iter().zip(&starts) {
        select(&mut s, story, *start, start + 1);
        s.execute(command, params).unwrap();
    }
    let got: Vec<Value> = starts.iter().map(|p| paragraph_at(&s, story, *p)["para"]["align"].clone()).collect();
    assert_eq!(got, ["fullyJustified", "left", "center", "right", "leftJustified"]);
    select(&mut s, story, at("Second"), at("Second") + 1);
    s.execute("text.para", &json!({"attrs": {"leftIndent": 18, "spaceBefore": 6}})).unwrap();
    let p = paragraph_at(&s, story, at("Second"));
    assert_eq!((p["para"]["leftIndent"].as_f64(), p["para"]["spaceBefore"].as_f64()), (Some(18.0), Some(6.0)));
    // Character formats, each on its own word.
    for (word, command, params) in [
        ("First", "format.bold", json!({})),
        ("paragraph", "format.italic", json!({})),
        ("here", "format.underline", json!({})),
        ("Second", "text.allCaps", json!({})),
        ("line", "text.char", json!({"attrs": {"fontSize": 18, "tracking": 50}})),
        ("fourth", "text.changeCase", json!({"case": "upper"})),
        ("1/2", "text.openType", json!({"feature": "frac", "on": true})),
        ("Fifth", "text.openType", json!({"figures": "tabularLining"})),
    ] {
        select(&mut s, story, at(word), at(word) + word.len());
        s.execute(command, &params).unwrap();
    }
    let attrs = |s: &mut Session| s.execute("text.selectionAttrs", &json!({})).unwrap();
    select(&mut s, story, at("Third"), at("Third") + 5);
    let third = attrs(&mut s)["chars"]["fontSize"].as_f64().unwrap();
    s.execute("format.increaseFontSize", &json!({})).unwrap();
    select(&mut s, story, at("one"), at("one") + 3);
    s.execute("format.decreaseFontSize", &json!({})).unwrap();
    let local = |word: &str| chars_at(&s, story, at(word) + 1)["over"].clone();
    assert_eq!(local("First")["fontStyle"], "Bold");
    assert_eq!(local("paragraph")["fontStyle"], "Italic");
    assert_eq!(local("here")["underline"], true);
    assert_eq!(local("Second")["capitalization"], "allCaps");
    assert_eq!((local("line")["fontSize"].as_f64(), local("line")["tracking"].as_f64()), (Some(18.0), Some(50.0)));
    assert_eq!((local("Third")["fontSize"].as_f64(), local("one")["fontSize"].as_f64()), (Some(third + 2.0), Some(third - 2.0)));
    assert_eq!(&story_text(&s, story)[at("fourth")..at("fourth") + 6], "FOURTH");
    assert!(local("1/2")["otfFeatures"].as_array().is_some_and(|f| f.contains(&json!("frac"))), "{}", local("1/2"));
    assert!(local("Fifth")["otfFeatures"].as_array().is_some_and(|f| !f.is_empty()), "{}", local("Fifth"));
    // Fill with Placeholder Text in a second, empty frame.
    let filler =
        id(&s.execute("frame.add", &json!({"frame": {"x": 36, "y": 400, "width": 300, "height": 150}, "content": "text", "caret": false})).unwrap());
    s.execute("text.fillWithPlaceholder", &json!({ "id": filler })).unwrap();
    assert!(story_text(&s, frame_story(&s, filler)).starts_with("Ovid ellum"));
    // Selection Attributes reads the same after reopening.
    select(&mut s, story, at("line"), at("line") + 4);
    let read = attrs(&mut s);
    survives_save_and_reopen(&mut s, "char-para-formats");
    let story = frame_story(&s, stack(&s)[0]);
    select(&mut s, story, at("line"), at("line") + 4);
    assert_eq!(without(&attrs(&mut s), &["story"]), without(&read, &["story"]));
}

#[test]
fn cjk_type_and_composite_fonts_survive_save_and_reopen() {
    let mut s = session();
    let text = "Tokyo 12 tower and a note";
    let r = s
        .execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 300, "height": 400}, "content": "text", "text": text, "caret": false}))
        .unwrap();
    let (t, story) = (id(&r), r["story"].as_u64().unwrap());
    let at = |word: &str| text.find(word).unwrap();
    for (word, command, params) in [
        ("12", "text.tateChuYoko", json!({"on": true})),
        ("Tokyo", "text.ruby", json!({"text": "とうきょう"})),
        ("tower", "text.kenten", json!({})),
        ("a note", "text.warichu", json!({"lines": 2, "relativeSize": 0.5, "align": "center"})),
    ] {
        select(&mut s, story, at(word), at(word) + word.len());
        s.execute(command, &params).unwrap();
    }
    let local = |word: &str| chars_at(&s, story, at(word) + 1)["over"].clone();
    assert_eq!(local("12")["tateChuYoko"], true);
    assert_eq!(local("Tokyo")["ruby"], "とうきょう");
    assert_eq!(local("tower")["kenten"], true, "Kenten toggles on");
    let w = local("a note");
    assert_eq!((w["warichu"].clone(), w["warichuLines"].as_u64(), w["warichuSize"].as_f64()), (json!(true), Some(2), Some(0.5)), "{w}");
    s.execute("select.set", &json!({"ids": [t]})).unwrap();
    s.execute("text.storyDirection", &json!({"vertical": true})).unwrap();
    assert!(s.doc().unwrap().doc.stories[&doc::StoryId(story)].vertical);
    s.execute(
        "style.compositeFont.set",
        &json!({"name": "Mixed", "entries": [{"characters": "", "fontFamily": "Inter"}, {"name": "Kana", "characters": "あいう", "fontFamily": "Inter", "relativeSize": 1.1}]}),
    )
    .unwrap();
    let fonts = s.execute("style.compositeFont.list", &json!({})).unwrap();
    assert!(fonts.as_array().unwrap().iter().any(|f| f["name"] == "Mixed" && f["entries"][1]["relativeSize"] == 1.1), "{fonts}");
    survives_save_and_reopen(&mut s, "cjk-type");
    assert_eq!(s.execute("style.compositeFont.list", &json!({})).unwrap(), fonts);
}

#[test]
fn fonts_hyphenation_type_on_path_and_outlines_survive_save_and_reopen() {
    let mut s = session();
    let r = s
        .execute(
            "frame.add",
            &json!({"frame": {"x": 72, "y": 72, "width": 328, "height": 228}, "content": "text", "text": "Some text here.", "caret": false}),
        )
        .unwrap();
    let story = r["story"].as_u64().unwrap();
    // A missing font, found and replaced.
    select(&mut s, story, 0, 4);
    s.execute("text.char", &json!({"fontFamily": "Nonexistent Sans", "fontStyle": "Bold"})).unwrap();
    let missing = s.execute("font.list", &json!({})).unwrap();
    assert_eq!((missing[0]["fontFamily"].clone(), missing[0]["missing"].clone()), (json!("Nonexistent Sans"), json!(true)));
    let r = s.execute("font.replace", &json!({"fontFamily": "Nonexistent Sans", "toFontFamily": "Inter", "toFontStyle": "Regular"})).unwrap();
    assert_eq!(r["changed"], 1);
    let over = chars_at(&s, story, 1)["over"].clone();
    assert_eq!((over["fontFamily"].clone(), over["fontStyle"].clone()), (json!("Inter"), json!("Regular")));
    let fonts = s.execute("font.list", &json!({})).unwrap();
    assert!(fonts.as_array().unwrap().iter().all(|f| f["missing"] == false), "{fonts}");
    // Hyphenation exceptions: three added, one removed.
    for word in ["ex~am~ple", "kition", "type~set~ting"] {
        s.execute("hyphenation.addException", &json!({ "word": word })).unwrap();
    }
    s.execute("hyphenation.removeException", &json!({"word": "kition"})).unwrap();
    let exceptions = s.execute("hyphenation.list", &json!({})).unwrap();
    assert_eq!(exceptions, json!(["ex~am~ple", "type~set~ting"]));
    // Type on a path, then its options.
    let line = id(&s.execute("line.add", &json!({"a": [100, 500], "b": [400, 500]})).unwrap());
    let on_path =
        s.execute("text.onPath", &json!({"id": line, "text": "Along the line", "start": 12, "align": "center"})).unwrap()["story"].as_u64().unwrap();
    s.execute("text.pathOptions", &json!({"id": line, "start": 24, "flip": true})).unwrap();
    let it = item(&s, line);
    let path = it.text_frame().unwrap().options.path.as_ref().unwrap();
    assert!(path.flip && near(path.start, 24.0));
    assert_eq!(story_text(&s, on_path), "Along the line");
    // Create Outlines: a text frame becomes the paths of its glyphs.
    let o = id(&s
        .execute(
            "frame.add",
            &json!({"frame": {"x": 100, "y": 600, "width": 300, "height": 80}, "content": "text", "text": "Outline", "caret": false}),
        )
        .unwrap());
    s.execute("select.set", &json!({"ids": [o]})).unwrap();
    let outlines = s.execute("text.convertToOutlines", &json!({"ids": [o]})).unwrap()["ids"].clone();
    let outline = item(&s, outlines[0].as_u64().unwrap());
    assert!(!outline.is_text_frame() && outline.path.subpaths.len() > 3, "{outlines}");
    let fonts = s.execute("font.list", &json!({})).unwrap();
    let families = s.execute("font.families", &json!({"fontFamily": "Inter"})).unwrap();
    survives_save_and_reopen(&mut s, "fonts-path-type");
    assert_eq!(s.execute("font.list", &json!({})).unwrap(), fonts);
    assert_eq!(s.execute("font.families", &json!({"fontFamily": "Inter"})).unwrap(), families);
    assert_eq!(s.execute("hyphenation.list", &json!({})).unwrap(), exceptions);
}

#[test]
fn paragraph_character_and_object_style_changes_survive_save_and_reopen() {
    let mut s = session();
    let text = "Heading\nBody text with emphasis\nA quoted line";
    let r = s
        .execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 364, "height": 264}, "content": "text", "text": text, "caret": false}))
        .unwrap();
    let story = r["story"].as_u64().unwrap();
    let at = |word: &str| text.find(word).unwrap();
    // Paragraph styles: three made, one edited and renamed, one deleted in favour of another.
    s.execute("style.paragraph.add", &json!({"name": "Head", "para": {"align": "center"}, "chars": {"fontSize": 24}})).unwrap();
    s.execute("style.paragraph.add", &json!({"name": "Body", "chars": {"fontSize": 10}})).unwrap();
    s.execute("style.paragraph.add", &json!({"name": "Temp"})).unwrap();
    s.execute("style.paragraph.edit", &json!({"name": "Body", "rename": "Body Text", "chars": {"fontSize": 11}})).unwrap();
    for (word, style) in [("Heading", "Head"), ("Body", "Body Text"), ("quoted", "Temp")] {
        select(&mut s, story, at(word), at(word) + 1);
        s.execute("style.paragraph.apply", &json!({ "name": style })).unwrap();
    }
    s.execute("style.paragraph.delete", &json!({"name": "Temp", "replaceWith": "Body Text"})).unwrap();
    // Character styles: three made, one edited, one deleted in favour of another.
    s.execute("style.character.add", &json!({"name": "Emphasis", "chars": {"fontStyle": "Italic"}})).unwrap();
    s.execute("style.character.add", &json!({"name": "Strong", "chars": {"fontStyle": "Bold"}})).unwrap();
    s.execute("style.character.add", &json!({"name": "Old", "chars": {"fontSize": 9}})).unwrap();
    s.execute("style.character.edit", &json!({"name": "Emphasis", "chars": {"underline": true}})).unwrap();
    for (word, style) in [("emphasis", "Emphasis"), ("Body", "Emphasis"), ("quoted", "Old")] {
        select(&mut s, story, at(word), at(word) + word.len());
        s.execute("style.character.apply", &json!({ "name": style })).unwrap();
    }
    s.execute("style.character.delete", &json!({"name": "Old", "replaceWith": "Strong"})).unwrap();
    // Break Link to Style: the heading keeps its look as local formatting, so does "Body".
    select(&mut s, story, 0, 7);
    s.execute("style.breakLink", &json!({"kind": "paragraph"})).unwrap();
    select(&mut s, story, at("Body"), at("Body") + 4);
    s.execute("style.breakLink", &json!({"kind": "character"})).unwrap();
    // The two paragraph styles go into a group, and the heading style gets export tagging.
    let r = s.execute("style.group", &json!({"kind": "paragraph", "names": ["Head", "Body Text"], "group": "Text"})).unwrap();
    assert_eq!(r["renamed"], json!({"Head": "Text/Head", "Body Text": "Text/Body Text"}));
    s.execute("style.exportTag", &json!({"style": "Text/Head", "tag": "h1", "class": "title"})).unwrap();
    // An object style with a fill and a paragraph style, applied to a second text frame.
    let card = id(&s
        .execute("frame.add", &json!({"frame": {"x": 36, "y": 400, "width": 200, "height": 100}, "content": "text", "text": "Card", "caret": false}))
        .unwrap());
    s.execute("style.object.add", &json!({"name": "Card", "fromSelection": false, "fill": "[Black]", "paragraphStyle": "Text/Body Text"})).unwrap();
    s.execute("select.set", &json!({"ids": [card]})).unwrap();
    s.execute("style.object.apply", &json!({"name": "Card", "ids": [card]})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    let head = paragraph_at(&s, story, 0);
    assert_eq!(head["style"], doc::styles::NO_PARA_STYLE);
    assert_eq!((head["para"]["align"].clone(), head["chars"]["fontSize"].as_f64()), (json!("center"), Some(24.0)), "{head}");
    assert_eq!(paragraph_at(&s, story, at("Body"))["style"], "Text/Body Text");
    assert_eq!(paragraph_at(&s, story, at("quoted"))["style"], "Text/Body Text", "Temp's paragraph took its replacement");
    let body = d.styles.para("Text/Body Text").unwrap();
    assert_eq!((body.chars.font_size, d.styles.para("Body").is_none()), (Some(11.0), true));
    let emphasis = chars_at(&s, story, at("emphasis") + 1);
    assert_eq!(emphasis["style"], "Emphasis");
    assert_eq!(serde_json::to_value(&d.styles.char_style("Emphasis").unwrap().chars).unwrap()["underline"], true);
    let broken = chars_at(&s, story, at("Body") + 1);
    assert_eq!((broken["style"].clone(), broken["over"]["fontStyle"].clone()), (json!(doc::story::NO_CHAR_STYLE), json!("Italic")), "{broken}");
    assert_eq!(chars_at(&s, story, at("quoted") + 1)["style"], "Strong", "Old's text took its replacement");
    assert!(d.styles.char_style("Old").is_none());
    let tags = serde_json::to_value(&d.styles.export_tags).unwrap();
    assert_eq!((tags["p:Text/Head"]["tag"].clone(), tags["p:Text/Head"]["class"].clone()), (json!("h1"), json!("title")), "{tags}");
    let c = item(&s, card);
    assert_eq!((c.object_style.as_str(), c.fill.swatch.as_str()), ("Card", "[Black]"));
    assert_eq!(paragraph_at(&s, frame_story(&s, card), 0)["style"], "Text/Body Text");
    let styles = s.execute("style.list", &json!({})).unwrap();
    survives_save_and_reopen(&mut s, "style-changes");
    assert_eq!(s.execute("style.list", &json!({})).unwrap(), styles);
}

#[test]
fn swatches_survive_save_and_reopen() {
    let mut s = session();
    s.execute("swatch.add", &json!({"name": "Brand Teal", "color": "#108080"})).unwrap();
    s.execute("swatch.add", &json!({"name": "Gold", "color": {"c": 0, "m": 20, "y": 100, "k": 0}, "spot": true})).unwrap();
    s.execute(
        "swatch.add",
        &json!({"name": "Sunset", "gradient": {"stops": [{"location": 0, "color": "#ff0000"}, {"location": 1, "color": "Gold"}]}}),
    )
    .unwrap();
    s.execute("swatch.add", &json!({"name": "Navy", "color": [0, 0, 128]})).unwrap();
    // Delete Swatch: Navy's frame takes Brand Teal.
    let a = frame(&mut s, 100.0, 100.0, 100.0, 100.0);
    s.execute("object.fill", &json!({"ids": [a], "swatch": "Navy"})).unwrap();
    s.execute("swatch.delete", &json!({"name": "Navy", "replaceWith": "Brand Teal"})).unwrap();
    assert_eq!(item(&s, a).fill.swatch, "Brand Teal");
    assert!(s.doc().unwrap().doc.swatch("Navy").is_none());
    // Add to Swatches: an unnamed colour becomes the swatch Orange.
    let b = frame(&mut s, 250.0, 100.0, 100.0, 100.0);
    let unnamed = s.execute("object.color", &json!({"ids": [b], "color": "#ff8000"})).unwrap()["swatch"].clone();
    assert!(s.doc().unwrap().doc.swatch(unnamed.as_str().unwrap()).unwrap().hidden);
    s.execute("swatch.addToSwatches", &json!({"swatch": unnamed, "name": "Orange"})).unwrap();
    assert_eq!(item(&s, b).fill.swatch, "Orange");
    // Add Unnamed Colors: a fill and a stroke colour become swatches.
    let c = frame(&mut s, 400.0, 100.0, 100.0, 100.0);
    s.execute("object.color", &json!({"ids": [c], "color": "#00ff00"})).unwrap();
    s.execute("object.color", &json!({"ids": [c], "color": "#0000ff", "target": "stroke"})).unwrap();
    assert!(s.execute("swatch.addUnnamed", &json!({})).unwrap()["added"].as_u64().unwrap() >= 2);
    let d = s.doc().unwrap().doc.clone();
    let ic = item(&s, c);
    for name in ["Orange", "Sunset", "Gold", ic.fill.swatch.as_str(), ic.stroke.swatch.as_str()] {
        assert!(d.swatch(name).is_some_and(|w| !w.hidden), "{name}");
    }
    // Load Swatches: a swatch exchange file that another document saved.
    let mut other = session();
    other.execute("swatch.add", &json!({"name": "Imported Red", "color": "#cc0000"})).unwrap();
    let ase = other.execute("swatch.save", &json!({"names": ["Imported Red"]})).unwrap()["base64"].clone();
    assert_eq!(s.execute("swatch.load", &json!({ "base64": ase })).unwrap()["added"], 1);
    assert!(s.doc().unwrap().doc.swatch("Imported Red").is_some_and(|w| !w.hidden));
    // Save Swatches reads the document's swatches: the same file after reopening.
    let saved = s.execute("swatch.save", &json!({})).unwrap()["base64"].clone();
    survives_save_and_reopen(&mut s, "swatches");
    assert_eq!(s.execute("swatch.save", &json!({})).unwrap()["base64"], saved);
}

#[test]
fn color_groups_and_inks_survive_save_and_reopen() {
    let mut s = session();
    s.execute("swatch.add", &json!({"name": "Brand Teal", "color": "#108080"})).unwrap();
    s.execute("swatch.add", &json!({"name": "Sky", "color": "#80c0ff"})).unwrap();
    s.execute("swatch.add", &json!({"name": "Gold", "color": {"c": 0, "m": 20, "y": 100, "k": 0}, "spot": true})).unwrap();
    s.execute("swatch.add", &json!({"name": "Silver", "color": [192, 192, 192], "spot": true})).unwrap();
    // Ink Manager: Gold printed as process, Silver an alias of Gold, then All Spots to Process.
    s.execute("ink.options", &json!({"ink": "Gold", "toProcess": true})).unwrap();
    s.execute("ink.options", &json!({"ink": "Silver", "alias": "Gold"})).unwrap();
    s.execute("ink.options", &json!({"allToProcess": true})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert!(d.inks.all_to_process);
    assert_eq!(d.inks.to_process, ["Gold"]);
    assert_eq!(d.inks.aliases, [("Silver".to_string(), "Gold".to_string())]);
    let inks = s.execute("ink.list", &json!({})).unwrap();
    assert_eq!(inks["inks"].as_array().unwrap().len(), 2, "{inks}");
    // Colour groups: two made; Silver moved into Metals; Sky taken out of Brand into a group that is ungrouped again; Metals renamed.
    s.execute("swatch.newColorGroup", &json!({"name": "Brand", "swatches": ["Brand Teal", "Sky"]})).unwrap();
    s.execute("swatch.newColorGroup", &json!({"name": "Metals", "swatches": ["Gold"]})).unwrap();
    s.execute("swatch.moveToGroup", &json!({"swatches": ["Silver"], "group": "Metals"})).unwrap();
    assert_eq!(s.execute("swatch.newColorGroup", &json!({"swatches": ["Sky"]})).unwrap()["name"], "Color Group 1");
    s.execute("swatch.ungroupColorGroup", &json!({"name": "Color Group 1"})).unwrap();
    s.execute("swatch.renameColorGroup", &json!({"name": "Metals", "to": "Metallic Inks"})).unwrap();
    let groups: Vec<Value> = s.doc().unwrap().doc.color_groups.iter().map(|g| json!({"name": g.name, "swatches": g.swatches})).collect();
    assert_eq!(groups, [json!({"name": "Brand", "swatches": ["Brand Teal"]}), json!({"name": "Metallic Inks", "swatches": ["Gold", "Silver"]})]);
    survives_save_and_reopen(&mut s, "color-groups-inks");
    assert_eq!(s.execute("ink.list", &json!({})).unwrap(), inks);
}

/// The id of the only table in the story of text frame `frame`.
fn table_id(s: &Session, frame: u64) -> u64 {
    let d = s.doc().unwrap().doc.clone();
    let tables: Vec<u64> = d.stories[&doc::StoryId(frame_story(s, frame))].tables.keys().copied().collect();
    assert_eq!(tables.len(), 1, "one table in the story");
    tables[0]
}

/// The only table in the story of text frame `frame`.
fn table_in(s: &Session, frame: u64) -> doc::Table {
    let d = s.doc().unwrap().doc.clone();
    (*d.stories[&doc::StoryId(frame_story(s, frame))].tables[&table_id(s, frame)]).clone()
}

/// The text of each cell in column `c`, top to bottom.
fn column_texts(t: &doc::Table, c: usize) -> Vec<String> {
    (0..t.nrows()).map(|r| t.cell(r, c).map_or(String::new(), |x| x.text.text.clone())).collect()
}

/// A read's answer as a list without the members that hold ids, in a fixed order: reads that walk
/// the stories go in story-id order, and reopening a file numbers the stories again.
fn sorted_without(v: &Value, keys: &[&str]) -> Vec<String> {
    let mut items: Vec<String> = without(v, keys).as_array().unwrap().iter().map(Value::to_string).collect();
    items.sort();
    items
}

/// Where each object of `ids` is among the first spread's top-level objects.
fn positions(s: &Session, ids: &Value) -> Vec<usize> {
    let stack = stack(s);
    ids.as_array().unwrap().iter().map(|i| stack.iter().position(|x| Some(*x) == i.as_u64()).unwrap()).collect()
}

/// An 8 × 8 red PNG picture made here, base64-encoded.
fn red_png() -> String {
    cmd::base64_encode(&kition_layout_render::Rendered { width: 8, height: 8, pixels: [255u8, 0, 0, 255].repeat(64) }.to_png())
}

/// A new text frame holding `text` (no caret in it): (frame id, story id).
fn text_frame(s: &mut Session, x: f64, y: f64, width: f64, height: f64, text: &str) -> (u64, u64) {
    let r = s
        .execute("frame.add", &json!({"frame": {"x": x, "y": y, "width": width, "height": height}, "content": "text", "text": text, "caret": false}))
        .unwrap();
    (id(&r), r["story"].as_u64().unwrap())
}

#[test]
fn table_rows_columns_and_merged_cells_survive_save_and_reopen() {
    let mut s = session();
    let f = id(&s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 500, "height": 700}, "content": "text"})).unwrap());
    let t = s.execute("table.insert", &json!({"rows": 3, "columns": 3, "headerRows": 1})).unwrap()["table"].as_u64().unwrap();
    let rows = [["Name", "Qty", "Note"], ["pear", "10", "p"], ["Apple", "9", "a"], ["fig", "100", "f"]];
    for (r, texts) in rows.iter().enumerate() {
        for (c, text) in texts.iter().enumerate() {
            s.execute("table.setCell", &json!({"table": t, "row": r, "column": c, "text": text})).unwrap();
        }
    }
    // Sort the body rows by quantity, largest first; then move a row and a column.
    assert_eq!(s.execute("table.sortRows", &json!({"table": t, "column": 1, "descending": true})).unwrap()["sorted"], 3);
    assert_eq!(column_texts(&table_in(&s, f), 0), ["Name", "fig", "pear", "Apple"]);
    s.execute("table.moveRow", &json!({"table": t, "from": 3, "to": 1})).unwrap();
    s.execute("table.moveColumn", &json!({"table": t, "from": 2, "to": 0})).unwrap();
    let tb = table_in(&s, f);
    assert_eq!(column_texts(&tb, 0), ["Note", "a", "f", "p"]);
    assert_eq!(column_texts(&tb, 1), ["Name", "Apple", "fig", "pear"]);
    // Drag the selected last row onto the first body row.
    let centre = |s: &Session, r: usize| {
        let d = s.doc().unwrap().doc.clone();
        let cs = s.cache.get(&d, doc::StoryId(frame_story(s, f)), None);
        let c = cs.frames[0].tables[0].cells.iter().find(|c| c.row == r && c.col == 0).unwrap().rect.center();
        let p = d.text_xf(d.item(doc::ItemId(f)).unwrap()) * c;
        json!([p.x, p.y])
    };
    let (from, to) = (centre(&s, 3), centre(&s, 1));
    s.execute("table.select", &json!({"table": t, "rows": [3, 3], "what": "row"})).unwrap();
    assert_eq!(s.execute("table.dropCells", &json!({"id": f, "from": from, "to": to})).unwrap()["moved"], 1);
    assert_eq!(column_texts(&table_in(&s, f), 1), ["Name", "pear", "Apple", "fig"]);
    // Rows: one above the first body row, one below the last, two inside; one of them deleted.
    s.execute("table.insertRowAbove", &json!({"table": t, "row": 1})).unwrap();
    s.execute("table.insertRowBelow", &json!({"table": t, "row": 4})).unwrap();
    assert_eq!(s.execute("table.insertRow", &json!({"table": t, "row": 2, "where": "below", "count": 2})).unwrap()["rows"], 8);
    assert_eq!(s.execute("table.deleteRow", &json!({"table": t, "rows": [1, 1]})).unwrap()["rows"], 7);
    assert_eq!(column_texts(&table_in(&s, f), 1), ["Name", "pear", "", "", "Apple", "fig", ""]);
    // Row heights: one exact height, two rows made even.
    s.execute("table.setRowHeight", &json!({"table": t, "row": 2, "height": 30, "mode": "exactly"})).unwrap();
    let even = s.execute("table.distributeRows", &json!({"table": t, "rows": [4, 5]})).unwrap();
    let tb = table_in(&s, f);
    assert_eq!((tb.rows[2].height, tb.rows[2].mode), (30.0, doc::RowHeightMode::Exactly));
    assert!(near(tb.rows[4].height, tb.rows[5].height) && tb.rows[5].mode == doc::RowHeightMode::Exactly, "{even}");
    // Columns: one at each side, one inside with its own width; the new first one deleted again.
    s.execute("table.insertColumnLeft", &json!({"table": t, "column": 0})).unwrap();
    s.execute("table.insertColumnRight", &json!({"table": t, "column": 3})).unwrap();
    assert_eq!(s.execute("table.insertColumn", &json!({"table": t, "column": 2, "where": "left", "width": 60})).unwrap()["columns"], 6);
    assert_eq!(s.execute("table.deleteColumn", &json!({"table": t, "columns": [0, 0]})).unwrap()["columns"], 5);
    s.execute("table.setColumnWidth", &json!({"table": t, "columns": [0, 4], "width": 90})).unwrap();
    s.execute("table.setColumnWidth", &json!({"table": t, "column": 1, "width": 50})).unwrap();
    s.execute("table.distributeColumns", &json!({"table": t, "columns": [0, 1]})).unwrap();
    let tb = table_in(&s, f);
    assert_eq!(tb.columns.iter().map(|c| c.width).collect::<Vec<_>>(), [70.0, 70.0, 90.0, 90.0, 90.0]);
    let heads: Vec<String> = (0..5).map(|c| column_texts(&tb, c)[0].clone()).collect();
    assert_eq!(heads, ["Note", "", "Name", "Qty", ""]);
    // Merges: the header's first three cells, split again side by side (two and one); the last two
    // cells of two body rows, one of them unmerged again.
    s.execute("table.merge", &json!({"table": t, "rows": [0, 0], "columns": [0, 2]})).unwrap();
    assert_eq!(table_in(&s, f).cell(0, 0).unwrap().column_span, 3);
    s.execute("table.splitVertically", &json!({"table": t, "row": 0, "column": 0})).unwrap();
    s.execute("table.merge", &json!({"table": t, "rows": [2, 2], "columns": [3, 4]})).unwrap();
    s.execute("table.merge", &json!({"table": t, "rows": [3, 3], "columns": [3, 4]})).unwrap();
    s.execute("table.unmerge", &json!({"table": t, "row": 3, "column": 3})).unwrap();
    let tb = table_in(&s, f);
    let spans: Vec<(u32, u32)> =
        [(0, 0), (0, 2), (2, 3), (3, 3), (3, 4)].iter().map(|&(r, c)| tb.cell(r, c).map(|x| (x.row_span, x.column_span)).unwrap()).collect();
    assert_eq!(spans, [(1, 2), (1, 1), (1, 2), (1, 1), (1, 1)]);
    // Table Options: border, spacing, no repeated header, alternating fills, a footer row.
    s.execute(
        "table.options",
        &json!({"table": t, "border": {"width": 2, "color": "[Black]"}, "spaceBefore": 6, "spaceAfter": 8, "repeatHeader": false,
            "altRows": {"first": 1, "firstColor": "[Black]", "firstTint": 0.1, "next": 2, "nextColor": "[Paper]"}, "footerRows": 1}),
    )
    .unwrap();
    let tb = table_in(&s, f);
    let o = &tb.options;
    assert_eq!((o.border.width, o.space_before, o.space_after, o.repeat_header), (2.0, 6.0, 8.0, false));
    assert_eq!(o.alt_rows.as_ref().map(|a| (a.first, a.next, a.first_color.clone())), Some((1, 2, "[Black]".to_string())));
    assert_eq!((tb.header_rows(), tb.footer_rows()), (1, 1));
    // Splitting a single cell one above the other adds a row that the cells beside it span.
    assert_eq!(s.execute("table.splitHorizontally", &json!({"table": t, "row": 1, "column": 0})).unwrap()["rows"], 8);
    assert_eq!(table_in(&s, f).cell(1, 1).unwrap().row_span, 2);
    // Tab in the last cell adds a row.
    s.execute("table.select", &json!({"table": t, "rows": [7, 7], "columns": [4, 4]})).unwrap();
    assert_eq!(s.execute("table.nextCell", &json!({})).unwrap(), json!({"row": 8, "column": 0}));
    assert_eq!(table_in(&s, f).nrows(), 9);
    let got = s.execute("table.get", &json!({"table": t})).unwrap();
    survives_save_and_reopen(&mut s, "table-rows-columns");
    // Get Table reads the same after reopening (ids aside).
    let t = table_id(&s, stack(&s)[0]);
    assert_eq!(without(&s.execute("table.get", &json!({"table": t})).unwrap(), &["story", "table"]), without(&got, &["story", "table"]));
}

#[test]
fn table_and_cell_styles_and_cell_options_survive_save_and_reopen() {
    let mut s = session();
    let f = id(&s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 400, "height": 400}, "content": "text"})).unwrap());
    let t = s.execute("table.insert", &json!({"rows": 2, "columns": 2, "headerRows": 1})).unwrap()["table"].as_u64().unwrap();
    s.execute("style.paragraph.add", &json!({"name": "Cell Head"})).unwrap();
    s.execute("style.cell.add", &json!({"name": "Head", "fill": "[Black]", "paragraphStyle": "Cell Head", "insets": 6})).unwrap();
    s.execute("style.cell.add", &json!({"name": "Body", "fill": "[Paper]", "vj": "center"})).unwrap();
    s.execute("style.table.add", &json!({"name": "Data", "header": "Head", "body": "Body", "border": {"width": 2, "color": "[Black]"}})).unwrap();
    s.execute("style.table.apply", &json!({"table": t, "name": "Data"})).unwrap();
    let tb = table_in(&s, f);
    let head = tb.cell(0, 0).unwrap();
    assert_eq!((tb.style.as_str(), head.style.as_str(), head.fill.as_str(), head.insets), ("Data", "Head", "[Black]", [6.0; 4]));
    assert_eq!(head.text.paras[0].style, "Cell Head");
    assert_eq!((tb.cell(2, 1).unwrap().style.as_str(), tb.cell(2, 1).unwrap().vj), ("Body", doc::VerticalJustification::Center));
    // Editing the styles updates the cells and the table that use them.
    s.execute("style.cell.edit", &json!({"name": "Head", "fill": "C=100 M=0 Y=0 K=0"})).unwrap();
    s.execute("style.table.edit", &json!({"name": "Data", "border": {"width": 4}})).unwrap();
    let tb = table_in(&s, f);
    assert_eq!((tb.cell(0, 1).unwrap().fill.as_str(), tb.options.border.width), ("C=100 M=0 Y=0 K=0", 4.0));
    // A cell style taken from a cell's look, and one applied to a single cell.
    s.execute("style.cell.add", &json!({"name": "Copied", "fromSelection": true, "table": t, "row": 1, "column": 0})).unwrap();
    s.execute("style.cell.add", &json!({"name": "Accent", "fill": "[Black]", "tint": 0.3, "stroke": {"width": 1.5, "color": "[Black]"}})).unwrap();
    assert_eq!(s.execute("style.cell.apply", &json!({"name": "Accent", "table": t, "row": 2, "column": 1})).unwrap()["cells"], 1);
    let d = s.doc().unwrap().doc.clone();
    let copied = d.styles.cell.iter().find(|c| c.name == "Copied").unwrap();
    assert_eq!((copied.fill.as_deref(), copied.vj), (Some("[Paper]"), Some(doc::VerticalJustification::Center)));
    let accent = table_in(&s, f).cell(2, 1).unwrap().clone();
    assert_eq!((accent.style.as_str(), accent.fill.as_str(), accent.fill_tint), ("Accent", "[Black]", 0.3));
    // Cell Options on one cell: fill, tint, two insets, vertical justification, text and a dashed outer stroke.
    s.execute(
        "table.setCell",
        &json!({"table": t, "row": 2, "column": 0, "fill": "[Black]", "tint": 0.5, "insets": {"top": 8, "left": 4}, "vj": "bottom", "text": "Total",
            "stroke": {"width": 2, "color": "[Black]", "type": "dashed", "edges": "outer"}}),
    )
    .unwrap();
    let c = table_in(&s, f).cell(2, 0).unwrap().clone();
    assert_eq!((c.fill.as_str(), c.fill_tint, c.text.text.as_str(), c.vj), ("[Black]", 0.5, "Total", doc::VerticalJustification::Bottom));
    assert_eq!((c.insets[0], c.insets[1]), (8.0, 4.0));
    assert!(c.strokes.iter().any(|st| st.width == 2.0 && matches!(st.kind, doc::StrokeType::Dashed { .. })), "{:?}", c.strokes);
    survives_save_and_reopen(&mut s, "table-styles");
}

#[test]
fn graphic_cells_survive_save_and_reopen() {
    let mut s = session();
    let f = id(&s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 300, "height": 300}, "content": "text"})).unwrap());
    let t = s.execute("table.insert", &json!({"rows": 1, "columns": 2})).unwrap()["table"].as_u64().unwrap();
    s.execute("table.setRowHeight", &json!({"table": t, "row": 0, "height": 100})).unwrap();
    // Two cells take a picture made here; one of them goes back to a text cell.
    let png = red_png();
    s.execute("table.placeGraphic", &json!({"table": t, "row": 0, "column": 0, "base64": png, "name": "red.png", "fit": "fill"})).unwrap();
    s.execute("table.placeGraphic", &json!({"table": t, "row": 0, "column": 1, "base64": png, "name": "red.png"})).unwrap();
    s.execute("table.textCell", &json!({"table": t, "row": 0, "column": 1})).unwrap();
    let tb = table_in(&s, f);
    assert_eq!(tb.cell(0, 0).unwrap().graphic.as_ref().map(|g| g.auto_fit), Some(doc::Fitting::FillProportionally));
    assert!(tb.cell(0, 1).unwrap().graphic.is_none());
    survives_save_and_reopen(&mut s, "graphic-cells");
}

#[test]
fn tables_made_from_text_turned_into_text_and_deleted_survive_save_and_reopen() {
    let mut s = session();
    // Text to table: three lines of comma-separated values.
    let (from_text, story) = text_frame(&mut s, 36.0, 36.0, 400.0, 150.0, "a,b\nc,d\ne,f");
    let n = story_text(&s, story).len();
    select(&mut s, story, 0, n);
    assert_eq!(s.execute("table.convertFromText", &json!({"columnSeparator": "comma"})).unwrap()["rows"], 3);
    let tb = table_in(&s, from_text);
    assert_eq!(
        (column_texts(&tb, 0), column_texts(&tb, 1)),
        (vec!["a".to_string(), "c".into(), "e".into()], vec!["b".to_string(), "d".into(), "f".into()])
    );
    // Table to text: the cells become tab-separated text.
    let r = s.execute("frame.add", &json!({"frame": {"x": 36, "y": 220, "width": 400, "height": 100}, "content": "text"})).unwrap();
    let to_text = r["story"].as_u64().unwrap();
    let t = s.execute("table.insert", &json!({"rows": 1, "columns": 2})).unwrap()["table"].as_u64().unwrap();
    s.execute("table.setCell", &json!({"table": t, "row": 0, "column": 0, "text": "left"})).unwrap();
    s.execute("table.setCell", &json!({"table": t, "row": 0, "column": 1, "text": "right"})).unwrap();
    s.execute("table.convertToText", &json!({"table": t})).unwrap();
    assert!(story_text(&s, to_text).contains("left\tright"), "{:?}", story_text(&s, to_text));
    assert!(s.doc().unwrap().doc.stories[&doc::StoryId(to_text)].tables.is_empty());
    // A story with two tables: the first one deleted.
    let (_, two) = text_frame(&mut s, 36.0, 360.0, 400.0, 300.0, "Two tables");
    let mut tables = vec![];
    for rows in [1, 2] {
        let n = story_text(&s, two).len();
        select(&mut s, two, n, n);
        tables.push(s.execute("table.insert", &json!({"rows": rows, "columns": 1})).unwrap()["table"].as_u64().unwrap());
    }
    s.execute("table.select", &json!({"table": tables[0]})).unwrap();
    s.execute("table.delete", &json!({"table": tables[0]})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    let st = &d.stories[&doc::StoryId(two)];
    assert_eq!(st.tables.keys().copied().collect::<Vec<_>>(), [tables[1]]);
    assert_eq!(st.tables[&tables[1]].nrows(), 2);
    assert!(st.text.starts_with("Two tables"), "{:?}", st.text);
    survives_save_and_reopen(&mut s, "tables-text-delete");
}

#[test]
fn footnotes_and_their_options_survive_save_and_reopen() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, 72.0, 72.0, 300.0, 400.0, "Body text with a note here and another one there.");
    let o = s
        .execute(
            "footnote.options",
            &json!({"style": "lowerRoman", "startAt": 2, "restart": "page", "prefix": "[", "suffix": "]", "rule": {"width": 100.0}}),
        )
        .unwrap();
    assert_eq!((o["style"].clone(), o["startAt"].clone(), o["rule"]["width"].clone()), (json!("lowerRoman"), json!(2), json!(100.0)));
    let at = |s: &Session, word: &str| story_text(s, story).find(word).unwrap();
    let p = at(&s, " here");
    select(&mut s, story, p, p);
    s.execute("footnote.insert", &json!({"text": "First source."})).unwrap();
    let p = at(&s, " there");
    select(&mut s, story, p, p);
    let second = s.execute("footnote.insert", &json!({})).unwrap()["id"].as_u64().unwrap();
    s.execute("footnote.setText", &json!({"story": story, "id": second, "text": "Second source."})).unwrap();
    // A third footnote, deleted again.
    let p = at(&s, " text");
    select(&mut s, story, p, p);
    let dropped = s.execute("footnote.insert", &json!({"text": "Dropped."})).unwrap()["id"].as_u64().unwrap();
    s.execute("footnote.delete", &json!({"story": story, "id": dropped})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    let st = &d.stories[&doc::StoryId(story)];
    assert_eq!(st.notes.iter().map(|n| n.text.text.as_str()).collect::<Vec<_>>(), ["First source.", "Second source."]);
    assert_eq!(st.text.matches(doc::FOOTNOTE_REF).count(), 2);
    assert_eq!((d.footnote_options.start_at, d.footnote_options.prefix.as_str()), (2, "["));
    let list = s.execute("footnote.list", &json!({})).unwrap();
    survives_save_and_reopen(&mut s, "footnotes");
    // The list and the options (Document Footnote Options with no parameters) read the same after reopening.
    assert_eq!(without(&s.execute("footnote.list", &json!({})).unwrap(), &["story", "id"]), without(&list, &["story", "id"]));
    assert_eq!(s.execute("footnote.options", &json!({})).unwrap(), o);
}

#[test]
fn endnotes_and_their_options_survive_save_and_reopen() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, 72.0, 72.0, 300.0, 300.0, "Endnotes go here and there.");
    let o = s.execute("endnote.options", &json!({"style": "upperRoman", "startAt": 3, "prefix": "(", "suffix": ")", "heading": "Notes"})).unwrap();
    assert_eq!((o["style"].clone(), o["startAt"].clone(), o["heading"].clone()), (json!("upperRoman"), json!(3), json!("Notes")));
    // The first endnote makes the endnote frame on a new last page.
    let n = story_text(&s, story).len();
    select(&mut s, story, n, n);
    let first = s.execute("endnote.insert", &json!({"text": "End one."})).unwrap();
    assert!(first["textFrame"].is_u64(), "{first}");
    assert_eq!(s.doc().unwrap().doc.page_count(), 3);
    select(&mut s, story, 0, 0);
    let edited = s.execute("endnote.insert", &json!({})).unwrap()["id"].as_u64().unwrap();
    s.execute("endnote.edit", &json!({"story": story, "id": edited, "text": "Edited."})).unwrap();
    let p = story_text(&s, story).find(" there").unwrap();
    select(&mut s, story, p, p);
    let gone = s.execute("endnote.insert", &json!({"text": "Gone."})).unwrap()["id"].as_u64().unwrap();
    s.execute("endnote.delete", &json!({"story": story, "id": gone})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    let st = &d.stories[&doc::StoryId(story)];
    assert_eq!(st.endnotes.iter().map(|n| n.text.text.as_str()).collect::<Vec<_>>(), ["Edited.", "End one."]);
    assert_eq!(st.text.matches(doc::ENDNOTE_REF).count(), 2);
    assert!(d.endnote_story.is_some());
    let list = s.execute("endnote.list", &json!({})).unwrap();
    let texts: Vec<Value> = list.as_array().unwrap().iter().map(|e| e["text"].clone()).collect();
    assert_eq!(texts, [json!("Edited."), json!("End one.")], "{list}");
    survives_save_and_reopen(&mut s, "endnotes");
    assert_eq!(without(&s.execute("endnote.list", &json!({})).unwrap(), &["story", "id"]), without(&list, &["story", "id"]));
    assert_eq!(s.execute("endnote.options", &json!({})).unwrap(), o);
}

#[test]
fn numbered_lists_bookmarks_and_table_of_contents_survive_save_and_reopen() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"pages": 3, "facingPages": false})).unwrap();
    s.execute("style.paragraph.add", &json!({"name": "Head"})).unwrap();
    let mut heads = vec![];
    for (page, text) in [(1, "Methods\nHow it was done"), (2, "Results\nWhat we found")] {
        let spread = s.doc().unwrap().doc.page_loc(page).unwrap().0;
        let r = s
            .execute(
                "frame.add",
                &json!({"spread": spread, "frame": {"x": 72, "y": 72, "width": 300, "height": 200}, "content": "text", "text": text, "caret": false}),
            )
            .unwrap();
        let story = r["story"].as_u64().unwrap();
        select(&mut s, story, 0, 0);
        s.execute("style.paragraph.apply", &json!({"name": "Head"})).unwrap();
        heads.push(story);
    }
    // Define Lists: two lists, one renamed and one deleted; a paragraph joins the renamed one.
    s.execute("list.define", &json!({"name": "Steps", "continueAcrossStories": false})).unwrap();
    s.execute("list.define", &json!({"name": "Figures"})).unwrap();
    s.execute("list.define", &json!({"name": "Steps", "rename": "Procedure"})).unwrap();
    s.execute("list.delete", &json!({"name": "Figures"})).unwrap();
    let lists: Vec<(String, bool)> = s.doc().unwrap().doc.settings.lists.iter().map(|l| (l.name.clone(), l.continue_across_stories)).collect();
    assert_eq!(lists, [("Procedure".to_string(), false)]);
    let p = story_text(&s, heads[0]).find("How").unwrap();
    select(&mut s, heads[0], p, p);
    s.execute("text.para", &json!({"attrs": {"listType": "numbers", "listName": "Procedure"}})).unwrap();
    assert_eq!(paragraph_at(&s, heads[0], p)["para"]["listName"], "Procedure");
    // Table of contents from the Head paragraphs on page 1; a heading changes and it is updated.
    let toc = s.execute("toc.generate", &json!({"styles": ["Head"], "title": "Contents", "page": 1})).unwrap();
    assert_eq!(toc["entries"], 2);
    let toc = toc["story"].as_u64().unwrap();
    let text = story_text(&s, toc);
    assert!(text.starts_with("Contents") && text.contains("Methods\t2") && text.contains("Results\t3"), "{text:?}");
    select(&mut s, heads[0], 0, 0);
    s.execute("text.insert", &json!({"text": "Our "})).unwrap();
    s.execute("toc.update", &json!({})).unwrap();
    let text = story_text(&s, toc);
    assert!(text.contains("Our Methods\t2") && text.contains("Results\t3"), "{text:?}");
    let entries = s.execute("toc.entries", &json!({"styles": ["Head"]})).unwrap();
    // Bookmarks: three made, one renamed, one deleted.
    s.execute("bookmark.add", &json!({"name": "Start", "page": 1})).unwrap();
    s.execute("bookmark.add", &json!({"page": 3})).unwrap();
    s.execute("bookmark.add", &json!({"name": "Drop", "page": 2})).unwrap();
    s.execute("bookmark.rename", &json!({"index": 1, "name": "Results page"})).unwrap();
    s.execute("bookmark.delete", &json!({"index": 2})).unwrap();
    let marks = s.execute("bookmark.list", &json!({})).unwrap();
    let names: Vec<(Value, Value)> = marks.as_array().unwrap().iter().map(|b| (b["name"].clone(), b["page"].clone())).collect();
    assert_eq!(names, [(json!("Start"), json!(0)), (json!("Results page"), json!(2))]);
    survives_save_and_reopen(&mut s, "lists-bookmarks-toc");
    assert_eq!(s.execute("toc.entries", &json!({"styles": ["Head"]})).unwrap(), entries);
    assert_eq!(s.execute("bookmark.list", &json!({})).unwrap(), marks);
}

#[test]
fn cross_references_anchors_and_formats_survive_save_and_reopen() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"pages": 3, "facingPages": false})).unwrap();
    let on_page = |s: &mut Session, page: usize, y: f64, text: &str| {
        let spread = s.doc().unwrap().doc.page_loc(page).unwrap().0;
        let r = s
            .execute(
                "frame.add",
                &json!({"spread": spread, "frame": {"x": 72, "y": y, "width": 300, "height": 100}, "content": "text", "text": text, "caret": false}),
            )
            .unwrap();
        r["story"].as_u64().unwrap()
    };
    on_page(&mut s, 2, 72.0, "Results: what we found\nDetails");
    let methods = on_page(&mut s, 1, 72.0, "Methods used");
    let src = on_page(&mut s, 0, 400.0, "See . Also .");
    // A cross-reference to the paragraph that contains "Results".
    let p = story_text(&s, src).find('.').unwrap();
    select(&mut s, src, p, p);
    s.execute("xref.insert", &json!({"paragraph": "Results"})).unwrap();
    // A named text anchor, and a cross-reference to it in a format defined here.
    let p = story_text(&s, methods).find("used").unwrap();
    select(&mut s, methods, p, p);
    let anchor = s.execute("anchor.add", &json!({"name": "methods"})).unwrap()["id"].as_u64().unwrap();
    s.execute("xref.defineFormat", &json!({"name": "Short", "definition": "(page <pageNum />)"})).unwrap();
    s.execute("xref.defineFormat", &json!({"name": "Short", "definition": "(p. <pageNum />)"})).unwrap();
    s.execute("xref.defineFormat", &json!({"name": "Named", "definition": "<txtAnchrName /> on page <pageNum />"})).unwrap();
    let p = story_text(&s, src).rfind('.').unwrap();
    select(&mut s, src, p, p);
    s.execute("xref.insert", &json!({"anchor": anchor, "format": "Named"})).unwrap();
    s.execute("xref.setFormat", &json!({"story": src, "index": 0, "format": "Short"})).unwrap();
    let xrefs = s.execute("xref.list", &json!({})).unwrap();
    let texts: Vec<(Value, Value)> = xrefs.as_array().unwrap().iter().map(|x| (x["format"].clone(), x["text"].clone())).collect();
    assert_eq!(texts, [(json!("Short"), json!("(p. 3)")), (json!("Named"), json!("methods on page 2"))]);
    let anchors = s.execute("anchor.list", &json!({})).unwrap();
    assert!(anchors.as_array().unwrap().iter().any(|a| a["name"] == "methods" && a["page"] == "2"), "{anchors}");
    let formats = s.execute("xref.formats", &json!({})).unwrap();
    let short = formats.as_array().unwrap().iter().find(|f| f["name"] == "Short").map(|f| f["definition"].clone());
    assert_eq!(short, Some(json!("(p. <pageNum />)")));
    survives_save_and_reopen(&mut s, "cross-references");
    // The reads answer the same after reopening (ids aside).
    assert_eq!(without(&s.execute("xref.list", &json!({})).unwrap(), &["story", "target"]), without(&xrefs, &["story", "target"]));
    assert_eq!(sorted_without(&s.execute("anchor.list", &json!({})).unwrap(), &["id", "story"]), sorted_without(&anchors, &["id", "story"]));
    assert_eq!(s.execute("xref.formats", &json!({})).unwrap(), formats);
}

#[test]
fn index_references_and_the_generated_index_survive_save_and_reopen() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"pages": 3, "facingPages": false})).unwrap();
    let mut stories = vec![];
    for (page, text) in ["Kerning adjusts pairs.", "Leading sets line spacing. Kerning again.", "Grids organise pages."].iter().enumerate() {
        let spread = s.doc().unwrap().doc.page_loc(page).unwrap().0;
        let r = s
            .execute(
                "frame.add",
                &json!({"spread": spread, "frame": {"x": 72, "y": 72, "width": 300, "height": 200}, "content": "text", "text": text, "caret": false}),
            )
            .unwrap();
        stories.push(r["story"].as_u64().unwrap());
    }
    // Page references: a topic from the selected word, nested topics with sort keys, and a See reference.
    select(&mut s, stories[0], 0, 7);
    s.execute("index.addReference", &json!({})).unwrap();
    select(&mut s, stories[1], 0, 0);
    s.execute("index.addReference", &json!({"topic": "Type > Leading", "sort": ["Type", "Leading"]})).unwrap();
    let p = story_text(&s, stories[1]).find("Kerning").unwrap();
    select(&mut s, stories[1], p, p);
    s.execute("index.addReference", &json!({"topic": "Kerning"})).unwrap();
    select(&mut s, stories[2], 0, 0);
    s.execute("index.addReference", &json!({"topic": "Line spacing", "range": "see", "seeTopic": "Type: Leading"})).unwrap();
    let r = s.execute("index.generate", &json!({"title": "Index", "page": 3, "frame": {"x": 72, "y": 300, "width": 300, "height": 400}})).unwrap();
    let index = r["story"].as_u64().unwrap();
    let text = story_text(&s, index);
    assert!(text.starts_with("Index\n") && text.contains("Kerning  1, 2") && text.contains("Line spacing  See Type: Leading"), "{text:?}");
    // One more reference to the end of its story, then Update Index.
    let p = story_text(&s, stories[2]).find("Grids").unwrap();
    select(&mut s, stories[2], p, p + 5);
    s.execute("index.addReference", &json!({"range": "toEndOfStory"})).unwrap();
    s.execute("index.update", &json!({})).unwrap();
    let text = story_text(&s, index);
    assert!(text.contains("Grids") && text.contains("Kerning  1, 2"), "{text:?}");
    let refs = s.execute("index.list", &json!({})).unwrap();
    assert_eq!(refs.as_array().unwrap().len(), 5, "{refs}");
    survives_save_and_reopen(&mut s, "index");
    assert_eq!(sorted_without(&s.execute("index.list", &json!({})).unwrap(), &["story"]), sorted_without(&refs, &["story"]));
}

#[test]
fn hyperlinks_survive_save_and_reopen() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, 72.0, 72.0, 300.0, 100.0, "Visit our site or write to us.");
    let button = frame(&mut s, 300.0, 300.0, 100.0, 100.0);
    let p = story_text(&s, story).find("site").unwrap();
    select(&mut s, story, p, p + 4);
    let site = s.execute("link.add", &json!({"url": "https://a.example"})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("link.edit", &json!({"id": site, "url": "https://b.example", "name": "Site"})).unwrap();
    s.execute("link.add", &json!({"page": 2, "ids": [button]})).unwrap();
    // A link to an email address, deleted again.
    let p = story_text(&s, story).find("write").unwrap();
    select(&mut s, story, p, p + 5);
    let mail = s.execute("link.add", &json!({"email": "team@example.com"})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("link.delete", &json!({"id": mail})).unwrap();
    let links = s.execute("link.list", &json!({})).unwrap();
    let names: Vec<Value> = links.as_array().unwrap().iter().map(|l| l["name"].clone()).collect();
    assert_eq!(names, [json!("Site"), json!("Page 2")], "{links}");
    assert!(links[0].to_string().contains("https://b.example"), "{links}");
    survives_save_and_reopen(&mut s, "hyperlinks");
    assert_eq!(without(&s.execute("link.list", &json!({})).unwrap(), &["id", "story"]), without(&links, &["id", "story"]));
}

#[test]
fn buttons_and_form_fields_survive_save_and_reopen() {
    let mut s = session();
    let ids: Vec<u64> = (0..6).map(|i| frame(&mut s, 72.0, 72.0 + 100.0 * i as f64, 120.0, 40.0)).collect();
    s.execute("select.set", &json!({"ids": [ids[0]]})).unwrap();
    s.execute("button.set", &json!({"ids": [ids[0]], "action": "page", "page": 1})).unwrap();
    s.execute("button.set", &json!({"ids": [ids[1]], "action": "url", "url": "https://example.com"})).unwrap();
    s.execute("button.set", &json!({"ids": [ids[2]], "action": "nextPage"})).unwrap();
    s.execute("button.clear", &json!({"ids": [ids[2]]})).unwrap();
    s.execute(
        "form.set",
        &json!({"ids": [ids[3]], "kind": "textField", "name": "Your name", "value": "Ada", "multiline": true, "required": true, "fontSize": 10}),
    )
    .unwrap();
    s.execute("form.set", &json!({"ids": [ids[4]], "kind": "comboBox", "options": ["One", "Two"], "value": "Two"})).unwrap();
    s.execute("form.set", &json!({"ids": [ids[5]], "kind": "checkBox"})).unwrap();
    s.execute("form.clear", &json!({"ids": [ids[5]]})).unwrap();
    let buttons = s.execute("button.list", &json!({})).unwrap();
    let kinds: Vec<Value> = buttons.as_array().unwrap().iter().map(|b| b["action"]["kind"].clone()).collect();
    assert_eq!(kinds, [json!("goToPage"), json!("goToUrl")], "{buttons}");
    assert!(item(&s, ids[2]).button.is_none() && item(&s, ids[5]).form_field.is_none());
    let field = item(&s, ids[3]).form_field.unwrap();
    assert_eq!((field.name.as_str(), field.value.as_str(), field.multiline, field.required, field.font_size), ("Your name", "Ada", true, true, 10.0));
    let fields = s.execute("form.list", &json!({})).unwrap();
    let combo = &fields.as_array().unwrap()[1];
    assert_eq!(
        (combo["name"].clone(), combo["value"].clone(), combo["options"].clone()),
        (json!("Combo Box 1"), json!("Two"), json!(["One", "Two"]))
    );
    survives_save_and_reopen(&mut s, "buttons-forms");
    assert_eq!(without(&s.execute("button.list", &json!({})).unwrap(), &["id"]), without(&buttons, &["id"]));
    assert_eq!(without(&s.execute("form.list", &json!({})).unwrap(), &["id"]), without(&fields, &["id"]));
}

/// 10 ms of a 440 Hz tone: 8-bit mono PCM at 8 kHz in a WAV file.
fn short_tone() -> Vec<u8> {
    let samples: Vec<u8> = (0..80).map(|i| (128.0 + 100.0 * (f64::from(i) * 440.0 * std::f64::consts::TAU / 8000.0).sin()) as u8).collect();
    let mut w = b"RIFF".to_vec();
    w.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    // PCM, one channel, 8000 samples and bytes a second, one byte a sample, 8 bits.
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&8000u32.to_le_bytes());
    w.extend_from_slice(&8000u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&8u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    w.extend_from_slice(&samples);
    w
}

#[test]
fn media_options_survive_save_and_reopen() {
    let mut s = session();
    // A video (the first bytes of an MP4 file) and a short tone, both made here.
    let clip = id(&s
        .execute("file.place", &json!({"base64": cmd::base64_encode(b"\x00\x00\x00\x18ftypmp42"), "name": "clip.mp4", "x": 100, "y": 100}))
        .unwrap());
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let tone = id(&s.execute("file.place", &json!({"base64": cmd::base64_encode(&short_tone()), "name": "tone.wav", "x": 100, "y": 400})).unwrap());
    s.execute("object.label", &json!({"ids": [clip], "label": "clip"})).unwrap();
    s.execute("object.label", &json!({"ids": [tone], "label": "tone"})).unwrap();
    s.execute("select.set", &json!({"ids": [clip, tone]})).unwrap();
    s.execute("media.options", &json!({"ids": [clip, tone], "playOnPageLoad": true, "loop": true, "controls": false})).unwrap();
    s.execute("media.options", &json!({"ids": [clip], "poster": {"base64": red_png(), "name": "poster.png"}})).unwrap();
    let m = item(&s, clip).media.unwrap();
    assert!(m.play_on_page_load && m.looping && !m.controls && m.poster.is_some(), "{m:?}");
    let t = item(&s, tone).media.unwrap();
    assert!(t.play_on_page_load && t.looping && !t.controls && t.poster.is_none(), "{t:?}");
    let got: Vec<Value> = [clip, tone].iter().map(|i| s.execute("media.get", &json!({"id": i})).unwrap()).collect();
    assert_eq!((got[0]["kind"].clone(), got[1]["kind"].clone()), (json!("video"), json!("audio")));
    survives_save_and_reopen(&mut s, "media");
    // Media reads the same after reopening; the poster is another asset id but still there.
    for (label, before) in ["clip", "tone"].iter().zip(&got) {
        let m = s.execute("object.findByLabel", &json!({"label": label})).unwrap()["ids"][0].as_u64().unwrap();
        s.execute("select.set", &json!({"ids": [m]})).unwrap();
        let after = s.execute("media.get", &json!({"id": m})).unwrap();
        assert_eq!(without(&after, &["poster"]), without(before, &["poster"]));
        assert_eq!(after["poster"].is_u64(), before["poster"].is_u64());
    }
}

#[test]
fn object_states_survive_save_and_reopen() {
    let mut s = session();
    let [a, b, c, e] = [(100.0, 100.0), (100.0, 100.0), (300.0, 100.0), (300.0, 100.0)].map(|(x, y)| frame(&mut s, x, y, 100.0, 100.0));
    s.execute("object.fill", &json!({"ids": [a], "swatch": "[Black]"})).unwrap();
    s.execute("select.set", &json!({"ids": [a, b]})).unwrap();
    let r = s.execute("state.add", &json!({"ids": [a, b]})).unwrap();
    assert_eq!(r["states"], json!(["State 1", "State 2"]));
    let group = r["id"].as_u64().unwrap();
    s.execute("state.rename", &json!({"id": group, "index": 1, "name": "Hover"})).unwrap();
    assert_eq!(s.execute("state.show", &json!({"id": group, "name": "Hover"})).unwrap()["active"], 1);
    s.execute("object.label", &json!({"ids": [group], "label": "button states"})).unwrap();
    // Two more objects become states, then are released to a plain group again.
    s.execute("select.set", &json!({"ids": [c, e]})).unwrap();
    let other = s.execute("state.add", &json!({})).unwrap()["id"].as_u64().unwrap();
    s.execute("state.release", &json!({"id": other})).unwrap();
    let g = item(&s, group);
    assert_eq!((g.states.clone(), g.active_state), (vec!["State 1".to_string(), "Hover".to_string()], 1));
    let o = item(&s, other);
    assert!(o.states.is_empty() && o.children().len() == 2);
    s.execute("select.set", &json!({"ids": [group]})).unwrap();
    let list = s.execute("state.list", &json!({"id": group})).unwrap();
    survives_save_and_reopen(&mut s, "object-states");
    let group = s.execute("object.findByLabel", &json!({"label": "button states"})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": [group]})).unwrap();
    assert_eq!(s.execute("state.list", &json!({"id": group})).unwrap(), list);
}

#[test]
fn articles_survive_save_and_reopen() {
    let mut s = session();
    let ids: Vec<u64> = (0..4).map(|i| frame(&mut s, 72.0, 72.0 + 150.0 * i as f64, 200.0, 100.0)).collect();
    assert_eq!(s.execute("article.new", &json!({"name": "Main", "ids": [ids[0], ids[1]]})).unwrap()["name"], "Main");
    s.execute("article.add", &json!({"name": "Main", "ids": [ids[2]]})).unwrap();
    s.execute("article.remove", &json!({"name": "Main", "ids": [ids[0]]})).unwrap();
    s.execute("article.options", &json!({"name": "Main", "to": "Story", "order": [ids[2], ids[1]], "export": false})).unwrap();
    assert_eq!(s.execute("article.new", &json!({"ids": [ids[3]]})).unwrap()["name"], "Article 1");
    s.execute("article.new", &json!({"name": "Drop", "ids": [ids[0]]})).unwrap();
    s.execute("article.delete", &json!({"name": "Drop"})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    let articles: Vec<(String, Vec<u64>, bool)> =
        d.articles.iter().map(|a| (a.name.clone(), a.items.iter().map(|i| i.0).collect(), a.export)).collect();
    assert_eq!(articles, [("Story".to_string(), vec![ids[2], ids[1]], false), ("Article 1".to_string(), vec![ids[3]], true)]);
    let read = |s: &Session, v: &Value| -> Vec<(Value, Vec<usize>, Value)> {
        v.as_array().unwrap().iter().map(|a| (a["name"].clone(), positions(s, &a["items"]), a["export"].clone())).collect()
    };
    let list = s.execute("article.list", &json!({})).unwrap();
    let before = read(&s, &list);
    survives_save_and_reopen(&mut s, "articles");
    // The articles read the same after reopening, their objects at the same places.
    let after = s.execute("article.list", &json!({})).unwrap();
    assert_eq!(read(&s, &after), before);
}

#[test]
fn xml_tags_structure_and_dtd_survive_save_and_reopen() {
    let mut s = session();
    s.execute("style.paragraph.add", &json!({"name": "Head"})).unwrap();
    for name in ["story", "aside", "drop"] {
        s.execute("xml.newTag", &json!({ "name": name })).unwrap();
    }
    let (a, story) = text_frame(&mut s, 72.0, 72.0, 328.0, 78.0, "Title A\nBody & more");
    select(&mut s, story, 0, 0);
    s.execute("style.paragraph.apply", &json!({"name": "Head"})).unwrap();
    let (b, note) = text_frame(&mut s, 72.0, 300.0, 328.0, 50.0, "See the glossary entry");
    let c = frame(&mut s, 72.0, 400.0, 100.0, 100.0);
    s.execute("xml.tag", &json!({"tag": "story", "ids": [a]})).unwrap();
    s.execute("xml.tag", &json!({"tag": "note", "ids": [b]})).unwrap();
    s.execute("xml.tag", &json!({"tag": "drop", "ids": [c]})).unwrap();
    // Deleting a tag untags its frame; the frame is tagged again with another one.
    s.execute("xml.deleteTag", &json!({"name": "drop"})).unwrap();
    assert!(item(&s, c).xml_tag.is_empty());
    s.execute("xml.tag", &json!({"tag": "figure", "ids": [c]})).unwrap();
    s.execute("xml.mapStyle", &json!({"style": "Head", "tag": "title"})).unwrap();
    let p = story_text(&s, note).find("glossary").unwrap();
    select(&mut s, note, p, p + 8);
    s.execute("xml.tagText", &json!({"tag": "term"})).unwrap();
    assert_eq!(chars_at(&s, note, p + 8)["over"]["xmlTag"], "term");
    let d = s.doc().unwrap().doc.clone();
    assert_eq!([a, b, c].map(|i| item(&s, i).xml_tag), ["story", "note", "figure"]);
    assert_eq!(d.xml.style_map, [("Head".to_string(), "title".to_string())]);
    // A DTD loaded and validated, deleted, then a second one loaded that also declares the figure.
    let dtd = "<!ELEMENT doc (story, note)><!ELEMENT story (#PCDATA | title)*><!ELEMENT title (#PCDATA)><!ELEMENT note (#PCDATA | term)*><!ELEMENT term (#PCDATA)>";
    assert_eq!(s.execute("xml.loadDtd", &json!({ "text": dtd })).unwrap()["elements"], 5);
    let first = s.execute("xml.validate", &json!({})).unwrap();
    assert_eq!(first["valid"], false, "the figure is not declared: {first}");
    s.execute("xml.deleteDtd", &json!({})).unwrap();
    assert_eq!(s.execute("xml.tags", &json!({})).unwrap()["dtd"], false);
    let dtd = format!("{}<!ELEMENT figure (#PCDATA)>", dtd.replace("(story, note)", "(story, note, figure)"));
    assert_eq!(s.execute("xml.loadDtd", &json!({ "text": dtd })).unwrap()["elements"], 6);
    let tags = s.execute("xml.tags", &json!({})).unwrap();
    let names: Vec<&str> = tags["tags"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(["story", "aside", "note", "figure", "title", "term", "doc"].iter().all(|n| names.contains(n)) && !names.contains(&"drop"), "{tags}");
    assert_eq!((tags["root"].clone(), tags["dtd"].clone()), (json!("doc"), json!(true)));
    let structure = s.execute("xml.structure", &json!({})).unwrap();
    let elements: Vec<Value> = structure["elements"].as_array().unwrap().iter().map(|e| e["tag"].clone()).collect();
    assert_eq!(elements, [json!("story"), json!("note"), json!("figure")]);
    let valid = s.execute("xml.validate", &json!({})).unwrap();
    survives_save_and_reopen(&mut s, "xml-structure");
    assert_eq!(s.execute("xml.tags", &json!({})).unwrap(), tags);
    assert_eq!(without(&s.execute("xml.structure", &json!({})).unwrap(), &["id"]), without(&structure, &["id"]));
    assert_eq!(s.execute("xml.validate", &json!({})).unwrap(), valid);
}

#[test]
fn editorial_notes_survive_save_and_reopen() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, 72.0, 72.0, 300.0, 100.0, "The cat sat on the mat.");
    let at = |s: &Session, word: &str| story_text(s, story).find(word).unwrap();
    let p = at(&s, " sat");
    select(&mut s, story, p, p);
    let kept = s.execute("note.new", &json!({"text": "Check this", "author": "Ann"})).unwrap()["id"].as_u64().unwrap();
    s.execute("note.edit", &json!({"story": story, "id": kept, "text": "Checked", "author": "Bob"})).unwrap();
    let p = at(&s, " on");
    select(&mut s, story, p, p);
    let gone = s.execute("note.new", &json!({"text": "Remove me"})).unwrap()["id"].as_u64().unwrap();
    s.execute("note.delete", &json!({"story": story, "id": gone})).unwrap();
    // A note whose text becomes part of the story.
    let p = at(&s, " mat");
    select(&mut s, story, p, p);
    let inline = s.execute("note.new", &json!({"text": " big"})).unwrap()["id"].as_u64().unwrap();
    s.execute("note.convertToText", &json!({"story": story, "id": inline})).unwrap();
    assert_eq!(story_text(&s, story).replace(doc::NOTE_MARK, ""), "The cat sat on the big mat.");
    let d = s.doc().unwrap().doc.clone();
    let notes: Vec<(String, String)> = d.stories[&doc::StoryId(story)].editorial.iter().map(|n| (n.text.clone(), n.author.clone())).collect();
    assert_eq!(notes, [("Checked".to_string(), "Bob".to_string())]);
    let list = s.execute("note.list", &json!({})).unwrap();
    survives_save_and_reopen(&mut s, "editorial-notes");
    assert_eq!(without(&s.execute("note.list", &json!({})).unwrap(), &["story", "id"]), without(&list, &["story", "id"]));
}

#[test]
fn tracked_changes_survive_save_and_reopen() {
    let mut s = session();
    let (_, one) = text_frame(&mut s, 72.0, 72.0, 400.0, 60.0, "The cat sat");
    let (_, two) = text_frame(&mut s, 72.0, 200.0, 400.0, 60.0, "Alpha beta");
    let (_, three) = text_frame(&mut s, 72.0, 320.0, 400.0, 60.0, "Red green blue");
    assert_eq!(s.execute("change.track", &json!({"on": true})).unwrap()["on"], true);
    // One: "cat" replaced by "dog"; the deletion accepted; " down" typed; the "dog" insertion rejected.
    select(&mut s, one, 4, 7);
    s.execute("text.insert", &json!({"text": "dog"})).unwrap();
    assert_eq!(story_text(&s, one), "The catdog sat");
    s.execute("change.accept", &json!({"story": one, "start": 4})).unwrap();
    let n = story_text(&s, one).len();
    select(&mut s, one, n, n);
    s.execute("text.insert", &json!({"text": " down"})).unwrap();
    s.execute("change.reject", &json!({"story": one, "start": 4})).unwrap();
    assert_eq!(story_text(&s, one), "The  sat down");
    // Two: "beta" replaced by "gamma", every change accepted.
    select(&mut s, two, 6, 10);
    s.execute("text.insert", &json!({"text": "gamma"})).unwrap();
    assert_eq!(s.execute("change.acceptAll", &json!({ "story": two })).unwrap()["changes"], 2);
    assert_eq!(story_text(&s, two), "Alpha gamma");
    // Three: "green " deleted and " violet" added; the addition accepted, the rest rejected.
    select(&mut s, three, 4, 10);
    s.execute("text.delete", &json!({})).unwrap();
    let n = story_text(&s, three).len();
    select(&mut s, three, n, n);
    s.execute("text.insert", &json!({"text": " violet"})).unwrap();
    let p = story_text(&s, three).find(" violet").unwrap();
    s.execute("change.accept", &json!({"story": three, "start": p})).unwrap();
    assert_eq!(s.execute("change.rejectAll", &json!({ "story": three })).unwrap()["changes"], 1);
    assert_eq!(story_text(&s, three), "Red green blue violet");
    // Still tracking, " down" is a pending insertion.
    let changes = s.execute("change.list", &json!({})).unwrap();
    let pending: Vec<(Value, Value)> = changes.as_array().unwrap().iter().map(|c| (c["kind"].clone(), c["text"].clone())).collect();
    assert_eq!(pending, [(json!("inserted"), json!(" down"))]);
    assert!(s.doc().unwrap().doc.settings.track_changes);
    survives_save_and_reopen(&mut s, "tracked-changes");
    assert_eq!(without(&s.execute("change.list", &json!({})).unwrap(), &["story"]), without(&changes, &["story"]));
}

#[test]
fn conditional_text_and_conditions_survive_save_and_reopen() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, 72.0, 72.0, 400.0, 100.0, "Print only. Web only. Draft only. Always.");
    s.execute("condition.new", &json!({"name": "Print", "color": [255, 0, 0]})).unwrap();
    s.execute("condition.new", &json!({"name": "Web", "hidden": true})).unwrap();
    s.execute("condition.new", &json!({"name": "Draft"})).unwrap();
    s.execute("condition.options", &json!({"name": "Print", "to": "Paper", "color": [0, 0, 255]})).unwrap();
    s.execute("condition.options", &json!({"name": "Web", "to": "Online"})).unwrap();
    let range = |s: &Session, words: &str| {
        let p = story_text(s, story).find(words).unwrap();
        (p, p + words.len())
    };
    for (words, condition) in [("Print only.", "Paper"), ("Web only.", "Online"), ("Draft only.", "Draft")] {
        let (a, b) = range(&s, words);
        select(&mut s, story, a, b);
        s.execute("condition.apply", &json!({ "name": condition })).unwrap();
    }
    // A condition deleted: its text stays, without the condition.
    s.execute("condition.delete", &json!({"name": "Draft"})).unwrap();
    let conditions = |s: &Session, words: &str| chars_at(s, story, range(s, words).1)["over"].get("conditions").cloned().unwrap_or(Value::Null);
    assert_eq!(
        ["Print only.", "Web only.", "Draft only.", "Always."].map(|w| conditions(&s, w)),
        [json!(["Paper"]), json!(["Online"]), Value::Null, Value::Null]
    );
    let list = s.execute("condition.list", &json!({})).unwrap();
    assert_eq!(list, json!([{"name": "Paper", "color": [0, 0, 255]}, {"name": "Online", "color": list[1]["color"].clone(), "hidden": true}]));
    survives_save_and_reopen(&mut s, "conditional-text");
    assert_eq!(s.execute("condition.list", &json!({})).unwrap(), list);
}

#[test]
fn spelling_dictionary_and_corrections_survive_save_and_reopen() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, 72.0, 72.0, 400.0, 100.0, "Teh quick brwon fox met a zorp and a kitionese.");
    assert_eq!(s.execute("spelling.setWords", &json!({"words": ["Zorp", "blorf"]})).unwrap()["words"], 2);
    s.execute("spelling.addWord", &json!({"word": "Kitionese"})).unwrap();
    let p = story_text(&s, story).find("brwon").unwrap();
    s.execute("spelling.change", &json!({"story": story, "start": p, "end": p + 5, "to": "brown"})).unwrap();
    assert_eq!(story_text(&s, story), "Teh quick brown fox met a zorp and a kitionese.");
    let words = s.execute("spelling.words", &json!({})).unwrap();
    assert_eq!(words, json!(["blorf", "zorp", "kitionese"]));
    let check = s.execute("spelling.check", &json!({})).unwrap();
    let flagged: Vec<Value> = check.as_array().unwrap().iter().map(|w| w["word"].clone()).collect();
    assert_eq!(flagged, [json!("Teh")], "{check}");
    survives_save_and_reopen(&mut s, "spelling");
    assert_eq!(s.execute("spelling.words", &json!({})).unwrap(), words);
    assert_eq!(without(&s.execute("spelling.check", &json!({})).unwrap(), &["story", "frame"]), without(&check, &["story", "frame"]));
}

#[test]
fn find_and_change_of_text_and_objects_survive_save_and_reopen() {
    let mut s = session();
    let (_, a) = text_frame(&mut s, 72.0, 72.0, 400.0, 100.0, "The cat sat on the mat. The cat ran.");
    let (_, b) = text_frame(&mut s, 72.0, 200.0, 400.0, 100.0, "A cat and a dog.");
    let shapes: Vec<u64> = (0..3).map(|i| frame(&mut s, 72.0 + 120.0 * i as f64, 400.0, 100.0, 100.0)).collect();
    s.execute("object.fill", &json!({"ids": [shapes[0], shapes[1]], "swatch": "[Black]"})).unwrap();
    // Change All in text: every "cat" becomes "dog"; "mat" becomes "rug" at 18 pt.
    assert_eq!(s.execute("edit.replace", &json!({"text": "cat", "replacement": "dog", "all": true, "scope": "document"})).unwrap()["replaced"], 3);
    s.execute("edit.replace", &json!({"text": "mat", "replacement": "rug", "all": true, "scope": "document", "attrs": {"fontSize": 18}})).unwrap();
    assert_eq!((story_text(&s, a), story_text(&s, b)), ("The dog sat on the rug. The dog ran.".to_string(), "A dog and a dog.".to_string()));
    let p = story_text(&s, a).find("rug").unwrap();
    assert_eq!(chars_at(&s, a, p + 3)["over"]["fontSize"], 18.0);
    // Change All for objects: the black ones become paper-filled, 50% opaque, with a 3 pt stroke.
    let changed =
        s.execute("edit.replaceObjects", &json!({"fill": "[Black]", "change": {"fill": "[Paper]", "strokeWidth": 3, "opacity": 0.5}})).unwrap();
    assert_eq!(changed["changed"], 2);
    let it = item(&s, shapes[1]);
    assert_eq!((it.fill.swatch.as_str(), it.stroke.width, it.opacity), ("[Paper]", 3.0, 0.5));
    // Find and Find Object read the document: the matches and the objects found, before and after reopening.
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let found = s.execute("edit.find", &json!({"text": "dog", "scope": "document"})).unwrap();
    assert_eq!(found["count"], 4);
    let objects = s.execute("edit.findObjects", &json!({"fill": "[Paper]", "select": false})).unwrap();
    let at = positions(&s, &objects["ids"]);
    assert_eq!(at, [2, 3]);
    survives_save_and_reopen(&mut s, "find-change");
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let again = s.execute("edit.find", &json!({"text": "dog", "scope": "document"})).unwrap();
    assert_eq!(again["count"], found["count"]);
    assert_eq!(sorted_without(&again["matches"], &["story"]), sorted_without(&found["matches"], &["story"]));
    let objects = s.execute("edit.findObjects", &json!({"fill": "[Paper]", "select": false})).unwrap();
    assert_eq!(positions(&s, &objects["ids"]), at);
}

#[test]
fn book_chapters_numbering_and_synchronized_styles_survive_save_and_reopen() {
    let dir = std::env::temp_dir().join(format!("kition-layout-roundtrip-book-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = |n: &str| dir.join(n).to_string_lossy().to_string();
    let mut s = Session::new();
    // Three chapters made with commands; the second holds the styles and the swatch the book shares.
    for (name, pages) in [("one.klayout", 3), ("two.klayout", 2), ("three.klayout", 1)] {
        s.execute("file.new", &json!({ "pages": pages })).unwrap();
        if name == "two.klayout" {
            s.execute("style.paragraph.add", &json!({"name": "Chapter Head", "chars": {"fontSize": 20}})).unwrap();
            s.execute("style.character.add", &json!({"name": "Term", "chars": {"fontStyle": "Italic"}})).unwrap();
            s.execute("swatch.add", &json!({"name": "Book Blue", "color": "#2050a0"})).unwrap();
        }
        s.execute("file.saveAs", &json!({"path": path(name)})).unwrap();
    }
    // The book: chapters added (one at the front), one removed, the second made the style source.
    s.execute("book.new", &json!({"path": path("book.dcbook")})).unwrap();
    s.execute("book.add", &json!({"path": path("two.klayout")})).unwrap();
    s.execute("book.add", &json!({"path": path("three.klayout")})).unwrap();
    s.execute("book.add", &json!({"path": path("one.klayout"), "at": 0})).unwrap();
    s.execute("book.remove", &json!({"index": 2})).unwrap();
    s.execute("book.styleSource", &json!({"index": 1})).unwrap();
    let list = s.execute("book.list", &json!({})).unwrap();
    let docs: Vec<(Value, Value)> = list["documents"].as_array().unwrap().iter().map(|d| (d["pages"].clone(), d["firstPage"].clone())).collect();
    assert_eq!((list["styleSource"].clone(), docs), (json!(1), vec![(json!(3), json!(1)), (json!(2), json!(4))]));
    assert_eq!(s.execute("book.paginate", &json!({})).unwrap()["pages"], 5);
    assert_eq!(s.execute("book.syncStyles", &json!({})).unwrap()["synced"], 1);
    assert_eq!(s.execute("book.exportPdf", &json!({})).unwrap()["pages"], 5);
    // Closing the book and opening its file again: the same chapters, order and style source.
    s.execute("book.close", &json!({})).unwrap();
    assert!(s.book.is_none());
    assert_eq!(s.execute("book.open", &json!({"path": path("book.dcbook")})).unwrap()["documents"], 2);
    assert_eq!(s.execute("book.list", &json!({})).unwrap(), list);
    assert_eq!(s.execute("book.exportPdf", &json!({})).unwrap()["pages"], 5);
    // The chapters the book wrote: the synchronized styles and the continued numbering, each
    // surviving save and reopen.
    s.execute("file.open", &json!({"path": path("one.klayout")})).unwrap();
    let d = s.doc().unwrap().doc.clone();
    assert!(d.styles.para("Chapter Head").is_some() && d.styles.character.iter().any(|c| c.name == "Term"));
    assert!(d.swatches.iter().any(|w| w.name == "Book Blue"));
    survives_save_and_reopen(&mut s, "book-chapter-one");
    s.execute("file.open", &json!({"path": path("two.klayout")})).unwrap();
    assert_eq!(s.doc().unwrap().doc.page_name(0), "4");
    survives_save_and_reopen(&mut s, "book-chapter-two");
    std::fs::remove_dir_all(&dir).ok();
}
