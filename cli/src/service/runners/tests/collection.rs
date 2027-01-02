use super::*;
use crate::diagnostics::sink;
use crate::runtime::backend::{BackendError, DiagnosticRecord, ExportOutcome};
use crate::runtime::fake::Call;
use tokio::time::Instant;

const COLLECT: &str = "diagnostics.collect";

fn record(directory: &str) -> DiagnosticRecord {
    DiagnosticRecord {
        pool: "d".into(),
        directory: directory.into(),
        raw_records: true,
    }
}

async fn preview(peer: &mut Peer) -> Value {
    let answer = peer.ask(COLLECT, json!({"preview":true})).await;
    assert!(answer["result"]["preview"].is_object(), "{answer}");
    answer["result"]["preview"].clone()
}

async fn finish(peer: &mut Peer, params: Value) -> Value {
    let reply = peer.ask(COLLECT, params).await;
    wait_for(peer, &reply).await
}

fn failed(operation: &Value) {
    assert_eq!(operation["state"], "failed", "{operation}");
    let error = &operation["error"];
    assert_eq!(error["category"], "failed");
    assert_eq!(error["reason"], "operation_failed");
    assert_eq!(error["retry"], "after_change");
}

#[tokio::test]
async fn every_recorded_destination_must_fit_all_its_new_bundles() {
    let case = Case::new();
    let retained = case.backend.retained();
    retained.adopt("a", &record("old"));
    retained.adopt("b", &record("old"));
    retained.adopt("c", &record("new"));
    let before = retained.views();
    case.serve(&NoMonitor, async |_, mut peer| {
        for (counts, room) in [
            ([None, Some(9)], json!(false)),
            ([Some(10), None], json!(false)),
            ([Some(9), None], Value::Null),
            ([Some(9), Some(8)], json!(true)),
        ] {
            case.backend.state.borrow_mut().bundle_counts = counts.into();
            let loss = preview(&mut peer).await;
            assert_eq!(loss["export_room"], json!([{"pool":"d","room":room}]));
            assert_eq!(
                loss["evidence"],
                json!([{"pool":"d","name":"a"},{"pool":"d","name":"b"},{"pool":"d","name":"c"}])
            );
            assert_eq!(retained.views(), before);
        }
        assert!(
            case.backend
                .state
                .borrow()
                .calls
                .iter()
                .all(|call| matches!(call, Call::CountBundles(_)))
        );
    })
    .await;
}

fn private_folder(case: &Case) -> std::path::PathBuf {
    let directory = case.folder.path().join("sink");
    std::fs::create_dir(&directory).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    sink::checked_sink(directory.to_str().unwrap(), None).unwrap()
}

#[tokio::test]
async fn aliases_share_demand_and_a_ninth_partial_bundle_requires_new_confirmation() {
    let case = Case::new();
    let directory = private_folder(&case);
    let upper = directory.with_file_name("SINK");
    let alias = if upper.is_dir() {
        upper
    } else {
        directory.join(".")
    };
    let retained = case.backend.retained();
    for (name, path) in [("a", &directory), ("b", &alias)] {
        let record = record(path.to_str().unwrap());
        retained.adopt(name, &record);
        let checked = sink::checked_sink(&record.directory, None).unwrap();
        let id = sink::directory_id(&checked).unwrap();
        case.backend
            .state
            .borrow_mut()
            .sink_ids
            .insert(record.directory, Some(id));
    }
    let before = retained.views();
    for _ in 0..8 {
        sink::create_bundle(&directory, "d").unwrap();
    }
    let counts = || {
        let counts = [&directory, &alias].map(|path| Some(sink::count_bundles(path, "d").unwrap()));
        case.backend.state.borrow_mut().bundle_counts = counts.into();
    };
    case.serve(&NoMonitor, async |_, mut peer| {
        counts();
        let loss = preview(&mut peer).await;
        assert_eq!(loss["export_room"][0]["room"], true);
        sink::create_bundle(&directory, "d").unwrap();
        counts();
        let answer = peer.ask(COLLECT, json!({"accept":{"loss":loss}})).await;
        assert_eq!(reason(&answer), "loss_not_accepted");
        assert_eq!(
            answer["error"]["data"]["preview"]["export_room"][0]["room"],
            false
        );
        assert_eq!(retained.views(), before);
        assert_eq!(sink::count_bundles(&directory, "d").unwrap(), 9);
        assert!(
            case.backend
                .state
                .borrow()
                .calls
                .iter()
                .all(|call| matches!(call, Call::CountBundles(_)))
        );
        case.backend
            .state
            .borrow_mut()
            .sink_ids
            .insert(alias.to_str().unwrap().into(), None);
        counts();
        assert_eq!(
            preview(&mut peer).await["export_room"][0]["room"],
            Value::Null
        );
        case.backend
            .state
            .borrow_mut()
            .sink_ids
            .insert(directory.to_str().unwrap().into(), None);
        for counts in [[Some(10), None], [None, Some(10)]] {
            case.backend.state.borrow_mut().bundle_counts = counts.into();
            assert_eq!(preview(&mut peer).await["export_room"][0]["room"], false);
        }
    })
    .await;
}

