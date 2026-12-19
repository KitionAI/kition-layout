//! The engine command bridge's session (`LayoutSession`) and the `.klayout` file it opens and
//! saves.

mod common;

use std::sync::Arc;

use common::*;
use kition_layout_doc::geom::Rect;
use kition_layout_doc::{Document, ItemId, ParaFormat, SpreadRef};
use kition_layout_kdm::kition_kit::kdm::{Origin, UndoScope, Version};
use kition_layout_kdm::{LayoutSession, compare::normalize, open_file, save_file};

fn person() -> Origin {
    Origin::person("person:a")
}

fn edited(doc: &Arc<Document>, f: impl FnOnce(&mut Document)) -> Arc<Document> {
    let mut d = (**doc).clone();
    f(&mut d);
    d.check().unwrap();
    Arc::new(d)
}

fn add_frame(d: &mut Document, text: &str) -> ItemId {
    let lid = d.default_layer();
    d.add_text_frame(SpreadRef::Doc(0), Rect::new(40.0, 40.0, 300.0, 200.0), lid, text, ParaFormat::default()).unwrap().0
}

#[test]
fn records_undoes_and_redoes_on_the_kdm_state() {
    let start = Arc::new(blank());
    let mut s = LayoutSession::create(&start, &Origin::system("create")).unwrap();
    assert!(!s.can_undo(), "the creating transaction is no undo step");
    let after = edited(&start, |d| {
        add_frame(d, "Hello");
    });
    assert_eq!(s.record(&person(), &after).unwrap(), 1);
    assert_eq!(s.record(&person(), &after).unwrap(), 0, "nothing changed");
    assert!(s.can_undo());
    let (done, _) = s.undo().unwrap();
    assert!(done);
    assert_eq!(normalize(s.document()), normalize(&start));
    assert!(s.can_redo());
    s.redo().unwrap();
    assert_eq!(normalize(s.document()), normalize(&after));
    // A system transaction is never an undo step.
    let more = edited(s.document(), |d| d.title = "Renamed".into());
    assert_eq!(s.record(&Origin::system("edit"), &more).unwrap(), 0);
}

#[test]
fn an_undo_group_is_one_step_and_ends_at_another_author() {
    let start = Arc::new(blank());
    let mut s = LayoutSession::create(&start, &Origin::system("create")).unwrap();
    s.begin_undo_group("person:a").unwrap();
    let one = edited(&start, |d| d.title = "One".into());
    let two = edited(&one, |d| d.title = "Two".into());
    assert_eq!(s.record(&person(), &one).unwrap(), 1);
    assert_eq!(s.record(&person(), &two).unwrap(), 0, "joined the group's step");
    // An agent's edit ends the person's group: it is a step of its own (on another register, so
    // KitModel 1.1 M12a's "a later write to the same register survives" stays out of the way).
    let three = edited(&two, |d| d.layers[0].name = "Agent".into());
    assert_eq!(s.record(&Origin::agent("agent:x"), &three).unwrap(), 1);
    assert!(!s.grouping());
    // M12a: each scope undoes its own steps.
    s.undo_in(UndoScope::Agent).unwrap();
    assert_eq!(s.document().layers[0].name, blank().layers[0].name, "the agent's undo takes the agent's step");
    assert_eq!(s.document().title, "Two", "and keeps the person's");
    s.undo_in(UndoScope::Person).unwrap();
    assert_eq!(s.document().title, blank().title, "the group undid as one step");
}

