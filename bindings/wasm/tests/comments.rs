//! Comment threads on a layout (Y5; KitCommon CM-C): anchored to items or to a point of a page,
//! written as their caller, one undo step each, saved with the content; editorial notes stay in the
//! text and are no comments.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use kition_kit::KitDocument;
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

fn scene_id(doc: &LayoutDocument, kind: &str, local: Option<u64>) -> String {
    let scene = doc.collaboration_scene().unwrap();
    let row = scene["rows"].as_array().unwrap().iter().find(|r| r["kind"] == kind && local.is_none_or(|l| r["local"] == l)).unwrap().clone();
    row["id"].as_str().unwrap().to_owned()
}

fn threads(doc: &mut LayoutDocument) -> Vec<Value> {
    doc.execute("comment.list", json!({})).unwrap()["threads"].as_array().unwrap().clone()
}

#[test]
fn threads_on_items_and_page_points_round_trip_and_undo_one_step_each() {
    let mut doc = LayoutDocument::create("Review.klayout", 612, 792).unwrap();
    let frame =
        doc.execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 228, "height": 128},"content":"text","text":"Headline"})).unwrap();
    let item = scene_id(&doc, "item", frame["id"].as_u64());
    let page = scene_id(&doc, "page", None);
    let on_item = doc
        .execute(
            "comment.add",
            json!({"body":"Tighten this","anchor":{"ids":[item],"page":page,"label":"Headline"},"created":"2026-12-03T10:00:00Z"}),
        )
        .unwrap();
    let thread = on_item["thread"].as_str().unwrap().to_owned();
    doc.execute("comment.add", json!({"body":"Space here","anchor":{"page":page,"point":{"x":300,"y":500}}})).unwrap();
    assert!(doc.execute("comment.add", json!({"body":"x","anchor":{"page":page}})).is_err(), "a page anchor needs a point");
    assert!(doc.execute("comment.add", json!({"body":"x","anchor":{"ids":["nope"]}})).is_err(), "an unknown item");
    assert!(doc.execute("comment.add", json!({"body":"  ","anchor":{"page":page,"point":{"x":1,"y":1}}})).is_err(), "an empty comment");
    doc.execute("comment.reply", json!({"id": thread, "body":"Done"})).unwrap();
    doc.execute("comment.resolve", json!({"id": thread})).unwrap();
    let listed = threads(&mut doc);
    assert_eq!(listed.len(), 2);
    let first = listed.iter().find(|t| t["id"] == thread.as_str()).unwrap();
    assert_eq!(first["resolved"], true);
    assert_eq!(first["comments"].as_array().unwrap().len(), 2);
    assert_eq!(first["anchor"]["ids"][0], item.as_str());
    assert_eq!(first["orphaned"], false);
    assert!(doc.dirty(), "a comment is an unsaved change");

    // Saved with the content, and back after reopening.
    let file = doc.save(None).unwrap();
    let mut back = LayoutDocument::open("Review.klayout", &file).unwrap();
    assert_eq!(threads(&mut back).len(), 2);

    // Each write is one undo step; the layout's content is untouched.
    let before = doc.inspect().unwrap()["spreads"].clone();
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(threads(&mut doc).iter().find(|t| t["id"] == thread.as_str()).unwrap()["resolved"], false);
    assert_eq!(doc.inspect().unwrap()["spreads"], before);

    // The item gone, its thread is orphaned, not lost, though its page is still there (H8); undo
    // brings the item and the thread's place back.
    let orphaned = |doc: &mut LayoutDocument| threads(doc).iter().find(|t| t["id"] == thread.as_str()).unwrap()["orphaned"].clone();
    doc.execute("edit.delete", json!({"ids":[frame["id"]]})).unwrap();
    assert_eq!(orphaned(&mut doc), true, "the item is gone, though the page is still there");
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(orphaned(&mut doc), false, "undo brings the item back");
    doc.execute("edit.delete", json!({"ids":[frame["id"]]})).unwrap();
    doc.execute("comment.delete", json!({"id": thread})).unwrap();
    assert_eq!(threads(&mut doc).len(), 1);
}

