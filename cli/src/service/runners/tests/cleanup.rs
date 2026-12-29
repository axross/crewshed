use super::*;
use crate::runtime::backend::{BackendError, DiagnosticRecord, ExportOutcome};

fn diagnostic() -> DiagnosticRecord {
    DiagnosticRecord {
        pool: "d".into(),
        directory: "private".into(),
        raw_records: false,
    }
}

fn stale(name: &str) -> FakeContainer {
    FakeContainer {
        name: name.into(),
        diagnostic: false,
    }
}

#[tokio::test(start_paused = true)]
async fn a_retry_keeps_what_the_first_attempt_removed() {
    let case = Case::new();
    case.store
        .set(&TokenKey::of("o", "r"), &Secret::new("planted".into()))
        .unwrap();
    let names = ["r-1-20250101000000000", "d-1-20250101000000000"];
    case.backend
        .state
        .borrow_mut()
        .containers
        .extend(names.map(stale));
    let mut lists = 0;
    case.backend.state.borrow_mut().on_list = Some(Box::new(move |_| {
        lists += 1;
        if lists == 2 {
            panic!("runtime failed after cleaning one pool");
        }
    }));
    case.serve(&NoMonitor, async |shared, mut peer| {
        let start = peer.ask("runners.start", json!({})).await;
        let mut state = shared.state.clone();
        state
            .wait_for(|s| s.runners.restart_due.is_some())
            .await
            .unwrap();
        assert_eq!(state.borrow().removed.as_ref().unwrap().items.len(), 1);
        let done = wait_for(&mut peer, &start).await;
        assert_eq!(done["state"], "succeeded", "{done}");
        let removed = &done["result"]["removed"];
        assert_eq!(removed.as_array().unwrap().len(), 2);
        for name in names {
            assert!(
                removed
                    .as_array()
                    .unwrap()
                    .contains(&json!({"kind":"container","name":name}))
            );
        }
        assert_eq!(
            json!(state.borrow().removed.as_ref().unwrap().items),
            *removed
        );
    })
    .await;
}

#[tokio::test]
async fn repairing_a_skipped_pool_adds_its_cleanup_to_the_state() {
    let case = Case::new();
    let early = "d-1-20250101000000000";
    let late = "r-1-20250101000000000";
    case.backend
        .state
        .borrow_mut()
        .containers
        .extend([stale(early), stale(late)]);
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let mut state = shared.state.clone();
        let first = state.borrow().removed.clone().unwrap();
        assert_eq!(first.items.len(), 1);
        assert_eq!(first.items[0].name, early);
        let repaired = peer
            .ask("tokens.set", json!({"repository":"o/r","token":"planted"}))
            .await;
        assert!(repaired.get("result").is_some(), "{repaired}");
        state.wait_for(|s| s.runners.up == 3).await.unwrap();
        let current = state.borrow();
        let removed = current.removed.as_ref().unwrap();
        assert_eq!(removed.items.len(), 2);
        assert_eq!(removed.items[0], first.items[0]);
        assert_eq!(removed.items[1].name, late);
    })
    .await;
}

#[tokio::test]
async fn a_failed_start_keeps_the_reason_each_pool_was_skipped() {
    let case = Case::new();
    case.folder
        .write("config.toml", &TWO_POOLS.replace("o/d", "o/missing"));
    case.serve(&NoMonitor, async |shared, mut peer| {
        let reply = peer.ask("runners.start", json!({})).await;
        let op = wait_for(&mut peer, &reply).await;
        assert_eq!(op["error"]["reason"], "no_pool_started");
        let state = shared.state.borrow();
        assert!(state.pools.iter().all(|p| p.state == "stopped"));
        assert!(
            state.pools[0]
                .reason
                .as_ref()
                .unwrap()
                .contains("token store failed")
        );
        assert!(state.pools[1].reason.as_ref().unwrap().contains("no token"));
    })
    .await;
}

