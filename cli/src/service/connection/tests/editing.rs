use super::*;
use crewshed_config::inspect::revision;
use std::fs;

#[tokio::test]
async fn a_batch_switches_targets_and_edits_the_pool_it_just_added() {
    let original = format!("\u{feff}# keep this\n{TWO_POOLS}")
        .replace("runners = 2", "runners = 2 # capacity")
        .replace('\n', "\r\n");
    let host = Core::with_config(
        Limits::default(),
        |_| {},
        Arc::new(MemoryTokenStore::default()),
        &original,
    );
    let mut peer = host.peer().await;
    let state = peer.ask("state.get", json!({})).await;
    let path = state["result"]["configuration"]["path"].as_str().unwrap();
    let mut params = json!({
        "revision":revision(original.as_bytes()),
        "edits":[
            {"op":"set","pool":"r","key":"organization","value":"example"},
            {"op":"unset","pool":"r","key":"repository"},
            {"op":"set","pool":"r","key":"runner_group","value":"Default"},
            {"op":"set","pool":"r","key":"runners","value":3},
            {"op":"remove_pool","pool":"d"},
            {"op":"add_pool","values":{"name":"new","repository":"o/new","runners":1}},
            {"op":"set","pool":"new","key":"name","value":"build"},
            {"op":"add_volume","pool":"build","values":{"suffix":"cache","mount_path":"/cache"}}
        ]
    });
    let checked = peer.ask("config.check", params.clone()).await;
    assert_eq!(checked["result"]["valid"], true, "{checked}");
    params["preview"] = json!(true);
    let preview = peer.ask("config.edit", params.clone()).await;
    assert!(preview["result"]["preview"].is_object(), "{preview}");
    assert_eq!(fs::read_to_string(path).unwrap(), original);
    params["preview"] = json!(false);
    let saved = peer.ask("config.edit", params.clone()).await;
    let result = &saved["result"];
    assert_eq!(result["operation"]["state"], "succeeded", "{saved}");
    assert_eq!(result["operation"]["method"], "config.edit");
    for field in ["effects", "repositories_released"] {
        assert_eq!(result[field], checked["result"][field]);
    }
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(result["revision"], revision(text.as_bytes()));
    assert!(text.starts_with("\u{feff}# keep this\r\n"));
    assert!(text.contains("runners = 3 # capacity\r\n"));
    assert!(!text.replace("\r\n", "").contains('\n'));
    assert!(text.contains("/cache"));
    let disk = peer.ask("config.read", json!({})).await;
    assert_eq!(disk["result"]["pools"][0]["organization"], "example");
    assert_eq!(disk["result"]["pools"][1]["name"], "build");
    assert_eq!(
        reason(&peer.ask("config.edit", params).await),
        "config_changed"
    );
    let remove = json!({"revision":result["revision"],"edits":[
        {"op":"remove_volume","pool":"build","suffix":"cache"}
    ]});
    let removed = peer.ask("config.edit", remove).await;
    assert_eq!(
        removed["result"]["operation"]["state"], "succeeded",
        "{removed}"
    );
    assert!(!fs::read_to_string(path).unwrap().contains("/cache"));
}

#[tokio::test]
async fn an_invalid_last_edit_keeps_the_file_and_running_plan() {
    let host = core();
    let mut peer = host.peer().await;
    let before = peer.ask("state.get", json!({})).await;
    let config = &before["result"]["configuration"];
    let path = config["path"].as_str().unwrap();
    let remove = json!({"op":"remove_pool","pool":"d"});
    for (first, last, expected) in [
        (
            remove.clone(),
            json!({"op":"unset","pool":"r","key":"runners"}),
            "config_invalid",
        ),
        (
            remove.clone(),
            json!({"op":"remove_pool","pool":"d"}),
            "unknown_pool",
        ),
        (
            remove.clone(),
            json!({"op":"remove_volume","pool":"r","suffix":"absent"}),
            "unknown_volume",
        ),
        (
            json!({"op":"set","pool":"d","key":"name","value":"r"}),
            json!({"op":"remove_pool","pool":"r"}),
            "invalid_parameter",
        ),
        (
            remove.clone(),
            json!({"op":"set","key":"schema_version","value":1}),
            "fixed_key",
        ),
        (
            remove.clone(),
            json!({"op":"unset","key":"lifecycle.keep_awake"}),
            "use_settings",
        ),
    ] {
        let params = json!({"revision":config["revision"],"edits":[first,last]});
        if matches!(expected, "unknown_pool" | "unknown_volume") {
            let checked = peer.ask("config.check", params.clone()).await;
            assert_eq!(reason(&checked), expected, "{checked}");
            assert_eq!(checked["error"]["data"]["place"], "params.edits[1]");
        }
        let answer = peer.ask("config.edit", params).await;
        assert_eq!(reason(&answer), expected, "{answer}");
        assert_eq!(fs::read_to_string(path).unwrap(), TWO_POOLS);
        assert_eq!(
            peer.ask("state.get", json!({})).await["result"],
            before["result"]
        );
    }
}

#[tokio::test]
async fn replay_checks_even_the_end_of_a_long_batch_before_using_the_old_revision() {
    let host = core();
    let mut peer = host.peer().await;
    let mut edits = vec![json!({"op":"set","pool":"r","key":"runners","value":2}); 100];
    edits[99]["value"] = json!(1);
    let mut params =
        json!({"revision":revision(TWO_POOLS.as_bytes()),"request_key":"batch","edits":edits});
    let first = peer.ask("config.edit", params.clone()).await;
    assert_eq!(
        first["result"]["operation"]["state"], "succeeded",
        "{first}"
    );
    let repeated = peer.ask("config.edit", params.clone()).await;
    assert_eq!(first["result"], repeated["result"]);
    params["edits"][99]["value"] = json!(2);
    assert_eq!(
        reason(&peer.ask("config.edit", params).await),
        "request_key_reused"
    );
    let disk = peer.ask("config.read", json!({})).await;
    assert_eq!(disk["result"]["pools"][0]["runners"], 1);
}