#[test]
fn editorial_notes_are_not_comments() {
    let mut doc = LayoutDocument::create("Notes.klayout", 612, 792).unwrap();
    let frame = doc.execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 228, "height": 128},"content":"text","text":"Body"})).unwrap();
    doc.execute("text.select", json!({"story": frame["story"], "anchor": 2, "focus": 2})).unwrap();
    doc.execute("note.new", json!({"text":"An editorial note"})).unwrap();
    assert!(threads(&mut doc).is_empty());
}

#[test]
fn a_thread_is_planned_as_its_lease_and_a_new_one_takes_none() {
    let mut doc = LayoutDocument::create("Leases.klayout", 612, 792).unwrap();
    doc.execute("frame.add", json!({"frame":{"x": 72, "y": 72, "width": 228, "height": 128},"content":"unassigned"})).unwrap();
    let page = scene_id(&doc, "page", None);
    let added = doc.execute("comment.add", json!({"body":"Hi","anchor":{"page":page,"point":{"x":1,"y":1}}})).unwrap();
    let plan = |request: Value| doc.collaboration_scopes(&request).unwrap();
    assert!(plan(json!({"command":"comment.add","params":{"body":"x","anchor":{"page":page,"point":{"x":1,"y":1}}}})).is_empty());
    let reply = plan(json!({"command":"comment.reply","params":{"id":added["thread"],"body":"x"}}));
    assert_eq!(reply.len(), 1);
    assert!(reply[0].contains(added["thread"].as_str().unwrap()));
}

#[test]
fn comment_navigation_uses_the_listed_anchors_without_writing() -> Result<(), String> {
    let mut doc = LayoutDocument::create("Review.klayout", 612, 792)?;
    let page = scene_id(&doc, "page", None);
    for x in [1, 2] {
        doc.execute("comment.add", json!({"body":format!("Review {x}"), "anchor":{"page":page,"point":{"x":x,"y":24}}}))?;
    }
    let commands = doc.commands();
    for id in ["comment.goto", "comment.next", "comment.previous"] {
        assert!(commands.iter().any(|c| c.id == id && !c.mutates && c.enabled), "{id}");
        assert!(!doc.agent_commands().iter().any(|c| c.id == id), "{id} is for the editor");
    }
    let before = doc.execute("comment.list", json!({}))?;
    let first = &before["threads"][0];
    let second = &before["threads"][1];
    assert_ne!(first["id"], second["id"]);
    let visit = doc.execute("comment.goto", json!({"id":first["id"]}))?;
    assert_eq!(visit, json!({"id":first["id"],"anchor":first["anchor"]}));
    assert_eq!(doc.execute("comment.previous", json!({"id":first["id"]}))?["anchor"], second["anchor"]);
    assert_eq!(doc.execute("comment.next", json!({"id":second["id"]}))?["id"], first["id"]);
    assert!(doc.execute("comment.goto", json!({"id":"missing"})).is_err());
    assert_eq!(doc.execute("comment.list", json!({}))?, before);
    Ok(())
}

