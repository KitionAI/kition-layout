//! The `.klayout` file as a KDM state: the file holds the document's
//! **content**, not its history (kition-sdk data model 7.3, rule M16b). [`save_file`] writes the
//! KDM state's content (`content.json`, the state and nothing else, data model 7.4); placed files
//! are references to the host's bytes ([`crate::assets`]). [`open_file`] loads it as the same
//! document (same docId, same object ids) and repairs once; it never writes. The history lives in
//! the host's history store (the live KDM state's [`LayoutSession::snapshot`]), never in the file.
//!
//! **A package** (kit-assets standard K3, K4) carries a copy of the bytes beside the references: one
//! `assets/<sha256>` entry for each placed file the content names. It is what a process writes that
//! no host keeps attachments for ([`package_every_file`]: the headless kit) and what a layout made of
//! another kind of file is written as ([`save_package`]), and a file opened from one saves as one
//! again. A plain file holds no bytes. A copy counts only while its bytes hash to
//! its name; a placed file with no such copy is a reference to the host's bytes.
//!
//! A file opens on top of the KDM state the host stored for its document through
//! [`LayoutSession::take_file`] (`kition_kit::session::take_file`, data model 7.3).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kition_kit::kdm::asset::{asset_hash_of, is_asset_hash};
use kition_kit::kdm::{ActorId, KDM_VERSION, KdmState, Version};
use kition_kit::session::{BlobSource, KitError, MemoryBlobs, sha256_hex};
use kition_layout_format::container::{self, Container, ContainerError, Meta};

use crate::session::{LayoutSession, referenced};
use crate::{Result, kit_err};

/// The kit id `meta.json` names.
pub const KIT: &str = "kit.layout";

/// Where a package carries the placed files' bytes: `assets/<sha256>`.
const PACKED: &str = "assets/";

static EVERY_FILE_A_PACKAGE: AtomicBool = AtomicBool::new(false);

/// Whether every file this process writes is a package, for a process that no host keeps
/// attachments for (the headless kit). Its KDM states then travel with their bytes too
/// ([`LayoutSession::carried_blobs`]).
pub fn package_every_file(on: bool) {
    EVERY_FILE_A_PACKAGE.store(on, Ordering::Relaxed);
}

/// Whether this process keeps the placed files' bytes itself ([`package_every_file`]).
pub fn packages_every_file() -> bool {
    EVERY_FILE_A_PACKAGE.load(Ordering::Relaxed)
}

