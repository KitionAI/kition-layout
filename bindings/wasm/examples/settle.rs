//! Writes the file the kit saves for a layout given as a folder holding its `meta.json` and
//! `content.json` (or as a `.klayout` file): the layout opened with the kit's code, as the editor
//! opens a file, and saved, then opened and saved again until the bytes no longer change. The
//! document id and every object id are kept.
//!
//! It then checks that the saved content is what the kit writes for that layout: the same objects,
//! member for member, as a new file of the layout holds (object ids aside). A value the kit would
//! not write (a member it does not read, a value in another form) is reported and nothing is
//! written.
//!
//! `cargo run -p kition-layout-kit --example settle -- <folder or .klayout> <out.klayout>`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;

use kition_layout_engine::DocState;
use kition_layout_engine::kdm_state::{klayout_of, klayout_over};
use kition_layout_format::container::{self, Container, Meta};
use serde_json::Value;

/// The `.klayout` bytes of `from`: a folder holding `meta.json` and `content.json`, or a file.
fn bytes_of(from: &Path) -> Result<Vec<u8>, String> {
    if !from.is_dir() {
        return std::fs::read(from).map_err(|error| format!("{}: {error}", from.display()));
    }
    let read = |name: &str| std::fs::read(from.join(name)).map_err(|error| format!("{name}: {error}"));
    let meta: Meta = serde_json::from_slice(&read("meta.json")?).map_err(|error| format!("meta.json: {error}"))?;
    container::write(&Container { meta, content: read("content.json")?, extra: Vec::new() }).map_err(|error| error.to_string())
}

/// The bytes the kit saves for the file `bytes` after opening it, and the layout it read.
fn resaved(bytes: &[u8]) -> Result<(Vec<u8>, kition_layout_doc::Document), String> {
    let state = DocState::open_klayout(bytes, None).map_err(|error| format!("on opening: {error}"))?;
    let doc = state.doc.as_ref().clone();
    let saved = klayout_over(Some(bytes), &doc).map_err(|error| format!("on saving: {error}"))?;
    Ok((saved, doc))
}

/// A file's content with every object id (and the document id) replaced by `#`, as the sorted
/// texts of its objects: what two files of one layout written with different ids share.
fn objects(bytes: &[u8]) -> Result<Vec<String>, String> {
    let parts = container::read(bytes).map_err(|error| error.to_string())?;
    let content: Value = serde_json::from_slice(&parts.content).map_err(|error| error.to_string())?;
    let mut ids: Vec<String> = content["objects"].as_object().map(|objects| objects.keys().cloned().collect()).unwrap_or_default();
    ids.extend(content["docId"].as_str().map(str::to_owned));
    // Longest first, so an id that holds another is replaced whole.
    ids.sort_by_key(|id| std::cmp::Reverse(id.len()));
    fn plain(v: &Value, ids: &[String]) -> Value {
        match v {
            Value::String(text) => Value::String(ids.iter().fold(text.clone(), |text, id| text.replace(id.as_str(), "#"))),
            Value::Array(items) => Value::Array(items.iter().map(|item| plain(item, ids)).collect()),
            Value::Object(map) => Value::Object(map.iter().map(|(key, item)| (key.clone(), plain(item, ids))).collect()),
            other => other.clone(),
        }
    }
    let mut out: Vec<String> = content["objects"].as_object().into_iter().flatten().map(|(_, object)| plain(object, &ids).to_string()).collect();
    out.sort();
    Ok(out)
}

/// The objects one side holds and the other does not (each text with how many more times).
fn differences(settled: &[String], fresh: &[String]) -> Vec<String> {
    let mut count: BTreeMap<&str, i64> = BTreeMap::new();
    for object in settled {
        *count.entry(object.as_str()).or_default() += 1;
    }
    for object in fresh {
        *count.entry(object.as_str()).or_default() -= 1;
    }
    count
        .into_iter()
        .filter(|(_, n)| *n != 0)
        .map(|(object, n)| format!("{} {object}", if n > 0 { "only in the settled file:" } else { "only in a new file:" }))
        .collect()
}

fn settle(from: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = bytes_of(from)?;
    for _ in 0..6 {
        let (again, doc) = resaved(&bytes)?;
        if again == bytes {
            let fresh = klayout_of(&doc).map_err(|error| error.to_string())?;
            let left = differences(&objects(&bytes)?, &objects(&fresh)?);
            if !left.is_empty() {
                return Err(format!("the settled content is not what the kit writes for the layout:\n{}", left.join("\n")));
            }
            return Ok(bytes);
        }
        bytes = again;
    }
    Err("the saved layout keeps changing when it is opened and saved again".to_owned())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &args[..] else { return Err("usage: settle <folder with meta.json and content.json | .klayout> <out.klayout>".to_owned()) };
    let bytes = settle(Path::new(from))?;
    std::fs::write(to, bytes).map_err(|error| format!("{to}: {error}"))?;
    println!("wrote {to}");
    Ok(())
}
