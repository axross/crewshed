use super::*;
use crewshed_client::loss::RunnerRef;

fn running() -> Core {
    Core::start_with(Limits::default(), |hub| {
        hub.fleet.active = true;
        hub.fleet.since = Some(std::time::SystemTime::now());
        hub.fleet.loss.runners = vec![RunnerRef {
            pool: "r".into(),
            slot: 2,
        }];
        hub.publish();
    })
}

#[tokio::test]
async fn edits_use_the_current_revision_and_report_changes_against_the_running_pools() {
    let core = running();
    let mut peer = core.peer().await;
    let before = peer.ask("state.get", json!({})).await["result"].clone();
    assert_eq!(before["runners"]["running"], true);
    let path = before["configuration"]["path"].as_str().unwrap();
    let read = peer.ask("config.read", json!({})).await;
    let revision = &read["result"]["revision"];
    assert!(revision.is_string());
    assert_eq!(read["result"]["settings"]["routing_label"], "axpc");
    assert_eq!(read["result"]["pools"][0]["runners"], 2);
    let edits = json!([
        {"op":"remove_pool","pool":"d"},
        {"op":"set","pool":"r","key":"runners","value":1},
        {"op":"add_pool","values":{"name":"extra","repository":"o/new","runners":1}},
        {"op":"set","pool":"extra","key":"labels","value":["another"]},
        {"op":"unset","pool":"extra","key":"labels"},
        {"op":"add_volume","pool":"extra","values":{"suffix":"cache","mount_path":"/cache"}},
        {"op":"remove_volume","pool":"extra","suffix":"cache"}
    ]);
    let params = json!({"revision":revision,"edits":edits});
    let checked = peer.ask("config.check", params.clone()).await;
    assert_eq!(
        checked["result"],
        json!({
            "valid":true,"problems":[],"problems_omitted":0,
            "repositories_released":["o/d"],
            "effects":[
                {"pool":"r","change":"runners_removed","runners_before":2,"runners_after":1,"stops_runners":true},
                {"pool":"extra","change":"added","runners_before":0,"runners_after":1,"stops_runners":false},
                {"pool":"d","change":"removed","runners_before":1,"runners_after":0,"stops_runners":false}
            ]
        }),
        "{checked}"
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), TWO_POOLS);
    let changed = TWO_POOLS.replace("o/r", "o/new");
    std::fs::write(path, &changed).unwrap();
    let stale = peer.ask("config.check", params).await;
    assert_eq!(reason(&stale), "config_changed");
    let disk = peer.ask("config.check", json!({})).await;
    assert_eq!(disk["result"]["repositories_released"], json!(["o/r"]));
    assert_eq!(disk["result"]["effects"][0]["change"], "restarted");
    assert_eq!(std::fs::read_to_string(path).unwrap(), changed);
    assert_eq!(peer.ask("state.get", json!({})).await["result"], before);
}

#[tokio::test]
async fn an_edit_check_accepts_one_to_one_hundred_operations() {
    let core = core();
    let mut peer = core.peer().await;
    let read = peer.ask("config.read", json!({})).await;
    let revision = &read["result"]["revision"];
    let edit = json!({"op":"set","pool":"r","key":"runners","value":1});
    for count in [0, 1, 100, 101] {
        let edits = vec![edit.clone(); count];
        let params = json!({"revision":revision,"edits":edits});
        let answer = peer.ask("config.check", params).await;
        if matches!(count, 1 | 100) {
            assert_eq!(answer["result"]["valid"], true, "{answer}");
        } else {
            assert_eq!(reason(&answer), "invalid_parameter");
            assert_eq!(answer["error"]["data"]["place"], "params.edits");
        }
    }
    assert_eq!(
        peer.ask("config.read", json!({})).await["result"],
        read["result"]
    );
}

