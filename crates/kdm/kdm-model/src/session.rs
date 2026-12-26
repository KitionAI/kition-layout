//! [`LayoutSession`]: one document's KDM state, its [`LayoutModel`] view and the bytes of its placed
//! files it has (references to the host's assets, [`crate::assets`]; never shipped), for the
//! engine's command bridge.
//!
//! It is `kition_kit::session::KitSession<LayoutModel>`'s flow on concrete, `Send` parts, as Kition
//! Vector's and Photo's sessions are: transactions with an origin, the KDM state's undo, the change
//! exchange, the repair after an import, an undo or a redo (inside a draft's merge and a restore),
//! and the view patched from the KDM state.
//! The engine reads placed files' bytes by hash, which `KitSession`'s boxed blob store does not
//! allow. Edits are diff-bridged: the engine changes its own [`Document`] and
//! [`LayoutSession::record`] writes what changed as one transaction ([`write_changes`]), then
//! adopts it as the view, so no command needs rewriting (E12).
//!
//! **Repair.** [`repair::repair_in`] (the validation rules V1–V10, V12, V13, the read repair V6
//! and the engine ids) runs inside a draft's merge (`KdmState::merge_changes_repaired`), its preview
//! and a restore, so its writes are part of that one change and undo step: one undo gives back the
//! exact state before, one redo the exact repaired state (data model 6.6 D9). A merge or a restore
//! that, repaired, leaves the document as it was records nothing. After an import, an undo or a
//! redo, and when a KDM state opens (a file written by another program), it runs as a `system`
//! transaction labelled `repair`, never an undo step, and only when there is something to repair.
//!
//! **Undo groups per author.** [`LayoutSession::begin_undo_group`] names the principal it is for:
//! a transaction of another principal ends the group first, so a person's gesture never takes in
//! an agent's edit (or the other way round).

use std::collections::BTreeSet;
use std::sync::Arc;

use kition_kit::kdm::asset::{asset_hash_of, asset_ref};
use kition_kit::kdm::diff::StateDiff;
use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, ObjectId, Origin, OriginKind, Tx, UndoOutcome, UndoScope, Version};
use kition_kit::session::{BlobSource, Damage, KitError, KitModel, MemoryBlobs};
use kition_layout_doc::Document;

use crate::{Ids, LayoutModel, Result, kit_err, repair, write_changes, write_document};

/// An open undo group: whose it is, and whether a transaction in it already made it a step.
#[derive(Clone, Debug)]
struct Group {
    principal: String,
    counted: bool,
}

/// One open document as a KDM state and the engine's view of it. See the module docs.
pub struct LayoutSession {
    kdm_state: KdmState,
    model: LayoutModel,
    blobs: MemoryBlobs,
    group: Option<Group>,
}

impl std::fmt::Debug for LayoutSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayoutSession").field("doc", &self.kdm_state.doc_id()).field("actor", &self.kdm_state.actor()).finish_non_exhaustive()
    }
}

/// Whether a transaction of `origin` is an undo step of this KDM state: a person's, an agent's or
/// an extension's, never an import's or the system's.
fn undoable(origin: &Origin) -> bool {
    !matches!(origin.kind, OriginKind::System | OriginKind::Import)
}

/// The hashes of the bytes the KDM state's assets refer to (their `asset`, `kition-asset:<sha256>`).
pub(crate) fn referenced(kdm_state: &KdmState) -> BTreeSet<String> {
    kdm_state
        .objects_of_type("Asset")
        .into_iter()
        .filter_map(|asset| kdm_state.get(&asset, "asset").ok())
        .filter_map(|reference| reference.as_str().and_then(asset_hash_of).map(str::to_owned))
        .collect()
}