/// What a session's file holds besides its content.
#[derive(Clone, Debug)]
pub struct FileBase {
    /// The KDM state's version when the file was read or written in this session.
    version: Version,
    doc_id: String,
    /// Whether the file carries its placed files' bytes, as every file saved over it then does.
    package: bool,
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

/// The container's parts with the docId its content holds, checked against `meta.json`. A host's
/// snapshot (the content with its `version`) in the content's place is refused as `damaged`.
fn read(bytes: &[u8]) -> Result<(Container, KdmState)> {
    let parts = container::read(bytes).map_err(container_error)?;
    let kdm_state = KdmState::load_content(crate::schema(), &parts.content, ActorId::random()).map_err(damaged)?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(damaged(format!("meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok((parts, kdm_state))
}

/// Opens a `.klayout` file as a KDM state of a fresh actor: the document the file holds, with its
/// docId and object ids, on a new line of changes.
pub fn open_file(bytes: &[u8]) -> Result<(LayoutSession, FileBase)> {
    let (parts, kdm_state) = read(bytes)?;
    let package = parts.extra.iter().any(|(name, _)| packed_hash(name).is_some());
    let (blobs, extra) = apart(parts.extra);
    let (session, version) = LayoutSession::from_kdm_state(kdm_state, blobs).map_err(damaged)?;
    let doc_id = session.doc_id().to_string();
    Ok((session, FileBase { version, doc_id, package, extra }))
}

/// The hash a package's entry `name` (`assets/<sha256>`) says its bytes have.
fn packed_hash(name: &str) -> Option<&str> {
    name.strip_prefix(PACKED).filter(|hash| is_asset_hash(hash))
}

/// A file's entries apart: the placed files' bytes a package carries (a copy whose bytes do not
/// hash to its name is a copy of nothing, and goes) and the entries this build does not know.
fn apart(entries: Vec<(String, Vec<u8>)>) -> (MemoryBlobs, Vec<(String, Vec<u8>)>) {
    let mut blobs = MemoryBlobs::default();
    let mut extra = Vec::new();
    for (name, bytes) in entries {
        match packed_hash(&name) {
            Some(hash) if sha256_hex(&bytes) == hash => {
                blobs.0.insert(hash.to_owned(), Arc::from(bytes));
            }
            Some(_) => {}
            None => extra.push((name, bytes)),
        }
    }
    (blobs, extra)
}

/// The bytes `kdm_state` refers to that `blobs` or another document of this process holds, by hash.
pub(crate) fn carried(kdm_state: &KdmState, blobs: &dyn BlobSource) -> Vec<(String, Arc<[u8]>)> {
    referenced(kdm_state)
        .into_iter()
        .filter_map(|hash| {
            let bytes = blobs.get(&hash).or_else(|| crate::assets::recall(&hash))?;
            Some((hash, bytes))
        })
        .collect()
}

/// What a save writes as `content.json`: the content of `kdm_state`, which depends on its state
/// alone (an unchanged layout saves to the same bytes), and the KDM state's version.
fn content(kdm_state: &KdmState) -> Result<(Vec<u8>, Version)> {
    Ok((kdm_state.content_snapshot().map_err(kit_err)?, kdm_state.version()))
}

/// The `.klayout` bytes of `kdm_state`'s content with the unknown entries `extra`, and for a
/// package with the placed files' bytes `package` holds.
fn write(kdm_state: &KdmState, package: Option<&dyn BlobSource>, mut extra: Vec<(String, Vec<u8>)>) -> Result<(Vec<u8>, Version)> {
    let (content, version) = content(kdm_state)?;
    if let Some(blobs) = package {
        extra.extend(carried(kdm_state, blobs).into_iter().map(|(hash, bytes)| (format!("{PACKED}{hash}"), bytes.to_vec())));
    }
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
/// the entries this build does not know, and whether it is a package): the bytes and what the file
/// then holds. The content depends on the state alone, so an unchanged layout saves to the same
/// bytes.
pub fn save_file(session: &LayoutSession, base: Option<&FileBase>) -> Result<SavedFile> {
    let doc_id = session.doc_id().to_string();
    let base = base.filter(|base| base.doc_id == doc_id);
    let package = packages_every_file() || base.is_some_and(|base| base.package);
    let extra = base.map(|base| base.extra.clone()).unwrap_or_default();
    let (bytes, version) = write(session.kdm_state(), package.then_some(session.blobs() as &dyn BlobSource), extra.clone())?;
    Ok(SavedFile { bytes, base: FileBase { version, doc_id, package, extra } })
}

/// The file [`save_file`] writes, always a package: a layout made of a document whose placed files no
/// host keeps (an IDML package opened to be read). A placed file whose bytes are nowhere here is an
/// error that names it, never a file that lacks it.
pub fn save_package(session: &LayoutSession, base: Option<&FileBase>) -> Result<SavedFile> {
    let lacking = lacking(session.kdm_state(), session.blobs());
    if !lacking.is_empty() {
        return Err(KitError::new(format!("the layout would lack these placed files, whose bytes are not here: {}", lacking.join(", "))));
    }
    let doc_id = session.doc_id().to_string();
    let extra = base.filter(|base| base.doc_id == doc_id).map(|base| base.extra.clone()).unwrap_or_default();
    let (bytes, version) = write(session.kdm_state(), Some(session.blobs() as &dyn BlobSource), extra.clone())?;
    Ok(SavedFile { bytes, base: FileBase { version, doc_id, package: true, extra } })
}

/// The names of the placed files `kdm_state` refers to whose bytes neither `blobs` nor another
/// document of this process holds.
fn lacking(kdm_state: &KdmState, blobs: &dyn BlobSource) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for asset in kdm_state.objects_of_type("Asset") {
        let get = |field: &str| kdm_state.get(&asset, field).unwrap_or_default();
        let (reference, size, name) = (get("asset"), get("size"), get("name"));
        // A link alone (its file was not there when it was placed) refers to no bytes.
        if size.as_u64() == Some(0) {
            continue;
        }
        if let Some(hash) = reference.as_str().and_then(asset_hash_of)
            && blobs.get(hash).is_none()
            && crate::assets::recall(hash).is_none()
        {
            names.insert(name.as_str().filter(|name| !name.is_empty()).unwrap_or(hash).to_owned());
        }
    }
    names.into_iter().collect()
}

/// `kdm_state` as a new `.klayout` file (`KitModel::export`): its content, as [`save_file`] writes it,
/// with the placed files' bytes `blobs` holds when this process keeps them itself.
pub(crate) fn export_file(kdm_state: &KdmState, blobs: &dyn BlobSource) -> Result<Vec<u8>> {
    write(kdm_state, packages_every_file().then_some(blobs), Vec::new()).map(|(bytes, _)| bytes)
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
/// kept, and of a package's placed files those the snapshot refers to.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    let mut parts = container::read(bytes).map_err(container_error)?;
    let kdm_state = load(snapshot)?;
    parts.meta.doc_id = kdm_state.doc_id().to_string();
    parts.content = kdm_state.content_snapshot().map_err(kit_err)?;
    let named = referenced(&kdm_state);
    parts.extra.retain(|(name, _)| packed_hash(name).is_none_or(|hash| named.contains(hash)));
    container::write(&parts).map_err(kit_err)
}

fn damaged(error: impl std::fmt::Display) -> KitError {
    KitError::new(format!("damaged: {error}"))
}

/// A layout snapshot loaded as a KDM state of a fresh actor: `damaged: …` when it does not load.
fn load(snapshot: &[u8]) -> Result<KdmState> {
    KdmState::load(crate::schema(), snapshot, ActorId::random()).map_err(damaged)
}
