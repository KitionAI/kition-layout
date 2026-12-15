//! Layer and guide dependencies read independently from their handlers.
use super::colleague_writers::reasons;
use super::*;

fn prepare(f: &Fixture, steps: &[(&str, Value)]) {
    let mut doc = f.disk();
    for (command, params) in steps {
        doc.execute(command, params.clone()).unwrap();
    }
    std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
}

fn colleague_field(f: &Fixture, target: &Value, field: &str, value: Value) {
    let path = f.root.join(FILE);
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut doc = f.disk();
    // The object model names a layer by its typed tool id (`layer:<n>`, the schema's prefix).
    let target = target.as_str().map(str::to_owned).unwrap_or_else(|| format!("layer:{target}"));
    let field_value = json!({field:value});
    kition_kit::session::model::Exchange::new()
        .batch(&mut doc, &json!({"ops":[{"op":"set","target":target,"field":"props","value":field_value}]}), false)
        .unwrap();
    std::fs::write(&path, doc.save(None).unwrap()).unwrap();
    std::fs::File::options().write(true).open(path).unwrap().set_modified(modified - std::time::Duration::from_secs(3600)).unwrap();
}

/// Hide/Lock Others is the editor's (`layer.others` is closed to agents; an agent sets each
/// layer's `hidden` or `locked` with `layer.set`): whatever a colleague changed, the agent's call
/// is refused naming the kept way and the file is as the colleague left it. That it holds the
/// flags it changes and leaves the other fields free is asserted on the editor's path
/// (declarations_independent.rs, row `layer.others`: `layout ~layerIds` and each other layer's
/// flag); its effect by the engine (cmd/layout.rs `merge_delete_unused_hide_and_lock_others`).
#[tokio::test]
async fn layer_others_is_refused_to_an_agent_naming_the_kept_way() {
    for mode in ["hidden", "locked", "show", "unlock"] {
        for change in ["affected-flag", "excluded-flag", "excluded-name", "other-property", "new-layer", "layer-order", "unrelated-item"] {
            let f = Fixture::new(Guard::Premise);
            let field = if matches!(mode, "hidden" | "show") { "hidden" } else { "locked" };
            let initial = matches!(mode, "hidden" | "unlock");
            for layer in &f.layers {
                let mut params = json!({"id":layer});
                params[field] = json!(initial);
                prepare(&f, &[("layer.set", params)]);
            }
            let basis = f.basis().await;
            let excluded = &f.layers[0];
            let affected = &f.layers[1];
            match change {
                "affected-flag" | "excluded-flag" => {
                    let mut params = json!({"id":if change == "affected-flag" {affected} else {excluded}});
                    params[field] = json!(!initial);
                    f.colleague(&[("layer.set", params)]);
                }
                "excluded-name" => f.colleague(&[("layer.set", json!({"id":excluded,"name":"Colleague"}))]),
                "other-property" => f.colleague(&[("layer.set", json!({"id":affected,"printable":false}))]),
                "new-layer" => f.colleague(&[("layer.new", json!({"name":"Colleague"}))]),
                "layer-order" => f.colleague(&[("layer.move", json!({"id":affected,"to":3}))]),
                _ => f.colleague(&[("object.opacity", json!({"ids":[f.c],"opacity":0.25}))]),
            }
            let mut params = json!({"id":excluded});
            params[mode] = json!(true);
            refused_step(&f, basis, "layer.others", params).await;
            f.close().await;
        }
    }
}

#[tokio::test]
async fn independent_layers_new_holds_the_count_used_for_name_and_color() {
    for explicit in [false, true] {
        for change in ["new-layer", "layer-name", "layer-flags", "layer-order", "unrelated-item"] {
            let f = Fixture::new(Guard::Premise);
            let basis = f.basis().await;
            f.colleague(&[match change {
                "new-layer" => ("layer.new", json!({"name":"Colleague"})),
                "layer-name" => ("layer.set", json!({"id":f.layers[1],"name":"Colleague"})),
                "layer-flags" => ("layer.set", json!({"id":f.layers[1],"hidden": true,"locked":true})),
                "layer-order" => ("layer.move", json!({"id":f.layers[1],"to":3})),
                _ => ("object.opacity", json!({"ids":[f.c],"opacity":0.25})),
            }]);
            let params = if explicit { json!({"name":"Mine"}) } else { json!({}) };
            let answer = f.write(basis, "layer.new", params).await;
            assert_eq!(reasons(&answer).is_some(), change == "new-layer", "explicit={explicit} {change}: {answer:?}");
            if change != "new-layer" {
                assert!(answer.is_ok(), "explicit={explicit} {change}: {answer:?}");
            }
            f.close().await;
        }
    }
}

