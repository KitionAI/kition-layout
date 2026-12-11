//! Regressions chosen from the independent handler readings.
use super::*;

#[tokio::test]
async fn global_light_is_refused_to_an_agent_naming_the_kept_way() {
    root_setting("object.globalLight").await;
}

#[tokio::test]
async fn primary_text_frame_is_refused_to_an_agent_naming_the_kept_way() {
    root_setting("object.primaryTextFrame").await;
}

#[tokio::test]
async fn story_direction_through_on_is_refused_to_an_agent_naming_the_kept_way() {
    for needed in [false, true] {
        let f = Fixture::new(Guard::Premise);
        let inspected = f.disk().inspect().unwrap();
        let frame = inspected["spreads"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|spread| spread["items"].as_array().unwrap())
            .find(|item| item["story"] == f.story)
            .unwrap()["id"]
            .clone();
        let basis = f.basis().await;
        f.colleague(&[if needed {
            ("story.setDirection", json!({"story":f.story,"direction":"rightToLeft"}))
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        }]);
        // The editor's own path (the selected frame's story, beside another program's save):
        // bindings/wasm/tests/settings_merge.rs::story_direction_of_the_selected_frame_beside_their_rename.
        refused_to_agents(
            &f,
            basis,
            json!([{
                "command":"story.setDirection","on":[frame],"params":{"direction":"leftToRight"}
            }]),
        )
        .await;
        f.close().await;
    }
}

async fn root_setting(command: &str) {
    for needed in [true, false] {
        let f = Fixture::new(Guard::Premise);
        let inspect = f.disk().inspect().unwrap();
        let frame = inspect["spreads"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|spread| spread["items"].as_array().unwrap())
            .find(|item| item["story"] == f.story)
            .unwrap()["id"]
            .clone();
        let basis = f.basis().await;
        let params = if command == "object.globalLight" { json!({"angle":80}) } else { json!({"ids":[frame]}) };
        let colleague = if needed {
            if command == "object.globalLight" { (command, json!({"angle":50})) } else { (command, json!({"ids":[frame],"on":true})) }
        } else {
            ("object.rename", json!({"id":f.b,"name":"Colleague"}))
        };
        f.colleague(&[colleague]);
        // The editor's own path (the session takes the other save and writes its own; the file
        // holds both): bindings/wasm/tests/settings_merge.rs.
        refused_step(&f, basis, command, params).await;
        if !needed {
            let saved = f.disk().inspect().unwrap();
            assert!(
                saved["spreads"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|spread| { spread["items"].as_array().unwrap().iter().any(|item| item["id"] == f.b && item["name"] == "Colleague") })
            );
        }
        f.close().await;
    }
}
