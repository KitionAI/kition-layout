//! Comment threads on text (comments-by-hand-1216, H1, H5, H8): a thread on the exact characters a
//! person selected in a story (or the word at the caret), its quote and page; the range follows edits (moves, widens,
//! narrows), and with all its text gone the thread is kept and listed as having lost its place;
//! one undo takes the edit and the range back together; saved and reopened as it was; its mark is
//! wherever the story's text is set now, in a thread of frames too.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

fn thread(doc: &mut LayoutDocument, id: &Value) -> Value {
    let list = doc.execute("comment.list", json!({})).unwrap();
    list["threads"].as_array().unwrap().iter().find(|t| &t["id"] == id).unwrap().clone()
}

fn range(doc: &mut LayoutDocument, id: &Value) -> (u64, u64) {
    let anchor = thread(doc, id)["anchor"].clone();
    (anchor["range"]["start"].as_u64().unwrap(), anchor["range"]["end"].as_u64().unwrap())
}

fn select(doc: &mut LayoutDocument, story: &Value, anchor: usize, focus: usize) {
    doc.execute("text.select", json!({"story": story, "anchor": anchor, "focus": focus})).unwrap();
}

#[test]
fn a_thread_on_selected_text_follows_its_text_and_is_kept_when_the_text_goes() {
    let mut doc = LayoutDocument::create("Text.klayout", 612, 792).unwrap();
    let frame = doc
        .execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 400, "height": 128},"content":"text","text":"Auroras appear when charged particles meet the air."}))
        .unwrap();
    let story = frame["story"].clone();
    // "charged" is bytes 20..27, characters 20..27.
    select(&mut doc, &story, 20, 27);
    let mut selected = doc.comment_selection().unwrap();
    assert_eq!(selected.as_object_mut().unwrap().remove("pageNumber"), Some(json!(1)), "the page's number, for the label");
    assert_eq!(selected["field"], "text");
    assert_eq!(selected["range"], json!({"start": 20, "end": 27}));
    assert_eq!(selected["quote"], "charged");
    assert!(selected["page"].is_string(), "the page the text is on: {selected}");
    let added = doc.execute("comment.add", json!({"body": "Which particles?", "anchor": selected})).unwrap();
    let id = added["thread"].clone();
    let listed = thread(&mut doc, &id);
    assert_eq!(listed["anchor"], selected, "comment.list gives the anchor back as it was made");
    assert_eq!(listed["orphaned"], false);
    let rects = doc.comment_rects(&listed["anchor"]);
    assert!(rects.as_array().is_some_and(|r| !r.is_empty()), "the text's mark: {rects}");

    // Typing inside widens it; deleting part of it narrows it; typing before it moves it.
    select(&mut doc, &story, 23, 23);
    doc.execute("text.insert", json!({"text": "XY"})).unwrap();
    assert_eq!(range(&mut doc, &id), (20, 29));
    select(&mut doc, &story, 20, 24);
    doc.execute("text.delete", json!({})).unwrap();
    assert_eq!(range(&mut doc, &id), (20, 25));
    select(&mut doc, &story, 0, 0);
    doc.execute("text.insert", json!({"text": "Q"})).unwrap();
    assert_eq!(range(&mut doc, &id), (21, 26));
    // Text typed at either end is outside it.
    select(&mut doc, &story, 26, 26);
    doc.execute("text.insert", json!({"text": "!"})).unwrap();
    assert_eq!(range(&mut doc, &id), (21, 26));
    let text = doc.execute("story.get", json!({"story": story})).unwrap()["text"].as_str().unwrap().to_owned();
    assert_eq!(text.chars().skip(21).take(5).collect::<String>(), "Yrged");

    // All of it deleted (and more): kept, empty, orphaned, with its quote.
    select(&mut doc, &story, 18, 30);
    doc.execute("text.delete", json!({})).unwrap();
    let gone = thread(&mut doc, &id);
    assert_eq!(gone["orphaned"], true);
    assert_eq!(gone["anchor"]["range"]["start"], gone["anchor"]["range"]["end"]);
    assert_eq!(gone["anchor"]["quote"], "charged");
    assert_eq!(gone["comments"][0]["body"], "Which particles?");
    // One undo gives the text and the range back.
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(thread(&mut doc, &id)["orphaned"], false);
    assert_eq!(range(&mut doc, &id), (21, 26));

    // Saved in the layout's own file and back after reopening.
    let before = thread(&mut doc, &id);
    let file = doc.save(None).unwrap();
    let mut back = LayoutDocument::open("Text.klayout", &file).unwrap();
    assert_eq!(thread(&mut back, &id), before);
}

