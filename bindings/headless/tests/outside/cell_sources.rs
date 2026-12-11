//! Cell styles are the editor's this round (`style.cell.add` is closed to agents): an agent's
//! creation of one is refused naming the kept way, and the file is as the colleague left it.
//! That the source resolver and the premise name the same cell is asserted on the editor's path
//! (bindings/wasm/tests/cell_style_source.rs).
use super::*;

#[tokio::test]
async fn cell_style_from_a_source_cell_is_refused_to_an_agent_naming_the_kept_way() {
    // Premise on the editor's path: cell_style_source.rs::explicit_cell_style_source_holds_the_addressed_cell
    // and declarations_independent.rs, row `style.cell.add` (`$CELL00 props.fill, …`).
    for change in ["source-fill", "other-cell", "source-text", "other-item"] {
        let f = Fixture::new(Guard::Premise);
        let mut doc = f.disk();
        doc.execute("text.select", json!({"story":f.story,"anchor":0})).unwrap();
        let table = doc.execute("table.insert", json!({"rows":2,"columns":2})).unwrap()["table"].clone();
        std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
        let address = json!({"story":f.story,"table":table,"row":1,"column":1});
        let basis = f.basis().await;
        f.colleague(&[match change {
            "source-fill" => ("table.setCell", json!({"story":f.story,"table":table,"row":1,"column":1,"fill":"Black"})),
            "other-cell" => ("table.setCell", json!({"story":f.story,"table":table,"row":0,"column":0,"fill":"Black"})),
            "source-text" => ("table.setCell", json!({"story":f.story,"table":table,"row":1,"column":1,"text":"Colleague"})),
            _ => ("object.rename", json!({"id":f.b,"name":"Colleague"})),
        }]);
        let mut params = json!({"name":"From Cell","fromSelection":true});
        params.as_object_mut().unwrap().extend(address.as_object().unwrap().clone());
        refused_to_agents(&f, basis, json!([{"command":"style.cell.add","params":params}])).await;
        f.close().await;
    }
}

#[tokio::test]
async fn cell_style_from_a_selected_cell_is_refused_to_an_agent_naming_the_kept_way() {
    // Premise on the editor's path: cell_style_source.rs::selected_cell_style_creation_declares_its_copied_source_values;
    // the style it makes: cell_style_source.rs::cell_style_creation_accepts_explicit_source_cell_addresses.
    for needed in [true, false] {
        let f = Fixture::new(Guard::Premise);
        let mut doc = f.disk();
        doc.execute("text.select", json!({"story":f.story,"anchor":0})).unwrap();
        let table = doc.execute("table.insert", json!({"rows":2,"columns":2})).unwrap()["table"].clone();
        std::fs::write(f.root.join(FILE), doc.save(None).unwrap()).unwrap();
        let basis = f.basis().await;
        f.colleague(&[if needed {
            ("table.setCell", json!({"story":f.story,"table":table,"row":1,"column":1,"fill":"Black"}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        refused_to_agents(
            &f,
            basis,
            json!([
                {"command":"table.select","params":{"story":f.story,"table":table,"row":1,"column":1}},
                {"command":"style.cell.add","params":{"name":"From Cell","fromSelection":true}}
            ]),
        )
        .await;
        f.close().await;
    }
}
