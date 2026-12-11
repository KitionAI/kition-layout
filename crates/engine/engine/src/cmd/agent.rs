//! `agent.call`: one call of an agent as one undo step. The kit's agent face
//! (`kition-layout-kit`'s `agent` module) turns an offered command, named by typed ids, into the
//! editor's own commands; this command runs them in order, each on the objects, text range or
//! table cells its step names (set as the selection for that step only), and then puts the
//! person's selection and current layer back. A step that fails takes the whole call back.
//!
//! A step's parameters and named objects may refer to an earlier step's answer: the string `"$k"`
//! is step `k`'s `id` (or its whole answer when it has none), `"$k.member"` that member of it.

use kition_layout_doc::{CellRange, ItemId, LayerId, Selection, StoryId, TableSel, TextSel};
use serde_json::{Value, json};

use super::{CommandSpec, bad, has_doc};
use crate::{Result, Session};

/// The command an agent's call runs as.
pub const CALL: &str = "agent.call";

/// [`CALL`]'s spec: found by id ([`super::find_command`]), never listed.
pub static SPEC: CommandSpec = CommandSpec {
    id: CALL,
    label: "Agent",
    menu: &[],
    shortcut: None,
    params: "{steps: [{command, params, items?, text?, cells?, layer?}]}",
    enabled: has_doc,
    run,
    journal: true,
    undoable: true,
};

fn refer(results: &[Value], text: &str) -> Option<Value> {
    let rest = text.strip_prefix('$')?;
    let (index, member) = rest.split_once('.').map_or((rest, None), |(i, m)| (i, Some(m)));
    let answer = results.get(index.parse::<usize>().ok()?)?;
    Some(match member {
        Some(member) => answer.get(member).cloned().unwrap_or(Value::Null),
        None => answer.get("id").cloned().unwrap_or_else(|| answer.clone()),
    })
}

fn subst(value: &Value, results: &[Value]) -> Value {
    match value {
        Value::String(text) => refer(results, text).unwrap_or_else(|| value.clone()),
        Value::Array(list) => Value::Array(list.iter().map(|v| subst(v, results)).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), subst(v, results))).collect()),
        _ => value.clone(),
    }
}

fn number(v: &Value, what: &str) -> Result<u64> {
    v.as_u64().ok_or_else(|| bad(CALL, format!("`{what}` is {v}, not a number")))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let steps = p.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    let (doc, selection, layer) = {
        let st = s.doc()?;
        (st.doc.clone(), st.selection.clone(), st.active_layer)
    };
    let mut results: Vec<Value> = Vec::new();
    let outcome = (|| -> Result<()> {
        for step in &steps {
            let step = subst(step, &results);
            let command = step.get("command").and_then(Value::as_str).ok_or_else(|| bad(CALL, "a step names its `command`"))?.to_owned();
            let params = step.get("params").cloned().unwrap_or_else(|| json!({}));
            let mut chosen = Selection::default();
            if let Some(items) = step.get("items").and_then(Value::as_array) {
                chosen.items = items.iter().map(|v| number(v, "items").map(ItemId)).collect::<Result<_>>()?;
            }
            if let Some(text) = step.get("text").filter(|t| t.is_object()) {
                let story = StoryId(number(&text["story"], "text.story")?);
                let start = number(&text["start"], "text.start")? as usize;
                let end = number(&text["end"], "text.end")? as usize;
                chosen.text = Some(TextSel { story, anchor: start, focus: end, frame: None, cell: None });
            }
            if let Some(cells) = step.get("cells").filter(|c| c.is_object()) {
                let n = |k: &str| number(&cells[k], k).map(|v| v as usize);
                chosen.cells = Some(TableSel {
                    story: StoryId(number(&cells["story"], "cells.story")?),
                    table: number(&cells["table"], "cells.table")?,
                    range: CellRange { r0: n("r0")?, c0: n("c0")?, r1: n("r1")?, c1: n("c1")? },
                });
            }
            {
                let st = s.doc_mut()?;
                st.selection = chosen;
                if let Some(l) = step.get("layer").and_then(Value::as_u64) {
                    st.active_layer = LayerId(l);
                }
            }
            let answer = s.execute(&command, &params)?;
            results.push(answer);
            s.doc_mut()?.active_layer = layer;
        }
        Ok(())
    })();
    let st = s.doc_mut()?;
    match outcome {
        Ok(()) => {
            // The person's selection, without what the call deleted.
            let d = st.doc.clone();
            let mut kept = selection;
            kept.items.retain(|id| d.item(*id).is_some());
            kept.anchors.retain(|(id, _, _)| d.item(*id).is_some());
            if kept.key.is_some_and(|k| d.item(k).is_none()) {
                kept.key = None;
            }
            if kept.text.as_ref().is_some_and(|t| d.story(t.story).is_none_or(|story| t.anchor.max(t.focus) > story.text.len())) {
                kept.text = None;
            }
            if kept.cells.as_ref().is_some_and(|c| d.story(c.story).is_none()) {
                kept.cells = None;
            }
            st.selection = kept;
            if d.layer(layer).is_some() {
                st.active_layer = layer;
            }
            Ok(json!({ "results": results }))
        }
        Err(error) => {
            st.doc = doc;
            st.selection = selection;
            st.active_layer = layer;
            st.revision += 1;
            Err(error)
        }
    }
}
