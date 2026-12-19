//! Window › Interactive › Buttons and Forms: objects that act when clicked in an interactive PDF
//! (go to a page, the next / previous / first / last page, or a URL).

use kition_layout_doc::{ButtonAction, FieldKind, FieldOption, FieldValue, FormField};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_selection, targets};
use crate::Result;

fn parse(p: &Value) -> Result<Option<ButtonAction>> {
    let a = p.get("action").and_then(Value::as_str).unwrap_or("nextPage");
    Ok(Some(match a {
        "none" => return Ok(None),
        "page" => ButtonAction::GoToPage {
            page: p.get("page").and_then(Value::as_u64).ok_or_else(|| bad("button.set", "`page` (0-based) required"))? as usize,
        },
        "firstPage" => ButtonAction::GoToFirstPage,
        "lastPage" => ButtonAction::GoToLastPage,
        "nextPage" => ButtonAction::GoToNextPage,
        "previousPage" => ButtonAction::GoToPreviousPage,
        "url" => ButtonAction::GoToUrl { url: p.get("url").and_then(Value::as_str).ok_or_else(|| bad("button.set", "`url` required"))?.to_string() },
        o => return Err(bad("button.set", format!("unknown action `{o}`"))),
    }))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "button.set",
            "Convert to Button",
            ["Object", "Interactive"],
            None,
            "{ids?, action: page|firstPage|lastPage|nextPage|previousPage|url|none, page?, url?} — the selected objects act on release in interactive PDF",
            has_selection,
            |s, p| {
                let ids = targets(s, p)?;
                let action = parse(p)?;
                s.edit(|d, _| {
                    for id in &ids {
                        if let Some(it) = d.item_mut(*id) {
                            it.button = action.clone();
                        }
                    }
                    Ok(json!({"buttons": ids.len()}))
                })
            }
        ),
        cmd!("button.clear", "Convert to Object", ["Object", "Interactive"], None, "{ids?}", has_selection, |s, p| {
            s.execute("button.set", &super::with_param(p, "action", json!("none")))
        }),
        cmd!(
            "form.addField",
            "Convert to Form Field",
            ["Object", "Interactive"],
            None,
            "{ids?, kind?: text|checkbox|comboBox|listBox|signature (text), name?, value?, options?: [{value, label}], multiline?, required?, fontSize?} — makes objects interactive PDF form fields → {ids}",
            has_selection,
            |s, p| {
                const ID: &str = "form.addField";
                let ids = targets(s, p)?;
                let kind = field_kind(p, ID)?.unwrap_or(FieldKind::Text);
                let p = p.clone();
                s.edit(|d, _| {
                    let mut taken: Vec<String> =
                        d.all_items().into_iter().filter_map(|i| d.item(i)?.form_field.as_ref().map(|f| f.name.clone())).collect();
                    for (k, id) in ids.iter().enumerate() {
                        let Some(it) = d.item_mut(*id) else { continue };
                        if it.form_field.is_some() {
                            return Err(bad(ID, format!("object {} is a form field already: form.setProps changes it", id.0)));
                        }
                        let mut f = FormField {
                            kind,
                            name: String::new(),
                            value: empty_value(kind),
                            options: vec![],
                            multiline: false,
                            required: false,
                            font_size: 0.0,
                        };
                        set_props(&mut f, &p, ID, k, ids.len())?;
                        if f.name.is_empty() {
                            // A unique default name.
                            let base = match kind {
                                FieldKind::Text => "Text Field",
                                FieldKind::Checkbox => "Check Box",
                                FieldKind::ComboBox => "Combo Box",
                                FieldKind::ListBox => "List Box",
                                FieldKind::Signature => "Signature",
                            };
                            let mut n = 1;
                            while taken.contains(&format!("{base} {n}")) {
                                n += 1;
                            }
                            f.name = format!("{base} {n}");
                        }
                        taken.push(f.name.clone());
                        it.form_field = Some(f);
                    }
                    Ok(json!({"ids": ids.iter().map(|i| i.0).collect::<Vec<_>>()}))
                })
            }
        ),
        cmd!(
            "form.setProps",
            "Form Field Options",
            [],
            None,
            "{ids?, kind?: text|checkbox|comboBox|listBox|signature, name?, value?, options?: [{value, label}], multiline?, required?, fontSize?} — changes form fields → {ids}",
            has_selection,
            |s, p| {
                const ID: &str = "form.setProps";
                let ids = targets(s, p)?;
                let kind = field_kind(p, ID)?;
                let p = p.clone();
                s.edit(|d, _| {
                    for (k, id) in ids.iter().enumerate() {
                        let Some(it) = d.item_mut(*id) else { continue };
                        let Some(f) = it.form_field.as_mut() else {
                            return Err(bad(ID, format!("object {} is not a form field: form.addField makes it one", id.0)));
                        };
                        if let Some(kind) = kind
                            && kind != f.kind
                        {
                            f.kind = kind;
                            if !fits(kind, f.value.as_ref()) {
                                f.value = empty_value(kind);
                            }
                        }
                        set_props(f, &p, ID, k, ids.len())?;
                    }
                    Ok(json!({"ids": ids.iter().map(|i| i.0).collect::<Vec<_>>()}))
                })
            }
        ),
        cmd!("form.removeField", "Convert to Object", [], None, "{ids?} — no longer a form field", has_selection, |s, p| {
            let ids = targets(s, p)?;
            s.edit(|d, _| {
                for id in &ids {
                    if let Some(it) = d.item_mut(*id) {
                        it.form_field = None;
                    }
                }
                Ok(Value::Null)
            })
        }),
        cmd!(
            query "form.listFields",
            "Form Fields",
            [],
            None,
            "{} → {fields: [{id, name, kind, valueKind?: text|boolean|choice, value?, required, options: [{value, label}], multiline, fontSize}]}",
            super::has_doc,
            |s, _| {
                let d = &s.doc()?.doc;
                let fields: Vec<Value> = d
                    .all_items()
                    .into_iter()
                    .filter_map(|id| {
                        let f = d.item(id)?.form_field.as_ref()?;
                        let mut out = json!({"id": id.0, "name": f.name, "kind": f.kind, "required": f.required, "options": f.options, "multiline": f.multiline, "fontSize": f.font_size});
                        if let Some(value_kind) = f.kind.value_kind() {
                            out["valueKind"] = json!(value_kind);
                        }
                        if let Some(value) = &f.value {
                            out["value"] = json!(value);
                        }
                        Some(out)
                    })
                    .collect();
                Ok(json!({"fields": fields}))
            }
        ),
        cmd!(query "button.list", "Buttons", [], None, "{} → [{id, name, action}]", super::has_doc, |s, _| {
            let d = &s.doc()?.doc;
            let mut out = Vec::new();
            for it in d.all_items().into_iter().filter_map(|id| d.item(id)) {
                if let Some(b) = &it.button {
                    out.push(json!({"id": it.id.0, "name": it.name, "action": b}));
                }
            }
            Ok(Value::Array(out))
        }),
    ]
}

