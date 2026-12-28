//! the client can leave, repeat or cancel a request independently of the
//! runner jobs and of any later changes to the configuration.

use super::*;

const METHODS: [&str; 3] = ["runners.stop", "runners.restart", "core.stop"];

fn id(answer: &Value) -> &Value {
    let id = &answer["result"]["operation"]["id"];
    assert!(id.is_string(), "{answer}");
    id
}

fn idle(case: &Case) {
    let mut state = case.backend.state.borrow_mut();
    for mark in state.marks.values_mut() {
        mark.job_started = false;
        mark.listening = true;
    }
}

#[tokio::test]
async fn cancelling_each_wait_keeps_the_runners_and_refuses_another_cancel() {
    for method in METHODS {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let params = json!({"mode":"after_jobs","accept":"any","request_key":"wait"});
            let first = peer.ask(method, params.clone()).await;
            let operation = id(&first);
            let mut other = Peer::connect(&shared, 64 * 1024);
            other.hello().await;
            drop(peer);
            let repeated = other.ask(method, params).await;
            assert_eq!(id(&repeated), operation);
            let conflict = other
                .ask(method, json!({"request_key":"wait","accept":"any"}))
                .await;
            assert_eq!(reason(&conflict), "request_key_reused");
            assert_eq!(shared.state.borrow().activity.word, "waiting");
            assert_eq!(
                shared.state.borrow().runners.wanted,
                method == "runners.restart"
            );
            for change in ["runners.start", "runners.restart"] {
                assert_eq!(reason(&other.ask(change, json!({})).await), "busy");
            }
            if method == "core.stop" {
                for preview in [false, true] {
                    let refused = other
                        .ask("runners.stop", json!({"preview":preview,"accept":"any"}))
                        .await;
                    assert_eq!(reason(&refused), "stop_waiting");
                }
            }
            let cancel = json!({"operation":operation});
            let preview = other
                .ask(
                    "operations.cancel",
                    json!({"operation":operation,"preview":true}),
                )
                .await;
            assert_eq!(preview["result"]["preview"]["start"], false);
            let cancelled = other.ask("operations.cancel", cancel.clone()).await;
            assert_eq!(id(&cancelled), operation);
            assert_eq!(cancelled["result"]["operation"]["state"], "cancelled");
            assert_eq!(
                cancelled["result"]["operation"]["cancelled_by"]["method"],
                "operations.cancel"
            );
            assert_eq!(shared.state.borrow().activity.word, "none");
            assert!(shared.state.borrow().runners.wanted);
            assert_eq!(shared.state.borrow().runners.up, 1);
            assert_eq!(
                reason(&other.ask("operations.cancel", cancel).await),
                "not_cancellable"
            );
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_wait_limit_accepts_current_jobs_and_fails_only_those_still_running() {
    for method in METHODS {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let waiting =
                json!({"mode":"after_jobs","wait_limit_seconds":30,"accept":{"max_failed_jobs":0}});
            let refused = peer.ask(method, waiting).await;
            assert_eq!(reason(&refused), "loss_not_accepted");
            let preview = &refused["error"]["data"]["preview"];
            assert_eq!(preview["running_jobs"], json!([{"pool":"d","slot":1}]));
            let request =
                json!({"mode":"after_jobs","wait_limit_seconds":30,"accept":{"loss":preview}});
            let first = peer.ask(method, request).await;
            assert!(
                first["result"]["operation"]["deadline"].is_string(),
                "{first}"
            );
            assert_eq!(shared.state.borrow().activity.word, "waiting");
            tokio::time::advance(Duration::from_secs(29)).await;
            assert_eq!(shared.state.borrow().activity.word, "waiting");
            let op = wait_for(&mut peer, &first).await;
            assert_eq!(op["state"], "succeeded", "{op}");
            assert_eq!(op["result"]["failed_jobs"], preview["running_jobs"]);
            if method == "runners.restart" {
                assert!(shared.state.borrow().runners.wanted);
            }
        })
        .await;
    }
}

#[tokio::test]
async fn waiting_for_jobs_finishes_early_and_another_start_registers_again() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let stop = peer
            .ask("runners.stop", json!({"mode":"after_jobs","accept":"any"}))
            .await;
        assert_eq!(shared.state.borrow().activity.word, "waiting");
        idle(&case);
        let done = timeout(Duration::from_secs(5), wait_for(&mut peer, &stop))
            .await
            .unwrap();
        assert_eq!(done["state"], "succeeded");
        assert_eq!(done["result"]["failed_jobs"], json!([]));
        assert!(!shared.state.borrow().runners.wanted);
        start(&shared, &mut peer).await;
        assert_eq!(case.registrar.seen.borrow().len(), 2);
    })
    .await;
}

