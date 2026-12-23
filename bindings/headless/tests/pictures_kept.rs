//! A picture an agent placed is there the next time the layout is opened (kit-assets standard K3,
//! K4): no host keeps attachments for the `kition-layout` executable, so the `.klayout` it writes
//! carries the bytes of the files its content names (`assets/<sha256>`). Through the kits' MCP
//! server's tools on the executable, as an agent calls them; each `Desk` is a server of its own.
//!
//! - Placed, closed and opened again, the layout exports the same picture, and goes on keeping it
//!   through later edits.
//! - A draft carries the pictures of its layout: made by one server and merged by another, the
//!   file still has them.
//! - A picture whose bytes are neither in the file nor anywhere here is reported.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kit::kdm::asset::sha256_hex;
use kition_kits::tools::{self, CallOptions, Guard};
use kition_kits::{KitDefinition, KitManager, drafts};
use kition_layout_kit::LayoutDocument;
use serde_json::{Value, json};

const FILE: &str = "Poster.klayout";
const PICTURE: &str = "photo.png";

/// A folder of the test's own, removed when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-layout-pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(std::fs::canonicalize(dir).unwrap())
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One `kition mcp` server on a folder, with a kit process of its own.
struct Desk(KitManager);

impl Desk {
    fn open(folder: &Path) -> Self {
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(folder.to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-layout"))))]);
        Self(kits.with_headless_drafts())
    }

    /// The desks of a test share one process, and with it what the tools remember of the file: to
    /// the second one the first one's edits are someone else's, so its writes are not held for them.
    async fn ok(&self, tool: &str, input: Value) -> Value {
        let options = CallOptions { guard: Guard::Off, ..CallOptions::default() };
        match tools::call_as(&self.0, tool, &input, options, "agent-pictures").await {
            Some(Ok(output)) => output.output,
            Some(Err(error)) => panic!("{tool} {input}: {}", error.structured()),
            None => panic!("{tool} is no tool"),
        }
    }

    async fn run(&self, draft: bool, command: &str, params: Value) -> Value {
        let ran = self.ok("layout_run", json!({ "path": FILE, "draft": draft, "steps": [{ "command": command, "params": params }] })).await;
        ran["completed"][0]["result"].clone()
    }

    /// What `layout_inspect` lists.
    async fn seen(&self) -> Value {
        self.ok("layout_inspect", json!({ "path": FILE })).await["details"].clone()
    }

    async fn place(&self) -> String {
        let spread = self.seen().await["spreads"][0]["id"].clone();
        let frame = json!({ "x": 72, "y": 72, "width": 200, "height": 200 });
        let placed = self.run(false, "file.place", json!({ "path": PICTURE, "spread": spread, "frame": frame })).await;
        placed["id"].as_str().unwrap_or_else(|| panic!("the frame's id: {placed}")).to_owned()
    }

    /// The layout as `layout_export` draws it.
    async fn drawn(&self, folder: &Folder, to: &str) -> Vec<u8> {
        self.ok("layout_export", json!({ "path": FILE, "to": to })).await;
        folder.read(to)
    }

    async fn codes(&self) -> Vec<String> {
        let found = self.ok("layout_check", json!({ "path": FILE })).await;
        found["diagnostics"].as_array().unwrap().iter().map(|one| one["code"].as_str().unwrap().to_owned()).collect()
    }

    async fn close(self) {
        self.0.shutdown().await;
    }
}

/// A picture no other test places, large enough for print at the size it is placed.
fn picture() -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(480, 480, |x, y| image::Rgba([(x / 2) as u8, (y / 2) as u8, 97, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// The hashes of the files a `.klayout` carries, each entry's bytes hashing to its name.
fn carried(file: &[u8]) -> Vec<String> {
    let parts = kition_layout_format::container::read(file).unwrap();
    parts
        .extra
        .iter()
        .filter_map(|(name, bytes)| {
            let hash = name.strip_prefix("assets/")?;
            assert_eq!(sha256_hex(bytes), hash, "{name}");
            Some(hash.to_owned())
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_placed_picture_is_there_when_the_layout_opens_again() {
    let folder = Folder::new("kept");
    std::fs::write(folder.0.join(PICTURE), picture()).unwrap();
    let hash = sha256_hex(&picture());

    let desk = Desk::open(&folder.0);
    desk.ok("layout_create", json!({ "path": FILE })).await;
    let empty = desk.drawn(&folder, "empty.png").await;
    let frame = desk.place().await;
    let before = desk.drawn(&folder, "before.png").await;
    assert_ne!(before, empty, "the control: the picture is drawn");
    desk.close().await;
    // The picture is the layout's now, not the workspace's file.
    std::fs::remove_file(folder.0.join(PICTURE)).unwrap();
    assert_eq!(carried(&folder.read(FILE)), std::slice::from_ref(&hash), "the file carries the picture");

    let desk = Desk::open(&folder.0);
    assert!(desk.drawn(&folder, "after.png").await == before, "the same page after a restart");
    assert_eq!(desk.codes().await, Vec::<String>::new());
    // In the person's editor, where the host keeps the pictures, the file stays the same package.
    let file = folder.read(FILE);
    assert!(LayoutDocument::open(FILE, &file).unwrap().save(None).unwrap() == file);
    // A later edit keeps it.
    desk.run(false, "object.set", json!({ "ids": [frame], "name": "Photo" })).await;
    desk.close().await;
    assert_eq!(carried(&folder.read(FILE)), [hash]);

    let desk = Desk::open(&folder.0);
    assert!(desk.drawn(&folder, "again.png").await == before, "the same page after an edit and a restart");
    desk.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_keeps_its_pictures_until_another_server_merges_it() {
    let folder = Folder::new("draft");
    std::fs::write(folder.0.join(PICTURE), picture()).unwrap();

    let desk = Desk::open(&folder.0);
    desk.ok("layout_create", json!({ "path": FILE })).await;
    desk.place().await;
    let before = desk.drawn(&folder, "before.png").await;
    let file = folder.read(FILE);
    desk.run(true, "layer.new", json!({ "name": "Notes" })).await;
    desk.close().await;
    assert!(folder.read(FILE) == file, "a draft leaves the file as it is");

    let desk = Desk::open(&folder.0);
    let merged = drafts::merge(&desk.0, FILE, false, None).await.unwrap_or_else(|error| panic!("merge: {}", error.message));
    assert_eq!(merged["merged"], true, "{merged}");
    assert_eq!(desk.seen().await["layers"].as_array().unwrap().len(), 2);
    assert_eq!(desk.codes().await, Vec::<String>::new());
    assert!(desk.drawn(&folder, "after.png").await == before);
    desk.close().await;
    assert_eq!(carried(&folder.read(FILE)), [sha256_hex(&picture())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_whose_bytes_are_nowhere_is_reported() {
    let folder = Folder::new("missing");
    // As the person's editor saves it: the host keeps the picture, the file names it.
    let mut doc = LayoutDocument::create(FILE, 612, 792).unwrap();
    let base64 = kition_layout_engine::cmd::base64_encode(&picture());
    let placed = doc.execute("file.place", json!({ "base64": base64, "name": PICTURE, "x": 72, "y": 72, "width": 200 })).unwrap();
    let file = doc.save(None).unwrap();
    assert_eq!(carried(&file), Vec::<String>::new());
    std::fs::write(folder.0.join(FILE), &file).unwrap();

    let desk = Desk::open(&folder.0);
    let found = desk.ok("layout_check", json!({ "path": FILE })).await;
    let missing = &found["diagnostics"][0];
    assert_eq!(missing["code"], "layout.missing-link", "{found}");
    assert!(missing["message"].as_str().unwrap().contains(PICTURE), "{missing}");
    assert_eq!(
        missing["target"]["objectId"].as_str().or(missing["target"]["path"].as_str()),
        Some(format!("shape:{}", placed["id"]).as_str()),
        "{missing}"
    );
    // An edit keeps the reference: where the host has the picture, it shows again.
    desk.run(false, "layer.new", json!({ "name": "Notes" })).await;
    desk.close().await;
    let content = String::from_utf8(kition_layout_format::container::read(&folder.read(FILE)).unwrap().content).unwrap();
    assert!(content.contains(&format!("kition-asset:{}", sha256_hex(&picture()))), "{content}");
}