/// The `kind` parameter of the form commands, if given.
fn field_kind(p: &Value, id: &str) -> Result<Option<FieldKind>> {
    match p.get("kind") {
        None | Some(Value::Null) => Ok(None),
        Some(kind) => serde_json::from_value(kind.clone()).map(Some).map_err(|_| bad(id, "`kind`: text|checkbox|comboBox|listBox|signature")),
    }
}

/// A new field's value, or the value a field takes when its kind changes and the old value does
/// not fit: unchecked for a check box, none for the others.
fn empty_value(kind: FieldKind) -> Option<FieldValue> {
    (kind == FieldKind::Checkbox).then_some(FieldValue::Boolean(false))
}

/// Whether `value` is of the value kind `kind` takes.
fn fits(kind: FieldKind, value: Option<&FieldValue>) -> bool {
    match (kind.value_kind(), value) {
        (_, None) => kind != FieldKind::Checkbox,
        (Some("boolean"), Some(FieldValue::Boolean(_))) => true,
        (Some("text" | "choice"), Some(FieldValue::Text(_))) => true,
        _ => false,
    }
}

/// One entry of `options`: `{value, label}`.
fn option(o: &Value, id: &str) -> Result<FieldOption> {
    let text =
        |key: &str| o.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| bad(id, "`options`: each is {value, label}, both strings"));
    Ok(FieldOption { value: text("value")?, label: text("label")? })
}