#[tokio::test]
async fn accepted_room_orders_shortage_unknown_and_available_and_requires_a_prior_count() {
    for (prior, count, allowed) in [
        (Some(true), None, false),
        (Some(true), Some(10), false),
        (None, Some(10), false),
        (None, Some(9), true),
        (Some(false), None, true),
        (Some(false), Some(9), true),
        (None, None, true),
    ] {
        let case = Case::new();
        let retained = case.backend.retained();
        retained.adopt("old", &record("private"));
        case.serve(&NoMonitor, async |_, mut peer| {
            let mut loss = preview(&mut peer).await;
            loss.as_object_mut().unwrap().remove("export_room");
            let missing = peer.ask(COLLECT, json!({"accept":{"loss":loss}})).await;
            assert_eq!(reason(&missing), "loss_not_accepted");
            assert_eq!(
                missing["error"]["data"]["category"],
                "confirmation_required"
            );
            assert_eq!(
                missing["error"]["data"]["preview"]["export_room"][0]["room"],
                true
            );
            loss["export_room"] = json!([{"pool":"d","room":prior}]);
            case.backend
                .state
                .borrow_mut()
                .bundle_counts
                .push_back(count);
            let reply = peer.ask(COLLECT, json!({"accept":{"loss":loss}})).await;
            if allowed {
                assert_eq!(wait_for(&mut peer, &reply).await["state"], "succeeded");
                assert!(!retained.contains("old"));
            } else {
                assert_eq!(reason(&reply), "loss_not_accepted");
                assert_eq!(
                    reply["error"]["data"]["preview"]["export_room"][0]["room"],
                    json!(count.map(|n| n < 10))
                );
                assert!(retained.contains("old"));
                assert!(
                    case.backend
                        .state
                        .borrow()
                        .calls
                        .iter()
                        .all(|call| matches!(call, Call::CountBundles(_)))
                );
            }
        })
        .await;
    }
}

#[tokio::test]
async fn room_entries_need_one_explicit_nullable_boolean_per_pool_within_limits() {
    let case = Case::new();
    case.serve(&NoMonitor, async |_, mut peer| {
        for rooms in [
            json!([{"pool":"d"}]),
            json!([{"pool":"d","room":true},{"pool":"d","room":false}]),
            json!([{"pool":"x".repeat(65),"room":null}]),
        ] {
            let answer = peer
                .ask(COLLECT, json!({"accept":{"loss":{"export_room":rooms}}}))
                .await;
            assert_eq!(reason(&answer), "invalid_parameter", "{answer}");
        }
        let empty = finish(&mut peer, json!({})).await;
        assert_eq!(empty["state"], "succeeded");
        assert_eq!(empty["result"]["pools"], json!([]));
    })
    .await;
}

