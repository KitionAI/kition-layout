//! `kition-layout`: the Layout kit for Kition's agent. The same document the in-page editor runs
//! (`kition-layout-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model (`model.describe`, `model.batch`) and the KDM state
//! methods (`model.open`, `model.import`, `model.export`, `model.save`) over the document's change
//! exchange (engine contract 2), and the identity a file carries (`file.identity`,
//! `file.fork`: a `.klayout` holds its KDM state's content, [`LayoutFiles`]).
//!
//! The executable's `main` serves [`backend`]; tests drive the same backend in-process.
//!
//! Its documents reach files only through the host (KHP A29, A45, section 10.6): every document
//! it makes is hosted (`kition_layout_kit::files::serve_hosted`), so its engine reads a file a
//! command or a document names only through the host, by its path in the workspace, reaches
//! nothing else by path, starts no program, and the process reads no font folder of the machine. Its
//! fonts are files the kit brings (`resources.lock.json`), asked of the host once a layout's text needs
//! one.
//!
//! No host keeps attachments for it, so the `.klayout` files and the KDM states it writes carry
//! the placed files' bytes (`kition_layout_kdm::file::package_every_file`).

use std::sync::Arc;

use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_layout_kit::LayoutDocument;

/// The kit's manifest.
pub const MANIFEST: &str = include_str!("../../../kit.json");
/// `inspect()` keys about the editing session rather than the file.
const VOLATILE: &[&str] = kition_layout_kit::EDITOR_STATE;

/// The files the kit brings.
const RESOURCES: &str = include_str!("../../../resources.lock.json");

/// The kit as `kit.json` declares it and with the files it brings, with the commands that name files an agent may run: they
/// read only what the host lends from the workspace.
pub fn kit() -> Result<KitInfo, String> {
    KitInfo::from_manifest(MANIFEST, kition_layout_kit::files::AGENT_FILE_COMMANDS, VOLATILE)?.with_resources(RESOURCES)
}

/// The backend the executable serves: from now on every document this process makes is hosted.
pub fn backend(kit: &KitInfo) -> Headless<LayoutDocument> {
    kition_layout_kit::files::serve_hosted();
    // An agent reaches the layout through this process: it serves the agent's face.
    kition_layout_kit::agent::serve_agents();
    // No host keeps attachments for this process: what it writes carries the placed files.
    kition_layout_kdm::file::package_every_file(true);
    Headless::<LayoutDocument>::with_kdm_state_port(kit.clone())
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(Arc::new(LayoutFiles)))
}

/// Where a `.klayout` file keeps the layout's KDM state (`file.identity` and `file.fork`, Kit
/// Process Protocol section 5.6): `content.json`, the document's content (no history). A
/// fork's file holds the copy's content there, with `meta.json`'s copy of the docId the copy's
/// (`kition_layout_kdm::file::replace_kdm_state`). An empty file or an IDML package holds none.
pub struct LayoutFiles;

fn unsupported(error: impl std::fmt::Display) -> kition_kit_server::RpcError {
    kition_kit_server::RpcError::kit_detail(kition_kit_server::ErrorReason::UnsupportedFormat, error.to_string())
}

impl kition_headless::EmbeddedKdmState for LayoutFiles {
    fn schema(&self) -> Arc<kition_kit::kdm::Schema> {
        kition_layout_kdm::schema()
    }

    fn kdm_state(&self, file: &[u8]) -> Result<Option<Vec<u8>>, kition_kit_server::RpcError> {
        kition_layout_kdm::file::embedded_kdm_state(file).map_err(unsupported)
    }

    fn replace(&self, file: &[u8], snapshot: &[u8]) -> Result<Vec<u8>, kition_kit_server::RpcError> {
        kition_layout_kdm::file::replace_kdm_state(file, snapshot).map_err(unsupported)
    }
}