/// The field properties of `p` on `f`, the `k`-th of `count` targets (a name given to several
/// targets is numbered). `value` is of the field's value kind: a string for a text field, a combo
/// box or a list box (empty: none), a boolean for a check box; a signature field takes none.
fn set_props(f: &mut FormField, p: &Value, id: &str, k: usize, count: usize) -> Result<()> {
    if let Some(v) = p.get("name").and_then(Value::as_str) {
        f.name = if count > 1 { format!("{v}{}", k + 1) } else { v.to_string() };
    }
    match p.get("value") {
        None | Some(Value::Null) => {}
        Some(v) => {
            f.value = match (f.kind.value_kind(), v) {
                (Some("boolean"), Value::Bool(b)) => Some(FieldValue::Boolean(*b)),
                (Some("text" | "choice"), Value::String(text)) => (!text.is_empty()).then(|| FieldValue::Text(text.clone())),
                (None, _) => return Err(bad(id, "a signature field takes no `value`")),
                (Some(value_kind), _) => {
                    return Err(bad(
                        id,
                        format!(
                            "`value`: this field's value kind is `{value_kind}` (a {})",
                            if value_kind == "boolean" { "boolean" } else { "string" }
                        ),
                    ));
                }
            };
        }
    }
    if let Some(v) = p.get("options").and_then(Value::as_array) {
        f.options = v.iter().map(|o| option(o, id)).collect::<Result<_>>()?;
    }
    if let Some(v) = p.get("multiline").and_then(Value::as_bool) {
        f.multiline = v;
    }
    if let Some(v) = p.get("required").and_then(Value::as_bool) {
        f.required = v;
    }
    if let Some(v) = p.get("fontSize").and_then(Value::as_f64) {
        f.font_size = v.max(0.0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn buttons_become_pdf_links() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 3})).unwrap();
        let id = s.execute("frame.add", &json!({"frame": {"x": 72, "y": 72, "width": 128, "height": 48}})).unwrap()["id"].clone();
        s.execute("button.set", &json!({"ids": [id], "action": "lastPage"})).unwrap();
        assert_eq!(s.execute("button.list", &json!({})).unwrap()[0]["action"]["kind"], "goToLastPage");
        let links = |s: &mut Session| {
            let r = s.execute("file.export", &json!({"format": "pdf"})).unwrap();
            let bytes = super::super::file::base64_decode(r["data"].as_str().unwrap());
            String::from_utf8_lossy(&bytes).matches("/Link").count()
        };
        let with = links(&mut s);
        s.execute("button.clear", &json!({"ids": [id]})).unwrap();
        assert!(with > links(&mut s), "the button exports a link annotation");
        // Form fields: a text field and a check box become AcroForm widgets.
        let t = s.execute("frame.add", &json!({"frame": {"x": 72, "y": 300, "width": 228, "height": 30}})).unwrap()["id"].clone();
        let c = s.execute("frame.add", &json!({"frame": {"x": 72, "y": 350, "width": 18, "height": 18}})).unwrap()["id"].clone();
        s.execute("form.addField", &json!({"ids": [t], "kind": "text", "name": "Your name", "value": "Ada"})).unwrap();
        s.execute("form.addField", &json!({"ids": [c], "kind": "checkbox", "value": true})).unwrap();
        let fields = s.execute("form.listFields", &json!({})).unwrap()["fields"].as_array().unwrap().clone();
        assert_eq!(fields.len(), 2);
        assert_eq!((&fields[0]["valueKind"], &fields[0]["value"]), (&json!("text"), &json!("Ada")));
        assert_eq!((&fields[1]["valueKind"], &fields[1]["value"]), (&json!("boolean"), &json!(true)));
        let r = s.execute("file.export", &json!({"format": "pdf"})).unwrap();
        let bytes = super::super::file::base64_decode(r["data"].as_str().unwrap());
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/AcroForm<</Fields[") && text.contains("/FT/Tx") && text.contains("(Your name)") && text.contains("/AS/On"), "fields");
        assert_eq!(kition_layout_render::pdf_page_count(&bytes), Some(3), "the update still reads");
        assert!(s.execute("button.list", &json!({})).unwrap().as_array().unwrap().is_empty());
    }

    #[test]
    fn form_fields_are_added_changed_and_removed() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        let a = s.execute("frame.add", &json!({"frame": {"x": 72, "y": 72, "width": 128, "height": 24}})).unwrap()["id"].clone();
        let field = |s: &mut Session| s.execute("form.listFields", &json!({})).unwrap()["fields"][0].clone();
        assert!(s.execute("form.setProps", &json!({"ids": [a], "required": true})).is_err(), "not a field yet");
        s.execute("form.addField", &json!({"ids": [a], "kind": "checkbox"})).unwrap();
        assert_eq!(field(&mut s)["value"], json!(false), "a check box starts unchecked");
        assert_eq!(field(&mut s)["name"], "Check Box 1");
        assert!(s.execute("form.addField", &json!({"ids": [a]})).is_err(), "a field already");
        assert!(s.execute("form.setProps", &json!({"ids": [a], "value": "On"})).is_err(), "a check box's value is a boolean");
        s.execute("form.setProps", &json!({"ids": [a], "value": true, "required": true})).unwrap();
        assert_eq!((field(&mut s)["value"].clone(), field(&mut s)["required"].clone()), (json!(true), json!(true)));
        assert!(s.execute("form.setProps", &json!({"ids": [a], "options": ["A"]})).is_err(), "an option is {{value, label}}");
        s.execute(
            "form.setProps",
            &json!({"ids": [a], "kind": "comboBox", "options": [{"value": "A", "label": "First"}, {"value": "B", "label": "B"}], "value": "B"}),
        )
        .unwrap();
        let f = field(&mut s);
        assert_eq!(f["options"], json!([{"value": "A", "label": "First"}, {"value": "B", "label": "B"}]));
        assert_eq!((f["kind"].clone(), f["valueKind"].clone(), f["value"].clone()), (json!("comboBox"), json!("choice"), json!("B")));
        s.execute("form.setProps", &json!({"ids": [a], "kind": "signature"})).unwrap();
        assert!(field(&mut s).get("valueKind").is_none() && field(&mut s).get("value").is_none(), "a signature takes no value");
        assert!(s.execute("form.setProps", &json!({"ids": [a], "value": "x"})).is_err());
        s.execute("form.removeField", &json!({"ids": [a]})).unwrap();
        assert!(s.execute("form.listFields", &json!({})).unwrap()["fields"].as_array().unwrap().is_empty());
    }
}