#[tokio::test]
async fn collection_keeps_the_initial_stop_reason_and_activity_time() {
    for reason in ["by_you", "no_configuration", "invalid_configuration"] {
        let case = Case::new();
        if reason == "no_configuration" {
            std::fs::remove_file(case.folder.path().join("config.toml")).unwrap();
        } else if reason == "invalid_configuration" {
            case.folder.write("config.toml", "unknown_planted = 1");
        }
        case.serve(&NoMonitor, async |_, mut peer| {
            let before = peer.ask("state.get", json!({})).await;
            let runners = &before["result"]["runners"];
            let activity = &before["result"]["activity"];
            assert_eq!(runners["reason"]["code"], reason);
            assert_eq!(finish(&mut peer, json!({})).await["state"], "succeeded");
            let after = peer.ask("state.get", json!({})).await;
            assert_eq!(after["result"]["runners"], *runners);
            assert_eq!(after["result"]["activity"], *activity);

            let gate = Rc::new(Notify::new());
            case.backend.state.borrow_mut().export_gate = Some(gate.clone());
            case.backend.retained().adopt("ended", &record("old"));
            let reply = peer.ask(COLLECT, json!({"accept":"any"})).await;
            let operation = &reply["result"]["operation"];
            let during = peer.ask("state.get", json!({})).await;
            assert_eq!(during["result"]["runners"], *runners);
            assert_eq!(during["result"]["activity"], json!({
                "word":"collecting", "operation":operation["id"], "since":operation["started_at"]
            }));
            gate.notify_one();
            assert_eq!(wait_for(&mut peer, &reply).await["state"], "succeeded");
            let after = peer.ask("state.get", json!({})).await;
            assert_eq!(after["result"]["runners"], *runners);
            assert_eq!(after["result"]["activity"], *activity);
        }).await;
    }
}

