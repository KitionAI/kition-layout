//! The layout as an agent sees it: one way per thing (the agent interface standard, kition-sdk
//! `docs/standards/agent-interface.md`). A small set of commands that name objects by typed ids (`shape:12`,
//! `story:7`, `page:3`, `spread:2`, `layer:4`, `table:9`, `swatch:…`, `style:…`) and take each value
//! in one form ([`values`]), listed in [`catalog`] and run by [`run`] as the editor's own commands
//! in one engine call (`agent.call`, one undo step that a failure takes back whole); a read in the
//! same names ([`read`]). The person's editor keeps every command as it is: the kit's headless
//! executable serves this face ([`serve_agents`]), and `kit.json`'s `agent.editorOnly` keeps every
//! other command from an agent.

pub mod catalog;
mod path;
pub mod read;
mod run;
pub mod values;

use std::sync::atomic::{AtomicBool, Ordering};

use kition_kit::{KitCommand, Under};
use kition_layout_engine::cmd::agent::CALL;
use serde_json::{Value, json};

use crate::LayoutDocument;
use values::{Named, kind_of, typed};

static FACE: AtomicBool = AtomicBool::new(false);

/// From now on this process serves its documents to agents through the kits' tools (the headless
/// kit): a document lists, runs and reads the agent's face. The person's editor never turns it on.
pub fn serve_agents() {
    FACE.store(true, Ordering::SeqCst);
}

thread_local! {
    /// Set for the length of one call that serves the agent in a process that serves the person
    /// ([`as_agent`]).
    static THIS_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this process serves the agent's face ([`serve_agents`]), or this call does ([`as_agent`]).
pub fn face() -> bool {
    FACE.load(Ordering::SeqCst) || THIS_CALL.get()
}

/// Runs `call` in the agent's face, whatever the process serves: the page's engine serves the person
/// and answers the guard of an agent working on the same open document
/// (`KitDocument::as_agent`, `ai/premise`).
pub fn as_agent<T>(call: impl FnOnce() -> T) -> T {
    let before = THIS_CALL.replace(true);
    let answer = call();
    THIS_CALL.set(before);
    answer
}

/// An id as its typed tool id, as the guard sees it in others' changes: a number by what it is
/// in `doc` (`12` → `"shape:12"`), a swatch's or a style's object identity with its prefix
/// (`"swatch:<identity>"`, `"style:<identity>"`, the schema's `toolId` prefixes); any other value
/// as it is.
pub fn type_value(doc: &kition_layout_doc::Document, named: &Named<'_>, v: &mut Value) {
    let n = v.as_u64().or_else(|| v.as_str().and_then(|t| t.parse().ok()));
    if let Some(n) = n
        && let Some(kind) = kind_of(doc, n)
    {
        *v = typed(kind, n);
        return;
    }
    if let Some(text) = v.as_str()
        && !text.contains(':')
    {
        if named.swatches().iter().any(|(id, _)| id == text) {
            *v = json!(format!("swatch:{text}"));
        } else if values::STYLE_FIELDS.iter().any(|field| named.styles(field).iter().any(|(id, _)| id == text)) {
            *v = json!(format!("style:{text}"));
        }
    }
}

/// A typed tool id as the editor's code takes it (`"shape:12"` → `12`, `"style:<identity>"` →
/// `"<identity>"`).
pub fn untype_value(v: &Value) -> Value {
    if let Some(text) = v.as_str()
        && let Some((prefix, rest)) = text.split_once(':')
    {
        if matches!(prefix, "shape" | "story" | "page" | "spread" | "layer" | "table")
            && let Ok(n) = rest.parse::<u64>()
        {
            return json!(n);
        }
        if matches!(prefix, "swatch" | "style") && !rest.contains(':') {
            return json!(rest);
        }
    }
    v.clone()
}

/// `under` with its objects named by their typed tool ids, as the guard matches them.
pub fn typed_under(doc: &kition_layout_doc::Document, named: &Named<'_>, mut under: Under) -> Under {
    let t = |v: &mut Value| type_value(doc, named, v);
    under.objects.iter_mut().for_each(t);
    for w in &mut under.within {
        t(&mut w.parent);
    }
    for o in &mut under.orders {
        t(&mut o.parent);
        o.objects.iter_mut().for_each(t);
    }
    for p in &mut under.premises {
        t(&mut p.id);
    }
    for c in &mut under.content {
        t(&mut c.id);
    }
    under
}

fn merge(into: &mut Under, more: Under) {
    into.objects.extend(more.objects);
    into.within.extend(more.within);
    into.orders.extend(more.orders);
    into.premises.extend(more.premises);
    into.content.extend(more.content);
    into.inputs.extend(more.inputs);
    if into.covers.is_none() {
        into.covers = more.covers;
    }
}

/// Each step of a call as the editor's command and the parameters its premise declarations read:
/// a step on a text range as the replacement of that range, a step on table cells with the cells
/// named. A step on what an earlier step made rests on nothing older than the call: left out.
fn engine_steps(steps: &[Value]) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for step in steps {
        if step.to_string().contains("\"$") {
            continue;
        }
        let engine = step["command"].as_str().unwrap_or_default().to_owned();
        let mut p = step["params"].clone();
        if let Some(text) = step.get("text").filter(|t| t.is_object()) {
            out.push(("story.replaceRange".to_owned(), json!({"story": text["story"], "start": text["start"], "end": text["end"], "text": ""})));
            continue;
        }
        if let Some(cells) = step.get("cells").filter(|c| c.is_object()) {
            p["story"] = cells["story"].clone();
            p["table"] = cells["table"].clone();
            p["rows"] = json!([cells["r0"], cells["r1"]]);
            p["columns"] = json!([cells["c0"], cells["c1"]]);
        }
        out.push((engine, p));
    }
    out
}

