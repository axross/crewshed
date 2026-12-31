use super::*;
use std::fs;
use std::path::Path;

#[tokio::test]
async fn a_preference_write_publishes_the_same_settings_as_a_fresh_read() {
    let host = core();
    let mut peer = host.peer().await;
    let mut events = host.peer().await;
    events
        .ask("events.subscribe", json!({"topic":"state"}))
        .await;
    let initial = events.read().await;
    let snapshot = &initial["params"]["snapshot"];
    assert_eq!(snapshot["login_entry"], json!({"state":"unverified"}));
    let mut revision = snapshot["state_revision"].as_u64().unwrap();
    for (key, default) in [
        ("start_at_login", false),
        ("keep_awake", true),
        ("stop_on_network_change", true),
        ("resume_after_stop", false),
    ] {
        for value in [Some(true), Some(false), None] {
            let answer = peer
                .ask("settings.set", json!({"key":key,"value":value}))
                .await;
            let result = &answer["result"];
            assert_eq!(
                result["settings"][key],
                json!({"on":value.unwrap_or(default),"defaulted":value.is_none()}),
                "{answer}"
            );
            assert_eq!(result["login_entry"], snapshot["login_entry"]);
            let next = result["state_revision"].as_u64().unwrap();
            assert!(next > revision);
            revision = next;
            let update = timeout(Duration::from_secs(3), events.read())
                .await
                .unwrap();
            let params = &update["params"];
            assert_eq!(params["state_revision"], revision);
            let content = params.get("snapshot").unwrap_or(&params["changed"]);
            assert_eq!(content["settings"], result["settings"]);
            assert_eq!(
                content
                    .get("login_entry")
                    .unwrap_or(&snapshot["login_entry"]),
                &result["login_entry"]
            );
            let fresh = peer.ask("state.get", json!({})).await;
            let listed = peer.ask("settings.get", json!({})).await;
            assert_eq!(fresh["result"]["state_revision"], revision);
            for field in ["settings", "login_entry"] {
                assert_eq!(fresh["result"][field], result[field]);
                assert_eq!(listed["result"][field], result[field]);
            }
            assert_eq!(fresh["result"]["configuration"]["last_apply"], Value::Null);
        }
    }
}

#[tokio::test]
async fn a_stalled_preference_save_serializes_writes_and_rechecks_the_file() {
    let host = core();
    let mut writer = host.peer().await;
    let mut other = host.peer().await;
    let before = writer.ask("state.get", json!({})).await;
    let config = &before["result"]["configuration"];
    let path = Path::new(config["path"].as_str().unwrap());
    let hold = path.with_file_name("hold-commit");
    let committing = path.with_file_name("committing");
    fs::write(&hold, []).unwrap();
    let params = json!({"key":"keep_awake","value":false});
    writer.send("settings.set", params.clone()).await;
    timeout(Duration::from_secs(3), async {
        while !committing.exists() {
            sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            other.ask("state.get", json!({})).await["result"],
            before["result"]
        );
        let second = other.ask("settings.set", params).await;
        assert_eq!(reason(&second), "busy");
        let reload = other
            .ask("config.reload", json!({"revision":config["revision"]}))
            .await;
        assert_eq!(reason(&reload), "busy");
    })
    .await
    .unwrap();
    let changed = format!("{TWO_POOLS}# manual change\n");
    fs::write(path, &changed).unwrap();
    fs::remove_file(hold).unwrap();
    assert_eq!(reason(&writer.read().await), "config_changed");
    assert_eq!(fs::read_to_string(path).unwrap(), changed);
    assert_eq!(
        other.ask("state.get", json!({})).await["result"],
        before["result"]
    );
}

#[tokio::test]
async fn invalid_settings_requests_cannot_unset_a_preference_or_start_runners() {
    let host = core();
    let mut peer = host.peer().await;
    let before = peer.ask("state.get", json!({})).await;
    for (params, expected) in [
        (json!({"key":"keep_awake"}), "invalid_parameter"),
        (
            json!({"key":"start_runners_on_launch","value":true}),
            "unknown_word",
        ),
        (
            json!({"key":"keep_awake","value":null,"future":true}),
            "unknown_parameter",
        ),
    ] {
        let answer = peer.ask("settings.set", params).await;
        assert_eq!(reason(&answer), expected, "{answer}");
    }
    assert_eq!(
        peer.ask("state.get", json!({})).await["result"],
        before["result"]
    );
}

#[tokio::test]
async fn the_core_finishes_a_preference_save_before_releasing_the_host() {
    let host = core();
    let mut writer = host.peer().await;
    let mut other = host.peer().await;
    let before = writer.ask("state.get", json!({})).await;
    let path = Path::new(before["result"]["configuration"]["path"].as_str().unwrap());
    let hold = path.with_file_name("hold-commit");
    let committing = path.with_file_name("committing");
    fs::write(&hold, []).unwrap();
    writer
        .send(
            "settings.set",
            json!({"key":"resume_after_stop","value":true}),
        )
        .await;
    timeout(Duration::from_secs(3), async {
        while !committing.exists() {
            sleep(Duration::from_millis(10)).await;
        }
        let stopped = other.ask("core.stop", json!({})).await;
        assert_eq!(stopped["result"]["operation"]["state"], "succeeded");
        assert!(!host.ended.is_finished());
        fs::remove_file(hold).unwrap();
        let answer = writer.read().await;
        assert_eq!(
            answer["result"]["settings"]["resume_after_stop"]["on"], true,
            "{answer}"
        );
        assert_eq!(writer.read().await["method"], "core.ending");
    })
    .await
    .unwrap();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("resume_after_stop = true")
    );
}

#[tokio::test]
async fn without_a_usable_plan_settings_show_defaults_and_leave_the_file_alone() {
    let invalid = TWO_POOLS.replace("runners = 2", "runners = -1");
    for (text, expected) in [
        ("broken", "config_unusable"),
        (invalid.as_str(), "config_invalid"),
    ] {
        let host = Core::with_config(
            Limits::default(),
            |_| {},
            Arc::new(MemoryTokenStore::default()),
            text,
        );
        let mut peer = host.peer().await;
        let state = peer.ask("state.get", json!({})).await;
        let path = state["result"]["configuration"]["path"].as_str().unwrap();
        let view = peer.ask("settings.get", json!({})).await;
        assert_eq!(
            view["result"]["settings"]["keep_awake"],
            json!({"on":true,"defaulted":true})
        );
        let answer = peer
            .ask("settings.set", json!({"key":"keep_awake","value":false}))
            .await;
        assert_eq!(reason(&answer), expected);
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }
}