#[test]
fn the_file_holds_the_content_and_no_version_actor_or_origin() {
    let start = Arc::new(rich());
    let mut s = LayoutSession::create(&start, &Origin::system("create")).unwrap();
    let bytes = save_file(&s, None).unwrap().bytes;
    let (opened, base) = open_file(&bytes).unwrap();
    assert_eq!(opened.doc_id(), s.doc_id());
    assert_eq!(&opened.version(), base.version());
    assert_eq!(opened.state_hash().unwrap(), s.state_hash().unwrap(), "the file holds the session's state, under its ids");
    assert_eq!(normalize(opened.document()), normalize(&start));
    assert!(!opened.can_undo());
    let parts = kition_layout_format::container::read(&bytes).unwrap();
    let content = String::from_utf8(parts.content.clone()).unwrap();
    assert!(content.starts_with("{\"kdm\":1,\"kit\":\"kit.layout\",\"docId\":"), "{content}");
    for key in ["\"version\"", "\"lineage\"", "\"actor\"", "\"origin\"", "system:", "person:"] {
        assert!(!content.contains(key), "the content holds no version, actor or origin: {key}");
    }
    assert!(content.contains("\"kition-asset:"), "the image is a reference to the host's bytes");
    assert!(content.contains("\"asset\":\"kition-asset:"), "the image is an asset reference (KitModel M30)");
    // The container reader refuses any `blobs/` entry, so the file read above holds no bytes.

    let after = edited(s.document(), |d| d.title = "Edited".into());
    s.record(&person(), &after).unwrap();
    let version = s.version();
    let again = save_file(&s, Some(&base)).unwrap().bytes;
    assert_eq!(s.version(), version, "a save writes nothing into the KDM state");
    let (reopened, _) = open_file(&again).unwrap();
    assert_eq!(reopened.document().title, "Edited");
    assert_eq!(reopened.state_hash().unwrap(), s.state_hash().unwrap());
    let content = String::from_utf8(kition_layout_format::container::read(&again).unwrap().content).unwrap();
    assert!(!content.contains("person:a"), "the edit's origin stays in the session");
    // Nothing new: the same bytes, from the session and from the file opened again.
    assert_eq!(save_file(&s, Some(&base)).unwrap().bytes, again);
    assert_eq!(save_file(&reopened, None).unwrap().bytes, again, "the reopened file saves the same bytes");
    assert!(s.can_undo(), "a save is no undo step and clears none");
    s.undo().unwrap();
    assert_ne!(s.document().title, "Edited", "the undo took back the last edit");
}

#[test]
fn damaged_and_foreign_files_are_refused() {
    assert!(open_file(b"not a layout").unwrap_err().to_string().starts_with("not-a-layout"));
    let engine_snapshot = kition_layout_format::save(&blank()).unwrap();
    assert!(open_file(&engine_snapshot).is_err(), "the engine's own snapshot is not a .klayout file");
    let s = LayoutSession::create(&Arc::new(blank()), &Origin::system("create")).unwrap();
    let bytes = save_file(&s, None).unwrap().bytes;
    let mut parts = kition_layout_format::container::read(&bytes).unwrap();
    parts.content = b"garbage".to_vec();
    let broken = kition_layout_format::container::write(&parts).unwrap();
    assert!(open_file(&broken).unwrap_err().to_string().starts_with("damaged"));
}

/// Y2: changes refer to placed files by `kition-asset:<sha256>`; the bytes stay in the session's
/// own store (the host keeps them), never in a change.
#[test]
fn changes_carry_asset_references_not_bytes() {
    let start = Arc::new(rich());
    let s = LayoutSession::create(&start, &Origin::system("create")).unwrap();
    let held = s.held_assets();
    assert!(!held.is_empty(), "the rich fixture places an image, whose bytes the session has");
    let changes = s.export_changes(&Version::empty()).unwrap();
    let (reference, _) = &held[0];
    let hash = reference.strip_prefix("kition-asset:").unwrap();
    let bytes = s.blobs().0.get(hash).unwrap();
    assert!(!changes.windows(bytes.len().min(64)).any(|w| w == &bytes[..bytes.len().min(64)]), "the image's bytes are in no change");
}

/// Y4: a linked picture keeps only a link inside the workspace (relative to the layout's folder,
/// never climbing out), as a property of its reference; a disk path or a URL never reaches the
/// file, and the picture stays a reference whatever its link says.
#[test]
fn a_linked_picture_keeps_only_a_workspace_relative_link() {
    let start = Arc::new(rich());
    let mut s = LayoutSession::create(&start, &Origin::system("create")).unwrap();
    for (link, kept) in [
        ("Links/photo.png", true),
        ("images/a b/photo.png", true),
        ("/Users/someone/photo.png", false),
        ("C:\\Pictures\\photo.png", false),
        ("file:///tmp/photo.png", false),
        ("../outside/photo.png", false),
    ] {
        let after = edited(s.document(), |d| {
            for asset in d.assets.values_mut() {
                Arc::make_mut(asset).link = Some(link.to_owned());
            }
        });
        s.record(&person(), &after).unwrap();
        let bytes = save_file(&s, None).unwrap().bytes;
        let content = String::from_utf8(kition_layout_format::container::read(&bytes).unwrap().content).unwrap();
        let escaped = serde_json::to_string(link).unwrap();
        assert_eq!(content.contains(&escaped), kept, "{link}");
        assert!(content.contains("\"kition-asset:"), "{link}: still a reference");
        let (opened, _) = open_file(&bytes).unwrap();
        let read: Vec<Option<String>> = opened.document().assets.values().map(|a| a.link.clone()).collect();
        assert!(read.iter().all(|l| l.as_deref() == kept.then_some(link)), "{link}: {read:?}");
    }
}
