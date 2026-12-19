use super::*;

impl LayoutDocument {
    pub(super) fn settings_premises(&self, command: &str, params: &Value, under: &mut Under) -> Result<(), String> {
        if command == "file.preferences" {
            let mut fields = Vec::new();
            for (key, value) in params.as_object().into_iter().flatten() {
                if let Some(members) = value.as_object() {
                    fields.extend(members.keys().map(|member| format!("setup.{key}.{member}")));
                } else {
                    fields.push(format!("setup.{key}"));
                }
            }
            under.premises.push(Premise::on("layout").fields(fields).positions(Vec::<String>::new()));
        }
        let named = match command {
            "condition.options" | "condition.delete" | "condition.apply" => Some("conditions"),
            "variable.define" | "variable.delete" | "variable.insert" => Some("textVariables"),
            "xref.defineFormat" => Some("xrefFormats"),
            "style.compositeFont.set" => Some("settings.compositeFonts"),
            "swatch.ungroupColorGroup" => Some("settings.colorGroups"),
            "list.define" | "list.delete" => Some("setup.lists"),
            "strokeStyle.new" | "strokeStyle.delete" => Some("settings.strokeStyles"),
            "article.add" | "article.remove" | "article.options" | "article.delete" => Some("settings.articles"),
            _ => None,
        };
        if let Some(field) = named
            && let Some(name) = params.get("name").and_then(Value::as_str)
        {
            // A definition kept as an object (`conditions`, `textVariables`, `xrefFormats`) is
            // also held as that object, whole: its content is what the handler reads.
            match self.named_object(field, name)? {
                Some(object) => under.premises.push(Premise::on(object)),
                // Gone by that name (renamed or deleted by another writer since): the list,
                // whose members' content a list premise holds.
                None if !field.contains('.') => {
                    under.premises.push(Premise::on("layout").fields([field]).positions(Vec::<String>::new()));
                }
                None => {}
            }
            let name = serde_json::to_string(name).map_err(crate::engine_error)?;
            under.premises.push(Premise::on("layout").fields([format!("{field}[name={name}]")]).positions(Vec::<String>::new()));
        }
        if matches!(command, "xref.insert" | "xref.setFormat") {
            // These handlers check existence; they do not read the format's definition.
            let format =
                params.get("format").and_then(Value::as_str).or_else(|| (command == "xref.insert").then_some("Full Paragraph & Page Number"));
            if let Some(format) = format {
                match self.named_object("xrefFormats", format)? {
                    Some(object) => under.premises.push(Premise::on(object).fields(["name"]).positions(Vec::<String>::new())),
                    // Not there by that name now: another writer may have renamed it since.
                    None => under.premises.push(Premise::on("layout").fields(["xrefFormats"]).positions(Vec::<String>::new())),
                }
                let format = serde_json::to_string(format).map_err(crate::engine_error)?;
                under.premises.push(Premise::on("layout").fields([format!("xrefFormats[name={format}].name")]).positions(Vec::<String>::new()));
            }
        }
        if command == "swatch.renameColorGroup" {
            let fields = ["name", "to"]
                .into_iter()
                .filter_map(|key| params.get(key).and_then(Value::as_str).map(|name| (key, name)))
                .map(|(key, name)| {
                    let name = serde_json::to_string(if key == "to" { name.trim() } else { name }).map_err(crate::engine_error)?;
                    Ok(format!("settings.colorGroups[name={name}].name"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            under.premises.push(Premise::on("layout").fields(fields).positions(Vec::<String>::new()));
        }
        if command == "ink.options" && params.get("allToProcess").and_then(Value::as_bool).is_some() {
            // The default false value is absent from the saved InkManager register.
            under.premises.push(Premise::on("layout").fields(["~inkAllToProcess"]).positions(Vec::<String>::new()));
        }
        let fields: &[&str] = match command {
            "object.globalLight" => &["setup.globalLight"],
            "object.primaryTextFrame" => &["setup.primaryStory"],
            "edit.transparencyBlendSpace" => &["setup.blendSpace"],
            "change.track" => &["setup.trackChanges"],
            "spelling.setWords" | "spelling.addWord" => &["settings.userWords"],
            "hyphenation.addException" | "hyphenation.removeException" => &["settings.hyphenationExceptions"],
            "footnote.options" | "footnote.insert" => &["settings.footnoteOptions"],
            "endnote.options" | "endnote.insert" | "endnote.edit" => &["settings.endnoteOptions", "settings.endnoteStory"],
            // The data source removed, or whose field a placeholder takes (its id and kind).
            "data.source.remove" | "data.placeholder.add" => &["settings.dataMerge.sources"],
            _ => &[],
        };
        if !fields.is_empty() {
            under.premises.push(Premise::on("layout").fields(fields.iter().copied()).positions(Vec::<String>::new()));
        }
        Ok(())
    }
}

impl LayoutDocument {
    /// The tool address of the object named `name` in the root's object list `field`, when
    /// `field` is one (a `settings.` or `setup.` path is not).
    fn named_object(&self, field: &str, name: &str) -> Result<Option<String>, String> {
        if field.contains('.') {
            return Ok(None);
        }
        let Some(kdm) = self.session.kdm() else { return Ok(None) };
        let kdm_state = kdm.kdm_state();
        let ids = kition_kit::kdm::tool_ids::ToolIds::of_kdm_state(kdm_state);
        for object in kdm_state.list(&kition_kit::kdm::ObjectId::from_string("layout"), field).map_err(crate::engine_error)? {
            if kdm_state.exists(&object) && kdm_state.get(&object, "name").map_err(crate::engine_error)? == name {
                return Ok(Some(ids.show(&object)));
            }
        }
        Ok(None)
    }
}
