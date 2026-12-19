//! Each stale write has a real colleague edit: an independent writer of the
//! file, or (`same_server`) another agent on the same server. Every behaviour has one colleague
//! change that must refuse and one unrelated change that must not.
use super::colleague_writers::{reasons, same_server};
use super::*;

fn prepare(f: &Fixture, steps: &[(&str, Value)]) -> Vec<Value> {
    let mut doc = f.disk();
    let results = steps.iter().map(|(id, params)| doc.execute(id, params.clone()).unwrap()).collect();
    std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
    results
}

async fn colleague_by(f: &Fixture, outside: bool, steps: &[(&str, Value)]) {
    if outside {
        f.colleague(steps);
    } else {
        same_server(f, steps).await;
    }
}

fn xml_tag(f: &Fixture, id: &Value) -> String {
    let structure = f.disk().execute("xml.structure", json!({})).unwrap();
    structure["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|element| element["id"] == *id)
        .map_or(String::new(), |element| element["tag"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn xml_delete_tag_is_refused_to_an_agent_naming_the_kept_way() {
    // XML tags are the editor's: the agent's `xml.deleteTag` is refused naming the kept way and the
    // file is as the colleague left it (a second agent on this server cannot tag either, so the
    // colleague is the outside writer). That it holds every item's tag is asserted on the editor's
    // path (declarations_independent.rs, row xml.deleteTag: `$A`, `$B` props.xmlTag); what it
    // does, by the engine (cmd/xml.rs delete_tag_untags_every_item_carrying_it_and_no_other).
    {
        let outside = true;
        for change in ["tags-another-item", "creates-a-tagged-item", "tags-with-another-name", "unrelated"] {
            let f = Fixture::new(Guard::Premise);
            prepare(&f, &[("xml.tag", json!({"tag":"story","ids":[f.a]})), ("xml.newTag", json!({"name":"other"}))]);
            let basis = f.basis().await;
            match change {
                "tags-another-item" => colleague_by(&f, outside, &[("xml.tag", json!({"tag":"story","ids":[f.c]}))]).await,
                "creates-a-tagged-item" => {
                    colleague_by(
                        &f,
                        outside,
                        &[
                            ("frame.add", json!({"frame":{"x": 400, "y": 400, "width": 40, "height": 40},"content":"unassigned"})),
                            ("xml.tag", json!({"tag":"story"})),
                        ],
                    )
                    .await
                }
                "tags-with-another-name" => colleague_by(&f, outside, &[("xml.tag", json!({"tag":"other","ids":[f.c]}))]).await,
                _ => colleague_by(&f, outside, &[("object.opacity", json!({"ids":[f.c],"opacity":0.25}))]).await,
            }
            refused_step(&f, basis, "xml.deleteTag", json!({"name":"story"})).await;
            assert_eq!(xml_tag(&f, &f.a), "story", "outside={outside} {change}: a refused write changes nothing");
            f.close().await;
        }
    }
}

#[tokio::test]
async fn compound_and_split_point_writes_are_refused_to_an_agent_naming_the_kept_way() {
    // Cutting a path at a point and a feather vector are the editor's (`path.split` and
    // `object.gradientFeather` are closed to agents): whether another writer moved the group or
    // changed something elsewhere, the agent's call is refused naming the kept way and the file is
    // as that writer left it. That both hold every ancestor's transform (spread coordinates mapped
    // through the group) is asserted on the editor's path
    // (bindings/wasm/tests/closed_premises.rs::point_writes_hold_their_ancestors_transforms).
    for outside in [true, false] {
        for (command, params) in [("path.split", json!({"at":[40,20]})), ("object.gradientFeather", json!({"from":[20,40],"to":[60,40]}))] {
            for needed in [true, false] {
                let f = Fixture::new(Guard::Premise);
                let group = prepare(&f, &[("arrange.group", json!({"ids":[f.a,f.b]}))]).remove(0)["id"].clone();
                let basis = f.basis().await;
                colleague_by(
                    &f,
                    outside,
                    &[if needed {
                        ("transform.move", json!({"ids":[group],"dx":7,"dy":3}))
                    } else {
                        ("object.opacity", json!({"ids":[f.c],"opacity":0.25}))
                    }],
                )
                .await;
                let mut params = params.clone();
                if command == "path.split" {
                    params["id"] = f.a.clone();
                } else {
                    params["ids"] = json!([f.a, f.b]);
                }
                refused_step(&f, basis, command, params).await;
                f.close().await;
            }
        }
    }
}

#[tokio::test]
async fn toc_generate_is_refused_to_an_agent_naming_the_kept_way() {
    // Tables of contents are the editor's: refused naming the kept way, the file as the colleague
    // left it. That generating one holds the style names it collects is asserted on the editor's
    // path (declarations_independent.rs, row toc.generate: `$BODY name`).
    for form in [json!({"styles":["Review"]}), json!({"entries":[{"style":"Review","level":1}]})] {
        for needed in [true, false] {
            let f = Fixture::new(Guard::Premise);
            prepare(&f, &[("style.paragraph.add", json!({"name":"Review"})), ("style.paragraph.add", json!({"name":"Other"}))]);
            let basis = f.basis().await;
            f.colleague(&[if needed {
                ("style.paragraph.edit", json!({"name":"Review","rename":"Gone"}))
            } else {
                ("style.paragraph.edit", json!({"name":"Other","rename":"Elsewhere"}))
            }]);
            refused_step(&f, basis, "toc.generate", form.clone()).await;
            f.close().await;
        }
    }
}

#[tokio::test]
async fn form_default_name_is_refused_to_an_agent_naming_the_kept_way() {
    // Form fields are the editor's (`form.addField` and `form.setProps` are closed to agents): whether
    // another writer added or renamed a field or changed something else, and with or without a name,
    // the agent's call is refused naming the kept way and the file is as that writer left it. (A
    // second agent on this server cannot make a form field either, so a field is added or renamed by
    // the outside writer.) That a default name holds the other fields' names, and an explicit one
    // none, is asserted on the editor's path
    // (bindings/wasm/tests/closed_premises.rs::form_default_name_holds_the_other_fields).
    for outside in [true, false] {
        for (change, name, _needed) in
            [("adds-a-field", None, true), ("adds-a-field", Some("Mine"), false), ("unrelated", None, false), ("renames-a-field", None, true)]
        {
            let f = Fixture::new(Guard::Premise);
            prepare(&f, &[("form.addField", json!({"ids":[f.b],"kind":"text","name":"Text Field 1"}))]);
            let basis = f.basis().await;
            match change {
                "adds-a-field" => f.colleague(&[("form.addField", json!({"ids":[f.c],"kind":"text"}))]),
                "renames-a-field" => f.colleague(&[("form.setProps", json!({"ids":[f.b],"kind":"text","name":"Renamed"}))]),
                _ => colleague_by(&f, outside, &[("object.opacity", json!({"ids":[f.c],"opacity":0.25}))]).await,
            }
            let mut params = json!({"ids":[f.a],"kind":"text"});
            if let Some(name) = name {
                params["name"] = json!(name);
            }
            refused_step(&f, basis, "form.addField", params).await;
            f.close().await;
        }
    }
}

const PEOPLE: &str = "TmFtZSxDb2RlCkFkYSwxCg==";
const PLACES: &str = "TmFtZSxDaXR5CkJvLE9zbG8K";

#[tokio::test]
async fn alternate_layouts_are_refused_to_an_agent_naming_the_kept_way() {
    // Alternate layouts are the editor's (`layout.addAlternate` and `layout.deleteAlternate` are
    // closed to agents; an agent adds, deletes and sets pages by `page:` id): whether another
    // writer put a frame on the alternate's page, deleted a source item or added a swatch, the
    // agent's call is refused naming the kept way and the file is as that writer left it. That
    // deleting one holds its pages and their items, and creating one its source pages' items, is
    // asserted on the editor's path
    // (bindings/wasm/tests/closed_premises.rs::alternate_layouts_hold_their_pages_and_sources).
    for (command, needed, outside) in [
        ("layout.deleteAlternate", true, true),
        ("layout.deleteAlternate", true, false),
        ("layout.deleteAlternate", false, true),
        ("layout.addAlternate", true, true),
        ("layout.addAlternate", true, false),
        ("layout.addAlternate", false, true),
    ] {
        let f = Fixture::new(Guard::Premise);
        let _first = if command == "layout.deleteAlternate" {
            prepare(&f, &[("layout.addAlternate", json!({"name":"Phone","width":300,"height":500}))]).remove(0)["firstPage"].clone()
        } else {
            json!(1)
        };
        let basis = f.basis().await;
        let spread = f.disk().inspect().unwrap()["spreads"].as_array().unwrap().len() - 1;
        colleague_by(
            &f,
            outside,
            &[if needed {
                if command == "layout.deleteAlternate" {
                    ("frame.add", json!({"frame":{"x": 20, "y": 20, "width": 40, "height": 40},"content":"unassigned","spread":spread}))
                } else {
                    ("edit.delete", json!({"ids":[f.a]}))
                }
            } else {
                ("swatch.add", json!({"name":"Unrelated","color":{"cmyk":[0,0,1,0]}}))
            }],
        )
        .await;
        let params = if command == "layout.deleteAlternate" { json!({"name":"Phone"}) } else { json!({"name":"Tablet","width":400,"height":600}) };
        refused_step(&f, basis, command, params).await;
        f.close().await;
    }
}

#[tokio::test]
async fn page_rule_for_all_pages_is_refused_to_an_agent_naming_the_kept_way() {
    // Liquid page rules are the editor's: refused naming the kept way, the file as the colleague
    // left it. That a rule for all pages holds every page is asserted on the editor's path
    // (declarations_independent.rs, row liquid.pageRule).
    for change in ["page-added", "rule-set", "unrelated"] {
        let f = Fixture::new(Guard::Premise);
        let basis = f.basis().await;
        f.colleague(&[match change {
            "page-added" => ("layout.pages.insert", json!({"count":1})),
            "rule-set" => ("liquid.pageRule", json!({"rule":"reCenter","pages":[3]})),
            _ => ("object.opacity", json!({"ids":[f.c],"opacity":0.25})),
        }]);
        refused_step(&f, basis, "liquid.pageRule", json!({"rule":"scale"})).await;
        f.close().await;
    }
}

#[tokio::test]
async fn data_merge_writes_are_refused_to_an_agent_naming_the_kept_way() {
    // Data merge is the editor's: refused naming the kept way, the file as the colleague left it.
    // That its writes hold the source is asserted on the editor's path (declarations_independent.rs,
    // rows data.source.remove, data.placeholder.add: `$ROOT settings.dataMerge.sources`).
    for (command, needed) in
        [("data.source.remove", true), ("data.source.remove", false), ("data.placeholder.add", true), ("data.placeholder.add", false)]
    {
        let f = Fixture::new(Guard::Premise);
        prepare(&f, &[("data.source.select", json!({"bytes":PEOPLE,"name":"people.csv"}))]);
        let basis = f.basis().await;
        f.colleague(&[if needed {
            ("data.source.select", json!({"bytes":PLACES,"name":"places.csv"}))
        } else {
            ("object.opacity", json!({"ids":[f.c],"opacity":0.25}))
        }]);
        let params = if command == "data.source.remove" { json!({}) } else { json!({"field":"Name","story":f.story}) };
        refused_step(&f, basis, command, params).await;
        f.close().await;
    }
}

#[tokio::test]
async fn parent_guides_by_prefix_are_refused_to_an_agent_naming_the_kept_way() {
    // Liquid guides are the editor's (`guide.liquid` is closed to agents, and a parent's prefix
    // names no spread for an agent): whether another writer swapped the prefixes of two parents or
    // renamed an unrelated layer, the agent's call is refused naming the kept way and the file is
    // as that writer left it. That a guide on a parent named by its prefix holds the parents'
    // prefixes is asserted on the editor's path
    // (bindings/wasm/tests/closed_premises.rs::parent_guides_hold_the_parent_prefix).
    for needed in [true, false] {
        let f = Fixture::new(Guard::Premise);
        prepare(
            &f,
            &[
                ("layout.parents.new", json!({"prefix":"B","name":"Other"})),
                ("guide.add", json!({"spread":{"kind":"parent","index":0},"page":0,"orientation":"horizontal","position":100})),
                ("guide.add", json!({"spread":{"kind":"parent","index":1},"page":0,"orientation":"horizontal","position":200})),
            ],
        );
        let basis = f.basis().await;
        if needed {
            // Swap the two parents' prefixes in one save.
            let mut doc = f.disk();
            let mut exchange = kition_kit::session::model::Exchange::new();
            let root = exchange.batch(&mut doc, &json!({"ops":[],"load":[{"target":"layout","fields":["parents"]}]}), true).unwrap();
            let parents = root["loaded"][0]["fields"]["parents"].as_array().unwrap().clone();
            let loads: Vec<Value> = parents.iter().map(|id| json!({"target":id,"fields":["prefix"]})).collect();
            let loaded = exchange.batch(&mut doc, &json!({"ops":[],"load":loads}), true).unwrap();
            let by = |prefix: &str| loaded["loaded"].as_array().unwrap().iter().find(|p| p["fields"]["prefix"] == prefix).unwrap()["id"].clone();
            let (a, b) = (by("A"), by("B"));
            exchange
                .batch(
                    &mut doc,
                    &json!({"ops":[
                        {"op":"set","target":a,"field":"prefix","value":"B"},
                        {"op":"set","target":b,"field":"prefix","value":"A"}
                    ]}),
                    false,
                )
                .unwrap();
            std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
        } else {
            f.colleague(&[("layer.set", json!({"id":f.layers[0],"name":"Renamed"}))]);
        }
        refused_step(&f, basis, "guide.liquid", json!({"spread":"A","page":0,"index":0})).await;
        f.close().await;
    }
}

#[tokio::test]
async fn long_text_offsets_hold_prefix_and_window() {
    // A story over 80 characters: change sets give it as an excerpt, and the kit finds the text
    // at the observation among the texts it held. An edit before or inside the range refuses;
    // one after it applies (rather than refusing as `place.unknown`).
    let long = "0123456789".repeat(12);
    for outside in [true, false] {
        for (change, at, needed) in [("before", 1, true), ("inside", 5, true), ("after", 100, false), ("just-after", 6, false)] {
            let f = Fixture::new(Guard::Premise);
            prepare(&f, &[("story.setText", json!({"story":f.story,"text":long}))]);
            let basis = f.basis().await;
            colleague_by(&f, outside, &[("story.replaceRange", json!({"story":f.story,"start":at,"end":at,"text":"Late"}))]).await;
            let answer =
                f.write(basis, "story.replaceRange", json!({"id":format!("story:{}", f.story),"range":{"start":4,"end":6},"text":"Mine"})).await;
            assert_eq!(reasons(&answer).is_some(), needed, "outside={outside} {change}: {answer:?}");
            if !needed {
                let text = f.disk().execute("story.get", json!({"story":f.story})).unwrap()["text"].as_str().unwrap().to_owned();
                assert!(text.starts_with("0123Mine") && text.contains("Late") && text.chars().count() == 126, "outside={outside} {change}: {text}");
            }
            f.close().await;
        }
    }
}

#[tokio::test]
async fn long_repeated_text_is_not_guessed_as_later() {
    // An insertion into a long run of one character could have been made anywhere in the run.
    for outside in [true, false] {
        let f = Fixture::new(Guard::Premise);
        prepare(&f, &[("story.setText", json!({"story":f.story,"text":"a".repeat(120)}))]);
        let basis = f.basis().await;
        colleague_by(&f, outside, &[("story.replaceRange", json!({"story":f.story,"start":0,"end":0,"text":"a"}))]).await;
        let answer = f.write(basis, "story.replaceRange", json!({"id":format!("story:{}", f.story),"range":{"start":4,"end":6},"text":"Mine"})).await;
        assert!(reasons(&answer).is_some(), "outside={outside}: {answer:?}");
        f.close().await;
    }
}

#[tokio::test]
async fn layer_deletion_is_held_per_layer() {
    // The items a layer's deletion deletes are a place of that layer: another agent's item put
    // on it refuses (on this server too), one put on another layer does not (it refused while
    // the root's `~layerItems` was compared whole).
    for outside in [true, false] {
        for change in ["moved-onto-layer", "created-on-layer", "moved-onto-other-layer", "created-on-other-layer"] {
            let f = Fixture::new(Guard::Premise);
            let (layer, other) = (f.layers[1].clone(), f.layers[2].clone());
            prepare(&f, &[("object.setLayer", json!({"ids":[f.b],"layer":layer}))]);
            let basis = f.basis().await;
            let target = if change.ends_with("other-layer") { other } else { layer.clone() };
            colleague_by(
                &f,
                outside,
                &if change.starts_with("moved") {
                    vec![("object.setLayer", json!({"ids":[f.c],"layer":target}))]
                } else {
                    vec![
                        ("layer.activate", json!({"id":target})),
                        ("frame.add", json!({"frame":{"x": 400, "y": 400, "width": 40, "height": 40},"content":"unassigned"})),
                    ]
                },
            )
            .await;
            let answer = f.write(basis, "layer.delete", json!({"id":format!("layer:{layer}")})).await;
            let needed = !change.ends_with("other-layer");
            assert_eq!(reasons(&answer).is_some(), needed, "outside={outside} {change}: {answer:?}");
            f.close().await;
        }
    }
}

#[tokio::test]
async fn waiting_for_sdk_root_composition_frames_are_compared_whole() {
    // Waiting for the SDK: a premise on `~compositionFrames.<story>` of the root is
    // touched by any change of the root's `~compositionFrames` (paths overlap; values at the
    // sub-path are not compared), and after a write on this server only the objects its change
    // set names are re-read, so the per-story value cannot be used. Moving another story's frame
    // therefore refuses fitting this one. Remove this pin when the SDK compares derived values at
    // a premise's sub-path or lets a kit name the objects whose derived values a change affects.
    for outside in [true, false] {
        let f = Fixture::new(Guard::Premise);
        let frame =
            prepare(&f, &[("frame.add", json!({"frame":{"x": 20, "y": 20, "width": 230, "height": 180},"content":"text","text":"Words to fit."}))])
                .remove(0);
        let basis = f.basis().await;
        let other =
            f.disk().inspect().unwrap()["stories"].as_array().unwrap().iter().find(|story| story["id"] == f.story).unwrap()["frames"][0].clone();
        colleague_by(&f, outside, &[("transform.move", json!({"ids":[other],"dx":0,"dy":20}))]).await;
        let answer = f.write(basis, "frame.fitText", json!({"ids":[super::shape(&frame["id"])]})).await;
        assert!(reasons(&answer).is_some(), "waiting for the SDK: this false refusal is expected for now (outside={outside}): {answer:?}");
        f.close().await;
    }
}

#[tokio::test]
async fn selected_placeholder_is_refused_to_an_agent_naming_the_kept_way() {
    // Data merge and the selection are the editor's: refused naming the kept way, the file as the
    // colleague left it. That a field inserted at the selection holds the selected story's text is
    // asserted on the editor's path (declarations_independent.rs, row data.placeholder.add:
    // `$STORY text`).
    for needed in [true, false] {
        let f = Fixture::new(Guard::Premise);
        prepare(&f, &[("data.source.select", json!({"bytes":PEOPLE,"name":"people.csv"}))]);
        let basis = f.basis().await;
        f.colleague(&[if needed {
            ("story.replaceRange", json!({"story":f.story,"start":0,"end":0,"text":"Early"}))
        } else {
            ("object.opacity", json!({"ids":[f.c],"opacity":0.25}))
        }]);
        refused_to_agents(
            &f,
            basis,
            json!([
                {"command":"text.select","params":{"story":f.story,"anchor":4,"focus":4}},
                {"command":"data.placeholder.add","params":{"field":"Name"}}
            ]),
        )
        .await;
        f.close().await;
    }
}