#[tokio::test]
async fn checking_invalid_and_reserved_edits_never_echoes_an_unknown_key() {
    let core = core();
    let mut peer = core.peer().await;
    let disk = peer.ask("config.read", json!({})).await;
    let planted = "ghp_plantedplantedplantedplanted";
    for (edit, expected) in [
        (
            json!({"op":"set","key":"schema_version","value":2}),
            "fixed_key",
        ),
        (
            json!({"op":"unset","key":"lifecycle.keep_awake"}),
            "use_settings",
        ),
        (json!({"op":"unset","key":planted}), "invalid_parameter"),
        (
            json!({"op":"unset","key":"pool[0].runners"}),
            "invalid_parameter",
        ),
        (
            json!({"op":"add_pool","values":{planted:"wrong"}}),
            "unknown_parameter",
        ),
        (
            json!({"op":"set","pool":"r","key":"repository","value":format!("o/{}", "x".repeat(101))}),
            "invalid_parameter",
        ),
    ] {
        let answer = peer
            .ask(
                "config.check",
                json!({"revision":disk["result"]["revision"],"edits":[edit]}),
            )
            .await;
        assert_eq!(reason(&answer), expected, "{answer}");
        assert!(!answer.to_string().contains(planted));
    }
    let invalid = peer.ask("config.check",json!({"revision":disk["result"]["revision"],"edits":[{"op":"unset","key":"runners","pool":"r"}]})).await;
    assert_eq!(invalid["result"]["valid"], false, "{invalid}");
    assert!(!invalid["result"]["problems"].as_array().unwrap().is_empty());
    let planted_file = format!("{planted} = 'secret'\n{TWO_POOLS}");
    let checked = peer.ask("config.check", json!({"file":planted_file})).await;
    assert_eq!(checked["result"]["valid"], false);
    assert!(!checked.to_string().contains(planted));
    assert_eq!(
        peer.ask("config.read", json!({})).await["result"],
        disk["result"]
    );
}

#[tokio::test]
async fn a_missing_file_is_not_migrated_on_a_read_or_check() {
    let core = core();
    let mut peer = core.peer().await;
    let state = peer.ask("state.get", json!({})).await;
    let path = std::path::Path::new(state["result"]["configuration"]["path"].as_str().unwrap());
    std::fs::remove_file(path).unwrap();
    let json_path = path.with_file_name("config.json");
    std::fs::write(&json_path, "{}").unwrap();
    let read = peer.ask("config.read", json!({})).await;
    assert_eq!(read["result"]["status"], "missing");
    assert!(read["result"].get("revision").is_none());
    let checked = peer.ask("config.check", json!({})).await;
    assert_eq!(checked["result"]["valid"], false);
    assert_eq!(
        checked["result"]["problems"][0]["message"],
        "config.toml is missing"
    );
    assert!(!path.exists());
    assert_eq!(std::fs::read_to_string(json_path).unwrap(), "{}");
}

#[tokio::test]
async fn collisions_have_the_same_bounded_prefix_on_start_listing_and_live_checks() {
    let count = 4_000;
    let header = TWO_POOLS.split_once("[[pool]]").unwrap().0;
    let file = format!(
        "{header}{}",
        "[[pool]]\nname='r'\nrepository='o/r'\nrunners=1\n".repeat(count)
    );
    assert!(file.len() < 1024 * 1024);
    let core = Core::with_config(
        Limits::default(),
        |_| {},
        Arc::new(MemoryTokenStore::default()),
        &file,
    );
    let mut peer = core.peer().await;
    let state = peer.ask("state.get", json!({})).await;
    let config = &state["result"]["configuration"];
    let problems = &config["problems"];
    assert_eq!(problems.as_array().unwrap().len(), 100);
    assert_eq!(problems[0]["path"], "pool[1].name");
    assert_eq!(problems[1]["path"], "pool[1].labels");
    let omitted = count * (count - 1) - 100;
    assert_eq!(config["problems_omitted"], omitted);
    for method in ["tokens.list", "config.read", "config.check"] {
        let answer = peer.ask(method, json!({})).await;
        let report = if method == "tokens.list" {
            assert_eq!(reason(&answer), "config_invalid");
            &answer["error"]["data"]
        } else {
            &answer["result"]
        };
        assert_eq!(&report["problems"], problems);
        assert_eq!(report["problems_omitted"], omitted);
    }
    assert!(peer.ask("core.status", json!({})).await["result"].is_object());
    let live = running();
    let mut client = live.peer().await;
    let before = client.ask("state.get", json!({})).await;
    let checked = client.ask("config.check", json!({"file":file})).await;
    assert_eq!(checked["result"]["valid"], false);
    assert_eq!(&checked["result"]["problems"], problems);
    assert_eq!(checked["result"]["problems_omitted"], omitted);
    assert_eq!(
        client.ask("state.get", json!({})).await["result"],
        before["result"]
    );
}

#[test]
fn four_pending_inspections_and_thirty_two_queued_leave_room_for_status() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let core = core();
        let mut client = core.peer().await;
        // occupy the only blocking thread so no inspection can finish before status.
        let (entered, waiting) = oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let held = tokio::task::spawn_blocking(move || {
            entered.send(()).unwrap();
            resume.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        waiting.await.unwrap();
        let mut ids = std::collections::BTreeSet::new();
        for _ in 0..36 {
            ids.insert(client.send("config.check", json!({})).await);
        }
        timeout(Duration::from_secs(5), async {
            let refused = client.ask("config.read", json!({})).await;
            assert_eq!(reason(&refused), "busy");
            assert_eq!(refused["error"]["data"]["retry"], "later");
            assert!(client.ask("core.status", json!({})).await["result"].is_object());
        })
        .await
        .unwrap();
        release.send(()).unwrap();
        held.await.unwrap();
        while !ids.is_empty() {
            let answer = client.read().await;
            assert!(ids.remove(&answer["id"].as_u64().unwrap()));
            assert_eq!(answer["result"]["valid"], true);
        }
    });
}

