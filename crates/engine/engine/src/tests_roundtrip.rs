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