impl LayoutDocument {
    pub(crate) fn named(&self) -> Named<'_> {
        Named { kdm_state: self.session.kdm().map(|kdm| kdm.kdm_state()) }
    }

    /// Runs the offered command `command` for an agent.
    pub(crate) fn agent_execute(&mut self, command: &str, params: &Value, origin: Option<&kition_kit::kdm::Origin>) -> Result<Value, String> {
        let before = self.active()?.doc.clone();
        let plan = {
            let ctx = run::Ctx { doc: &before, named: self.named() };
            run::plan(&ctx, command, params)?
        };
        let call = json!({"steps": plan.steps});
        let answer = match origin {
            Some(origin) => self.session.execute_as(CALL, &call, origin),
            None => self.session.execute(CALL, &call),
        }
        .map_err(crate::engine_error)?;
        if let Ok(state) = self.active() {
            crate::place::history::remember(&state.doc);
        }
        let after = self.active()?.doc.clone();
        let results = answer["results"].as_array().cloned().unwrap_or_default();
        Ok(run::answer(&plan.answer, &results, &before, &after, &self.named()))
    }

    /// What an offered call rests on: the premises of the editor's commands it runs as, each step
    /// with the objects, text range or cells it names given in the parameters the editor's
    /// premise declarations read.
    pub(crate) fn agent_under(&self, command: &str, params: &Value) -> Result<Option<Under>, String> {
        // A command an agent runs as the editor has it rests on what the editor's declares.
        if !catalog::is_kept(command) {
            return self.under_call(command, params);
        }
        let doc = self.active()?.doc.clone();
        let ctx = run::Ctx { doc: &doc, named: self.named() };
        let Ok(plan) = run::plan(&ctx, command, params) else { return Ok(None) };
        // A swatch named by its id rests on that swatch alone (the editor's form names it by its
        // name, which rests on every swatch's name).
        if matches!(command, "swatch.set" | "swatch.delete")
            && let Some(id) = params.get("id").filter(|v| v.is_string())
        {
            let mut under = Under::default();
            under.premises.push(kition_kit::Premise::on(id.clone()));
            if let Some(other) = params.get("replaceWith").filter(|v| v.is_string()) {
                under.premises.push(kition_kit::Premise::on(other.clone()));
            }
            return Ok(Some(under));
        }
        let mut all: Option<Under> = None;
        for (engine, p) in engine_steps(&plan.steps) {
            if let Some(u) = self.under_call(&engine, &p)? {
                all = Some(match all.take() {
                    Some(mut a) => {
                        merge(&mut a, u);
                        a
                    }
                    None => u,
                });
            }
        }
        // A master page named by its id rests on that master and on the one it is to be based on
        // (the editor's form names a master by its prefix, which its own premise answer reads).
        if command == "masterPage.set"
            && let Some(id) = params.get("id").filter(|v| v.is_string())
        {
            let under = all.get_or_insert_with(Under::default);
            under.premises.push(kition_kit::Premise::on(id.clone()));
            if let Some(based) = params.get("basedOn").filter(|v| v.is_string()) {
                under.premises.push(kition_kit::Premise::on(based.clone()));
            }
        }
        Ok(all)
    }

    /// What was at the place an offered call holds by `covers`, at `basis`: the editor's answer
    /// for the engine command its steps run as, objects named by their typed ids.
    pub(crate) fn agent_covered(
        &self,
        command: &str,
        params: &Value,
        asks: &[kition_kit::CoveredAsk],
    ) -> Result<Option<kition_kit::CoveredAt>, String> {
        let doc = self.active()?.doc.clone();
        // A command an agent runs as the editor has it holds what the editor's holds.
        let steps = if catalog::is_kept(command) {
            let ctx = run::Ctx { doc: &doc, named: self.named() };
            let Ok(plan) = run::plan(&ctx, command, params) else { return Ok(None) };
            engine_steps(&plan.steps)
        } else {
            vec![(command.to_owned(), params.clone())]
        };
        let given: Vec<(Value, Value)> = asks.iter().map(|ask| (untype_value(&ask.id), ask.id.clone())).collect();
        let asks: Vec<kition_kit::CoveredAsk> = asks
            .iter()
            .map(|ask| {
                let mut ask = ask.clone();
                ask.id = untype_value(&ask.id);
                for value in ask.before.values_mut() {
                    *value = untype_value(value);
                }
                ask
            })
            .collect();
        // Each id back as the guard asked it (an object since deleted is no longer in the layout).
        let named = self.named();
        let back = |v: &mut Value| match given.iter().find(|(n, _)| n == v) {
            Some((_, typed)) => *v = typed.clone(),
            None => type_value(&doc, &named, v),
        };
        for (engine, p) in steps {
            if let Some(mut at) = self.covered_call(&engine, &p, &asks)? {
                at.under.iter_mut().for_each(back);
                at.covered.iter_mut().for_each(|c| back(&mut c.id));
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// The layout as an agent reads it, from the editor's read of it (`editor_read`, for each
    /// story's overset).
    pub(crate) fn agent_read(&self, editor_read: &Value) -> Result<Value, String> {
        let state = self.active()?;
        let overset = |n: u64| {
            editor_read["stories"].as_array().and_then(|l| l.iter().find(|s| s["id"].as_u64() == Some(n))).and_then(|s| s["overset"].as_bool())
        };
        let mut read = read::read(&state.doc, &self.named(), &overset);
        read["canUndo"] = json!(state.can_undo());
        read["canRedo"] = json!(state.can_redo());
        Ok(read)
    }
}

/// The commands as an agent is offered them ([`catalog`]): each in its one form, with nothing
/// read from the editor's state. The others stay listed for the host; `kit.json`'s
/// `agent.editorOnly` keeps them from an agent.
pub fn agent_commands(commands: &mut Vec<KitCommand>) {
    commands.retain(|c| c.id != CALL);
    for kept in catalog::kept() {
        let notation = format!(
            "{{{}}}",
            kept.schema
                .as_object()
                .map(|m| m.iter().map(|(k, v)| if v["required"] == true { k.clone() } else { format!("{k}?") }).collect::<Vec<_>>().join(", "))
                .unwrap_or_default()
        );
        let names = |key: &str, prefix: &str| kept.schema[key]["description"].as_str().is_some_and(|d| d.contains(&format!("`{prefix}:")));
        let targets = if names("ids", "shape") {
            Some("ids")
        } else if names("id", "shape") {
            Some("id")
        } else {
            None
        };
        let command = KitCommand {
            id: kept.id.to_owned(),
            title: kept.title.to_owned(),
            description: kept.description,
            params: Some(notation),
            schema: Some(kept.schema),
            mutates: kept.mutates,
            enabled: true,
            targets,
            ..Default::default()
        };
        match commands.iter().position(|c| c.id == kept.id) {
            Some(at) => commands[at] = command,
            None => commands.push(command),
        }
    }
    // What a call of a command an agent runs as the editor has it cannot do without.
    for command in commands {
        for key in catalog::needed_members(&command.id) {
            if let Some(Value::Object(member)) = command.schema.as_mut().and_then(|schema| schema.get_mut(*key)) {
                member.insert("required".into(), json!(true));
            }
        }
    }
}

/// Diagnostics as an agent reads them: the object by its typed id (`objectId`, the `part` its
/// page), no counted page, and each fix in the offered commands' form.
pub fn typed_diagnostics(doc: &kition_layout_doc::Document, found: &mut [kition_kit::diagnostics::Diagnostic]) {
    for d in found {
        if let Some(n) = d.target.path.as_deref().and_then(|p| p.strip_prefix("item:")).and_then(|n| n.parse::<u64>().ok()) {
            d.target.object_id = Some(kition_kit::diagnostics::ObjectRef::Text(format!("shape:{n}")));
            d.target.path = None;
        }
        if let Some(page) = d.target.page.take() {
            let id = doc.spreads.iter().flat_map(|s| s.pages.iter()).nth((page as usize).saturating_sub(1)).map(|p| p.id.0);
            d.target.part = id.map(|id| format!("page:{id}"));
        }
        if let Some(fix) = d.fix.as_mut()
            && let Some(ids) = fix.params.as_mut().and_then(|p| p.get_mut("ids")).and_then(Value::as_array_mut)
        {
            ids.iter_mut().for_each(|v| type_value(doc, &Named { kdm_state: None }, v));
        }
    }
}
