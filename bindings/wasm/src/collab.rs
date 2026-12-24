//! Kition's collaboration members (engine contract 2):
//! the layout as a KDM state.
//!
//! The engine keeps its own `Session` (the command bridge to each document's KDM state,
//! `kition_layout_engine::kdm_state`), not a `kition_kit::session::KitSession`, so
//! `kition_kit::export_kit_session!` does not apply; these members are added by hand with the JS
//! names and shapes of `kition-sdk`'s `session::web`, so Kition's host code is the same for every
//! kit. The wasm bindings live in [`crate::web`].
//!
//! A `.klayout` file holds the document's content, not its history (kition-sdk
//! data model 7.3, rule M16b): opening one alone opens a KDM state of its content (same docId, same
//! object ids), and opening it with the KDM state the host stored takes the file into that KDM state.
//! The members below answer `kdm_state/*` so a host can store the history and a KDM state on the same
//! line of changes (an agent's draft) can take them in order. Placed files are references to the
//! host's assets (`kition-asset:<sha256>`, the kit asset standard): changes and KDM states carry no
//! bytes, and the editor hands the engine the bytes the host keeps with
//! [`LayoutDocument::add_asset`]. The blob bundles of the SDK's contract (`blobs`, `blobsSince`,
//! `addBlobs`, encoded `(64-char ASCII-hex sha256, u64 LE length, bytes) * N`) are therefore empty
//! where a host keeps the bytes. The headless kit has no such host
//! (`kition_layout_kdm::file::package_every_file`): its bundles hold the placed files the layout
//! refers to, so an agent's draft keeps its pictures. Every engine takes a bundle, and refuses one
//! whose bytes do not hash to their name.

use std::collections::HashMap;
use std::sync::Arc;

use kition_kit::KitDocument;
use kition_layout_engine::Session;
use kition_layout_kdm::kition_kit::kdm::{Origin, UndoScope, Version};
use kition_layout_kdm::kition_kit::session::{Damage, MemoryBlobs};
use serde_json::{Value, json};

use crate::{LayoutDocument, engine_error};