#[tokio::test(start_paused = true)]
async fn admission_rechecks_the_names_after_counting_and_skips_running_and_claimed_targets() {
    let case = Case::new();
    let retained = case.backend.retained();
    let record = record("old");
    retained.adopt("free", &record);
    let running = retained.started("running", &record);
    retained.adopt("claimed", &record);
    let _claim = retained.claim("claimed").unwrap();
    let _active = retained.started("active", &record);
    case.serve(&NoMonitor, async |_, mut peer| {
        case.backend.state.borrow_mut().stall_counts = true;
        let loss = preview(&mut peer).await;
        assert_eq!(loss["evidence"], json!([{"pool":"d","name":"free"}]));
        peer.send(COLLECT, json!({"accept":{"loss":loss}})).await;
        let status = peer.ask("core.status", json!({})).await;
        assert_eq!(status["result"]["run_id"], RUN_ID);
        drop(running);
        let refused = peer.read().await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        assert_eq!(
            refused["error"]["data"]["preview"]["evidence"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(case.backend.state.borrow().bundles.is_empty());
        let done = finish(&mut peer, json!({"accept":"any"})).await;
        assert_eq!(done["state"], "succeeded");
        assert_eq!(retained.names(), ["active", "claimed"]);
        let backend = case.backend.state.borrow();
        assert_eq!(
            backend.bundles,
            [
                ("free".into(), record.clone()),
                ("running".into(), record.clone())
            ]
        );
        let deadlines: Vec<_> = backend
            .calls
            .iter()
            .filter_map(|call| match call {
                Call::ExportDiagnostic(_, deadline) => Some(*deadline),
                _ => None,
            })
            .collect();
        assert_eq!(deadlines.len(), 2);
        assert_eq!(deadlines[0], deadlines[1]);
    })
    .await;
}

#[tokio::test]
async fn gaps_and_manual_recovery_fail_even_when_every_managed_container_was_removed() {
    let case = Case::new();
    let retained = case.backend.retained();
    for name in ["a", "b", "c"] {
        retained.adopt(name, &record("old"));
    }
    retained.set_unmanaged("r", vec!["manual".into()]);
    case.backend.state.borrow_mut().export_results = [
        ExportOutcome::Gap,
        ExportOutcome::Failed,
        ExportOutcome::SinkFull,
    ]
    .into();
    case.serve(&NoMonitor, async |_, mut peer| {
        let result = finish(&mut peer, json!({"accept":"any"})).await;
        failed(&result);
        assert_eq!(
            result["result"]["pools"],
            json!([
                {"pool":"d","written":1,"removed":3,"outcomes":[
                    {"name":"a","export":"gap","removed":true},
                    {"name":"b","export":"failed","removed":true},
                    {"name":"c","export":"sink_full","removed":true}]},
                {"pool":"r","written":0,"removed":0,"outcomes":[
                    {"name":"manual","export":"manual_recovery","removed":false}]}
            ])
        );
        assert!(retained.names().is_empty());
        failed(&finish(&mut peer, json!({})).await);
        assert_eq!(retained.unmanaged(), [("r".into(), "manual".into())]);
    })
    .await;
}

#[tokio::test]
async fn each_gap_fails_even_when_removal_succeeds() {
    for (outcome, word, stop_failed, written) in [
        (ExportOutcome::Complete, "complete", true, 1),
        (ExportOutcome::Gap, "gap", false, 1),
        (ExportOutcome::SinkFull, "sink_full", false, 0),
        (ExportOutcome::Failed, "failed", false, 0),
        (ExportOutcome::Skipped, "skipped", false, 0),
    ] {
        let case = Case::new();
        case.backend.retained().adopt("ended", &record("old"));
        case.backend
            .state
            .borrow_mut()
            .export_results
            .push_back(outcome);
        if stop_failed {
            case.backend.state.borrow_mut().stop_error = Some(BackendError::new("planted"));
        }
        case.serve(&NoMonitor, async |_, mut peer| {
            let result = finish(&mut peer, json!({"accept":"any"})).await;
            failed(&result);
            assert_eq!(result["result"]["stop_failed"], stop_failed);
            assert_eq!(
                result["result"]["pools"],
                json!([{
                    "pool":"d","written":written,"removed":1,"outcomes":[
                        {"name":"ended","export":word,"removed":true}
                    ]
                }])
            );
            assert!(!result.to_string().contains("planted"));
        })
        .await;
    }
}

#[tokio::test]
async fn a_failed_batch_stop_does_not_claim_that_each_target_failed_to_stop() {
    let case = Case::new();
    case.backend.retained().adopt("one", &record("old"));
    let mut second = record("new");
    second.pool = "second".into();
    case.backend.retained().adopt("two", &second);
    case.backend.state.borrow_mut().stop_error = Some(BackendError::new("one group unavailable"));
    case.serve(&NoMonitor, async |_, mut peer| {
        let result = finish(&mut peer, json!({"accept":"any"})).await;
        failed(&result);
        assert_eq!(result["result"]["stop_failed"], true);
        let pools = result["result"]["pools"].as_array().unwrap();
        assert_eq!(pools.len(), 2);
        for (pool, name) in pools.iter().zip(["one", "two"]) {
            assert_eq!(
                pool["outcomes"],
                json!([{"name":name,"export":"complete","removed":true}])
            );
        }
    })
    .await;
}

#[tokio::test]
async fn retry_after_an_admitted_partial_export_only_removes_the_target() {
    let case = Case::new();
    let directory = private_folder(&case);
    case.backend
        .retained()
        .adopt("ended", &record(directory.to_str().unwrap()));
    let destination = directory.clone();
    {
        let mut state = case.backend.state.borrow_mut();
        state.admit_failed_export = true;
        state.export_results.push_back(ExportOutcome::Failed);
        state.remove_error = Some(BackendError::new("unavailable"));
        state.on_export = Some(Box::new(move || {
            sink::create_bundle(&destination, "d").unwrap();
        }));
    }
    case.serve(&NoMonitor, async |_, mut peer| {
        let result = finish(&mut peer, json!({"accept":"any"})).await;
        failed(&result);
        let pool = &result["result"]["pools"][0];
        assert_eq!(pool["written"], 0);
        assert_eq!(pool["outcomes"][0]["export"], "failed");
        assert!(case.backend.retained().is_exported("ended"));
        case.backend.state.borrow_mut().remove_error = None;
        let retry = finish(&mut peer, json!({"accept":"any"})).await;
        assert_eq!(retry["state"], "succeeded");
        let pool = &retry["result"]["pools"][0];
        assert_eq!(pool["written"], 0);
        assert_eq!(pool["removed"], 1);
        assert_eq!(pool["outcomes"][0]["export"], "already_exported");
        assert_eq!(sink::count_bundles(&directory, "d").unwrap(), 1);
    })
    .await;
}

#[tokio::test]
async fn removal_retry_needs_no_room_and_writes_no_second_bundle() {
    let case = Case::new();
    let retained = case.backend.retained();
    let directory = private_folder(&case);
    let record = record(directory.to_str().unwrap());
    let sink = sink::checked_sink(&record.directory, None).unwrap();
    for _ in 0..9 {
        sink::create_bundle(&sink, "d").unwrap();
    }
    retained.adopt("ended", &record);
    case.backend
        .state
        .borrow_mut()
        .bundle_counts
        .push_back(Some(sink::count_bundles(&sink, "d").unwrap()));
    case.backend.state.borrow_mut().on_export = Some(Box::new(move || {
        sink::create_bundle(&sink, "d").unwrap();
    }));
    case.backend.state.borrow_mut().remove_error = Some(BackendError::new("planted"));
    case.serve(&NoMonitor, async |_, mut peer| {
        let result = finish(&mut peer, json!({"accept":"any"})).await;
        failed(&result);
        assert!(!result.to_string().contains("bundle-"));
        assert!(!result.to_string().contains("planted"));
        assert!(retained.is_exported("ended"));
        case.backend.state.borrow_mut().remove_error = None;
        let loss = preview(&mut peer).await;
        assert!(loss.get("export_room").is_none());
        let retry = finish(&mut peer, json!({"accept":{"loss":loss}})).await;
        assert_eq!(retry["state"], "succeeded");
        assert_eq!(
            retry["result"]["pools"][0]["outcomes"][0]["export"],
            "already_exported"
        );
        assert_eq!(sink::count_bundles(&directory, "d").unwrap(), 10);
        assert!(retained.names().is_empty());
        assert_eq!(
            case.backend.state.borrow().bundles,
            [("ended".into(), record.clone())]
        );
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_execution_cannot_join_an_earlier_preview_or_another_acceptance() {
    for preview_first in [true, false] {
        let case = Case::new();
        case.backend.retained().adopt("ended", &record("old"));
        case.serve(&NoMonitor, async |shared, mut peer| {
            let mut other = Peer::connect(&shared, 64 * 1024);
            other.hello().await;
            let loss = preview(&mut peer).await;
            let execute = json!({"request_key":"same","accept":{"loss":loss}});
            case.backend.state.borrow_mut().stall_counts = true;
            let mut first = json!({"request_key":"same"});
            if preview_first {
                first = execute.clone();
                first["preview"] = json!(true);
            }
            peer.send(COLLECT, first).await;
            peer.ask("core.status", json!({})).await;
            let refused = other.ask(COLLECT, execute.clone()).await;
            assert_eq!(reason(&refused), "busy", "{refused}");
            peer.read().await;
            case.backend.state.borrow_mut().stall_counts = false;
            case.backend
                .state
                .borrow_mut()
                .bundle_counts
                .push_back(Some(10));
            let fresh = other.ask(COLLECT, execute).await;
            assert_eq!(reason(&fresh), "loss_not_accepted", "{fresh}");
            assert_eq!(
                fresh["error"]["data"]["preview"]["export_room"][0]["room"],
                false
            );
            assert!(case.backend.retained().contains("ended"));
            assert!(case.backend.state.borrow().bundles.is_empty());
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_shared_count_bounds_waiters_and_drops_abandoned_previews() {
    let case = Case::new();
    case.backend.retained().adopt("ended", &record("old"));
    case.backend.state.borrow_mut().stall_counts = true;
    case.serve(&NoMonitor, async |shared, mut peer| {
        let mut other = Peer::connect(&shared, 64 * 1024);
        other.hello().await;
        let params = json!({"preview":true,"request_key":"same"});
        for _ in 0..32 {
            peer.send(COLLECT, params.clone()).await;
        }
        let refused = peer.ask(COLLECT, params).await;
        assert_eq!(reason(&refused), "busy");
        drop(peer);
        tokio::time::sleep(Duration::from_millis(100)).await;
        case.backend.state.borrow_mut().stall_counts = false;
        let loss = preview(&mut other).await;
        assert_eq!(loss["export_room"][0]["room"], true);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn concurrent_keys_share_one_operation_across_disconnect_and_stops_wait_for_it() {
    for (method, active) in [
        ("core.stop", false),
        ("runners.stop", false),
        ("core.stop", true),
        ("runners.stop", true),
    ] {
        let case = Case::new();
        let gate = Rc::new(Notify::new());
        case.backend.state.borrow_mut().stall_counts = true;
        case.backend.state.borrow_mut().export_gate = Some(gate.clone());
        case.serve(&NoMonitor, async |shared, mut peer| {
            if active {
                start(&shared, &mut peer).await;
            }
            case.backend.retained().adopt("ended", &record("old"));
            let mut other = Peer::connect(&shared, 64 * 1024);
            other.hello().await;
            let params = json!({"accept":"any","request_key":"one"});
            let (first, second) = tokio::join!(
                peer.ask(COLLECT, params.clone()),
                other.ask(COLLECT, params.clone())
            );
            assert_eq!(first["result"], second["result"]);
            let op = &first["result"]["operation"];
            assert_eq!(op["state"], "running", "{first}");
            assert!(op["progress"]["message"].is_string());
            drop(peer);
            let replay = other.ask(COLLECT, json!({"request_key":"one"})).await;
            assert_eq!(replay["result"], first["result"]);
            let status = other.ask("core.status", json!({})).await;
            assert_eq!(status["result"]["activity"]["word"], "collecting");
            assert_eq!(status["result"]["runners"]["running"], active);
            for (name, args, expected) in [
                (COLLECT, json!({"preview":true}), "busy"),
                ("runners.start", json!({}), "busy"),
                ("runners.restart", json!({}), "busy"),
                ("config.reload", json!({"revision":"r"}), "busy"),
                (
                    "settings.set",
                    json!({"key":"keep_awake","value":true}),
                    "busy",
                ),
                (
                    "operations.cancel",
                    json!({"operation":op["id"]}),
                    "not_cancellable",
                ),
                (
                    "runners.start",
                    json!({"request_key":"one"}),
                    "request_key_reused",
                ),
            ] {
                let answer = other.ask(name, args).await;
                assert_eq!(reason(&answer), expected, "{answer}");
            }
            let at = Instant::now();
            let stop = other.ask(method, json!({"accept":"any"})).await;
            assert_eq!(stop["result"]["operation"]["state"], "running", "{stop}");
            let id = other
                .send("operations.wait", json!({"operation":op["id"]}))
                .await;
            other
                .send(
                    "operations.wait",
                    json!({"operation":stop["result"]["operation"]["id"]}),
                )
                .await;
            tokio::time::sleep(Duration::from_secs(17)).await;
            assert!(case.backend.retained().contains("ended"));
            gate.notify_one();
            let done = other.read().await;
            assert_eq!(done["id"], id);
            assert_eq!(done["result"]["operation"]["state"], "succeeded");
            assert_eq!(
                other.read().await["result"]["operation"]["state"],
                "succeeded"
            );
            assert!(at.elapsed() <= Duration::from_secs(24));
            assert_eq!(case.backend.state.borrow().bundles.len(), 1);
        })
        .await;
    }
}

#[tokio::test]
async fn masked_or_ambiguous_names_are_never_an_authority_to_remove() {
    let case = Case::new();
    let retained = case.backend.retained();
    retained.adopt("ghp_plantedplantedplantedplanted", &record("private"));
    retained.adopt("<masked>", &record("private"));
    case.serve(&NoMonitor, async |_, mut peer| {
        for params in [json!({"preview":true}), json!({"accept":"any"})] {
            let answer = peer.ask(COLLECT, params).await;
            assert_eq!(reason(&answer), "operation_failed");
            assert!(!answer.to_string().contains("planted"));
        }
        assert!(case.backend.state.borrow().calls.is_empty());
        assert_eq!(retained.names().len(), 2);
    })
    .await;
}
