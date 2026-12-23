//! The `.klayout` file: the Kition document file of kition-sdk's `KitModel` (M25 to M27), read
//! and written by kition-sdk's `kition-container` for the layout's format ([`LAYOUT`]). A ZIP whose
//! entries are, in this order,
//!
//! | Entry | Compression | Content |
//! | --- | --- | --- |
//! | `mimetype` | STORE, first, no extra field | the ASCII bytes `application/vnd.kition.layout+zip` |
//! | `meta.json` | DEFLATE | [`Meta`] (`format` `kition.layout`, `formatVersion`, `kit` `kit.layout`, `kdm`, `schemaVersion`, `docId`) |
//! | `content.json` | DEFLATE (level 6) | the document's content: the KDM content encoding (kition-sdk data model 7.4), its state and nothing else |
//!
//! The file holds no history (kition-sdk data model 7.3, rule M16b): no change log, no deleted
//! content, no person's or agent's origin. The history lives in the host's history store. The
//! content refers to placed files by asset references (`kition-asset:<sha256>`, `KitModel` M30), and
//! the host keeps their bytes (the kit asset standard); a file written where no host does (the
//! headless kit) carries them as `assets/<sha256>` entries (`kition-layout-kdm` reads and writes them).
//! Any other entry with a safe name is kept byte for byte and written back ([`Container::extra`]).
//! This module knows bytes only: what `content.json` holds is the KDM's business
//! (`kition-layout-kdm` opens it).
//!
//! The reader refuses, opening nothing and never panicking, what `kition-container` refuses
//! (`not-a-layout`: no stored `mimetype` first entry naming the layout's media type, or a
//! `meta.json` naming another format; `damaged`: a missing part, an unsafe or duplicate entry
//! name, encryption, ZIP64, a limit broken; `too-new`: a newer `formatVersion`) and, on top of it,
//! any `blobs/` entry (`damaged`: placed files' bytes are the host's, never the file's); the
//! writer leaves such an entry out.

pub use kition_container::{Container, ContainerError, FORMAT_VERSION, Format, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_META_RATIO, MAX_TOTAL_BYTES, Meta};

use crate::MIME;

/// `meta.json`'s `format`.
pub const FORMAT: &str = "kition.layout";
/// `meta.json`'s `kit`.
pub const KIT: &str = "kit.layout";

/// Kition Layout's file format.
pub const LAYOUT: Format =
    Format { media_type: MIME, name: FORMAT, kit: KIT, product: "Kition Layout", not_ours: "not-a-layout", too_new: "too-new" };

/// The entries a layout file never holds: placed files' bytes.
const BLOBS: &str = "blobs/";

/// Whether `bytes` start like a `.klayout` container: a ZIP whose first local entry is a stored
/// `mimetype` holding the layout MIME (the ODF/EPUB check, without unzipping).
pub fn is_container(bytes: &[u8]) -> bool {
    LAYOUT.is_container(bytes)
}

/// Reads a `.klayout` file's parts. Never writes, never panics on bad input.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    let container = LAYOUT.read(bytes)?;
    if let Some((name, _)) = container.extra.iter().find(|(name, _)| name.starts_with(BLOBS)) {
        return Err(ContainerError::Damaged(format!("{name}: a layout file holds no placed file's bytes (they are the host's assets)")));
    }
    Ok(container)
}