#[tokio::test]
async fn a_restart_rejects_a_broken_file_and_pins_the_checked_smaller_plan() {
    let case = Case::new();
    case.store
        .set(&TokenKey::of("o", "r"), &Secret::new("planted".into()))
        .unwrap();
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let first = peer.ask("runners.start", json!({})).await;
        assert_eq!(wait_for(&mut peer, &first).await["state"], "succeeded");
        let mut state = shared.state.clone();
        state.wait_for(|s| s.runners.up == 3).await.unwrap();
        case.folder.write("config.toml", "unknown_planted=1");
        for preview in [true, false] {
            let refused = peer
                .ask("runners.restart", json!({"preview":preview,"accept":"any"}))
                .await;
            assert_eq!(reason(&refused), "config_invalid");
            assert_eq!(state.borrow().runners.up, 3);
        }
        case.folder.write(
            "config.toml",
            &TWO_POOLS.replace("runners = 2", "runners = 1"),
        );
        let idle_only = peer
            .ask("runners.restart", json!({"mode":"if_idle","accept":"any"}))
            .await;
        assert_eq!(reason(&idle_only), "jobs_running");
        let refused = peer
            .ask("runners.restart", json!({"mode":"after_jobs"}))
            .await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        let preview = &refused["error"]["data"]["preview"];
        assert_eq!(preview["runners"], json!([{"pool":"r","slot":2}]));
        assert_eq!(preview["running_jobs"], json!([]));
        let restart = peer
            .ask(
                "runners.restart",
                json!({"mode":"after_jobs","accept":{"loss":preview}}),
            )
            .await;
        assert_eq!(state.borrow().activity.word, "waiting");
        case.folder.write("config.toml", "broken=1");
        idle(&case);
        let done = wait_for(&mut peer, &restart).await;
        assert_eq!(done["state"], "succeeded", "{done}");
        assert_eq!(done["result"]["failed_jobs"], json!([]));
        state.wait_for(|s| s.runners.up == 2).await.unwrap();
        assert_eq!(state.borrow().runners.slots, 2);
        assert_eq!(state.borrow().configuration.status, "valid");
    });
    timeout(Duration::from_secs(15), trial).await.unwrap();
}

#[tokio::test]
async fn a_cancel_ends_a_start_after_acceptance_and_waits_for_its_result() {
    let case = Case::new();
    case.folder.write("hold-start", "");
    case.serve(&NoMonitor, async |shared, mut peer| {
        let first = peer.ask("runners.start", json!({})).await;
        let operation = id(&first);
        let refused = peer
            .ask("operations.cancel", json!({"operation":operation}))
            .await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        let loss = &refused["error"]["data"]["preview"];
        assert_eq!(loss["start"], true);
        let cancel = peer
            .ask(
                "operations.cancel",
                json!({"operation":operation,"accept":{"loss":loss}}),
            )
            .await;
        assert_eq!(id(&cancel), operation);
        let op = wait_for(&mut peer, &first).await;
        assert_eq!(op, cancel["result"]["operation"]);
        assert_eq!(op["state"], "cancelled");
        assert!(!shared.state.borrow().runners.wanted);
    })
    .await;
}

#[tokio::test]
async fn replacing_a_wait_cancels_its_return_and_names_the_caller() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let restart = peer
            .ask("runners.restart", json!({"mode":"after_jobs"}))
            .await;
        assert_eq!(shared.state.borrow().activity.word, "waiting");
        let stop = peer
            .ask("runners.stop", json!({"mode":"after_jobs","accept":"any"}))
            .await;
        let old = wait_for(&mut peer, &restart).await;
        assert_eq!(old["state"], "cancelled");
        assert_eq!(old["cancelled_by"]["method"], "runners.stop");
        let now = peer.ask("runners.stop", json!({"accept":"any"})).await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "cancelled");
        assert_eq!(wait_for(&mut peer, &now).await["state"], "succeeded");
        assert!(!shared.state.borrow().runners.wanted);
    })
    .await;
}

fn stale_container(case: &Case) {
    case.backend
        .state
        .borrow_mut()
        .containers
        .push(FakeContainer {
            name: "d-1-20250101000000000".into(),
            diagnostic: false,
        });
}

