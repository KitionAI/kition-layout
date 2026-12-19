//! Ordered server batches carried through Layout's exported KDM state port.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_kit::kdm::live_port::LiveRequest;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

const FILE: &str = "Writers.klayout";

fn write(doc: &mut LayoutDocument, request: LiveRequest) {
    request.through(|ticket| doc.import_changes(ticket), str::to_owned).unwrap();
}

fn read(doc: &mut LayoutDocument, request: LiveRequest) -> Vec<u8> {
    request.through(|ticket| doc.export_changes(ticket), str::to_owned).unwrap()
}

fn checkpoint(doc: &mut LayoutDocument) -> LayoutDocument {
    let file = doc.save(Some(FILE)).unwrap();
    let snapshot = doc.snapshot().unwrap();
    let blobs = doc.blobs().unwrap();
    let mut back = LayoutDocument::open_with_kdm_state(FILE, &file, &snapshot, &blobs).unwrap();
    assert_eq!(back.version().unwrap(), doc.version().unwrap());
    assert!(back.snapshot().unwrap() == snapshot, "cold snapshot bytes");
    assert!(back.save(Some(FILE)).unwrap() == file, "cold file bytes");
    back
}

fn submit(docs: &mut [LayoutDocument], who: usize, seq: &mut u64) {
    let changes = read(&mut docs[who], LiveRequest::Export);
    if changes.is_empty() {
        return;
    }
    *seq += 1;
    for (index, doc) in docs.iter_mut().enumerate() {
        if index == who {
            write(doc, LiveRequest::Accept(*seq, changes.clone()));
        } else {
            write(doc, LiveRequest::Receive(*seq, changes.clone(), None));
        }
    }
}

fn frame(doc: &mut LayoutDocument, x: u32) -> Value {
    doc.execute("frame.add", json!({"frame":{"x": x, "y": 50, "width": 80.0, "height": 130.0},"content":"text","text":"ab"})).unwrap()
}

fn type_at(doc: &mut LayoutDocument, story: &Value, at: usize, text: &str) {
    doc.execute("text.select", json!({"story":story,"anchor":at,"focus":at})).unwrap();
    doc.execute("text.insert", json!({"text":text,"raw":true})).unwrap();
}

#[test]
fn live_editing_two_writers_thread_and_personal_multi_object_undo() {
    let mut a = LayoutDocument::create(FILE, 612, 792).unwrap();
    let first = frame(&mut a, 10);
    let second = frame(&mut a, 160);
    let third = frame(&mut a, 300);
    let b = checkpoint(&mut a);
    let mut docs = [a, b];
    for d in &mut docs {
        write(d, LiveRequest::Start(0));
    }
    let mut seq = 0;
    docs[0].execute("object.opacity", json!({"ids":[first["id"],second["id"]],"opacity":0.25})).unwrap();
    let batch = read(&mut docs[0], LiveRequest::Export);
    let objects: Vec<Vec<String>> = serde_json::from_slice(&read(&mut docs[1], LiveRequest::TouchedObjects(vec![batch]))).unwrap();
    assert!(objects[0].len() >= 2);
    docs[1].execute("object.opacity", json!({"ids":[third["id"]],"opacity":0.6})).unwrap();
    submit(&mut docs, 0, &mut seq);
    submit(&mut docs, 1, &mut seq);
    fn opacities(doc: &LayoutDocument) -> Vec<f64> {
        doc.inspect().unwrap()["spreads"][0]["items"].as_array().unwrap().iter().map(|i| i["opacity"].as_f64().unwrap_or(1.0)).collect()
    }
    // Inspect reads the stored f32 opacity as its shortest decimal: 0.6 as written.
    assert_eq!(opacities(&docs[0]), [0.25, 0.25, 0.6]);
    assert!(docs[0].undo().unwrap().0);
    submit(&mut docs, 0, &mut seq);
    assert_eq!(opacities(&docs[1]), [1.0, 1.0, 0.6]);
    for (doc, text) in docs.iter_mut().zip(["雪", "🌙"]) {
        type_at(doc, &first["story"], 1, text);
    }
    submit(&mut docs, 0, &mut seq);
    submit(&mut docs, 1, &mut seq);
    for d in &docs {
        assert_eq!(d.inspect().unwrap()["stories"][0]["preview"], "a雪🌙b");
    }
    assert!(docs[1].undo().unwrap().0);
    submit(&mut docs, 1, &mut seq);
    assert_eq!(docs[0].inspect().unwrap()["stories"][0]["preview"], "a雪b");
}

