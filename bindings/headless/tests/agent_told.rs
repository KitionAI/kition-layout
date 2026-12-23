//! What an agent is told is so, through the kits' MCP server's tools on the `kition-layout`
//! executable:
//!
//! - A refused command names what the agent runs instead, in words that read after "use", and only
//!   commands it is offered.
//! - A parameter a command requires is not described as one that can be left out.
//! - The one line on an open layout says its pages and their size, not the canvas around them.
//! - A new layout has the page `kit.json` gives one, unless a size is named.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

/// A folder with `Leaflet.klayout`, the conformance layout, served by the tools.
struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-layout-told-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        std::fs::write(dir.join("Leaflet.klayout"), include_bytes!("../../../conformance/basic.klayout")).unwrap();
        let kit = KitDefinition::from_manifest_text(MANIFEST).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-layout"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), "agent-told").await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn done(&self, tool: &str, input: Value) -> KitToolOutput {
        self.call(tool, &input).await.unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    /// The message a call is refused with.
    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(ran) => panic!("{tool} {input} ran: {}", ran.output),
            Err(refused) => refused.message,
        }
    }

    /// The commands the tools list.
    async fn offered(&self) -> BTreeSet<String> {
        let listed = self.done("layout_commands", json!({ "path": "Leaflet.klayout" })).await.output;
        listed["commands"].as_array().unwrap().iter().map(|command| command["id"].as_str().unwrap().to_owned()).collect()
    }

    /// `command` as the tools list it, in detail.
    async fn listed(&self, command: &str) -> Value {
        let found = self.done("layout_commands", json!({ "path": "Leaflet.klayout", "query": command, "detail": true })).await.output;
        found["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).unwrap_or_else(|| panic!("{command} is offered")).clone()
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The command ids a text names (`layer.add`, `table.*`), not a stored field (`kind.props`), a type
/// (`kdm.Color`) nor a sentence's end.
fn named(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '*'))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| {
            word.split_once('.').is_some_and(|(space, name)| {
                space.starts_with(|c: char| c.is_ascii_lowercase()) && !name.is_empty() && !["kind", "kdm"].contains(&space)
            })
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_names_what_an_agent_runs_in_words_that_read_after_use() {
    let ws = Workspace::new("refusals");
    let offered = ws.offered().await;
    let runs = |command: &str| {
        command.strip_suffix(".*").map_or_else(|| offered.contains(command), |space| offered.iter().any(|id| id.starts_with(&format!("{space}."))))
    };
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let mut wrong = Vec::new();
    for (key, text) in manifest["agent"]["editorOnly"].as_object().unwrap().iter().filter_map(|(key, text)| Some((key, text.as_str()?))) {
        // "use {text}": a thing to use, or "nothing: <why>"; never a sentence of its own.
        let first = text.split([' ', ':']).next().unwrap();
        if ["give", "leave", "name", "write", "an"].contains(&first) || (first == "nothing" && !text.starts_with("nothing: ")) {
            wrong.push(format!("{key}: \"use {text}\" is no phrase"));
        }
        for command in named(text).into_iter().filter(|command| !runs(command)) {
            wrong.push(format!("{key}: names {command}, which an agent is not offered"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // What replaces text is a command an agent has.
    let refused = ws.refused("layout_run", json!({ "path": "Leaflet.klayout", "steps": [{ "command": "edit.replace", "params": {} }] })).await;
    assert!(refused.contains("use story.replaceRange {id, range, text}"), "{refused}");
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_required_parameter_is_not_described_as_left_out() {
    let ws = Workspace::new("required");
    for command in ws.offered().await {
        let params = ws.listed(&command).await["params"].clone();
        for name in params["required"].as_array().into_iter().flatten() {
            let told = params["properties"][name.as_str().unwrap()]["description"].as_str().unwrap_or_default();
            assert!(!told.ends_with("(left out: the whole story)"), "{command} requires {name}, and says: {told}");
        }
    }
    // What a call cannot do without is listed as required, and a call without it is refused by it.
    for (command, needed) in [
        ("comment.add", &["anchor", "body"][..]),
        ("comment.edit", &["body", "comment", "id"]),
        ("comment.reply", &["body", "id"]),
        ("comment.resolve", &["id"]),
        ("font.replace", &["fontFamily", "toFontFamily"]),
    ] {
        let params = ws.listed(command).await["params"].clone();
        let mut required: Vec<&str> = params["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        required.sort_unstable();
        assert_eq!(required, needed, "{command}");
        let refused = ws.refused("layout_run", json!({ "path": "Leaflet.klayout", "steps": [{ "command": command, "params": {} }] })).await;
        assert!(needed.iter().any(|name| refused.contains(&format!("`{name}`"))), "{command}: {refused}");
    }
    // `text.char` takes its range or the whole story; `story.replaceRange` has to be given one.
    let range = |listed: &Value| listed["params"]["properties"]["range"]["description"].as_str().unwrap().to_owned();
    assert!(range(&ws.listed("text.char").await).ends_with("(left out: the whole story)"));
    let replace = ws.listed("story.replaceRange").await;
    assert!(replace["params"]["required"].as_array().unwrap().contains(&json!("range")), "{replace}");
    assert!(range(&replace).starts_with("{start, end}: characters counted"), "{replace}");
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_layout_is_summed_up_by_its_pages() {
    let ws = Workspace::new("summary");
    ws.done("layout_create", json!({ "path": "New.klayout", "size": { "width": 420, "height": 595 } })).await;
    let seen = ws.done("layout_inspect", json!({ "path": "New.klayout" })).await;
    assert!(seen.summary.contains("1 page, 420 × 595 pt"), "{}", seen.summary);
    let step = json!({ "command": "page.add", "params": {} });
    let ran = ws.done("layout_run", json!({ "path": "New.klayout", "steps": [step] })).await;
    assert!(ran.summary.contains("2 pages, 420 × 595 pt"), "{}", ran.summary);
    ws.close().await;
}

/// The page a new document has in the host's own New (`kit.json` `creates[].size`), a Letter page:
/// it was one of 1920 × 1080 points. A size the agent names wins, each side for itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_layout_has_the_manifests_page_unless_a_size_is_given() {
    let ws = Workspace::new("create-size");
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["creates"][0]["size"], json!({ "width": 612, "height": 792 }));
    for (name, input, page) in [
        ("Plain.klayout", json!({}), "612 × 792"),
        ("Poster.klayout", json!({ "size": { "width": 1920, "height": 1080 } }), "1920 × 1080"),
        ("Narrow.klayout", json!({ "size": { "width": 300 } }), "300 × 792"),
    ] {
        let mut input = input;
        input["path"] = json!(name);
        ws.done("layout_create", input).await;
        let seen = ws.done("layout_inspect", json!({ "path": name })).await;
        assert!(seen.summary.contains(&format!("1 page, {page} pt")), "{name}: {}", seen.summary);
    }
    ws.close().await;
}