#[tokio::test(start_paused = true)]
async fn sleep_and_network_changes_stop_waiting_jobs_without_registering_again() {
    for method in METHODS {
        for cause in ["slept", "network_changed"] {
            let case = Case::new();
            stale_container(&case);
            let signals = Rc::new(FakeSignals::new());
            signals.set_network(network("one"));
            let monitor = SignalMonitor::new(
                signals.clone(),
                &SystemClock,
                &case.log,
                NetworkGate::new(),
                Cadence::default(),
            );
            case.serve(&monitor, async |shared, mut peer| {
                start(&shared, &mut peer).await;
                let first = peer
                    .ask(method, json!({"mode":"after_jobs","accept":"any"}))
                    .await;
                assert_eq!(shared.state.borrow().activity.word, "waiting");
                if cause == "slept" {
                    signals.sleep()
                } else {
                    signals.set_network(network("two"));
                }
                let done = wait_for(&mut peer, &first).await;
                assert_eq!(
                    done["result"]["failed_jobs"],
                    json!([{"pool":"d","slot":1}]),
                    "{done}"
                );
                if method == "runners.restart" {
                    assert_eq!(done["state"], "failed");
                    assert_eq!(done["error"]["reason"], cause);
                    assert_eq!(done["result"]["removed"], json!([]));
                    assert_eq!(
                        shared.state.borrow().removed.as_ref().unwrap().items.len(),
                        1
                    );
                } else {
                    assert_eq!(done["state"], "succeeded");
                }
                assert!(!shared.state.borrow().runners.wanted);
                assert_eq!(case.registrar.seen.borrow().len(), 1);
            })
            .await;
        }
    }
}

#[tokio::test]
async fn a_stop_can_end_a_restart_check_while_the_file_read_is_held() {
    let mut case = Case::new();
    let readers = Arc::new(tokio::sync::Semaphore::new(1));
    case.readers = Some(readers.clone());
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let _held = readers.acquire().await.unwrap();
        let mut other = Peer::connect(&shared, 64 * 1024);
        other.hello().await;
        peer.send("runners.restart", json!({"accept":"any"})).await;
        peer.send("core.status", json!({})).await;
        let status = peer.read().await;
        assert_eq!(status["result"]["runners"]["up"], 1, "{status}");
        assert_eq!(
            reason(&other.ask("runners.restart", json!({"accept":"any"})).await),
            "busy"
        );
        let stop = other.ask("runners.stop", json!({"accept":"any"})).await;
        assert_eq!(reason(&peer.read().await), "busy");
        assert_eq!(wait_for(&mut other, &stop).await["state"], "succeeded");
        assert_eq!(case.registrar.seen.borrow().len(), 1);
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn only_a_preview_releases_its_pending_check_on_disconnect() {
    use tokio::io::AsyncWriteExt;

    for preview in [true, false] {
        let case = Case::new();
        let trial = case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let mut other = Peer::connect(&shared, 64 * 1024);
            other.hello().await;
            let reads = case.store.memory.reads_of(&TokenKey::of("o", "d"));
            let (entered, release) = case.store.hold(reads + 1);
            peer.send(
                "runners.restart",
                json!({"preview":preview,"mode":"after_jobs","request_key":"again"}),
            )
            .await;
            entered.notified().await;
            peer.write.shutdown().await.unwrap();
            peer.served.await.unwrap();
            let check = other.ask("runners.start", json!({})).await;
            if preview {
                assert_eq!(
                    check["result"]["operation"]["state"], "succeeded",
                    "{check}"
                );
            } else {
                assert_eq!(reason(&check), "busy");
            }
            release.send(()).unwrap();
            if !preview {
                let mut state = shared.state.clone();
                state
                    .wait_for(|s| s.activity.word == "waiting")
                    .await
                    .unwrap();
                let again = other
                    .ask(
                        "runners.restart",
                        json!({"mode":"after_jobs","request_key":"again"}),
                    )
                    .await;
                let cancelled = other
                    .ask("operations.cancel", json!({"operation":id(&again)}))
                    .await;
                assert_eq!(cancelled["result"]["operation"]["state"], "cancelled");
            }
        });
        timeout(Duration::from_secs(10), trial).await.unwrap();
    }
}

async fn hold_restart(case: &Case, shared: &Shared, peer: &mut Peer) -> Value {
    start(shared, peer).await;
    case.folder.write("hold-start", "");
    let first = peer.ask("runners.restart", json!({"accept":"any"})).await;
    shared
        .state
        .clone()
        .wait_for(|s| s.activity.word == "starting")
        .await
        .unwrap();
    assert!(case.backend.state.borrow().containers.is_empty());
    first
}

struct StopMonitor {
    trigger: Notify,
    cause: StopReason,
}

