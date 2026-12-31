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
        let checked = peer.ask("config.check", params.clone()).await;
        let mut preview = params;
        preview["preview"] = json!(true);
        let edited = peer.ask("config.edit", preview).await;
        if matches!(count, 1 | 100) {
            assert_eq!(checked["result"]["valid"], true, "{checked}");
            assert!(edited["result"]["preview"].is_object(), "{edited}");
        } else {
            for answer in [checked, edited] {
                assert_eq!(reason(&answer), "invalid_parameter");
                assert_eq!(answer["error"]["data"]["place"], "params.edits");
            }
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
        for method in ["config.check", "config.edit"] {
            let params = json!({"revision":disk["result"]["revision"],"edits":[edit]});
            let answer = peer.ask(method, params).await;
            assert_eq!(reason(&answer), expected, "{answer}");
            assert!(!answer.to_string().contains(planted));
        }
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
    let old = &before["result"];
    std::fs::write(old["configuration"]["path"].as_str().unwrap(), &file).unwrap();
    let revision = crewshed_config::inspect::revision(file.as_bytes());
    let refused = client
        .ask("config.reload", json!({"revision":revision}))
        .await;
    assert_eq!(reason(&refused), "config_invalid");
    assert_eq!(&refused["error"]["data"]["problems"], problems);
    assert_eq!(refused["error"]["data"]["problems_omitted"], omitted);
    let live = client.ask("state.get", json!({})).await;
    let config = &live["result"]["configuration"];
    assert_eq!(&config["problems"], problems);
    assert_eq!(config["problems_omitted"], omitted);
    assert_eq!(config["revision"], old["configuration"]["revision"]);
    assert_eq!(config["in_use"]["source"], "last_valid");
    assert_eq!(live["result"]["pools"], old["pools"]);
    assert!(client.ask("core.status", json!({})).await["result"].is_object());
}

