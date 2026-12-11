//! What the blind readings name a write reads, an independent writer changes.
use super::*;

/// Typing at the selection (`text.select` + `text.insert`) is the editor's: an agent writes text
/// with `story.replaceRange`. Whatever a colleague changed (tracking turned on, another frame
/// renamed), the agent's typing is refused naming the kept way and the file is as the colleague
/// left it. That typing holds track changes is asserted on the editor's path
/// (declarations_independent.rs, row `text.insert`: `layout setup.trackChanges`).
#[tokio::test]
async fn typing_is_refused_to_an_agent_naming_the_kept_way() {
    for change in ["track", "other-item"] {
        let f = Fixture::new(Guard::Premise);
        let basis = f.basis().await;
        f.colleague(&[if change == "track" {
            ("change.track", json!({"on":true}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        refused_to_agents(
            &f,
            basis,
            json!([
                {"command":"text.select","params":{"story":f.story,"anchor":2,"focus":4}},
                {"command":"text.insert","params":{"text":"x","raw":true}}
            ]),
        )
        .await;
        f.close().await;
    }
}

/// A new text frame's story takes its direction from the binding (doc/src/edit.rs:176): a
/// colleague who switches the binding changes what the agent's frame is created as.
#[tokio::test]
async fn new_text_frame_holds_creation_defaults() {
    for change in ["binding", "other-item"] {
        let f = Fixture::new(Guard::Premise);
        let spread = f.read().await["spreads"][0]["id"].clone();
        let basis = f.basis().await;
        f.colleague(&[if change == "binding" {
            ("layout.documentSetup", json!({"binding":"rightToLeft"}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        let answer = f
            .write(
                basis,
                "frame.add",
                json!({"spread":spread,"frame":{"x": 400, "y": 20, "width": 100, "height": 100},"content":"text","text":"New"}),
            )
            .await;
        if change == "binding" {
            conflict(&answer.unwrap_err(), "changed");
        } else {
            assert!(answer.is_ok(), "unrelated {change} must apply: {answer:?}");
        }
        f.close().await;
    }
}

/// Table styles are the editor's this round (`style.table.edit` is closed to agents): the agent's
/// edit is refused naming the kept way, whatever a colleague changed, and the file is as the
/// colleague left it. That the edit holds the tables using the style is asserted on the editor's
/// path (declarations_independent.rs, row `style.table.edit`: `$TABLE style, options`).
#[tokio::test]
async fn table_style_edit_is_refused_to_an_agent_naming_the_kept_way() {
    for change in ["table-options", "other-item"] {
        let f = Fixture::new(Guard::Premise);
        let mut doc = f.disk();
        doc.execute("text.select", json!({"story":f.story,"anchor":0})).unwrap();
        let table = doc.execute("table.insert", json!({"rows":2,"columns":2})).unwrap()["table"].clone();
        doc.execute("style.table.add", json!({"name":"Grid"})).unwrap();
        doc.execute("style.table.apply", json!({"name":"Grid","story":f.story,"table":table})).unwrap();
        std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
        let basis = f.basis().await;
        f.colleague(&[if change == "table-options" {
            ("table.options", json!({"story":f.story,"table":table,"spaceAfter":9}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        refused_to_agents(&f, basis, json!([{"command":"style.table.edit","params":{"name":"Grid","spaceBefore":8}}])).await;
        f.close().await;
    }
}

/// Text variables are the editor's (`variable.insert` at the selection is closed to agents): the
/// agent's insertion is refused naming the kept way, whatever a colleague changed, and the file is
/// as the colleague left it. That the insertion holds the variable list is asserted on the
/// editor's path (declarations_independent.rs, row `variable.insert`: `layout textVariables`).
#[tokio::test]
async fn variable_insertion_is_refused_to_an_agent_naming_the_kept_way() {
    for change in ["earlier-variable", "other-item"] {
        let f = Fixture::new(Guard::Premise);
        let mut doc = f.disk();
        doc.execute("variable.define", json!({"name":"First","kind":"custom","text":"One"})).unwrap();
        doc.execute("variable.define", json!({"name":"Var","kind":"custom","text":"Value"})).unwrap();
        std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
        let basis = f.basis().await;
        f.colleague(&[if change == "earlier-variable" {
            ("variable.delete", json!({"name":"First"}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        refused_to_agents(
            &f,
            basis,
            json!([
                {"command":"text.select","params":{"story":f.story,"anchor":2,"focus":2}},
                {"command":"variable.insert","params":{"name":"Var"}}
            ]),
        )
        .await;
        f.close().await;
    }
}

/// Articles are the editor's (`article.new` is closed to agents): the agent's new article is
/// refused naming the kept way, whatever a colleague changed, and the file is as the colleague
/// left it. That a new article holds the article names is asserted on the editor's path
/// (declarations_independent.rs, row `article.new`: `$ROOT settings.articles`).
#[tokio::test]
async fn new_article_is_refused_to_an_agent_naming_the_kept_way() {
    for change in ["article", "other-item"] {
        let f = Fixture::new(Guard::Premise);
        let basis = f.basis().await;
        f.colleague(&[if change == "article" {
            ("article.new", json!({"ids":[f.c]}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        refused_to_agents(&f, basis, json!([{"command":"article.new","params":{"ids":[f.a]}}])).await;
        f.close().await;
    }
}

/// Effects are the editor's this round (`object.dropShadow` is closed to agents): the agent's
/// drop shadow is refused naming the kept way, whatever a colleague changed, and the file is as
/// the colleague left it. That a drop shadow holds only that effect is asserted on the editor's
/// path (declarations_independent.rs, row `object.dropShadow`: `$A effects.dropShadow.on,
/// effects.dropShadow.distance`, with `xf` and `name` free).
#[tokio::test]
async fn drop_shadow_is_refused_to_an_agent_naming_the_kept_way() {
    for change in ["shadow", "rename", "move"] {
        let f = Fixture::new(Guard::Premise);
        let basis = f.basis().await;
        f.colleague(&[match change {
            "shadow" => ("object.dropShadow", json!({"ids":[f.a],"distance":3})),
            "rename" => ("object.rename", json!({"id":f.a,"name":"Colleague"})),
            _ => ("transform.move", json!({"ids":[f.a],"dx":5,"dy":0})),
        }]);
        refused_to_agents(&f, basis, json!([{"command":"object.dropShadow","params":{"ids":[f.a],"distance":10}}])).await;
        f.close().await;
    }
}