#[test]
fn live_editing_three_writers_soak_checkpoint_and_late_join() {
    let mut a = LayoutDocument::create(FILE, 612, 792).unwrap();
    let frames = [frame(&mut a, 10), frame(&mut a, 130), frame(&mut a, 250)];
    let b = checkpoint(&mut a);
    let mut docs = vec![a, b];
    let mut seq = 0;
    for d in &mut docs {
        write(d, LiveRequest::Start(seq));
        assert!(read(d, LiveRequest::Export).is_empty());
    }
    type_at(&mut docs[0], &frames[0]["story"], 0, "join");
    submit(&mut docs, 0, &mut seq);
    let mut late = checkpoint(&mut docs[1]);
    write(&mut late, LiveRequest::Start(seq));
    assert!(read(&mut late, LiveRequest::Export).is_empty());
    docs.push(late);
    let mut seed = 971u32;
    for _ in 0..48 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let who = (seed >> 16) as usize % 3;
        let f = &frames[(seed >> 8) as usize % 3];
        if seed & 1 == 0 {
            type_at(&mut docs[who], &f["story"], 0, "x");
        } else {
            docs[who].execute("object.opacity", json!({"ids":[f["id"]],"opacity":(seed % 100) as f64 / 100.0})).unwrap();
        }
        submit(&mut docs, (seed >> 24) as usize % 3, &mut seq);
    }
    for who in 0..3 {
        submit(&mut docs, who, &mut seq);
    }
    let agreed = docs[0].snapshot().unwrap();
    for d in &mut docs {
        assert!(read(d, LiveRequest::Export).is_empty());
        assert!(d.snapshot().unwrap() == agreed);
        assert!(checkpoint(d).snapshot().unwrap() == agreed);
    }
}

#[test]
fn live_editing_remote_typing_moves_the_threaded_story_selection() {
    let mut a = LayoutDocument::create(FILE, 612, 792).unwrap();
    let first = frame(&mut a, 10);
    a.execute("frame.thread", json!({"from":first["id"],"frame":{"x": 200, "y": 70, "width": 120, "height": 180}})).unwrap();
    let b = checkpoint(&mut a);
    let mut docs = [a, b];
    for d in &mut docs {
        write(d, LiveRequest::Start(0));
    }
    docs[0].execute("text.select", json!({"story":first["story"],"anchor":2,"focus":1})).unwrap();
    type_at(&mut docs[1], &first["story"], 0, "雪");
    submit(&mut docs, 1, &mut 0);
    let inspected = docs[0].inspect().unwrap();
    assert_eq!(inspected["selection"]["text"]["anchor"], 5);
    assert_eq!(inspected["selection"]["text"]["focus"], 4);
    assert_eq!(inspected["selection"]["selectedText"], "b");
    assert_eq!(inspected["stories"][0]["frames"].as_array().unwrap().len(), 2);
}

#[test]
fn live_editing_concurrent_new_frames_keep_distinct_numbers_on_reopen() {
    let mut a = LayoutDocument::create(FILE, 612, 792).unwrap();
    let mut b = checkpoint(&mut a);
    for doc in [&mut a, &mut b] {
        write(doc, LiveRequest::Start(0));
    }
    let left = frame(&mut a, 10);
    let right = frame(&mut b, 180);
    a.execute("select.set", json!({"ids":[left["id"]]})).unwrap();
    b.execute("select.set", json!({"ids":[right["id"]]})).unwrap();
    let first = read(&mut a, LiveRequest::Export);
    let receive = kition_kit::session::__live_receive(&b, 1, &first);
    write(&mut b, receive);
    write(&mut a, LiveRequest::Accept(1, first));
    let second = read(&mut b, LiveRequest::Export);
    let receive = kition_kit::session::__live_receive(&a, 2, &second);
    write(&mut a, receive);
    write(&mut b, LiveRequest::Accept(2, second));
    for (doc, x) in [(&a, 10.), (&b, 180.)] {
        let inspected = doc.inspect().unwrap();
        let selected = &inspected["selection"]["items"][0];
        let items = inspected["spreads"][0]["items"].as_array().unwrap();
        assert_eq!(
            items.iter().find(|it| &it["id"] == selected).unwrap()["area"]["x"].as_f64(),
            Some(x),
            "the selection follows the same frame through renumbering"
        );
    }
    let mut reopened = checkpoint(&mut b);
    let info = reopened.inspect().unwrap();
    let items = info["spreads"][0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_ne!(items[0]["id"], items[1]["id"]);
    assert!(reopened.snapshot().unwrap() == a.snapshot().unwrap());
}