/// Writes a `.klayout` file: the entries in the order of the module docs, unknown entries last
/// (a `blobs/` entry left out). `meta.format`, `meta.formatVersion` and `meta.kit` are set here.
/// The same parts give the same bytes (no entry carries a time).
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    if container.extra.iter().any(|(name, _)| name.starts_with(BLOBS)) {
        let extra = container.extra.iter().filter(|(name, _)| !name.starts_with(BLOBS)).cloned().collect();
        return LAYOUT.write(&Container { extra, ..container.clone() });
    }
    LAYOUT.write(container)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, Write};

    use kition_container::META;

    use super::*;

    fn sample() -> Container {
        Container {
            meta: Meta { kit: "kit.layout".into(), kdm: 1, schema_version: 1, doc_id: "doc-1".into(), ..Default::default() },
            content: b"content bytes".to_vec(),
            extra: vec![("later/thing.json".into(), b"{}".to_vec())],
        }
    }

    #[test]
    fn round_trips_every_part_with_mimetype_first_and_stored() {
        let bytes = write(&sample()).unwrap();
        assert!(is_container(&bytes));
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(&bytes[38..38 + MIME.len()], MIME.as_bytes());
        let back = read(&bytes).unwrap();
        assert_eq!(back.content, b"content bytes");
        assert_eq!(back.meta.format, FORMAT);
        assert_eq!(back.meta.kit, "kit.layout");
        assert_eq!(back.extra, sample().extra, "an unknown entry survives");
        assert_eq!(write(&back).unwrap(), bytes, "writing what was read gives the same bytes");
    }

    /// `meta.json` holds what identifies the content and nothing that changes with a save.
    #[test]
    fn meta_json_names_the_content_only() {
        let bytes = write(&sample()).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut json = String::new();
        zip.by_name(META).unwrap().read_to_string(&mut json).unwrap();
        let meta: serde_json::Value = serde_json::from_str(&json).unwrap();
        let mut keys: Vec<&str> = meta.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["docId", "format", "formatVersion", "kdm", "kit", "schemaVersion"]);
        let names: Vec<String> = zip.file_names().map(str::to_owned).collect();
        assert!(names.iter().all(|name| !name.starts_with("changes/") && name != "snapshot.bin"), "{names:?}");
    }

    /// A ZIP built entry by entry, for damaged files.
    fn zip_of(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut out);
            for (name, bytes, deflate) in entries {
                let method = if *deflate { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
                zip.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
        }
        out.into_inner()
    }

    fn meta_json() -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "format": FORMAT, "formatVersion": 1, "kit": "kit.layout", "kdm": 1, "schemaVersion": 1, "docId": "d"
        }))
        .unwrap()
    }

    #[test]
    fn refuses_damaged_and_foreign_files() {
        let meta = meta_json();
        let mime = MIME.as_bytes();
        let not = |bytes: &[u8]| matches!(read(bytes), Err(ContainerError::NotOurs { code: "not-a-layout", .. }));
        let bad = |bytes: &[u8]| matches!(read(bytes), Err(ContainerError::Damaged(_)));
        assert!(not(b"not a zip"));
        assert!(not(&zip_of(&[("meta.json", &meta, true), ("mimetype", mime, false)])), "mimetype not first");
        assert!(not(&zip_of(&[("mimetype", mime, true), ("meta.json", &meta, true)])), "mimetype compressed");
        assert!(not(&zip_of(&[("mimetype", b"application/zip", false)])), "another MIME");
        assert!(bad(&zip_of(&[("mimetype", mime, false), ("content.json", b"s", true)])), "no meta.json");
        assert!(bad(&zip_of(&[("mimetype", mime, false), ("meta.json", &meta, true)])), "no content");
        assert!(
            bad(&zip_of(&[
                ("mimetype", mime, false),
                ("meta.json", &meta, true),
                ("snapshot.bin", b"s", false),
                ("changes/000001.bin", b"c", false)
            ])),
            "a file with a change log and no content entry"
        );
        for name in ["../evil", "/abs", "a\\b", "C:/x", "a/../b"] {
            assert!(
                bad(&zip_of(&[("mimetype", mime, false), ("meta.json", &meta, true), ("content.json", b"s", true), (name, b"x", false)])),
                "{name}"
            );
        }
        // `blobs/` and the SHA-256 of the bytes `x`.
        let blob = "blobs/2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
        assert!(
            bad(&zip_of(&[("mimetype", mime, false), ("meta.json", &meta, true), ("content.json", b"s", true), (blob, b"x", false)])),
            "a file with placed files' bytes in it"
        );
        let bomb = serde_json::to_vec(&serde_json::json!({ "format": FORMAT, "formatVersion": 1, "kit": "kit.layout", "kdm": 1, "schemaVersion": 1, "docId": "d", "pad": " ".repeat(200_000) })).unwrap();
        assert!(bad(&zip_of(&[("mimetype", mime, false), ("meta.json", &bomb, true), ("content.json", b"s", true)])), "deflate bomb");
        let newer = serde_json::to_vec(&serde_json::json!({ "format": FORMAT, "formatVersion": 9 })).unwrap();
        assert_eq!(
            read(&zip_of(&[("mimetype", mime, false), ("meta.json", &newer, true), ("content.json", b"s", true)])),
            Err(ContainerError::TooNew { code: "too-new", product: "Kition Layout", version: 9 })
        );
        let other = serde_json::to_vec(&serde_json::json!({ "format": "klayout", "version": 1 })).unwrap();
        assert!(not(&zip_of(&[("mimetype", mime, false), ("meta.json", &other, true), ("document.json", b"{}", true)])), "the engine's own snapshot");
    }

    /// The layout's parameters of the shared container: its media type, format name, kit id and
    /// error codes.
    #[test]
    fn the_layout_format_names_its_file() {
        assert_eq!(LAYOUT.media_type, "application/vnd.kition.layout+zip");
        assert_eq!(LAYOUT.name, "kition.layout");
        assert_eq!(LAYOUT.kit, "kit.layout");
        let error = read(b"not a zip").unwrap_err().to_string();
        assert!(error.starts_with("not-a-layout: "), "{error}");
        let mime = MIME.as_bytes();
        let newer = serde_json::to_vec(&serde_json::json!({ "format": FORMAT, "formatVersion": 9 })).unwrap();
        let error = read(&zip_of(&[("mimetype", mime, false), ("meta.json", &newer, true), ("content.json", b"s", true)])).unwrap_err().to_string();
        assert!(error.starts_with("too-new: ") && error.contains("Kition Layout (format 9)"), "{error}");
    }

    /// A `blobs/` entry handed to the writer is left out, so what it writes is read again.
    #[test]
    fn the_writer_leaves_placed_files_bytes_out() {
        let mut parts = sample();
        parts.extra.push(("blobs/2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881".into(), b"x".to_vec()));
        let bytes = write(&parts).unwrap();
        assert_eq!(bytes, write(&sample()).unwrap());
        assert_eq!(read(&bytes).unwrap().extra, sample().extra);
    }

    /// The `.klayout` files in the repository, written before the shared container: read and
    /// written again they are the same bytes.
    #[test]
    fn files_written_before_keep_their_bytes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut files = Vec::new();
        for dir in ["conformance", "web/public/starters", "web/public/sample"] {
            let Ok(entries) = std::fs::read_dir(root.join(dir)) else { continue };
            files.extend(entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|e| e == "klayout")));
        }
        assert!(!files.is_empty(), "the repository's .klayout files");
        for file in files {
            let bytes = std::fs::read(&file).unwrap();
            let parts = read(&bytes).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            assert!(write(&parts).unwrap() == bytes, "{}: written again, the same bytes", file.display());
        }
    }
}