#[test]
fn a_text_anchor_is_checked_and_its_quote_read_from_the_text() {
    let mut doc = LayoutDocument::create("Checks.klayout", 612, 792).unwrap();
    let frame =
        doc.execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 400, "height": 128},"content":"text","text":"Short text"})).unwrap();
    select(&mut doc, &frame["story"], 0, 5);
    let anchor = doc.comment_selection().unwrap();
    let owner = anchor["ids"][0].clone();
    let page = anchor["page"].clone();
    let other = doc.execute("frame.add", json!({"frame":{"x": 72, "y": 300, "width": 400, "height": 128},"content":"text","text":"Other"})).unwrap();
    select(&mut doc, &other["story"], 0, 2);
    let other = doc.comment_selection().unwrap()["ids"][0].clone();
    // Without a quote the engine reads it from the text.
    let added =
        doc.execute("comment.add", json!({"body": "x", "anchor": {"ids": [owner], "field": "text", "range": {"start": 6, "end": 10}}})).unwrap();
    assert_eq!(thread(&mut doc, &added["thread"])["anchor"]["quote"], "text");
    let refused = [
        json!({"ids": [owner], "field": "body", "range": {"start": 0, "end": 1}}),
        json!({"ids": [owner], "field": "text", "range": {"start": 0, "end": 11}}),
        json!({"ids": [owner], "field": "text", "range": {"start": 3, "end": 3}}),
        json!({"ids": [owner], "field": "text"}),
        json!({"ids": [owner], "field": "text", "range": {"start": 0, "end": 1}, "point": {"x": 1, "y": 1}}),
        json!({"ids": [owner, other], "field": "text", "range": {"start": 0, "end": 1}, "page": page}),
        json!({"ids": ["nope"], "field": "text", "range": {"start": 0, "end": 1}}),
        json!({"page": page, "point": {"x": 1, "y": 1}, "range": {"start": 0, "end": 1}}),
    ];
    for anchor in refused {
        assert!(doc.execute("comment.add", json!({"body": "x", "anchor": anchor})).is_err(), "refused: {anchor}");
    }
    // A caret: the word at it; a caret between words: no text to comment on.
    select(&mut doc, &frame["story"], 3, 3);
    let word = doc.comment_selection().unwrap();
    assert_eq!((word["range"].clone(), word["quote"].clone()), (json!({"start": 0, "end": 5}), json!("Short")));
    select(&mut doc, &frame["story"], 10, 10);
    assert_eq!(doc.comment_selection().unwrap()["quote"], "text", "at the end of a word");
    let spaced = doc.execute("frame.add", json!({"frame":{"x": 72, "y": 500, "width": 400, "height": 128},"content":"text","text":"a  b"})).unwrap();
    select(&mut doc, &spaced["story"], 2, 2);
    assert_eq!(doc.comment_selection().unwrap(), Value::Null);
}

#[test]
fn a_thread_on_text_in_a_thread_of_frames_is_marked_where_that_text_is_set() {
    let mut doc = LayoutDocument::create("Threaded.klayout", 612, 792).unwrap();
    let words = "one two three four five six seven eight nine ten ".repeat(12);
    let first = doc.execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 120, "height": 60},"content":"text","text": words})).unwrap();
    let second = doc.execute("frame.add", json!({"frame":{"x": 300, "y": 400, "width": 200, "height": 300},"content":"unassigned"})).unwrap();
    doc.execute("frame.thread", json!({"from": first["id"], "to": second["id"]})).unwrap();
    let story = first["story"].clone();
    let end = words.len() - 1;
    select(&mut doc, &story, end - 9, end);
    let mut anchor = doc.comment_selection().unwrap();
    anchor.as_object_mut().unwrap().remove("pageNumber");
    doc.execute("comment.add", json!({"body": "The last words", "anchor": anchor})).unwrap();
    let scene = doc.collaboration_scene().unwrap();
    let bounds = |local: &Value| -> Vec<f64> {
        let row = scene["rows"].as_array().unwrap().iter().find(|r| r["kind"] == "item" && &r["local"] == local).unwrap();
        row["bounds"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()
    };
    let frame = bounds(&second["id"]);
    let rects = doc.comment_rects(&anchor);
    let rects = rects.as_array().unwrap();
    assert!(!rects.is_empty());
    for rect in rects {
        let r: Vec<f64> = rect.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!(
            r[0] >= frame[0] - 1.0 && r[2] <= frame[2] + 1.0 && r[1] >= frame[1] - 1.0 && r[3] <= frame[3] + 1.0,
            "{r:?} in the second frame {frame:?}"
        );
    }
}