#[test]
fn four_pending_inspections_and_thirty_two_queued_leave_room_for_status() {
    use crate::agent::log::AgentLog;
    use crate::service::testing::Folder;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let folder = Folder::new();
        let log = AgentLog::open(&folder.path().join("logs"), 512).unwrap();
        let core = Core::start_with(Limits::default(), |hub| hub.log = Some(log.active_path()));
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
        for _ in 0..4 {
            ids.insert(client.send("config.check", json!({})).await);
        }
        timeout(Duration::from_secs(5), async {
            for method in ["logs.list", "logs.read"] {
                let refused = client.ask(method, json!({})).await;
                assert_eq!(reason(&refused), "busy");
                assert_eq!(refused["error"]["data"]["retry"], "later");
            }
            assert!(client.ask("state.get", json!({})).await["result"].is_object());
        })
        .await
        .unwrap();
        let read = client.send("config.read", json!({})).await;
        ids.insert(read);
        for _ in 0..31 {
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
            if answer["id"] == read {
                assert!(answer["result"]["revision"].is_string());
            } else {
                assert_eq!(answer["result"]["valid"], true);
            }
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

#[tokio::test]
async fn replay_after_disconnect_and_state_events_identify_the_saved_change_even_on_stop() {
    for active in [false, true] {
        let host = if active { running() } else { core() };
        let mut reader = host.peer().await;
        let mut events = host.peer().await;
        events
            .ask("events.subscribe", json!({"topic":"state"}))
            .await;
        let initial = events.read().await;
        let revision = &initial["params"]["snapshot"]["configuration"]["revision"];
        assert!(revision.is_string());
        let file = format!(
            "{}\n# {}a\n",
            TWO_POOLS.replace("runners = 2", "runners = 1"),
            "z".repeat(300)
        );
        let mut params =
            json!({"file":file,"revision":revision,"request_key":"saved","accept":"any"});
        let mut leaving = host.peer().await;
        leaving.send("config.apply", params.clone()).await;
        leaving.write.shutdown().await.unwrap();
        leaving.served.await.unwrap();
        let saved = crewshed_config::inspect::revision(file.as_bytes());
        let mut state = host.shared.state.clone();
        timeout(
            Duration::from_secs(5),
            state.wait_for(|s| s.configuration.revision.as_ref() == Some(&saved)),
        )
        .await
        .unwrap()
        .unwrap();
        params["accept"] = json!("none");
        let first = reader.ask("config.apply", params.clone()).await;
        let id = &first["result"]["operation"]["id"];
        assert!(id.is_string(), "{first}");
        assert_eq!(first["result"]["revision"], saved);
        if active {
            assert_eq!(first["result"]["operation"]["state"], "running");
            reader.ask("runners.stop", json!({"accept":"any"})).await;
        }
        let repeated = reader.ask("config.apply", params.clone()).await;
        let op = &repeated["result"]["operation"];
        assert_eq!(&op["id"], id);
        assert_eq!(op["result"]["applied"], !active);
        assert_eq!(op["result"]["revision"], saved);
        assert_eq!(repeated["result"]["effects"], first["result"]["effects"]);
        let fresh = reader.ask("state.get", json!({})).await;
        let current = &fresh["result"];
        assert_eq!(current["state_revision"], op["state_revision"]);
        let update = timeout(Duration::from_secs(5), async {
            loop {
                let event = events.read().await;
                if event["params"]["state_revision"] == current["state_revision"] {
                    break event;
                }
            }
        })
        .await
        .unwrap();
        let config = &current["configuration"];
        let params_update = &update["params"];
        let content = params_update
            .get("snapshot")
            .unwrap_or(&params_update["changed"]);
        assert_eq!(&content["configuration"], config);
        assert_eq!(
            config["last_apply"]["outcome"],
            if active { "abandoned" } else { "applied" }
        );
        assert_eq!(config["last_apply"]["revision"], saved);
        params["file"] = json!(format!("{file}# different suffix"));
        assert_eq!(
            reason(&reader.ask("config.apply", params).await),
            "request_key_reused"
        );
    }
}

#[tokio::test]
async fn losing_a_slot_needs_confirmation_and_releasing_a_repository_keeps_its_token() {
    let store = Arc::new(MemoryTokenStore::default());
    let key = TokenKey::of("o", "d");
    store.set(&key, &Secret::new("planted".into())).unwrap();
    let host = Core::with_store(
        Limits::default(),
        |hub| {
            hub.fleet.active = true;
            hub.fleet.since = Some(std::time::SystemTime::now());
            let slot = RunnerRef {
                pool: "d".into(),
                slot: 1,
            };
            hub.fleet.loss.runners.push(slot.clone());
            hub.fleet.loss.running_jobs.push(slot);
            hub.publish();
        },
        store.clone(),
    );
    let mut peer = host.peer().await;
    let before = peer.ask("state.get", json!({})).await["result"].clone();
    let path = before["configuration"]["path"].as_str().unwrap();
    let next = TWO_POOLS.rsplit_once("[[pool]]").unwrap().0;
    let mut params =
        json!({"file":next,"revision":before["configuration"]["revision"],"preview":true});
    let predicted = peer.ask("config.apply", params.clone()).await;
    let loss = &predicted["result"]["preview"];
    assert_eq!(loss["runners"], json!([{"pool":"d","slot":1}]));
    assert_eq!(loss["running_jobs"], loss["runners"]);
    params["preview"] = json!(false);
    let rejected = peer.ask("config.apply", params.clone()).await;
    assert_eq!(reason(&rejected), "loss_not_accepted");
    assert_eq!(&rejected["error"]["data"]["preview"], loss);
    assert_eq!(peer.ask("state.get", json!({})).await["result"], before);
    assert_eq!(std::fs::read_to_string(path).unwrap(), TWO_POOLS);
    params["accept"] = json!({"loss":loss});
    let answer = peer.ask("config.apply", params).await;
    assert_eq!(answer["result"]["repositories_released"], json!(["o/d"]));
    assert_eq!(std::fs::read_to_string(path).unwrap(), next);
    assert!(store.get(&key).unwrap().is_some());
}

#[tokio::test]
async fn staging_a_replacement_leaves_ping_responsive_and_rechecks_the_file() {
    let host = core();
    let mut writer = host.peer().await;
    let mut other = host.peer().await;
    let state = writer.ask("state.get", json!({})).await;
    let config = &state["result"]["configuration"];
    let path = std::path::Path::new(config["path"].as_str().unwrap());
    let hold = path.with_file_name("hold-sync");
    let syncing = path.with_file_name("syncing");
    std::fs::write(&hold, []).unwrap();
    let params = json!({"revision":config["revision"], "file":format!("# updated\n{TWO_POOLS}")});
    let mut preview = params.clone();
    preview["preview"] = json!(true);
    let checked = writer.ask("config.apply", preview).await;
    assert!(checked["result"]["preview"].is_object());
    assert!(!syncing.exists());
    writer.send("config.apply", params).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while !syncing.exists() {
            sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(other.ask("core.ping", json!({})).await["result"], json!({}));
        assert_eq!(std::fs::read_to_string(path).unwrap(), TWO_POOLS);
    })
    .await
    .unwrap();
    std::fs::write(path, "competing save").unwrap();
    std::fs::remove_file(hold).unwrap();
    assert_eq!(reason(&writer.read().await), "config_changed");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "competing save");
    assert!(
        std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .all(|file| !file
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp"))
    );
}

#[tokio::test]
async fn a_stalled_commit_serializes_writes_but_allows_queries_and_stops() {
    for stop in [false, true] {
        let host = core();
        let mut writer = host.peer().await;
        let mut other = host.peer().await;
        let state = writer.ask("state.get", json!({})).await;
        let config = &state["result"]["configuration"];
        let path = std::path::Path::new(config["path"].as_str().unwrap());
        let hold = path.with_file_name("hold-commit");
        let committing = path.with_file_name("committing");
        std::fs::write(&hold, []).unwrap();
        let file = TWO_POOLS.replace("runners = 2", "runners = 1");
        let params =
            json!({"revision":config["revision"], "file":file, "request_key":"publishing"});
        writer.send("config.apply", params.clone()).await;
        timeout(Duration::from_secs(3), async {
            while !committing.exists() {
                sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(other.ask("core.ping", json!({})).await["result"], json!({}));
            if stop {
                let collision = other
                    .ask(
                        "runners.stop",
                        json!({"mode":"now", "request_key":"publishing"}),
                    )
                    .await;
                assert_eq!(reason(&collision), "busy");
                let stopped = other.ask("runners.stop", json!({"mode":"now"})).await;
                assert_eq!(stopped["result"]["operation"]["state"], "succeeded");
            }
            let refused = other.ask("config.apply", params).await;
            assert_eq!(reason(&refused), "busy");
            assert_eq!(std::fs::read_to_string(path).unwrap(), TWO_POOLS);
        })
        .await
        .unwrap();
        if !stop {
            std::fs::write(path, "competing save").unwrap();
        }
        std::fs::remove_file(hold).unwrap();
        let answer = timeout(Duration::from_secs(3), writer.read())
            .await
            .unwrap();
        if !stop {
            assert_eq!(reason(&answer), "config_changed");
            assert_eq!(std::fs::read_to_string(path).unwrap(), "competing save");
            continue;
        }
        assert_eq!(std::fs::read_to_string(path).unwrap(), file);
        let saved = crewshed_config::inspect::revision(file.as_bytes());
        let op = &answer["result"]["operation"];
        assert_eq!(op["state"], "cancelled", "{answer}");
        assert_eq!(op["cancelled_by"]["method"], "runners.stop");
        assert_eq!(op["result"]["applied"], false);
        assert_eq!(op["result"]["revision"], saved);
        let fresh = other.ask("state.get", json!({})).await;
        let current = &fresh["result"];
        assert_eq!(current["runners"]["running"], false);
        assert_eq!(current["configuration"]["revision"], saved);
        assert_eq!(
            current["configuration"]["last_apply"]["outcome"],
            "abandoned"
        );
    }
}

#[tokio::test]
async fn writes_validate_text_limits_before_consulting_the_disk() {
    let host = core();
    let mut peer = host.peer().await;
    let read = peer.ask("config.read", json!({})).await;
    let limit = usize::try_from(crewshed_config::MAX_CONFIG_BYTES).unwrap();
    let file = format!("{TWO_POOLS}#{}", "x".repeat(limit - TWO_POOLS.len() - 1));
    let mut params = json!({"file":file,"revision":read["result"]["revision"],"preview":true,"request_key":"k".repeat(200)});
    let preview = peer.ask("config.apply", params.clone()).await;
    assert!(preview["result"]["preview"].is_object(), "{preview}");
    params["file"] = json!(format!("{file}x"));
    let invalid = peer.ask("config.apply", params).await;
    assert_eq!(invalid["error"]["data"]["place"], "params.file");
    assert!(!invalid.to_string().contains("xxxxxxxx"));
    for method in ["config.apply", "config.reload"] {
        let mut params = json!({"revision":"z".repeat(64),"preview":true});
        if method == "config.apply" {
            params["file"] = json!(TWO_POOLS);
        }
        assert_eq!(
            reason(&peer.ask(method, params.clone()).await),
            "config_changed"
        );
        params["revision"] = json!("z".repeat(65));
        let answer = peer.ask(method, params).await;
        assert_eq!(answer["error"]["data"]["place"], "params.revision");
        assert!(!answer.to_string().contains("zzzz"));
    }
}