/// Delete Unused Layers is the editor's (`layer.deleteUnused` is closed to agents; an agent
/// deletes a layer by id with `layer.delete`): whatever a colleague changed, the agent's call is
/// refused naming the kept way and the file is as the colleague left it. That it holds which
/// layers are used and the layer list is asserted on the editor's path
/// (declarations_independent.rs, row `layer.deleteUnused`: `layout ~layerIds, ~usedLayerIds`).
#[tokio::test]
async fn delete_unused_layers_is_refused_to_an_agent_naming_the_kept_way() {
    for change in ["unused-becomes-used", "new-used-item", "new-layer", "layer-name", "layer-order", "used-to-used", "unrelated-item"] {
        let f = Fixture::new(Guard::Premise);
        let basis = f.basis().await;
        match change {
            "unused-becomes-used" => f.colleague(&[("object.setLayer", json!({"ids":[f.c],"layer":f.layers[1]}))]),
            "new-used-item" => f.colleague(&[
                ("layer.activate", json!({"id":f.layers[1]})),
                ("frame.add", json!({"frame":{"x": 400, "y": 400, "width": 40, "height": 40},"content":"unassigned"})),
            ]),
            "new-layer" => f.colleague(&[("layer.new", json!({"name":"Colleague"}))]),
            "layer-name" => f.colleague(&[("layer.set", json!({"id":f.layers[1],"name":"Colleague"}))]),
            "layer-order" => f.colleague(&[("layer.move", json!({"id":f.layers[1],"to":3}))]),
            "used-to-used" => f.colleague(&[("object.setLayer", json!({"ids":[f.c],"layer":f.layers[0]}))]),
            _ => f.colleague(&[("object.opacity", json!({"ids":[f.c],"opacity":0.25}))]),
        }
        refused_step(&f, basis, "layer.deleteUnused", json!({})).await;
        f.close().await;
    }
}

/// Delete Unused Layers on an empty layout is the editor's too (`layer.deleteUnused` is closed to
/// agents): whether a colleague reordered or renamed the layers, the agent's call is refused
/// naming the kept way and the file is as the colleague left it. That it holds the layer list is
/// asserted on the editor's path (declarations_independent.rs, row `layer.deleteUnused`); that it
/// keeps the first layer when nothing is used, by the engine (cmd/layout.rs
/// `delete_unused_keeps_the_first_layer_when_nothing_is_used`).
#[tokio::test]
async fn delete_unused_layers_of_an_empty_layout_is_refused_to_an_agent_naming_the_kept_way() {
    for needed in [false, true] {
        let f = Fixture::new(Guard::Premise);
        let inspected = f.disk().inspect().unwrap();
        let ids: Vec<Value> = inspected["spreads"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|spread| spread["items"].as_array().unwrap().iter().map(|item| item["id"].clone()))
            .collect();
        prepare(&f, &[("edit.delete", json!({"ids":ids}))]);
        let basis = f.basis().await;
        f.colleague(&[if needed {
            ("layer.move", json!({"id":f.layers[1],"to":0}))
        } else {
            ("layer.set", json!({"id":f.layers[1],"name":"Colleague"}))
        }]);
        refused_step(&f, basis, "layer.deleteUnused", json!({})).await;
        f.close().await;
    }
}

/// Guides are the editor's (`guide.move` and `guide.delete` are closed to agents): whatever a
/// colleague changed, the agent's call is refused naming the kept way and the file is as the
/// colleague left it. That a guide edit holds only its layer's protection is asserted on the
/// editor's path (declarations_independent.rs, rows `guide.move` and `guide.delete`: the layer's
/// `~guideEditable` and the page's guides).
#[tokio::test]
async fn guide_edits_are_refused_to_an_agent_naming_the_kept_way() {
    for command in ["guide.move", "guide.delete"] {
        for change in ["locked", "hidden", "showGuides", "layer-name", "other-layer", "unrelated-item"] {
            let f = Fixture::new(Guard::Premise);
            prepare(&f, &[("layer.activate", json!({"id":f.layers[0]})), ("guide.add", json!({"orientation":"vertical","position":100}))]);
            let basis = f.basis().await;
            match change {
                "locked" => f.colleague(&[("layer.set", json!({"id":f.layers[0],"locked":true}))]),
                "hidden" => f.colleague(&[("layer.set", json!({"id":f.layers[0],"hidden": true}))]),
                "showGuides" => colleague_field(&f, &f.layers[0], "showGuides", json!(false)),
                "layer-name" => f.colleague(&[("layer.set", json!({"id":f.layers[0],"name":"Colleague"}))]),
                "other-layer" => f.colleague(&[("layer.set", json!({"id":f.layers[1],"locked":true,"hidden": true}))]),
                _ => f.colleague(&[("object.opacity", json!({"ids":[f.c],"opacity":0.25}))]),
            }
            let params = if command == "guide.move" { json!({"page":0,"index":0,"position":200}) } else { json!({"page":0,"index":0}) };
            refused_step(&f, basis, command, params).await;
            f.close().await;
        }
    }
}
