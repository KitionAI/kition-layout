//! Trial runs: an edit run on a copy of the session, only to see what it would change (the leases
//! a live-editing host coordinates are planned from the difference, `bindings/wasm/src/live.rs`).

use std::sync::Arc;

use kition_layout_doc::Document;
use serde_json::Value;

use crate::{Result, Session};

impl Session {
    /// A copy of the active document's editing state that writes no KDM state and touches nothing
    /// of this session: the document as the KDM state last saw it (a dialog's preview or a tool's
    /// gesture is planned from where it began), the selection, the tool, the preferences and the
    /// clipboards ([`Session::editor_snapshot`]), the host's files and the agent gate.
    pub fn planning_copy(&self) -> Result<Session> {
        let st = self.doc()?;
        let mut base = st.clone();
        if let Some(it) = &st.interaction {
            base.doc = it.doc.clone();
            base.selection = it.selection.clone();
        }
        base.interaction = None;
        base.preview_stash = None;
        base.preview_record = None;
        let mut copy = Session {
            cache: self.cache.clone(),
            origin: self.origin.clone(),
            host_files: self.host_files,
            agent_gate: self.agent_gate,
            typing_format: self.typing_format.clone(),
            clock: self.clock,
            comment_role: self.comment_role,
            comment_name: self.comment_name.clone(),
            ..Session::new()
        };
        copy.add_document(base);
        if let Some(saved) = self.editor_snapshot() {
            let selection = copy.doc()?.selection.clone();
            copy.restore_editor(saved);
            copy.doc_mut()?.selection = selection;
        }
        // Inside a command: the top-level bookkeeping (writing the KDM state, ending typing) never runs.
        copy.depth = 1;
        Ok(copy)
    }

    /// Runs `steps` in order on this (planning) session and answers the document after them. The
    /// first step that fails fails the trial.
    pub fn trial(&mut self, steps: &[(String, Value)]) -> Result<Arc<Document>> {
        for (command, params) in steps {
            self.execute(command, params)?;
        }
        Ok(self.doc()?.doc.clone())
    }
}