impl Monitor for StopMonitor {
    fn begin(&self) {}
    fn hold(&self) {}
    fn release(&self) {}
    fn report(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }
    async fn maintain(&self) -> std::convert::Infallible {
        pending().await
    }
    async fn watch(&self) -> StopReason {
        self.trigger.notified().await;
        self.cause.clone()
    }
}

#[tokio::test]
async fn events_fail_the_second_half_of_a_restart_without_registering_again() {
    let change = crate::macos::watch::NetworkChange {
        from: "one".into(),
        to: "two".into(),
    };
    for (cause, reason) in [
        (StopReason::Slept, "slept"),
        (StopReason::NetworkChanged(change), "network_changed"),
        (StopReason::RestartLimit, "operation_failed"),
    ] {
        let case = Case::new();
        let monitor = StopMonitor {
            trigger: Notify::new(),
            cause,
        };
        let trial = case.serve(&monitor, async |shared, mut peer| {
            let first = hold_restart(&case, &shared, &mut peer).await;
            monitor.trigger.notify_one();
            let done = wait_for(&mut peer, &first).await;
            assert_eq!(done["state"], "failed", "{done}");
            assert_eq!(done["error"]["reason"], reason, "{done}");
            assert_eq!(
                done["result"]["failed_jobs"],
                json!([{"pool":"d","slot":1}])
            );
            let state = shared.state.borrow();
            assert!(!state.runners.wanted);
            assert!(state.runners.restart_due.is_none());
            assert_eq!(case.registrar.seen.borrow().len(), 1);
        });
        timeout(Duration::from_secs(10), trial).await.unwrap();
    }
}

#[tokio::test]
async fn a_stop_during_the_second_half_of_a_restart_counts_only_its_own_jobs() {
    let case = Case::new();
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let first = hold_restart(&case, &shared, &mut peer).await;
        let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
        let done = wait_for(&mut peer, &first).await;
        assert_eq!(done["state"], "cancelled");
        assert_eq!(done["cancelled_by"]["method"], "runners.stop");
        assert_eq!(
            done["result"]["failed_jobs"],
            json!([{"pool":"d","slot":1}])
        );
        let stopped = wait_for(&mut peer, &stop).await;
        assert_eq!(stopped["result"]["failed_jobs"], json!([]));
        assert!(!shared.state.borrow().runners.wanted);
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_stop_during_the_first_half_of_a_restart_ends_the_return() {
    for method in ["runners.stop", "core.stop"] {
        let case = Case::new();
        stale_container(&case);
        case.backend.state.borrow_mut().stop_hangs = true;
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let first = peer.ask("runners.restart", json!({"accept":"any"})).await;
            assert_eq!(shared.state.borrow().activity.word, "stopping");
            let refused = peer
                .ask(
                    "operations.cancel",
                    json!({"operation":id(&first),"accept":"any"}),
                )
                .await;
            assert_eq!(reason(&refused), "not_cancellable");
            let preview = peer.ask(method, json!({"preview":true})).await;
            assert_eq!(preview["result"]["preview"]["start"], true);
            let mut other = Peer::connect(&shared, 64 * 1024);
            other.hello().await;
            let stop = peer
                .ask(method, json!({"accept":{"max_failed_jobs":0}}))
                .await;
            let (cancelled, stopped) =
                tokio::join!(wait_for(&mut peer, &first), wait_for(&mut other, &stop));
            assert_eq!(cancelled["state"], "cancelled");
            assert_eq!(
                cancelled["result"]["failed_jobs"],
                json!([{"pool":"d","slot":1}])
            );
            assert_eq!(cancelled["result"]["removed"], json!([]));
            assert_eq!(
                shared.state.borrow().removed.as_ref().unwrap().items.len(),
                1
            );
            assert_eq!(stopped["state"], "succeeded");
            assert_eq!(stopped["result"]["failed_jobs"], json!([]));
            assert!(!shared.state.borrow().runners.wanted);
            assert_eq!(case.registrar.seen.borrow().len(), 1);
        })
        .await;
    }
}

#[tokio::test]
async fn deadlines_beyond_the_last_protocol_year_are_refused() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        for method in METHODS {
            for preview in [true, false] {
                let params = json!({
                    "mode":"after_jobs",
                    "preview":preview,
                    "wait_limit_seconds":300_000_000_000_u64,
                    "accept":"any"
                });
                let refused = peer.ask(method, params).await;
                assert_eq!(reason(&refused), "invalid_parameter");
                assert_eq!(
                    refused["error"]["data"]["place"],
                    "params.wait_limit_seconds"
                );
            }
        }
        assert!(shared.state.borrow().operations.is_empty());
        assert_eq!(shared.state.borrow().runners.up, 1);
    })
    .await;
}