/// A commenter's thread lives in the stored KDM state alone (a read-only document's file is never
/// written, Kit UI protocol UI-R7): opened again with the file unchanged since (`fileUnchanged`),
/// the KDM state's threads stay; with a file changed since, the file wins, its comments with it.
#[test]
fn a_commenters_thread_in_the_stored_kdm_state_stays_while_the_file_is_unchanged() {
    let mut doc = LayoutDocument::create("Review.klayout", 612, 792).unwrap();
    let page = scene_id(&doc, "page", None);
    doc.execute("comment.add", json!({"body":"In the file","anchor":{"page":page,"point":{"x":10,"y":10}}})).unwrap();
    let file = doc.save(None).unwrap();
    let mut commenter = LayoutDocument::open("Review.klayout", &file).unwrap();
    let theirs = commenter.execute("comment.add", json!({"body":"Can it wait?","anchor":{"page":page,"point":{"x":20,"y":20}}})).unwrap();
    let (snapshot, blobs) = (commenter.snapshot().unwrap(), commenter.blobs().unwrap());
    let bodies = |doc: &mut LayoutDocument| {
        let mut bodies = threads(doc).iter().map(|thread| thread["comments"][0]["body"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        bodies.sort();
        bodies
    };

    let mut kept = LayoutDocument::open_with_kdm_state_keeping("Review.klayout", &file, &snapshot, &blobs, true).unwrap();
    assert_eq!(bodies(&mut kept), ["Can it wait?", "In the file"]);
    assert!(threads(&mut kept).iter().any(|thread| thread["id"] == theirs["thread"]));

    let mut file_wins = LayoutDocument::open_with_kdm_state_keeping("Review.klayout", &file, &snapshot, &blobs, false).unwrap();
    assert_eq!(bodies(&mut file_wins), ["In the file"]);
}

/// A step the editor runs for its person (an agent origin labelled `ai/run`) writes the person's
/// display name, never `ai/run`; any other agent writes its own name (document-data-1218 R6).
#[test]
fn a_step_the_editor_runs_writes_the_persons_name_and_an_agent_its_own() {
    use kition_kit::comments::CommentMembers;
    use kition_kit::kdm::Origin;
    let mut doc = LayoutDocument::create("Review.klayout", 612, 792).unwrap();
    doc.set_comment_name("Robin");
    let page = scene_id(&doc, "page", None);
    let anchor = json!({"page": page, "point": {"x": 100, "y": 100}});
    let run_step = Origin::agent("person:local").with_label(kition_kit::comments::RUN_LABEL);
    doc.execute_as("comment.add", json!({"body": "From the page", "anchor": anchor}), &run_step).unwrap();
    let named = Origin::agent("person:local").with_label("claude-code-x3k9");
    doc.execute_as("comment.add", json!({"body": "From the agent", "anchor": anchor}), &named).unwrap();
    let names: Vec<(String, Value)> = threads(&mut doc)
        .iter()
        .map(|thread| (thread["comments"][0]["body"].as_str().unwrap().to_owned(), thread["comments"][0]["name"].clone()))
        .collect();
    assert!(names.contains(&("From the page".to_owned(), json!("Robin"))), "{names:?}");
    assert!(names.contains(&("From the agent".to_owned(), json!("claude-code-x3k9"))), "{names:?}");
}

#[test]
fn ids_are_thread_and_comment_kdm_object_ids_and_only_those_forms_are_taken() {
    let mut doc = LayoutDocument::create("Ids.klayout", 612, 792).unwrap();
    let page = scene_id(&doc, "page", None);
    let added = doc.execute("comment.add", json!({"body":"Here","anchor":{"page":page,"point":{"x":10,"y":10}}})).unwrap();
    let (thread, comment) = (added["thread"].as_str().unwrap().to_owned(), added["comment"].as_str().unwrap().to_owned());
    assert!(thread.starts_with("thread:") && comment.starts_with("comment:"), "{added}");
    let listed = threads(&mut doc);
    assert_eq!(listed[0]["id"], thread.as_str());
    assert_eq!(listed[0]["comments"][0]["id"], comment.as_str());
    // The bare KDM object id, or the comment's id where the thread's is asked, is refused.
    let bare = thread.trim_start_matches("thread:");
    assert!(doc.execute("comment.reply", json!({"id": bare, "body":"x"})).is_err(), "a bare id is no thread's id");
    assert!(doc.execute("comment.reply", json!({"id": comment, "body":"x"})).is_err(), "a comment's id is no thread's id");
    let bare_comment = comment.trim_start_matches("comment:");
    assert!(doc.execute("comment.edit", json!({"id": thread, "comment": bare_comment, "body":"x"})).is_err(), "a bare id is no comment's id");
    let replied = doc.execute("comment.reply", json!({"id": thread, "body":"Re"})).unwrap();
    assert_eq!(replied["thread"], thread.as_str());
    assert!(replied["comment"].as_str().unwrap().starts_with("comment:"), "{replied}");
    let edited = doc.execute("comment.edit", json!({"id": thread, "comment": comment, "body":"There"})).unwrap();
    assert_eq!(edited, json!({"thread": thread, "comment": comment}));
}