#[tokio::test]
async fn a_large_shared_label_keeps_the_first_hundred_collisions_in_every_answer() {
    use std::fmt::Write;

    let mut file = format!(
        "schema_version=1\nrouting_label='{}'\nimage_name='runner:local'\n",
        "a".repeat(200_000)
    );
    for index in 1..=15 {
        writeln!(
            file,
            "[[pool]]\nname='p{index:02}'\nrepository='o/r'\nrunners=1"
        )
        .unwrap();
    }
    assert!(file.len() < 1024 * 1024);
    let core = Core::with_config(
        Limits::default(),
        |_| {},
        Arc::new(MemoryTokenStore::default()),
        &file,
    );
    let mut peer = core.peer().await;
    let state = peer.ask("state.get", json!({})).await;
    let config = &state["result"]["configuration"];
    assert_eq!(config["status"], "invalid");
    assert_eq!(config["problems_omitted"], 5);
    let problems = config["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 100);
    let pairs = (1..15).flat_map(|later| (0..later).map(move |earlier| (later, earlier)));
    for (problem, (later, earlier)) in problems.iter().zip(pairs) {
        assert_eq!(problem["path"], format!("pool[{later}].labels"));
        assert!(
            problem["message"]
                .as_str()
                .unwrap()
                .ends_with(&format!("pool[{earlier}]"))
        );
    }
    for (method, params) in [
        ("tokens.list", json!({})),
        ("config.read", json!({})),
        ("config.check", json!({})),
        ("config.check", json!({"file":file})),
    ] {
        let answer = peer.ask(method, params).await;
        let report = match method {
            "tokens.list" => {
                assert_eq!(reason(&answer), "config_invalid");
                &answer["error"]["data"]
            }
            "config.read" => {
                assert_eq!(answer["result"]["status"], "invalid");
                &answer["result"]
            }
            _ => {
                assert_eq!(answer["result"]["valid"], false);
                &answer["result"]
            }
        };
        assert_eq!(report["problems"], config["problems"], "{method}");
        assert_eq!(report["problems_omitted"], 5, "{method}");
    }
    assert!(peer.ask("core.status", json!({})).await["result"].is_object());
}

#[tokio::test]
async fn changing_a_large_routing_default_only_restarts_pools_that_inherit_it() {
    use std::fmt::Write;

    let label = "a".repeat(200_000);
    let mut file =
        format!("schema_version=1\nrouting_label='{label}'\nimage_name='runner:local'\n");
    for index in 1..=100 {
        writeln!(
            file,
            "[[pool]]\nname='p{index:03}'\nrepository='o/r{index}'\nrunners=1"
        )
        .unwrap();
    }
    file.push_str("[[pool]]\nname='fixed'\nrepository='o/fixed'\nrunners=1\nlabels=['fixed']\n");
    let core = Core::with_config(
        Limits::default(),
        |_| {},
        Arc::new(MemoryTokenStore::default()),
        &file,
    );
    let mut peer = core.peer().await;
    let read = peer.ask("config.read", json!({})).await;
    assert_eq!(read["result"]["status"], "valid");
    assert_eq!(read["result"]["settings"]["routing_label"], label);
    let proposal = json!({
        "revision":read["result"]["revision"],
        "edits":[{"op":"set","key":"routing_label","value":"b".repeat(200_000)}]
    });
    let checked = peer.ask("config.check", proposal).await;
    assert_eq!(checked["result"]["valid"], true);
    assert_eq!(checked["result"]["repositories_released"], json!([]));
    let effects = checked["result"]["effects"].as_array().unwrap();
    assert_eq!(effects.len(), 101);
    for (index, effect) in (1..=100).zip(effects) {
        assert_eq!(effect["pool"], format!("p{index:03}"));
        assert_eq!(effect["change"], "restarted");
        assert_eq!(effect["stops_runners"], false);
    }
    assert_eq!(effects[100]["pool"], "fixed");
    assert_eq!(effects[100]["change"], "unchanged");
    let disk = peer.ask("config.check", json!({})).await;
    assert_eq!(disk["result"]["valid"], true);
    let unchanged = disk["result"]["effects"].as_array().unwrap();
    assert_eq!(unchanged.len(), 101);
    assert!(
        unchanged
            .iter()
            .all(|effect| effect["change"] == "unchanged")
    );
    let status = peer.ask("core.status", json!({})).await;
    assert_eq!(status["result"]["runners"]["slots"], 101);
}