impl LayoutDocument {
    /// Opens a file with the KDM state a host stored for it (`snapshot`, its history; the Kit UI
    /// protocol's `kdm_state` capability) and that KDM state's blobs (a blob bundle). A `.klayout`
    /// file of the same document (which holds the content and no history) is taken into the
    /// stored KDM state ([`kition_layout_kdm::LayoutSession::take_file`]): nothing when the KDM state
    /// holds the file's state; otherwise (the file was saved elsewhere, or changed outside) the
    /// file's state, as one `system` transaction keyed by object id, on the stored KDM state's line
    /// of changes. A `.klayout` file of another
    /// document, or a KDM state that does not open, leaves the file as [`KitDocument::open`] opens
    /// it. Empty `bytes` mean there is no file yet, only the KDM state (a host opening a shared
    /// layout from its sync room): the layout is the KDM state's alone, and a KDM state that does not
    /// open is an error. For any other file (IDML) a KDM state that does not open is ignored and the
    /// file opens as [`KitDocument::open`] opens it.
    ///
    /// The file wins in the comments too: [`Self::open_with_kdm_state_keeping`] keeps the stored
    /// ones when the file is unchanged since.
    pub fn open_with_kdm_state(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, false)
    }

    /// [`Self::open_with_kdm_state`], with `file_unchanged` (the frame's `fileUnchanged`, the fifth
    /// argument of `openWithKdmState`): the `.klayout` file is as it was when the KDM state was
    /// stored, so the KDM state's comment threads and comments are the document's and stay
    /// ([`kition_layout_kdm::LayoutSession::take_file_keeping_comments`]). A commenter's live
    /// there alone, since a read-only document's file is never written (Kit UI protocol UI-R7). A
    /// file changed since wins whole, its comments with it.
    pub fn open_with_kdm_state_keeping(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8], file_unchanged: bool) -> Result<Self, String> {
        let blobs = checked_blobs(blobs)?;
        if kition_layout_kdm::is_klayout(bytes) {
            let (file, base) = kition_layout_kdm::open_file(bytes).map_err(engine_error)?;
            let stored = kition_layout_kdm::LayoutSession::open(snapshot, blobs).map_err(engine_error);
            let Ok(mut stored) = stored else {
                return Self::open(name, bytes);
            };
            if stored.doc_id() != file.doc_id() {
                return Self::open(name, bytes);
            }
            if file_unchanged { stored.take_file_keeping_comments(&file) } else { stored.take_file(&file) }
                .map_err(|error| format!("damaged: {error}"))?;
            let mut session = crate::files::session();
            session.add_document(kition_layout_engine::DocState::with_kdm(stored, Some(base), None));
            let document = Self::from_session(session);
            if let Ok(state) = document.active() {
                crate::place::history::remember(&state.doc);
            }
            return Ok(document);
        }
        let restored = (|| -> Result<Session, String> {
            let mut session = crate::files::session();
            session.open_snapshot(snapshot, blobs).map_err(engine_error)?;
            Ok(session)
        })();
        match restored {
            Ok(session) => Ok(Self::from_session(session)),
            Err(error) if bytes.is_empty() => Err(error),
            Err(_) => Self::open(name, bytes),
        }
    }

    /// Whether the layout has its KDM state (it always does once open: a `.klayout` file brings
    /// one, and a new or imported layout makes one at once).
    pub fn has_kdm_state(&self) -> bool {
        self.session.kdm().is_some()
    }

    /// The KDM state's own document id (stable across saves, and the same on every KDM state of the
    /// layout), for the Kit UI protocol's `kdm_state/info`.
    pub fn doc_id(&self) -> Option<String> {
        self.session.doc_id()
    }

    pub fn version(&mut self) -> Result<Vec<u8>, String> {
        Ok(self.session.version().map_err(engine_error)?.encode())
    }

    /// The changes since `since` (empty bytes: every change).
    pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        self.session.export_changes(&decode_version(since)?).map_err(engine_error)
    }

    /// Imports a peer's (or stored) changes; add their blobs first with
    /// [`LayoutDocument::add_blobs`]. Only the KDM state's repair follows: no page is added or
    /// removed because of someone else's typing.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage, String> {
        use kition_kit::kdm::live_port::LiveRequest;
        if let Some(request) = LiveRequest::from_import(bytes) {
            let before = matches!(request, LiveRequest::Receive(..)).then(|| self.editor_state());
            let damage = request.through(|key| self.session.import_changes(key).map_err(engine_error), str::to_owned)?;
            self.before_live_receive = before;
            return Ok(damage);
        }
        self.session.import_changes(bytes).map_err(engine_error)
    }

    pub fn snapshot(&mut self) -> Result<Vec<u8>, String> {
        self.session.snapshot().map_err(engine_error)
    }

    /// Undoes this KDM state's last step. `done` is `false`, not an error, when there is nothing to
    /// undo.
    pub fn undo(&mut self) -> Result<(bool, Damage), String> {
        let done = self.can_undo();
        if done {
            self.session.undo_redo(true, None).map_err(engine_error)?;
        }
        Ok((done, if done { Damage::Full } else { Damage::None }))
    }

    pub fn redo(&mut self) -> Result<(bool, Damage), String> {
        let done = self.can_redo();
        if done {
            self.session.undo_redo(false, None).map_err(engine_error)?;
        }
        Ok((done, if done { Damage::Full } else { Damage::None }))
    }

    pub fn can_undo(&self) -> bool {
        self.session.active().is_some_and(|state| state.can_undo())
    }

    pub fn can_redo(&self) -> bool {
        self.session.active().is_some_and(|state| state.can_redo())
    }

    /// Runs a command as `origin` (a person, an agent): the KDM state records it as theirs. Contract
    /// 1's [`KitDocument::execute`] is this with the local person.
    pub fn execute_as(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        // An agent's step (through the person's editor too, where its steps arrive with an agent
        // origin), a host's through the tools and the headless kit's calls: an offered command runs
        // in its one form.
        let agent = origin.kind == kition_layout_kdm::kition_kit::kdm::OriginKind::Agent;
        if (crate::agent::face() || kition_kit::dispatch::takes_listed_form(origin.kind)) && crate::agent::catalog::is_kept(command) {
            return self.agent_execute(command, &params, Some(origin));
        }
        // The kit's own check, an allow-list: an agent reaches only what its face lists.
        if agent && !crate::agent::catalog::allowed(command) {
            return Err(format!(
                "unknown-command: `{command}` is a command of the person's editor; layout_commands lists the commands an agent runs"
            ));
        }
        if kition_kit::comments::NAVIGATION.contains(&command) {
            let listed = self.session.execute("comment.list", &serde_json::json!({})).map_err(engine_error)?;
            return kition_kit::comments::navigate(command, &params, &listed).map_err(|error| error.to_string());
        }
        self.refuse_unknown(command, &params)?;
        if command == crate::render::ID {
            return crate::render::run(self, &params);
        }
        let params = crate::addresses::resolve(command, &params, self.session.kdm().map(|kdm| kdm.kdm_state()))?;
        let answer = self.session.execute_as(command, &params, origin).map_err(engine_error)?;
        self.command_result(command, answer)
    }

    /// The blobs another KDM state of this layout needs: the placed files the layout refers to in
    /// the headless kit; an empty bundle where a host keeps them.
    pub fn blobs(&mut self) -> Result<Vec<u8>, String> {
        self.session.version().map_err(engine_error)?;
        Ok(self.session.kdm().map(|kdm| encode_blobs(&kdm.carried_blobs())).unwrap_or_default())
    }

    /// Takes the blobs that came with a headless KDM state's changes. Bytes that do not hash to
    /// their name are refused.
    pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.session.add_blobs(&checked_blobs(bytes)?).map_err(engine_error)
    }

    /// The blobs for the changes since `since`: [`Self::blobs`], whatever `since` holds of them.
    pub fn blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        decode_version(since)?;
        self.blobs()
    }

    /// The references (`kition-asset:<sha256>`) of the placed files whose bytes the engine lacks.
    pub fn wanted_assets(&self) -> Vec<String> {
        self.session.wanted_assets()
    }

    /// Hands the engine the bytes the host keeps for `reference`: refused when they do not hash to
    /// it. Not an edit. Answers whether they were new to it.
    pub fn add_asset(&mut self, reference: &str, bytes: &[u8]) -> Result<bool, String> {
        let hash =
            kition_layout_kdm::kition_kit::kdm::asset::asset_hash_of(reference).ok_or_else(|| format!("not an asset reference: {reference}"))?;
        if kition_layout_kdm::kition_kit::session::sha256_hex(bytes) != hash {
            return Err(format!("the bytes do not hash to {reference}"));
        }
        let wanted = self.session.wanted_assets().iter().any(|r| r == reference);
        let mut blobs = MemoryBlobs::default();
        blobs.0.insert(hash.to_owned(), Arc::from(bytes));
        self.session.add_blobs(&blobs).map_err(engine_error)?;
        Ok(wanted)
    }

    /// The references of the placed files whose bytes the engine has, with their types
    /// (`[[reference, mime], …]`): the editor keeps them in the host's store.
    pub fn held_assets(&mut self) -> Result<Vec<(String, String)>, String> {
        self.session.held_assets().map_err(engine_error)
    }

    /// The bytes the engine has for `reference`.
    pub fn asset_bytes_of(&mut self, reference: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.session.asset_bytes(reference).map_err(engine_error)?.map(|bytes| bytes.to_vec()))
    }

    /// The replicated state, the KDM state made first if there is none yet (for the tests).
    #[cfg(test)]
    fn replicated_state(&mut self) -> Result<Value, String> {
        self.session.version().map_err(engine_error)?;
        let kdm = self.session.kdm().ok_or("the layout has no KDM state")?;
        kdm.kdm_state().state_json().map_err(engine_error)
    }

    /// Takes a draft's changes (from a KDM state on this one's line, an agent's draft) in as one
    /// undo step of the person (`mergeChanges`, as `kition-sdk`'s `export_kit_session!` answers
    /// it), also under the agent's origin Kition's editor passes (KitModel M12a), with the
    /// layout's repair in the same step: the engine's layout follows, and one Undo takes the
    /// whole draft back to the exact state before. Add the draft's blobs first. Answers
    /// `{"damage", "summary", "scope"}`: `summary` the `StateDiff` of what the merge and its repair
    /// changed (read at the objects they wrote), `scope` the undo scope of the step (`"person"`,
    /// or `null` when the draft, repaired, changes nothing and no step was recorded). A refused
    /// merge changes nothing.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<Value, String> {
        let since = self.session.version().map_err(engine_error)?;
        let (scope, damage) = self.session.merge_changes(bytes, origin).map_err(engine_error)?;
        let kdm = self.session.kdm().ok_or("the layout has no KDM state")?;
        let summary = kdm.kdm_state().diff_since(&since).map_err(engine_error)?;
        Ok(json!({ "damage": damage, "summary": summary.to_json(), "scope": scope.map(UndoScope::as_str) }))
    }

    /// What merging a draft's changes would change in the layout now, the layout's repair
    /// included as [`LayoutDocument::merge_changes`] runs it, as `StateDiff` JSON: what accepting
    /// the draft gives. Nothing changes. Refuses what [`LayoutDocument::merge_changes`] refuses.
    pub fn compare_changes(&self, bytes: &[u8]) -> Result<Value, String> {
        let kdm = self.session.kdm().ok_or("the layout has no KDM state, so no draft of it")?;
        Ok(kdm.compare_changes(bytes).map_err(engine_error)?.to_json())
    }

    /// Writes the state a snapshot holds (a checkpoint of this layout, the Kit UI protocol's
    /// `kdm_state/restore`) over the layout by object id, with the layout's repair in it, as one
    /// undo step of `origin`'s scope: the engine's layout follows. Add the blobs it references
    /// first. Nothing changes when the states are equal; another document's snapshot is refused.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage, String> {
        self.session.restore_state(snapshot, origin).map(|(_, damage)| damage).map_err(engine_error)
    }

    /// An agent's reply (JSON text) with every object id it holds as a value or a key named as
    /// the tool interface names it (its tool id, KitObjectModel OM9); unchanged without a KDM state
    /// or when the schema declares no tool ids. The layout keeps its own ids. The editor sends
    /// every `ai/inspect`, `document/check` and `ai/run` reply through it, so the tool ids are read
    /// only at the objects the reply names (`ToolIds::show_reply`), never for the whole layout.
    pub fn model_reply(&self, value: &str) -> Result<String, String> {
        let value: Value = serde_json::from_str(value).map_err(|error| format!("the reply is not JSON: {error}"))?;
        let Some(kdm) = self.session.kdm() else { return Ok(value.to_string()) };
        Ok(kition_kit::kdm::tool_ids::ToolIds::show_reply(kdm.kdm_state(), &value).to_string())
    }

    /// What changed since the version `since` (empty bytes: since the KDM state began), a receipt
    /// as `kition-sdk`'s `changesSince` answers it: `{"changes": StateDiff}`, or
    /// `{"changes": null, "unavailable": "<why>"}` when the KDM state's log does not hold `since`
    /// (or there is no KDM state).
    pub fn changes_since(&self, since: &[u8]) -> Value {
        let Some(kdm) = self.session.kdm() else { return json!({ "changes": null, "unavailable": "the layout has no KDM state" }) };
        let kdm_state = kdm.kdm_state();
        match decode_version(since).and_then(|since| kdm_state.changes_since(&since).map_err(|error| error.to_string())) {
            Ok(changes) => json!({ "changes": changes.to_recorded_json(kdm_state.schema()) }),
            Err(error) => json!({ "changes": null, "unavailable": error }),
        }
    }

    /// `model/describe` (`KitObjectModel 1.0`) over the layout's change exchange.
    pub fn model_describe(&mut self) -> Result<Value, String> {
        kition_kit::session::model::Exchange::new().describe(self).map_err(|error| error.to_json().to_string())
    }

    /// `model/batch` over the layout's change exchange: the request and the answer as JSON; a
    /// failure's message is the error's JSON (`{"code", "index", "message"}`).
    pub fn model_batch(&mut self, request: &Value) -> Result<Value, String> {
        kition_kit::session::model::Exchange::new().batch(self, request, false).map_err(|error| error.to_json().to_string())
    }

    /// How many times the layout left its KDM state because it refused a write (a bug); the next
    /// edit makes a fresh KDM state that collaborators must join from its snapshot. Hosts watch this.
    pub fn kdm_resets(&self) -> u32 {
        self.session.active().map_or(0, |state| u32::try_from(state.kdm_resets()).unwrap_or(u32::MAX))
    }

    /// The schema version the KDM state reads (`kit.json`'s `model.schemaVersion`).
    pub fn schema_version(&self) -> u32 {
        self.session.kdm().map_or(1, |kdm| kdm.kdm_state().schema().schema_version)
    }

    /// The newest schema version any of the KDM state's changes was written under (rule M5a).
    pub fn author_schema_version(&self) -> Option<u32> {
        self.session.kdm().and_then(|kdm| kdm.kdm_state().author_schema_version())
    }
}

