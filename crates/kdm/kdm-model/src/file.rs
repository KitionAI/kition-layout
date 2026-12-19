//! The `.klayout` file as a KDM state: the file holds the document's
//! **content**, not its history (kition-sdk data model 7.3, rule M16b). [`save_file`] writes the
//! KDM state's content (`content.json`, the state and nothing else, data model 7.4); placed files
//! are references to the host's bytes ([`crate::assets`]), never in the file. [`open_file`] loads it as the same document (same docId, same object ids)
//! and repairs once; it never writes. The history lives in the host's history store (the live
//! KDM state's [`LayoutSession::snapshot`]), never in the file.
//!
//! A file opens on top of the KDM state the host stored for its document through
//! [`LayoutSession::take_file`] (`kition_kit::session::take_file`, data model 7.3).

use kition_kit::kdm::{ActorId, KDM_VERSION, KdmState, Origin, Version, comment};
use kition_kit::session::{KitError, MemoryBlobs};
use kition_layout_format::container::{self, Container, ContainerError, Meta};

use crate::session::LayoutSession;
use crate::{Result, kit_err};

/// The kit id `meta.json` names.
pub const KIT: &str = "kit.layout";

/// What a session's file holds besides its content.
#[derive(Clone, Debug)]
pub struct FileBase {
    /// The KDM state's version when the file was read or written in this session.
    version: Version,
    doc_id: String,
    /// Entries this build does not know, written back as they were.
    extra: Vec<(String, Vec<u8>)>,
}

impl FileBase {
    /// The KDM state version the file holds.
    pub fn version(&self) -> &Version {
        &self.version
    }
}

/// A save: the file's bytes and what the file then holds.
#[derive(Debug)]
pub struct SavedFile {
    pub bytes: Vec<u8>,
    pub base: FileBase,
}

/// Why a file did not open, as the host reports it: `not-a-layout: …`, `damaged: …`, or a newer
/// format.
fn container_error(error: ContainerError) -> KitError {
    KitError::new(error.to_string())
}

/// The container's parts with the docId its content holds, checked against `meta.json`.
fn read(bytes: &[u8]) -> Result<(Container, KdmState)> {
    let parts = container::read(bytes).map_err(container_error)?;
    let kdm_state = load(&parts.content)?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(damaged(format!("meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok((parts, kdm_state))
}

/// Opens a `.klayout` file as a KDM state of a fresh actor: the document the file holds, with its
/// docId and object ids, on a new line of changes.
pub fn open_file(bytes: &[u8]) -> Result<(LayoutSession, FileBase)> {
    let parts = container::read(bytes).map_err(container_error)?;
    let (session, version) = LayoutSession::open_with_version(&parts.content, MemoryBlobs::default()).map_err(damaged)?;
    let doc_id = session.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(damaged(format!("meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok((session, FileBase { version, doc_id, extra: parts.extra }))
}

/// What a save writes as `content.json`: the content of `kdm_state`, which depends on its state
/// alone (an unchanged layout saves to the same bytes), and the KDM state's version.
fn content(kdm_state: &KdmState) -> Result<(Vec<u8>, Version)> {
    Ok((kdm_state.content_snapshot().map_err(kit_err)?, kdm_state.version()))
}

/// The `.klayout` bytes of `kdm_state`'s content with the unknown entries `extra`.
fn write(kdm_state: &KdmState, extra: Vec<(String, Vec<u8>)>) -> Result<(Vec<u8>, Version)> {
    let (content, version) = content(kdm_state)?;
    let parts = Container {
        meta: Meta {
            kit: KIT.to_owned(),
            kdm: KDM_VERSION,
            schema_version: kdm_state.schema().schema_version,
            doc_id: kdm_state.doc_id().to_string(),
            ..Default::default()
        },
        content,
        extra,
    };
    let bytes = container::write(&parts).map_err(kit_err)?;
    Ok((bytes, version))
}

/// The file `session` saves to, with `base` (what its file holds, when it is the same document, for
/// the entries this build does not know): the bytes and what the file then holds. The content
/// depends on the state alone, so an unchanged layout saves to the same bytes.
pub fn save_file(session: &LayoutSession, base: Option<&FileBase>) -> Result<SavedFile> {
    let doc_id = session.doc_id().to_string();
    let extra = base.filter(|base| base.doc_id == doc_id).map(|base| base.extra.clone()).unwrap_or_default();
    let (bytes, version) = write(session.kdm_state(), extra.clone())?;
    Ok(SavedFile { bytes, base: FileBase { version, doc_id, extra } })
}

/// `kdm_state` as a new `.klayout` file (`KitModel::export`): its content, as [`save_file`] writes it.
pub(crate) fn export_file(kdm_state: &KdmState) -> Result<Vec<u8>> {
    write(kdm_state, Vec::new()).map(|(bytes, _)| bytes)
}

/// The KDM state a `.klayout` file embeds (`file.identity`, KitModel M7a): its content,
/// checked against `meta.json`'s copy of the docId. `None` for a file that holds no KDM state: an
/// empty file (one made for the kit before it saved a layout there) or an IDML package (another
/// program's file, which opens as a new KDM state each time). Other bytes answer `not-a-layout: …`
/// or `damaged: …`, as [`open_file`] does; never repairs, never writes.
pub fn embedded_kdm_state(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if bytes.is_empty() || kition_layout_idml::is_idml(bytes) {
        return Ok(None);
    }
    let (parts, _) = read(bytes)?;
    Ok(Some(parts.content))
}

/// `bytes` (a `.klayout` file) holding the document `snapshot` instead of its own
/// (`file.fork`, KitModel M7a): `content.json` is the snapshot's content, `meta.json`'s docId
/// the snapshot's, so no earlier identity stays in the file. Entries this build does not know are
/// kept.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    let mut parts = container::read(bytes).map_err(container_error)?;
    let kdm_state = load(snapshot)?;
    parts.meta.doc_id = kdm_state.doc_id().to_string();
    parts.content = kdm_state.content_snapshot().map_err(kit_err)?;
    container::write(&parts).map_err(kit_err)
}

/// `bytes` (a `.klayout` file) without its comment threads (`KitTemplates 1.0` TI5: a layout made
/// from a template holds none of the template author's comments unless the caller keeps them).
/// The same document id, every other object and entry kept; a file that holds no thread, or no
/// KDM state (an empty file, an IDML package), comes back as it was.
pub fn without_comments(bytes: &[u8]) -> Result<Vec<u8>> {
    let Some(content) = embedded_kdm_state(bytes)? else { return Ok(bytes.to_vec()) };
    let mut kdm_state = load(&content)?;
    let threads = kdm_state.objects_of_type(comment::COMMENT_THREAD_TYPE);
    if threads.is_empty() {
        return Ok(bytes.to_vec());
    }
    kdm_state
        .transact(&Origin::system("template.instantiate"), |tx| threads.iter().try_for_each(|thread| comment::delete_thread(tx, thread)))
        .map_err(kit_err)?;
    replace_kdm_state(bytes, &kdm_state.content_snapshot().map_err(kit_err)?)
}

fn damaged(error: impl std::fmt::Display) -> KitError {
    KitError::new(format!("damaged: {error}"))
}

/// A layout snapshot loaded as a KDM state of a fresh actor: `damaged: …` when it does not load.
fn load(snapshot: &[u8]) -> Result<KdmState> {
    KdmState::load(crate::schema(), snapshot, ActorId::random()).map_err(damaged)
}