/// [`KdmState::transact_unless_unchanged`] with a kit error kept aside: the KDM's closure must fail
/// with a [`KdmError`]. A transaction that leaves the state as it was writes nothing.
fn transact_unless_unchanged(kdm_state: &mut KdmState, origin: &Origin, f: impl FnOnce(&mut Tx<'_>) -> Result<()>) -> Result<()> {
    let mut kit_error = None;
    let result = kdm_state.transact_unless_unchanged(origin, |tx| {
        f(tx).map_err(|error| match error {
            KitError::Kdm(error) => error,
            other => {
                let message = other.to_string();
                kit_error = Some(other);
                KdmError::Engine(message)
            }
        })
    });
    match (result, kit_error) {
        (_, Some(error)) => Err(error),
        (result, None) => result.map(|((), _)| ()).map_err(kit_err),
    }
}

/// [`write_changes`], and the comment threads on text follow what it changed in their text, in the
/// same transaction (so one undo takes both back).
fn write_followed(tx: &mut Tx<'_>, before: &Document, after: &Document, ids: &mut Ids, blobs: &mut MemoryBlobs) -> kition_kit::kdm::Result<()> {
    let (followed, texts) = crate::comments::followed_text(tx);
    write_changes(tx, before, after, ids, blobs)?;
    if followed.is_empty() {
        return Ok(());
    }
    crate::comments::follow_text_anchors(tx, followed, &texts)
}

impl LayoutSession {
    /// A new KDM state holding `document`, written in one creating transaction of `origin` (a
    /// `system` one: never an undo step). The view is `document` itself, with its local ids.
    pub fn create(document: &Arc<Document>, origin: &Origin) -> Result<Self> {
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (mut kdm_state, ()) = KdmState::create_with(LayoutModel::schema(), DocId::new(), ActorId::random(), origin, |tx| {
            write_document(tx, document, &mut ids, &mut blobs).map(|_| ())
        })
        .map_err(kit_err)?;
        kdm_state.take_changed();
        Ok(Self { kdm_state, model: LayoutModel::from_parts(document.clone(), ids), blobs, group: None })
    }

    /// This document again, holding `document`, on a new line of changes with an empty undo
    /// history: what goes on where this KDM state refused a change and was left. It keeps the docId
    /// and the comment threads, and the objects' ids too while this state still loads (`document` is
    /// then written over it as one transaction of `origin`); a document whose state does not is
    /// written anew, its threads beside it.
    pub fn afresh(&self, document: &Arc<Document>, origin: &Origin) -> Result<Self> {
        self.reopened(document, origin).or_else(|_| self.rewritten(document, origin))
    }

    fn reopened(&self, document: &Arc<Document>, origin: &Origin) -> Result<Self> {
        let content = self.kdm_state.content_snapshot().map_err(kit_err)?;
        let kdm_state = KdmState::load_content(LayoutModel::schema(), &content, ActorId::random()).map_err(kit_err)?;
        let (mut session, _) = Self::from_kdm_state(kdm_state, self.blobs.clone())?;
        session.record(origin, document)?;
        Ok(session)
    }

    fn rewritten(&self, document: &Arc<Document>, origin: &Origin) -> Result<Self> {
        use kition_kit::session::{keep_comments, state, write_state};
        let schema = LayoutModel::schema();
        let (mut blobs, mut ids) = (self.blobs.clone(), Ids::default());
        let (mut kdm_state, ()) = KdmState::create_with(Arc::clone(&schema), self.doc_id(), ActorId::random(), origin, |tx| {
            write_document(tx, document, &mut ids, &mut blobs).map(|_| ())
        })
        .map_err(kit_err)?;
        let written = state(&kdm_state)?;
        let mut with_comments = written.clone();
        keep_comments(&state(&self.kdm_state)?, &mut with_comments);
        transact_unless_unchanged(&mut kdm_state, origin, |tx| write_state(tx, &schema, &written, &with_comments))?;
        kdm_state.take_changed();
        Ok(Self { kdm_state, model: LayoutModel::from_parts(document.clone(), ids), blobs, group: None })
    }

    /// Opens a KDM state from a snapshot (a KDM state's, which keeps its line of changes, or a file's
    /// content, which starts a new one) as a KDM state of a fresh actor; `blobs` holds what it
    /// references. The state is repaired once (a `system` transaction, only when there is
    /// something to repair), so a file written by another program opens consistent.
    pub fn open(snapshot: &[u8], blobs: MemoryBlobs) -> Result<Self> {
        Self::open_with_version(snapshot, blobs).map(|(session, _)| session)
    }

    /// [`LayoutSession::open`], also answering the version the snapshot holds (before the
    /// repair), which is what the file holds.
    pub fn open_with_version(snapshot: &[u8], blobs: MemoryBlobs) -> Result<(Self, Version)> {
        Self::from_kdm_state(KdmState::load(LayoutModel::schema(), snapshot, ActorId::random()).map_err(kit_err)?, blobs)
    }

    /// [`LayoutSession::open_with_version`] of a KDM state already loaded (a file's content, which
    /// [`crate::file`] reads).
    pub(crate) fn from_kdm_state(mut kdm_state: KdmState, blobs: MemoryBlobs) -> Result<(Self, Version)> {
        let loaded = kdm_state.version();
        repair_all(&mut kdm_state)?;
        kdm_state.take_changed();
        let model = LayoutModel::load(&kdm_state, &blobs)?;
        Ok((Self { kdm_state, model, blobs, group: None }, loaded))
    }

    /// The view: the document as of the last record, undo, redo or import.
    pub fn document(&self) -> &Arc<Document> {
        self.model.document()
    }

    pub fn model(&self) -> &LayoutModel {
        &self.model
    }

    /// Writes what differs between the view and `after` as one transaction of `origin`, then makes
    /// `after` the view. Answers how many undo steps that made: 1, or 0 when nothing replicated
    /// changed, `origin` is not an undoable one, or the transaction joined an open undo group that
    /// already is a step. On failure nothing is written and the view is unchanged.
    pub fn record(&mut self, origin: &Origin, after: &Arc<Document>) -> Result<u32> {
        if self.group.as_ref().is_some_and(|group| undoable(origin) && group.principal != origin.principal) {
            self.end_undo_group();
        }
        let mut ids = self.model.ids().clone();
        let before = self.kdm_state.version();
        let (model, blobs) = (&self.model, &mut self.blobs);
        let result = self.kdm_state.transact(origin, |tx| write_followed(tx, model.document(), after, &mut ids, blobs));
        self.kdm_state.take_changed();
        result.map_err(kit_err)?;
        self.model.adopt(after.clone(), ids);
        let wrote = self.kdm_state.version() != before;
        if !wrote || !undoable(origin) {
            return Ok(0);
        }
        Ok(match &mut self.group {
            None => 1,
            Some(group) if !group.counted => {
                group.counted = true;
                1
            }
            Some(_) => 0,
        })
    }

    /// Gives back what a `mirror` comments part restores (`kition_kit::comments::reconcile_own`):
    /// each named comment's author's user id and its mentioned people's ids, as one `system`
    /// change labelled `comments` that is no undo step. The layout's content and the view do not
    /// change. On failure nothing is written.
    pub fn restore_comments(&mut self, restorations: &[kition_kit::comments::Restoration]) -> Result<()> {
        use kition_kit::kdm::comment;
        let result = self.kdm_state.transact(&Origin::system("comments"), |tx| {
            for restored in restorations {
                let Some(id) = restored.id.strip_prefix(kition_kit::comments::COMMENT).map(ObjectId::from_string) else {
                    return Err(KdmError::Engine(format!("{:?} is not a comment's id (comment:<id>)", restored.id)));
                };
                if tx.object_type(&id).ok().as_deref() != Some(comment::COMMENT_TYPE) {
                    return Err(KdmError::Engine(format!("{:?} is not a comment", restored.id)));
                }
                if let Some(author) = &restored.author {
                    tx.set(&id, "author", serde_json::json!(author))?;
                }
                if let Some(mentions) = &restored.mentions {
                    comment::set_mentions(tx, &id, mentions)?;
                }
            }
            Ok(())
        });
        self.kdm_state.take_changed();
        result.map_err(kit_err)
    }

    /// Runs comment command `id` ([`crate::comments::write`]) as one transaction of `origin`: the
    /// threads change, the layout's content and the view do not. Answers what it wrote and how many
    /// undo steps that made (as [`LayoutSession::record`] counts them). On failure nothing is written.
    pub fn write_comments(
        &mut self,
        origin: &Origin,
        id: &str,
        params: &serde_json::Value,
        caller: &crate::comments::Caller<'_>,
    ) -> Result<(serde_json::Value, u32)> {
        if self.group.as_ref().is_some_and(|group| undoable(origin) && group.principal != origin.principal) {
            self.end_undo_group();
        }
        let before = self.kdm_state.version();
        let mut answer = serde_json::Value::Null;
        let result = self.kdm_state.transact(origin, |tx| {
            answer = crate::comments::write(tx, id, params, caller).map_err(KdmError::Engine)?;
            crate::repair::store_addresses(tx)?;
            Ok(())
        });
        self.kdm_state.take_changed();
        result.map_err(kit_err)?;
        let wrote = self.kdm_state.version() != before;
        if !wrote || !undoable(origin) {
            return Ok((answer, 0));
        }
        let steps = match &mut self.group {
            None => 1,
            Some(group) if !group.counted => {
                group.counted = true;
                1
            }
            Some(_) => 0,
        };
        Ok((answer, steps))
    }

    /// Imports a reread file's document (`after`) into this KDM state as one `import` transaction,
    /// then makes it the view. Only what differs between the view and `after` is written, so
    /// every surviving object keeps its identity and unchanged values stay as they are; an
    /// `import` transaction is never an undo step, so both scopes keep their undo and redo steps.
    /// On failure nothing is written and the view is unchanged.
    pub fn reread(&mut self, after: &Arc<Document>) -> Result<()> {
        self.end_undo_group();
        let mut ids = self.model.ids().clone();
        let (model, blobs) = (&self.model, &mut self.blobs);
        let origin = Origin::new(OriginKind::Import, "file reread");
        let result = self.kdm_state.transact(&origin, |tx| write_followed(tx, model.document(), after, &mut ids, blobs));
        self.kdm_state.take_changed();
        result.map_err(kit_err)?;
        self.model.adopt(after.clone(), ids);
        Ok(())
    }

    /// Starts an undo group for `principal` (ending any open one first): its transactions until
    /// [`LayoutSession::end_undo_group`] undo as one step.
    pub fn begin_undo_group(&mut self, principal: &str) -> Result<()> {
        self.end_undo_group();
        self.kdm_state.begin_undo_group().map_err(kit_err)?;
        self.group = Some(Group { principal: principal.to_owned(), counted: false });
        Ok(())
    }

    pub fn end_undo_group(&mut self) {
        self.kdm_state.end_undo_group();
        self.group = None;
    }

    /// Whether an undo group is open.
    pub fn grouping(&self) -> bool {
        self.group.is_some()
    }

    /// Undoes this KDM state's last undo step in `scope` (never an import or a repair, and never the
    /// other scope's steps, Kition platform KitModel 1.1 M12a), repairs the result and patches the
    /// view. Answers whether there was one, and the damage.
    pub fn undo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage)> {
        self.step_in(scope, true).map(|(outcome, damage)| (outcome.is_done(), damage))
    }

    pub fn redo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage)> {
        self.step_in(scope, false).map(|(outcome, damage)| (outcome.is_done(), damage))
    }

    /// [`LayoutSession::undo_in`] (`undo`) or [`LayoutSession::redo_in`], answering what the
    /// KDM state took off its stack ([`UndoOutcome`]: the steps it passed over, which changed
    /// nothing any more, and the one it took back), so a history kept beside the KDM state's (the
    /// engine's step labels) stays in step with it.
    pub fn step_in(&mut self, scope: UndoScope, undo: bool) -> Result<(UndoOutcome, Damage)> {
        let possible = if undo { self.can_undo_in(scope) } else { self.can_redo_in(scope) };
        if !possible {
            return Ok((UndoOutcome::default(), Damage::None));
        }
        self.group = None;
        let outcome = if undo { self.kdm_state.undo_in(scope) } else { self.kdm_state.redo_in(scope) }.map_err(kit_err)?;
        let damage = self.settle()?;
        Ok((outcome, damage))
    }

    pub fn can_undo_in(&self, scope: UndoScope) -> bool {
        self.kdm_state.can_undo_in(scope)
    }

    pub fn can_redo_in(&self, scope: UndoScope) -> bool {
        self.kdm_state.can_redo_in(scope)
    }

    /// [`LayoutSession::undo_in`] the person's scope.
    pub fn undo(&mut self) -> Result<(bool, Damage)> {
        self.undo_in(UndoScope::Person)
    }

    /// [`LayoutSession::redo_in`] the person's scope.
    pub fn redo(&mut self) -> Result<(bool, Damage)> {
        self.redo_in(UndoScope::Person)
    }

    pub fn can_undo(&self) -> bool {
        self.can_undo_in(UndoScope::Person)
    }

    pub fn can_redo(&self) -> bool {
        self.can_redo_in(UndoScope::Person)
    }

    /// Imports remote or stored changes (their blobs added first, [`LayoutSession::add_blobs`]),
    /// ending any open undo group first, then repairs the merged state and patches the view. Only
    /// the repair runs: no derived edit (autoflow, Smart Text Reflow) follows a merge.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        use kition_kit::kdm::live_port::LiveRequest;
        if let Some(request) = LiveRequest::from_import(bytes) {
            // The default macro supplies the object-model batch checker. Rebasing a
            // Layout command also needs the model repairs, including assigning unique
            // engine numbers to objects independently created from the same checkpoint.
            let request = match request {
                LiveRequest::Receive(seq, changes, check) => LiveRequest::Receive(
                    seq,
                    changes,
                    Some(Box::new(move |tx| {
                        repair::repair_in(tx)?;
                        if let Some(check) = &check {
                            check(tx)?;
                        }
                        Ok(())
                    })),
                ),
                other => other,
            };
            request.apply(&mut self.kdm_state, |tx, _| repair::repair_in(tx)).map_err(kit_err)?;
            let changed = self.kdm_state.take_changed();
            return self.refresh(&changed);
        }
        self.end_undo_group();
        self.kdm_state.import_changes(bytes).map_err(kit_err)?;
        self.settle()
    }

    /// Takes a draft's changes (made on a KDM state of this one's line, an agent's draft) in as one
    /// transaction of `origin` with the repair of the merged state in it
    /// (`KdmState::merge_changes_repaired`, [`repair::repair_in`]): one undo step of the **person**
    /// (KitModel M12a, also for an agent's `origin`: the person accepted it) unless `origin` is a
    /// `system` or `import` one, and one undo of it gives back the exact state before the merge.
    /// The edits made here since the draft began stay. Patches the view; add the draft's blobs
    /// first ([`LayoutSession::add_blobs`]). Answers the undo scope the merge's step was recorded
    /// in (`DraftMerge::scope`; `None` for no step: also when the draft, repaired, changes
    /// nothing) and the damage. A refused merge (also one whose repair fails) changes nothing.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.end_undo_group();
        let before = self.kdm_state.version();
        let merged = self.kdm_state.merge_changes_repaired(bytes, origin, |tx, _| repair::repair_in(tx));
        let merged = match merged {
            Ok(merged) => merged,
            Err(error) => {
                self.kdm_state.take_changed();
                return Err(kit_err(error));
            }
        };
        self.took_in(&before, merged.scope)
    }

    /// What merging a draft's changes would change in the document now, the repair included as
    /// [`LayoutSession::merge_changes`] runs it (`KdmState::compare_changes_repaired`), so a draft's
    /// preview is what accepting it gives. Nothing changes; refuses what the merge refuses.
    pub fn compare_changes(&self, bytes: &[u8]) -> Result<StateDiff> {
        self.kdm_state.compare_changes_repaired(bytes, |tx, _| repair::repair_in(tx)).map_err(kit_err)
    }

    /// What recording `after` ([`LayoutSession::record`]) would change in the KDM state, object by
    /// object (ids as stored, not tool ids); nothing changes. A trial run's answer, from which the
    /// leases of a live-editing host are planned.
    pub fn changes_to(&self, after: &Arc<Document>) -> Result<StateDiff> {
        let since = self.kdm_state.version();
        let mut draft = self.kdm_state.fork(ActorId::random()).map_err(kit_err)?;
        let mut ids = self.model.ids().clone();
        let mut blobs = MemoryBlobs::default();
        let model = &self.model;
        draft
            .transact(&Origin::system("plan"), |tx| write_changes(tx, model.document(), after, &mut ids, &mut blobs).map(|_| ()))
            .map_err(kit_err)?;
        draft.diff_since(&since).map_err(kit_err)
    }

    /// The canonical state merging a draft's changes would give, the repair included
    /// (`KdmState::merged_state_repaired`); nothing changes. Refuses what the merge refuses.
    pub fn merged_state(&self, bytes: &[u8]) -> Result<serde_json::Value> {
        self.kdm_state.merged_state_repaired(bytes, |tx, _| repair::repair_in(tx)).map_err(kit_err)
    }

    /// Writes the state `snapshot` holds (a snapshot or content of this document, as a host's
    /// checkpoint keeps it) over the KDM state as one transaction of `origin`, keyed by object id
    /// (`kition_kit::session::write_state`), so every object the two share keeps its id, with the
    /// repair of the restored state in it ([`repair::repair_in`]): one undo step of its scope unless
    /// `origin` is a `system` or `import` one, which gives back the exact state before. Nothing
    /// changes, and no step is recorded, when the states are equal or the repaired restore leaves
    /// the document as it was. Refuses another document's snapshot. Add the blobs it references
    /// first. Answers the step's scope (`None` for none) and the damage.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        self.end_undo_group();
        let schema = LayoutModel::schema();
        let loaded = KdmState::load(Arc::clone(&schema), snapshot, ActorId::random()).map_err(kit_err)?;
        if loaded.doc_id() != self.kdm_state.doc_id() {
            return Err(kit_err(KdmError::WrongDocument { expected: self.kdm_state.doc_id().to_string(), found: loaded.doc_id().to_string() }));
        }
        let (now, then) = (kition_kit::session::state(&self.kdm_state)?, kition_kit::session::state(&loaded)?);
        if now == then {
            return Ok((None, Damage::None));
        }
        let before = self.kdm_state.version();
        let result = transact_unless_unchanged(&mut self.kdm_state, origin, |tx| {
            kition_kit::session::write_state(tx, &schema, &now, &then)?;
            repair::repair_in(tx).map_err(kit_err)
        });
        if let Err(error) = result {
            self.kdm_state.take_changed();
            return Err(error);
        }
        self.took_in(&before, UndoScope::of(origin.kind))
    }

    /// After a merge or a restore wrote one transaction (with its repair in it) since `before`, an
    /// undo step of `scope` if any: patches the view as an import does (no repair of its own: it
    /// ran inside). Answers the step's scope, `None` when nothing was written.
    fn took_in(&mut self, before: &Version, scope: Option<UndoScope>) -> Result<(Option<UndoScope>, Damage)> {
        let wrote = self.kdm_state.version() != *before;
        let changed = self.kdm_state.take_changed();
        let damage = self.refresh(&changed)?;
        Ok((scope.filter(|_| wrote), damage))
    }

    pub fn export_changes(&self, since: &Version) -> Result<Vec<u8>> {
        self.kdm_state.export_changes(since).map_err(kit_err)
    }

    pub fn version(&self) -> Version {
        self.kdm_state.version()
    }

    /// The document's state with its version ([`KdmState::snapshot`]): for the host's history
    /// store and new KDM states on the same line of changes, never for a person's file.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.kdm_state.snapshot().map_err(kit_err)
    }

    /// Takes `file` (a session opened from a `.klayout` file of the same document) into this one,
    /// the KDM state the host stored with the document's history (kition-sdk data model 7.3,
    /// `kition_kit::session::take_file`): nothing when this KDM state holds the file's state;
    /// otherwise the file's state, written by object id as one `system` transaction labelled
    /// `import`. The file's blobs come
    /// first. Then the result is repaired and the view patched, as after an import. Refuses a file
    /// of another document.
    pub fn take_file(&mut self, file: &LayoutSession) -> Result<Damage> {
        self.take_file_with(file, false)
    }

    /// [`Self::take_file`], but this KDM state's comment threads and comments stay
    /// (`kition_kit::session::take_file_keeping_comments`): for a file unchanged since this KDM state
    /// was stored, whose comments are this KDM state's, a commenter's among them (a read-only
    /// document's file is never written, Kit UI protocol UI-R7).
    pub fn take_file_keeping_comments(&mut self, file: &LayoutSession) -> Result<Damage> {
        self.take_file_with(file, true)
    }

    fn take_file_with(&mut self, file: &LayoutSession, keep_comments: bool) -> Result<Damage> {
        self.end_undo_group();
        self.add_blobs(file.blobs())?;
        if keep_comments {
            kition_kit::session::take_file_keeping_comments(&mut self.kdm_state, &file.kdm_state)?;
        } else {
            kition_kit::session::take_file(&mut self.kdm_state, &file.kdm_state)?;
        }
        self.settle()
    }

    /// SHA-256 of the replicated state: equal on KDM states that hold the same state.
    pub fn state_hash(&self) -> Result<String> {
        self.kdm_state.state_hash().map_err(kit_err)
    }

    pub fn doc_id(&self) -> DocId {
        self.kdm_state.doc_id()
    }

    pub fn kdm_state(&self) -> &KdmState {
        &self.kdm_state
    }

    /// Every blob the store holds (what the KDM state references, and what undo or a pending import
    /// can still bring back).
    pub fn blobs(&self) -> &MemoryBlobs {
        &self.blobs
    }

    /// The bytes that travel with this KDM state, by hash: every placed file it refers to whose
    /// bytes this session has, in a process that keeps them itself
    /// ([`crate::file::package_every_file`]: a draft of the headless kit is written away with them);
    /// none where the host keeps them.
    pub fn carried_blobs(&self) -> MemoryBlobs {
        if !crate::file::packages_every_file() {
            return MemoryBlobs::default();
        }
        MemoryBlobs(crate::file::carried(&self.kdm_state, &self.blobs).into_iter().collect())
    }

    /// The references the state holds whose bytes this session has, with each one's type.
    pub fn held_assets(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .kdm_state
            .objects_of_type("Asset")
            .into_iter()
            .filter_map(|asset| {
                let reference = self.kdm_state.get(&asset, "asset").ok()?;
                let hash = asset_hash_of(reference.as_str()?)?;
                self.blobs.0.contains_key(hash).then(|| {
                    let mime = self.kdm_state.get(&asset, "mime").ok().and_then(|m| m.as_str().map(str::to_owned)).unwrap_or_default();
                    (asset_ref(hash), mime)
                })
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Adds placed files' bytes for references the document holds: the ones the host handed back
    /// ([`crate::assets`]), a package's, or those that travelled with a headless KDM state
    /// ([`Self::carried_blobs`]). Answers whether the view
    /// changed: bytes the state references that were missing reload the files that show them.
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) -> Result<bool> {
        let needed = referenced(&self.kdm_state);
        let mut late = false;
        for (hash, bytes) in &blobs.0 {
            if !self.blobs.0.contains_key(hash) {
                late |= needed.contains(hash);
                self.blobs.0.insert(hash.clone(), bytes.clone());
                crate::assets::remember(hash, bytes);
            }
        }
        if !late {
            return Ok(false);
        }
        let assets: BTreeSet<ObjectId> = self.kdm_state.objects_of_type("Asset").into_iter().collect();
        self.refresh(&assets)?;
        Ok(true)
    }

    /// Repairs what an import, undo or redo left, then patches the view with both. The view
    /// follows the KDM state even if the repair fails.
    fn settle(&mut self) -> Result<Damage> {
        let mut changed = self.kdm_state.take_changed();
        let repaired = if changed.is_empty() { Ok(()) } else { repair_all(&mut self.kdm_state) };
        changed.extend(self.kdm_state.take_changed());
        let damage = self.refresh(&changed)?;
        repaired?;
        Ok(damage)
    }

    fn refresh(&mut self, changed: &BTreeSet<ObjectId>) -> Result<Damage> {
        if changed.is_empty() {
            return Ok(Damage::None);
        }
        let blobs: &dyn BlobSource = &self.blobs;
        self.model.apply(&self.kdm_state, changed, blobs)
    }
}

/// Every repair ([`repair::repair_in`]) in one `system` transaction labelled `repair` (written only
/// when there is something to repair): after an import, an undo or a redo, and when a KDM state
/// opens.
fn repair_all(kdm_state: &mut KdmState) -> Result<()> {
    kdm_state.transact(&Origin::system("repair"), repair::repair_in).map_err(kit_err)
}

#[cfg(test)]
mod tests {
    use kition_kit::comments::Role;
    use kition_layout_doc::build::NewDocument;
    use kition_layout_doc::geom::Rect;
    use kition_layout_doc::{ParaFormat, SpreadRef};
    use serde_json::{Value, json};

    use super::*;

    fn threads(session: &LayoutSession) -> Vec<Value> {
        crate::comments::list(session.kdm_state()).unwrap()["threads"].as_array().unwrap().clone()
    }

    /// A state that does not load again is written anew from its document: the same docId, the same
    /// threads, and it goes on from there.
    #[test]
    fn a_document_written_anew_keeps_its_id_and_its_threads() {
        let person = Origin::person("person:a");
        let mut start = Document::new(&NewDocument::default());
        let (layer, place) = (start.default_layer(), Rect::new(40.0, 40.0, 300.0, 200.0));
        let frame = start.add_text_frame(SpreadRef::Doc(0), place, layer, "Hello", ParaFormat::default()).unwrap().0;
        let mut session = LayoutSession::create(&Arc::new(start), &Origin::system("create")).unwrap();
        let caller = crate::comments::Caller { principal: "person:a", local: true, now: "2026-01-01T00:00:00Z", role: Role::Edit, name: Some("Ada") };
        let frame = session.model().ids().item(frame).unwrap().as_str().to_owned();
        session.write_comments(&person, "comment.add", &json!({"body": "Tighten this", "anchor": {"ids": [frame]}}), &caller).unwrap();
        let mut document = (**session.document()).clone();
        document.title = "Goes on".into();

        let mut anew = session.rewritten(&Arc::new(document), &Origin::system("create")).unwrap();
        assert_eq!(anew.doc_id(), session.doc_id());
        assert_eq!(anew.document().title, "Goes on");
        assert!(!anew.can_undo(), "an undo history of its own");
        let (before, after) = (threads(&session), threads(&anew));
        assert_eq!((after.len(), &after[0]["id"], &after[0]["comments"]), (1, &before[0]["id"], &before[0]["comments"]), "{after:?}");
        let mut more = (**anew.document()).clone();
        more.title = "And on".into();
        assert_eq!(anew.record(&person, &Arc::new(more)).unwrap(), 1);
        let bytes = crate::save_file(&anew, None).unwrap().bytes;
        let (opened, _) = crate::open_file(&bytes).unwrap();
        assert_eq!((opened.doc_id(), opened.document().title.as_str(), threads(&opened).len()), (session.doc_id(), "And on", 1));
    }
}