#[tokio::test]
async fn a_vm_is_a_leftover_only_after_its_release_fails() {
    use crate::runtime::backend::JobHost;

    let case = Case::new();
    let name = "d-1-20250101000000000";
    let host = JobHost {
        pool: "d".into(),
        slot: 1,
    };
    case.serve(&NoMonitor, async |shared, mut peer| {
        let mut previous = json!([]);
        for fails in [false, true, false, true] {
            start(&shared, &mut peer).await;
            let entered = Rc::new(Notify::new());
            let (allow, gate) = watch::channel(false);
            {
                let mut backend = case.backend.state.borrow_mut();
                assert!(backend.hosts.contains(&host));
                backend.job_vms = vec![(host.clone(), name.into())];
                backend.release_gate = Some((entered.clone(), gate));
                backend.release_error = fails.then(|| BackendError::new("release failed"));
            }
            let stopping = peer.ask("runners.stop", json!({"accept":"any"})).await;
            timeout(Duration::from_secs(5), entered.notified())
                .await
                .unwrap();
            let status = peer.ask("core.status", json!({})).await;
            assert_eq!(status["result"]["activity"]["word"], "stopping");
            assert_eq!(status["result"]["leftovers"], previous);
            assert_eq!(json!(shared.state.borrow().leftovers), previous);
            allow.send_replace(true);
            let op = wait_for(&mut peer, &stopping).await;
            let expected = if fails {
                json!([{"kind":"vm","name":name}])
            } else {
                json!([])
            };
            assert_eq!(op["result"]["leftovers"], expected);
            assert_eq!(json!(shared.state.borrow().leftovers), expected);
            previous = expected;
        }
        {
            let mut backend = case.backend.state.borrow_mut();
            backend.release_gate = None;
            backend.release_error = None;
            backend.unexported = true;
            backend.containers.push(stale(name));
        }
        start(&shared, &mut peer).await;
        let state = shared.state.borrow();
        assert!(state.leftovers.is_empty());
        assert_eq!(state.removed.as_ref().unwrap().items[0].name, name);
    })
    .await;
}

#[tokio::test]
async fn restarting_an_idle_slot_requires_acceptance_of_its_newly_held_evidence() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let names = case.backend.running_containers();
        case.backend
            .state
            .borrow_mut()
            .marks
            .get_mut(&names[0])
            .unwrap()
            .job_started = false;
        let retained = case.backend.retained();
        let first = "d-1-20250101000000000";
        let later = "d-1-20250101000000001";
        let unaffected = "r-1-20250101000000000";
        retained.adopt(first, &diagnostic());
        retained.adopt(
            unaffected,
            &DiagnosticRecord {
                pool: "r".into(),
                ..diagnostic()
            },
        );
        let next = format!("{TWO_POOLS}labels = [\"changed\"]\n");
        let disk = peer.ask("config.read", json!({})).await;
        let mut params = json!({"revision":disk["result"]["revision"],"file":next,"preview":true});
        let before = peer.ask("config.apply", params.clone()).await;
        let preview = &before["result"]["preview"];
        assert_eq!(
            preview["evidence"],
            json!([{"pool":"d","name":first}]),
            "{before}"
        );
        for field in ["running_jobs", "unknown_jobs", "runners"] {
            assert_eq!(preview[field], json!([]), "{before}");
        }
        retained.adopt(later, &diagnostic());
        params["preview"] = json!(false);
        params["accept"] = json!({"loss":preview});
        let refused = peer.ask("config.apply", params).await;
        assert_eq!(reason(&refused), "loss_not_accepted", "{refused}");
        let evidence = refused["error"]["data"]["preview"]["evidence"]
            .as_array()
            .unwrap();
        assert_eq!(evidence.len(), 2);
        for name in [first, later] {
            assert!(evidence.contains(&json!({"pool":"d","name":name})));
            assert!(retained.contains(name));
        }
        assert!(retained.contains(unaffected));
        assert_eq!(case.backend.running_containers(), names);
        assert_eq!(case.registrar.seen.borrow().len(), 1);
        assert_eq!(
            std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
            TWO_POOLS
        );
    })
    .await;
}

#[tokio::test]
async fn a_stop_requires_acceptance_of_newly_held_evidence_even_when_export_fails() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let name = "d-1-20250101000000000";
        let retained = case.backend.retained();
        let running = retained.started(name, &diagnostic());
        let before = peer.ask("runners.stop", json!({"preview":true})).await;
        let preview = &before["result"]["preview"];
        assert_eq!(preview["evidence"], json!([]));
        drop(running);
        let refused = peer
            .ask("runners.stop", json!({"accept":{"loss":preview}}))
            .await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        let loss = &refused["error"]["data"]["preview"];
        assert_eq!(loss["evidence"], json!([{"pool":"d","name":name}]));
        assert!(retained.contains(name));
        assert_eq!(
            peer.ask("core.status", json!({})).await["result"]["held_evidence"],
            1
        );
        case.backend
            .state
            .borrow_mut()
            .export_results
            .push_back(ExportOutcome::Failed);
        let stop = peer
            .ask("runners.stop", json!({"accept":{"loss":loss}}))
            .await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
        assert!(!retained.contains(name));
        assert!(case.log.text().contains("Diagnostic gap"));
    })
    .await;
}

async fn stop(peer: &mut Peer) -> Value {
    let reply = peer.ask("runners.stop", json!({"accept":"any"})).await;
    let operation = wait_for(peer, &reply).await;
    assert_eq!(operation["state"], "succeeded", "{operation}");
    operation["result"]["leftovers"].clone()
}