fn decode_version(since: &[u8]) -> Result<Version, String> {
    if since.is_empty() { Ok(Version::empty()) } else { Version::decode(since).map_err(|error| error.to_string()) }
}

/// Encodes blobs for one call's worth of blob transfer: `(64-byte ASCII-hex hash, u64 LE length,
/// bytes) * N`.
pub(crate) fn encode_blobs(blobs: &MemoryBlobs) -> Vec<u8> {
    let mut hashes: Vec<&String> = blobs.0.keys().collect();
    hashes.sort();
    let mut out = Vec::new();
    for hash in hashes {
        let data = &blobs.0[hash];
        out.extend_from_slice(hash.as_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

/// A bundle's blobs; bytes that do not hash to their name are refused.
fn checked_blobs(bundle: &[u8]) -> Result<MemoryBlobs, String> {
    let blobs = decode_blobs(bundle)?;
    match blobs.0.iter().find(|(hash, bytes)| kition_layout_kdm::kition_kit::session::sha256_hex(bytes) != **hash) {
        Some((hash, _)) => Err(format!("blob bundle: the bytes of {hash} do not hash to it")),
        None => Ok(blobs),
    }
}

/// Reverses [`encode_blobs`]; truncated or malformed input is an error, never a panic.
pub(crate) fn decode_blobs(bytes: &[u8]) -> Result<MemoryBlobs, String> {
    let mut map = HashMap::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let hash_end = i.checked_add(64).ok_or("blob bundle: overflow")?;
        let hash = bytes.get(i..hash_end).ok_or("truncated blob bundle: hash")?;
        let hash = std::str::from_utf8(hash).map_err(|_| "blob bundle: hash is not ASCII".to_owned())?.to_owned();
        let len_end = hash_end.checked_add(8).ok_or("blob bundle: overflow")?;
        let len_bytes: [u8; 8] =
            bytes.get(hash_end..len_end).ok_or("truncated blob bundle: length")?.try_into().map_err(|_| "blob bundle: length".to_owned())?;
        let len = usize::try_from(u64::from_le_bytes(len_bytes)).map_err(|_| "blob bundle: length too large".to_owned())?;
        let data_end = len_end.checked_add(len).ok_or("blob bundle: overflow")?;
        let data = bytes.get(len_end..data_end).ok_or("truncated blob bundle: data")?;
        map.insert(hash, Arc::from(data));
        i = data_end;
    }
    Ok(MemoryBlobs(map))
}

/// The object model (`KitObjectModel 1.0`) over the document's change exchange: `kition-layout`
/// serves `model.describe` and `model.batch` headless through
/// `kition_kit::session::model::Exchange`, and `model.open`, `model.import`, `model.export` and
/// `model.save` through these members, with the placed images the changes reference: an agent's
/// draft (KHP A12) is a KDM state opened so.
impl kition_kit::session::model::KdmStatePort for LayoutDocument {
    fn model_schema(&self) -> Arc<kition_kit::kdm::Schema> {
        kition_layout_kdm::schema()
    }

    fn model_export(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        self.export_changes(since)
    }

    fn model_import(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.import_changes(bytes).map(|_| ())
    }

    fn model_command(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        self.execute_as(command, params, origin)
    }

    fn model_commands(&self) -> Vec<kition_kit::KitCommand> {
        self.commands()
    }

    fn model_add_blobs(&mut self, blobs: &[u8]) -> Result<(), String> {
        self.add_blobs(blobs)
    }

    fn model_blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        self.blobs_since(since)
    }

    /// A shared layout with no file yet (a server's headless kit opening a sync room, an agent's
    /// draft): the KDM state alone, failing rather than falling back to an empty layout.
    fn model_open_kdm_state(name: &str, snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_with_kdm_state(name, &[], snapshot, blobs)
    }
}

/// The comments as `comment.list {}` gives them, and what a `mirror` comments part gives back to
/// them (`kition_kit::comments::reconcile_own`): a Layout comment's id is the KDM state's object
/// id, a token the part keeps as it is.
impl kition_kit::comments::OwnComments for LayoutDocument {
    fn comment_list(&self) -> kition_kit::session::Result<Value> {
        self.session.listed_comments().map_err(|error| kition_kit::session::KitError::new(error.to_string()))
    }

    fn restore_comments(&mut self, restorations: &[kition_kit::comments::Restoration]) -> kition_kit::session::Result<()> {
        self.session.restore_comments(restorations).map_err(|error| kition_kit::session::KitError::new(error.to_string()))
    }
}

/// The comment members (`reconcileComments`, `setCommentRole`, `setCommentName`), exported by
/// `kition_kit::export_comment_members!` beside `export_kit_document!`.
impl kition_kit::comments::CommentMembers for LayoutDocument {
    /// Gives the comments the user ids the comments part the host stored holds (Kit UI protocol
    /// UI-R8): a `.klayout` holds its comments, so its part is a mirror. Answers the damage.
    fn reconcile_comments(&mut self, part: &kition_kit::kdm::comments_part::KitionComments) -> Result<Value, String> {
        let changed = kition_kit::comments::reconcile_own(self, part)?;
        Ok(serde_json::to_value(if changed { Damage::Full } else { Damage::None }).unwrap_or(Value::Null))
    }

    /// What the person the editor serves may do with comments (KitCommon CM-C12).
    fn set_comment_role(&mut self, role: kition_kit::comments::Role) {
        self.session.comment_role = role;
    }

    /// The display name of the person the editor serves: a comment whose author is only that name
    /// is theirs (KitCommon CM-C12, `kition_kit::comments::is_own`).
    fn set_comment_name(&mut self, name: &str) {
        self.session.comment_name = (!name.trim().is_empty()).then(|| name.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use kition_kit::KitDocument;
    use kition_kit::session::model::{Exchange, ModelErrorCode};
    use serde_json::json;

    use super::*;

    fn fixture() -> Vec<u8> {
        let mut doc = LayoutDocument::create("Flyer.klayout", 612, 792).unwrap();
        doc.execute("frame.add", json!({ "frame": {"x": 72, "y": 72, "width": 144, "height": 72}, "content": "unassigned" })).unwrap();
        doc.save(None).unwrap()
    }

    fn frame(doc: &mut LayoutDocument, x: u32) {
        doc.execute("frame.add", json!({ "frame": {"x": x, "y": 300, "width": 40.0, "height": 40.0}, "content": "unassigned" })).unwrap();
    }

    fn items(doc: &LayoutDocument) -> usize {
        doc.session.doc().unwrap().doc.spreads.iter().map(|sp| sp.items.len()).sum()
    }

    #[test]
    fn a_klayout_file_brings_its_kdm_state() {
        let bytes = fixture();
        let a = LayoutDocument::open("Flyer.klayout", &bytes).unwrap();
        let b = LayoutDocument::open("Flyer.klayout", &bytes).unwrap();
        assert!(a.has_kdm_state());
        assert_eq!(a.doc_id(), b.doc_id(), "the identity travels with the file");
        assert!(!a.dirty() && !a.can_undo());
        let created = LayoutDocument::create("New.klayout", 612, 792).unwrap();
        assert!(created.has_kdm_state() && !created.dirty() && !created.can_undo());
    }

    #[test]
    fn undo_redo_report_done_and_damage() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        frame(&mut doc, 300);
        let (done, damage) = doc.undo().unwrap();
        assert!(done && damage != Damage::None);
        assert!(doc.can_redo());
        assert!(doc.redo().unwrap().0);
        doc.undo().unwrap();
        assert!(!doc.undo().unwrap().0, "nothing left to undo is no error");
    }

    #[test]
    fn a_kdm_state_opens_without_a_file_and_a_bad_one_is_an_error() {
        let mut a = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        frame(&mut a, 300);
        let changes = a.export_changes(&[]).unwrap();
        let b = LayoutDocument::open_with_kdm_state("Shared.klayout", &[], &changes, &a.blobs().unwrap()).unwrap();
        assert_eq!(b.doc_id(), a.doc_id());
        assert_eq!(items(&b), 2);
        assert!(!b.dirty());
        assert!(LayoutDocument::open_with_kdm_state("Shared.klayout", &[], b"not a KDM state", &[]).is_err());
        // A .klayout file wins over a stored KDM state: it is what the person saved.
        let file = a.save(None).unwrap();
        let other = LayoutDocument::create("Other.klayout", 612, 792).unwrap().snapshot().unwrap();
        let c = LayoutDocument::open_with_kdm_state("Flyer.klayout", &file, &other, &[]).unwrap();
        assert_eq!(c.doc_id(), a.doc_id());
    }

    /// A draft (a KDM state on the layout's line, an agent's) merges in as one step of the person's
    /// Undo, also under the agent's origin Kition's editor passes (KitModel M12a): the comparison
    /// beforehand names what the merge does and changes nothing, the engine's layout follows the
    /// merge, the edits made here meanwhile (a retitle and a frame beside the draft's, in the same
    /// items tree) stay, one Undo gives back the exact state before the merge and one Redo the exact
    /// merged state, and a refused merge changes nothing.
    #[test]
    fn a_draft_merges_in_as_one_undo_step_and_the_layout_follows() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let base = doc.version().unwrap();
        let mut draft = LayoutDocument::open_with_kdm_state("Flyer.klayout", &[], &doc.snapshot().unwrap(), &doc.blobs().unwrap()).unwrap();
        frame(&mut draft, 400);
        let changes = draft.export_changes(&base).unwrap();
        doc.model_batch(&json!({ "ops": [{ "op": "set", "target": "layout", "field": "title", "value": "Meanwhile" }] })).unwrap();
        frame(&mut doc, 100);
        let before = items(&doc);
        let state_before = doc.replicated_state().unwrap();
        let version = doc.version().unwrap();
        let preview = doc.compare_changes(&changes).unwrap();
        assert_eq!(doc.version().unwrap(), version, "comparing changes nothing");
        let origin = Origin::agent("agent:helper");
        let answer = doc.merge_changes(&changes, &origin).unwrap();
        assert_eq!(answer["summary"], preview, "the comparison named what the merge did: {answer}");
        assert_eq!(answer["scope"], "person", "the person's step, under the agent's origin: {answer}");
        assert_ne!(answer["damage"], json!("none"), "{answer}");
        assert_eq!(items(&doc), before + 1, "the engine's layout follows the merge");
        assert_eq!(doc.session.doc().unwrap().doc.title, "Meanwhile", "the edit made here stays");
        assert!(doc.dirty());
        let merged = doc.replicated_state().unwrap();
        assert!(doc.undo().unwrap().0);
        assert_eq!(items(&doc), before, "one undo takes the whole draft back");
        assert_eq!(doc.replicated_state().unwrap(), state_before, "to the exact state before the merge");
        assert_eq!(doc.session.doc().unwrap().doc.title, "Meanwhile", "the person's edits stay");
        assert!(doc.redo().unwrap().0);
        assert_eq!(doc.replicated_state().unwrap(), merged, "one redo: the exact merged state");
        let at = doc.version().unwrap();
        assert!(doc.merge_changes(b"not changes", &origin).is_err());
        assert_eq!(doc.version().unwrap(), at, "a refused merge changes nothing");
    }

    /// An earlier state (a checkpoint's snapshot) is written over the layout by object id as one
    /// undo step: the KDM state holds that state again, with the same ids, and Undo takes it back.
    #[test]
    fn a_restored_state_keeps_the_ids_and_undoes_as_one_step() {
        use kition_kit::kdm::{ActorId, KdmState};
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let checkpoint = doc.snapshot().unwrap();
        let before = items(&doc);
        frame(&mut doc, 300);
        assert_eq!(items(&doc), before + 1);
        let edited = doc.replicated_state().unwrap();
        let origin = Origin::person("person:local");
        let damage = doc.restore_state(&checkpoint, &origin).unwrap();
        assert_ne!(damage, Damage::None);
        assert_eq!(items(&doc), before, "the engine's layout follows the restore");
        let then = KdmState::load(kition_layout_kdm::schema(), &checkpoint, ActorId::random()).unwrap().state_json().unwrap();
        assert_eq!(doc.replicated_state().unwrap()["objects"], then["objects"], "the checkpoint's objects, under their ids");
        let at = doc.version().unwrap();
        assert_eq!(doc.restore_state(&checkpoint, &origin).unwrap(), Damage::None, "the same state again changes nothing");
        assert_eq!(doc.version().unwrap(), at);
        let restored = doc.replicated_state().unwrap();
        assert!(doc.undo().unwrap().0);
        assert_eq!(items(&doc), before + 1, "one undo takes the restore back");
        assert_eq!(doc.replicated_state().unwrap(), edited, "to the exact state before the restore");
        assert!(doc.redo().unwrap().0);
        assert_eq!(doc.replicated_state().unwrap(), restored, "one redo: the exact restored state");
        let other = LayoutDocument::create("Other.klayout", 612, 792).unwrap().snapshot().unwrap();
        assert!(doc.restore_state(&other, &origin).is_err(), "another document's state is refused");
    }

    /// An agent's reply names objects by their tool ids; text that merely holds an id stays.
    #[test]
    fn a_reply_names_objects_by_their_tool_ids() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let state = doc.replicated_state().unwrap();
        let item = state["objects"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, object)| object["$type"] == "Item")
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| panic!("an item object: {state}"));
        let shown: Value =
            serde_json::from_str(&doc.model_reply(&json!({ "target": item, "note": format!("about {item}") }).to_string()).unwrap()).unwrap();
        assert!(shown["target"].as_str().is_some_and(|id| id != item), "{shown}");
        assert_eq!(shown["note"], json!(format!("about {item}")), "text that holds an id stays");
        assert!(doc.model_reply("not json").is_err());
    }

    /// `modelReply` reads the tool ids of the objects a reply names alone (the editor sends every
    /// `ai/inspect`, `document/check` and `ai/run` reply through it): in a layout of many objects, a
    /// reply naming one gives the ids the whole layout's tool ids give, and a reply naming none
    /// comes back as it was.
    #[test]
    fn a_reply_reads_only_the_objects_it_names() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        for x in 0..40 {
            frame(&mut doc, 10 * x);
        }
        let state = doc.replicated_state().unwrap();
        let item = state["objects"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, object)| object["$type"] == "Item")
            .map(|(id, _)| id.clone())
            .next_back()
            .unwrap_or_else(|| panic!("an item object: {state}"));
        let reply = json!({ "target": item, "items": [{ "id": item, "note": "one of many" }] });
        let shown: Value = serde_json::from_str(&doc.model_reply(&reply.to_string()).unwrap()).unwrap();
        let kdm_state = doc.session.kdm().unwrap().kdm_state();
        let whole = kition_kit::kdm::tool_ids::ToolIds::of_kdm_state(kdm_state);
        assert_eq!(shown, whole.show_reply_json(&reply), "the ids the whole layout's tool ids give");
        assert!(shown["target"].as_str().is_some_and(|id| id != item), "{shown}");
        let none = json!({ "pages": 2, "note": "no object here", "items": [] }).to_string();
        assert_eq!(doc.model_reply(&none).unwrap(), none, "a reply naming no object comes back as it was");
    }

    /// A receipt names what changed since a version; a version the log does not hold is
    /// unavailable, never an empty change set.
    #[test]
    fn changes_since_answers_a_receipt_or_unavailable() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let since = doc.version().unwrap();
        frame(&mut doc, 300);
        let receipt = doc.changes_since(&since);
        assert!(receipt["changes"].is_object(), "{receipt}");
        assert!(receipt["changes"].to_string().contains("Item"), "the new frame is in the receipt: {receipt}");
        let other = LayoutDocument::create("Other.klayout", 612, 792).unwrap().version().unwrap();
        let refused = doc.changes_since(&other);
        assert!(refused["changes"].is_null() && refused["unavailable"].is_string(), "{refused}");
    }

    /// The wasm `modelDescribe` and `modelBatch` members answer the object model over the
    /// layout's change exchange.
    #[test]
    fn model_describe_and_model_batch_answer_the_object_model() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let described = doc.model_describe().unwrap();
        assert_eq!(described["capability"], "KitObjectModel 1.0");
        let title = json!({ "ops": [{ "op": "set", "target": "layout", "field": "title", "value": "From modelBatch" }] });
        doc.model_batch(&title).unwrap();
        assert_eq!(doc.session.doc().unwrap().doc.title, "From modelBatch");
        let bad = doc.model_batch(&json!({ "ops": [{ "op": "set", "target": "nothing-here", "field": "title", "value": 1 }] })).unwrap_err();
        assert!(serde_json::from_str::<Value>(&bad).is_ok_and(|error| error["code"].is_string()), "{bad}");
    }

    #[test]
    fn blobs_round_trip_and_bad_bundles_are_errors() {
        let mut blobs = MemoryBlobs::default();
        blobs.0.insert("a".repeat(64), Arc::from(b"hello".as_slice()));
        blobs.0.insert("b".repeat(64), Arc::from(b"".as_slice()));
        let back = decode_blobs(&encode_blobs(&blobs)).unwrap();
        assert_eq!(back.0.len(), 2);
        assert!(decode_blobs(&[1, 2, 3]).is_err());
        let mut lying = "a".repeat(64).into_bytes();
        lying.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(decode_blobs(&lying).is_err());
    }

    /// `kition-layout` serves the object model through `KdmStatePort`: a command and a model edit in
    /// batches reach the engine, and a read-only batch refuses writes.
    #[test]
    fn serves_the_object_model_over_its_change_exchange() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let mut exchange = Exchange::new();
        let described = exchange.describe(&mut doc).unwrap();
        assert_eq!(described["capability"], "KitObjectModel 1.0");
        assert!(described["commands"].as_array().unwrap().iter().any(|command| command["id"] == "frame.add"));
        let command = json!({ "ops": [{ "op": "command", "id": "frame.add", "params": { "frame": {"x": 300, "y": 300, "width": 40, "height": 40}, "content": "unassigned" } }] });
        assert_eq!(exchange.batch(&mut doc, &command, true).unwrap_err().code, ModelErrorCode::ReadOnly);
        exchange.batch(&mut doc, &command, false).unwrap();
        assert_eq!(items(&doc), 2, "the command ran in the engine");
        let title = json!({ "ops": [{ "op": "set", "target": "layout", "field": "title", "value": "Renamed by a script" }] });
        exchange.batch(&mut doc, &title, false).unwrap();
        assert_eq!(doc.session.doc().unwrap().doc.title, "Renamed by a script", "the model edit reached the engine's view");
        let loaded = exchange.batch(&mut doc, &json!({ "ops": [], "load": [{ "target": "layout", "fields": ["title"] }] }), false).unwrap();
        assert_eq!(loaded["loaded"][0]["fields"]["title"], "Renamed by a script");
    }
}