#[tokio::test]
async fn a_failed_batch_keeps_only_guests_whose_removal_and_vm_release_both_failed() {
    let vms = ["d-1-20250101000000000", "d-2-20250101000000000"];
    for release_fails in [false, true] {
        let case = Case::new();
        case.folder.write(
            "config.toml",
            &TWO_POOLS.replace("runners = 1", "runners = 2"),
        );
        case.serve(&NoMonitor, async |shared, mut peer| {
            let reply = peer.ask("runners.start", json!({})).await;
            assert_eq!(wait_for(&mut peer, &reply).await["state"], "succeeded");
            let mut state = shared.state.clone();
            state.wait_for(|s| s.runners.up == 2).await.unwrap();
            let failed = {
                let mut backend = case.backend.state.borrow_mut();
                backend.running.sort();
                let removed = backend.running[0].clone();
                backend.removed_guests.push(removed);
                backend.remove_error = Some(BackendError::new("one guest removal failed"));
                backend.hosts.sort_by_key(|host| host.slot);
                backend.job_vms = backend
                    .hosts
                    .iter()
                    .cloned()
                    .zip(vms.map(String::from))
                    .collect();
                backend.release_error = release_fails.then(|| BackendError::new("release failed"));
                backend.running[1].clone()
            };
            let expected = if release_fails {
                json!([
                    {"kind":"container","name":failed},
                    {"kind":"vm","name":vms[0]},
                    {"kind":"vm","name":vms[1]},
                ])
            } else {
                json!([])
            };
            assert_eq!(stop(&mut peer).await, expected);
            assert_eq!(json!(state.borrow().leftovers), expected);
            if release_fails {
                {
                    let mut backend = case.backend.state.borrow_mut();
                    backend.unexported = true;
                    backend.containers.extend(vms.map(stale));
                }
                let reply = peer.ask("runners.start", json!({})).await;
                assert_eq!(wait_for(&mut peer, &reply).await["state"], "failed");
                assert_eq!(json!(state.borrow().leftovers), expected);
            }
        })
        .await;
    }
}

#[tokio::test]
async fn a_leftover_survives_an_unrelated_start_and_a_failed_cleanup_until_removed() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let name = case.backend.state.borrow().running[0].clone();
        let failure = BackendError::new("removal refused");
        case.backend.state.borrow_mut().remove_error = Some(failure.clone());
        let expected = json!([{"kind":"container","name":name}]);
        assert_eq!(stop(&mut peer).await, expected);
        case.backend
            .state
            .borrow_mut()
            .containers
            .push(FakeContainer {
                name: name.clone(),
                diagnostic: false,
            });
        case.backend.state.borrow_mut().remove_error = None;
        case.folder.write(
            "config.toml",
            &TWO_POOLS.replace("name = \"d\"", "name = \"other\""),
        );
        start(&shared, &mut peer).await;
        assert_eq!(stop(&mut peer).await, expected);
        case.folder.write("config.toml", TWO_POOLS);
        case.backend.state.borrow_mut().remove_error = Some(failure);
        start(&shared, &mut peer).await;
        case.backend.state.borrow_mut().remove_error = None;
        assert_eq!(stop(&mut peer).await, expected);
        start(&shared, &mut peer).await;
        assert_eq!(
            shared.state.borrow().removed.as_ref().unwrap().items[0].name,
            name
        );
        assert_eq!(stop(&mut peer).await, json!([]));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_stop_deadline_does_not_restore_an_already_removed_container() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let ordinary = case.backend.state.borrow().running[0].clone();
        case.backend
            .retained()
            .adopt("d-1-20250101000000000", &diagnostic());
        case.backend.state.borrow_mut().export_gate = Some(Rc::new(tokio::sync::Notify::new()));
        let left = stop(&mut peer).await;
        assert!(
            left.as_array()
                .unwrap()
                .iter()
                .all(|item| item["name"] != ordinary)
        );
        assert!(case.log.text().contains("before the deadline"));
    })
    .await;
}

#[tokio::test]
async fn a_successful_listing_clears_a_leftover_the_operator_already_removed() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        case.backend.state.borrow_mut().remove_error = Some(BackendError::new("removal refused"));
        assert_eq!(stop(&mut peer).await.as_array().unwrap().len(), 1);
        case.backend.state.borrow_mut().remove_error = None;
        start(&shared, &mut peer).await;
        assert!(shared.state.borrow().leftovers.is_empty());
        assert!(
            shared
                .state
                .borrow()
                .removed
                .as_ref()
                .unwrap()
                .items
                .is_empty()
        );
    })
    .await;
}
