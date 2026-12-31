//! the requests that the hub answers, on a hub that the test drives itself.

use serde_json::{Value, json};

use super::super::testing::{Folder, RUN_ID, TWO_POOLS, configured, reason, run};
use super::*;

struct Rig {
    hub: Hub,
    waits: Arc<Waits>,
    to: mpsc::UnboundedSender<Response>,
    answers: mpsc::UnboundedReceiver<Response>,
    asked: i64,
}

fn client(name: &str) -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: name.to_string(),
        version: "1".to_string(),
    }
}

fn stop(mode: &str, preview: bool, request_key: Option<&str>) -> Ask {
    Ask::Stop(StopParams {
        mode: serde_json::from_value(json!(mode)).unwrap(),
        wait_limit_seconds: None,
        preview,
        accept: Accept::Nothing,
        request_key: request_key.map(str::to_string),
    })
}

impl Rig {
    fn new() -> Self {
        let folder = Folder::new();
        folder.write("config.toml", TWO_POOLS);
        let (to, answers) = mpsc::unbounded_channel();
        Self {
            hub: Hub::new(run(), configured(&folder)),
            waits: Waits::new(2),
            to,
            answers,
            asked: 0,
        }
    }

    /// hands a request to the hub and gives its id.
    fn send(&mut self, ask: Ask) -> (i64, Flow) {
        self.asked += 1;
        let flow = self.hub.handle(Call {
            origin: client("test"),
            ask,
            reply: Reply {
                id: Id::Number(self.asked.into()),
                to: self.to.clone(),
            },
        });
        (self.asked, flow)
    }

    fn answered(&mut self) -> Option<Value> {
        let answer = self.answers.try_recv().ok()?;
        Some(serde_json::to_value(answer).unwrap())
    }

    fn ask(&mut self, ask: Ask) -> Value {
        let (id, _) = self.send(ask);
        let answer = self.answered().expect("no answer");
        assert_eq!(answer["id"], id);
        answer
    }

    fn wait(&self, operation: &str) -> Ask {
        Ask::Wait(operation.to_string(), Arc::clone(&self.waits))
    }

    /// an operation that runs, as a later slice's waiting stop would be.
    fn running(&mut self) -> String {
        self.hub.operations.start(
            "runners.stop",
            client("other"),
            Some("after_jobs".to_string()),
            SystemTime::now(),
        )
    }
}

#[test]
fn a_failed_migration_write_keeps_its_json_plan_only_while_toml_is_absent() {
    use super::super::config;
    use crate::host_config::{FileStatus, Migration, MigrationFailure, Origin};
    use crate::profile::Profile;

    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    let mut hub = Hub::new(run(), configured(&folder));
    std::fs::remove_file(folder.path().join("config.toml")).unwrap();
    folder.write("config.json", "{}");
    let previous = Arc::make_mut(&mut hub.configured.loaded);
    previous.file = FileStatus::Missing;
    previous.in_use.as_mut().unwrap().origin = Origin::Json;
    previous.migration = Migration::Failed(MigrationFailure::WriteFailed("read only".into()));
    let reload = |hub: &mut Hub| {
        hub.fleet.preparing = true;
        let next = config::load(folder.path(), Profile::Axpc, hub.configured.runner_read());
        hub.loaded(Ok(Some(next)));
    };
    reload(&mut hub);
    assert_eq!(
        hub.configured.loaded.in_use.as_ref().unwrap().origin,
        Origin::Json
    );
    assert!(!folder.path().join("config.toml").exists());
    folder.write("config.toml", "invalid = true");
    reload(&mut hub);
    assert!(hub.configured.loaded.in_use.is_none());
    assert_eq!(hub.configured.loaded.file, FileStatus::Invalid);
    assert_eq!(hub.configured.loaded.migration, Migration::None);
}

#[test]
fn a_system_shutdown_does_not_offer_a_core_stop_operation() {
    let mut rig = Rig::new();
    rig.hub.fleet.active = true;
    rig.hub.shutdown();
    for preview in [true, false] {
        let refused = rig.ask(stop("now", preview, Some("late")));
        assert_eq!(reason(&refused), "core_stopping");
    }
    assert!(rig.hub.operations.listed().is_empty());
}

#[test]
fn an_idle_core_says_that_nothing_runs() {
    let mut rig = Rig::new();
    let status = rig.ask(Ask::Status)["result"].clone();
    assert_eq!(status["state_revision"], 1);
    assert_eq!(status["run_id"], RUN_ID);
    assert_eq!(status["core_version"], "9.9.9");
    assert_eq!(status["activity"]["word"], "none");
    assert_eq!(status["runners"]["running"], false);
    assert_eq!(status["runners"]["wanted"], false);
    assert_eq!(status["runners"]["up"], 0);
    assert_eq!(status["runners"]["slots"], 3);
    assert_eq!(status["runners"]["reason"]["code"], "by_you");
    assert_eq!(status["build_running"], false);
    assert_eq!(status["held_evidence"], 0);
    assert_eq!(status["leftovers"], json!([]));
    assert_eq!(status["operations"], json!([]));
    assert_eq!(rig.ask(Ask::List)["result"]["operations"], json!([]));
}

#[test]
fn a_stop_is_an_operation_that_has_already_succeeded() {
    let mut rig = Rig::new();
    let (_, flow) = rig.send(stop("now", false, None));
    assert_eq!(flow, Flow::End);
    let operation = rig.answered().unwrap()["result"]["operation"].clone();
    assert_eq!(operation["id"], format!("{RUN_ID}-1"));
    assert_eq!(operation["state"], "succeeded");
    let got = rig.ask(Ask::Get(format!("{RUN_ID}-1")));
    assert_eq!(got["result"]["operation"], operation);
    let waited = rig.ask(rig.wait(&format!("{RUN_ID}-1")));
    assert_eq!(waited["result"]["operation"], operation);
}

#[test]
fn a_preview_of_a_stop_changes_nothing() {
    let mut rig = Rig::new();
    let (_, flow) = rig.send(stop("now", true, None));
    assert_eq!(flow, Flow::Continue);
    let preview = rig.answered().unwrap();
    let nothing = serde_json::to_value(Loss::default()).unwrap();
    assert_eq!(preview["result"], json!({ "preview": nothing }));
    assert_eq!(rig.ask(Ask::List)["result"]["operations"], json!([]));
}

#[test]
fn a_stop_must_accept_the_evidence_in_each_pool_by_name() {
    use crewshed_client::loss::Evidence;

    for stop in [Ask::Stop, Ask::StopRunners] {
        let mut rig = Rig::new();
        rig.hub.fleet.active = true;
        let evidence = |pool: &str, name: &str| Evidence {
            pool: pool.into(),
            name: name.into(),
        };
        let current = Loss {
            evidence: vec![evidence("r", "one")],
            ..Loss::default()
        };
        rig.hub.fleet.loss = current.clone();
        for previous in [
            vec![],
            vec![evidence("d", "one")],
            vec![evidence("r", "two")],
        ] {
            let refused = rig.ask(stop(StopParams {
                accept: Accept::Loss(Loss {
                    evidence: previous,
                    ..Loss::default()
                }),
                ..StopParams::default()
            }));
            assert_eq!(reason(&refused), "loss_not_accepted");
            assert_eq!(refused["error"]["data"]["preview"], json!(current));
            assert!(!rig.hub.fleet.stopping);
            assert!(rig.hub.operations.listed().is_empty());
        }
        let accepted = rig.ask(stop(StopParams {
            accept: Accept::Loss(current),
            ..StopParams::default()
        }));
        let operation = &accepted["result"]["operation"];
        assert_eq!(operation["state"], "running");
        assert!(
            operation["progress"]["message"]
                .as_str()
                .unwrap()
                .contains("Stopping")
        );
        assert!(rig.hub.fleet.stopping);
    }
}

#[tokio::test]
async fn a_read_left_by_a_cancelled_start_does_not_own_the_next_start() {
    let mut rig = Rig::new();
    let folder = Folder::new();
    rig.hub.configured = configured(&folder);
    rig.hub.fleet.profile = Some(Profile::Axpc);
    let readers = rig.hub.fleet.readers();
    let first = readers.try_acquire().unwrap();
    let _second = readers.try_acquire().unwrap();
    let start = rig.ask(Ask::Start(Default::default()));
    let operation = &start["result"]["operation"];
    let id = operation["id"].as_str().unwrap().to_string();
    let reading = &operation["progress"]["message"];
    assert!(reading.as_str().unwrap().contains("Reading"));
    tokio::task::yield_now().await;
    assert!(!rig.hub.fleet.reading.is_empty());
    let stop = rig.ask(Ask::StopRunners(StopParams {
        accept: Accept::Any,
        ..StopParams::default()
    }));
    assert_eq!(stop["result"]["operation"]["state"], "running");
    assert!(rig.hub.fleet.reading.is_empty());
    assert_eq!(rig.hub.event(runners::Event::Ended(None)), Flow::Continue);
    let cancelled = rig.ask(Ask::Get(id));
    assert_eq!(cancelled["result"]["operation"]["state"], "cancelled");
    assert!(cancelled["result"]["operation"]["progress"].is_null());
    folder.write("config.toml", TWO_POOLS);
    let next = rig.ask(Ask::Start(Default::default()));
    let id = next["result"]["operation"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(next["result"]["operation"]["state"], "running");
    drop(first);
    let result = rig.hub.fleet.reading.join_next().await.unwrap();
    rig.hub.loaded(result);
    assert!(rig.hub.fleet.launch);
    assert!(rig.hub.fleet.reading.is_empty());
    let launching = rig.ask(Ask::Get(id.clone()));
    let progress = &launching["result"]["operation"]["progress"]["message"];
    assert!(progress.as_str().unwrap().contains("Starting"));
    assert_ne!(progress, reading);
    rig.hub.event(runners::Event::Started);
    let done = rig.ask(Ask::Get(id));
    assert_eq!(done["result"]["operation"]["state"], "succeeded");
    assert!(done["result"]["operation"]["progress"].is_null());
}

#[tokio::test]
async fn a_start_with_an_invalid_file_still_reports_what_the_last_stop_left_behind() {
    use crewshed_client::state::{Leftover, Removed};

    let mut rig = Rig::new();
    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    rig.hub.configured = configured(&folder);
    rig.hub.fleet.profile = Some(Profile::Axpc);
    rig.hub.fleet.since = Some(SystemTime::now());
    rig.hub.fleet.left = vec![Leftover {
        kind: "container".into(),
        name: "kept".into(),
    }];
    rig.hub.fleet.removed = Some(Removed {
        at: "2026-01-01T00:00:00Z".into(),
        items: vec![Leftover {
            kind: "container".into(),
            name: "gone".into(),
        }],
    });
    rig.hub.publish();
    let state = rig.hub.state();
    assert!(state.borrow().removed.is_some());
    folder.write("config.toml", "schema_version = 999");
    let start = rig.ask(Ask::Start(Default::default()));
    let result = rig.hub.fleet.reading.join_next().await.unwrap();
    rig.hub.loaded(result);
    let id = start["result"]["operation"]["id"].as_str().unwrap();
    let done = rig.ask(Ask::Get(id.into()));
    assert_eq!(
        done["result"]["operation"]["error"]["reason"],
        "config_invalid"
    );
    let status = rig.ask(Ask::Status);
    assert_eq!(status["result"]["leftovers"][0]["name"], "kept");
    assert_eq!(state.borrow().leftovers, rig.hub.fleet.left);
    assert!(state.borrow().removed.is_none());
}

#[test]
fn a_pending_retry_explains_why_no_manual_start_is_needed() {
    use crewshed_client::error::ReasonCode;
    let mut rig = Rig::new();
    rig.hub.fleet.active = true;
    rig.hub.event(runners::Event::Ended(Some((
        ReasonCode::OperationFailed,
        SystemTime::now(),
    ))));
    let status = rig.ask(Ask::Status);
    let runners = &status["result"]["runners"];
    assert_eq!(runners["reason"]["code"], "runtime_failure");
    let message = runners["reason"]["message"].as_str().unwrap();
    assert!(message.contains("automatically"));
    assert!(!message.contains("runners start"));
    assert!(runners["restart_due"].is_string());
    assert_eq!(reason(&rig.ask(Ask::Start(Default::default()))), "busy");
}

#[test]
fn the_restart_window_ends_at_the_failure_even_when_cleanup_takes_longer() {
    use crewshed_client::error::ReasonCode;
    use std::time::Duration;

    for elapsed in [599, 600, 601] {
        let mut rig = Rig::new();
        rig.hub.fleet.active = true;
        let first = SystemTime::now() - Duration::from_secs(elapsed + 2);
        for second in [0, 100, 300, elapsed] {
            let failed_at = first + Duration::from_secs(second);
            let ended = runners::Event::Ended(Some((ReasonCode::OperationFailed, failed_at)));
            assert_eq!(rig.hub.event(ended), Flow::Continue);
            if second != elapsed {
                assert!(rig.hub.fleet.deadline().is_some());
                rig.hub.retry();
            }
        }
        assert_eq!(rig.hub.fleet.deadline().is_some(), elapsed > 600);
        assert_eq!(rig.hub.fleet.active, elapsed > 600);
    }
}

#[tokio::test]
async fn shutdown_during_a_start_explains_why_the_start_failed() {
    let mut rig = Rig::new();
    rig.hub.fleet.profile = Some(Profile::Axpc);
    let start = rig.ask(Ask::Start(Default::default()));
    let id = start["result"]["operation"]["id"].as_str().unwrap();
    let (waiting, _) = rig.send(rig.wait(id));
    rig.hub.shutdown();
    assert_eq!(rig.hub.event(runners::Event::Ended(None)), Flow::End);
    let answer = rig.answered().unwrap();
    assert_eq!(answer["id"], waiting);
    let operation = &answer["result"]["operation"];
    assert_eq!(operation["state"], "failed");
    assert_eq!(operation["error"]["reason"], "operation_failed");
    let next = operation["error"]["next_step"].as_str().unwrap();
    assert!(next.contains("shutting down") && next.contains("runners start"));
    let reason = rig.hub.fleet.reason.as_ref().unwrap();
    assert_eq!(reason.code, "core_stopping");
    assert_eq!(reason.message, next);
}

const ONE_POOL_JSON: &str = r#"{"imageName":"actions-runner:local","repositories":[
    {"owner":"o","repository":"r","name":"r","slots":1,"tokenPath":"C:\\no-such.token","volumes":[]}]}"#;

#[tokio::test]
async fn a_runner_start_cannot_migrate_a_file_that_appeared_after_core_launch() {
    let mut rig = Rig::new();
    let folder = Folder::new();
    rig.hub.configured = configured(&folder);
    rig.hub.fleet.profile = Some(Profile::Axpc);
    folder.write("config.json", ONE_POOL_JSON);
    let start = rig.ask(Ask::Start(Default::default()));
    let result = rig.hub.fleet.reading.join_next().await.unwrap();
    rig.hub.loaded(result);
    assert!(!folder.path().join("config.toml").exists());
    let id = start["result"]["operation"]["id"].as_str().unwrap();
    let done = rig.ask(Ask::Get(id.into()));
    assert_eq!(
        done["result"]["operation"]["error"]["reason"],
        "no_configuration"
    );
    assert!(!rig.hub.fleet.launch);
}

#[tokio::test]
async fn a_start_keeps_the_validated_json_when_its_conversion_could_not_be_written() {
    use crate::host_config::{FileStatus, Migration, MigrationFailure, Origin};

    let mut rig = Rig::new();
    let folder = Folder::new();
    folder.write("config.json", ONE_POOL_JSON);
    rig.hub.configured = configured(&folder);
    // model a failed write without changing filesystem permissions.
    std::fs::remove_file(folder.path().join("config.toml")).unwrap();
    let original = Arc::make_mut(&mut rig.hub.configured.loaded);
    original.file = FileStatus::Missing;
    original.in_use.as_mut().unwrap().origin = Origin::Json;
    original.migration = Migration::Failed(MigrationFailure::WriteFailed("read-only".into()));
    let held = original.clone();
    rig.hub.fleet.profile = Some(Profile::Axpc);
    rig.ask(Ask::Start(Default::default()));
    let result = rig.hub.fleet.reading.join_next().await.unwrap();
    rig.hub.loaded(result);
    assert!(rig.hub.fleet.launch);
    assert_eq!(*rig.hub.configured.loaded, held);
    assert!(!folder.path().join("config.toml").exists());
}

#[test]
fn a_request_key_is_compared_without_preview_and_accept() {
    let mut rig = Rig::new();
    let first = rig.ask(stop("now", false, Some("key")));
    // the same request again, with another accepted loss and as a preview
    let mut accepted = stop("now", false, Some("key"));
    if let Ask::Stop(params) = &mut accepted {
        params.accept = Accept::Any;
    }
    let again = rig.ask(accepted);
    assert_eq!(again["result"], first["result"]);
    let preview = rig.ask(stop("now", true, Some("key")));
    assert!(preview["result"]["preview"].is_object(), "{preview}");
    for preview in [false, true] {
        let (_, flow) = rig.send(stop("if_idle", preview, Some("key")));
        assert_eq!(flow, Flow::Continue);
        let refused = rig.answered().unwrap();
        assert_eq!(reason(&refused), "request_key_reused");
        assert_eq!(refused["error"]["data"]["category"], "conflict");
    }
    assert_eq!(
        rig.ask(Ask::List)["result"]["operations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_wait_is_answered_when_its_operation_has_finished() {
    let mut rig = Rig::new();
    let id = rig.running();
    rig.send(rig.wait(&id));
    assert_eq!(rig.answered(), None);
    let running = rig.ask(Ask::Get(id));
    assert_eq!(running["result"]["operation"]["state"], "running");
}

#[test]
fn every_wait_is_answered_before_the_stop_that_ends_the_core() {
    let mut rig = Rig::new();
    let id = rig.running();
    let (first, _) = rig.send(rig.wait(&id));
    let (second, _) = rig.send(rig.wait(&id));
    let (stopped, flow) = rig.send(stop("now", false, None));
    assert_eq!(flow, Flow::End);
    for waiting in [first, second] {
        let answer = rig.answered().unwrap();
        assert_eq!(answer["id"], waiting);
        let operation = &answer["result"]["operation"];
        assert_eq!(operation["state"], "cancelled");
        assert_eq!(operation["cancelled_by"]["method"], "core.stop");
        assert_eq!(operation["cancelled_by"]["origin"]["name"], "test");
        assert_eq!(operation["origin"]["name"], "other");
    }
    assert_eq!(rig.answered().unwrap()["id"], stopped);
    assert_eq!(rig.answered(), None);
}

#[test]
fn the_waits_of_a_connection_that_has_ended_are_dropped() {
    let mut rig = Rig::new();
    let id = rig.running();
    let (other, answers) = mpsc::unbounded_channel();
    rig.hub.handle(Call {
        origin: client("test"),
        ask: rig.wait(&id),
        reply: Reply {
            id: Id::Number(0.into()),
            to: other,
        },
    });
    rig.send(rig.wait(&id));
    drop(answers);
    assert_eq!(rig.hub.waiting.len(), 2);
    assert_eq!(rig.hub.take(ToHub::Left), Flow::Continue);
    assert_eq!(rig.hub.waiting.len(), 1);
    // the dropped wait gave its place back
    assert!(rig.waits.place().is_some());
}

#[test]
fn a_wait_past_the_places_of_its_connection_is_refused_until_one_is_free() {
    let mut rig = Rig::new();
    let first = rig.running();
    let second = rig.running();
    rig.send(rig.wait(&first));
    rig.send(rig.wait(&second));
    let refused = rig.ask(rig.wait(&second));
    assert_eq!(reason(&refused), "wait_limit");
    // a finished operation is answered without a place
    let finished = rig.hub.operations.finish(
        &first,
        Outcome {
            error: None,
            state: OperationState::Succeeded,
            result: None,
            cancelled_by: None,
            state_revision: 1,
        },
        SystemTime::now(),
    );
    rig.hub.settle(finished.as_ref());
    assert!(rig.answered().is_some());
    let waited = rig.ask(rig.wait(&first));
    assert_eq!(waited["result"]["operation"]["state"], "succeeded");
    rig.send(rig.wait(&second));
    assert_eq!(rig.answered(), None);
    assert_eq!(rig.hub.waiting.len(), 2);
}

#[test]
fn a_cancel_of_an_operation_that_waits_for_nothing_is_refused() {
    let mut rig = Rig::new();
    let id = rig.running();
    for preview in [false, true] {
        let refused = rig.ask(Ask::Cancel(CancelParams {
            operation: id.clone(),
            preview,
            accept: Accept::Nothing,
        }));
        assert_eq!(reason(&refused), "not_cancellable");
    }
    let unknown = rig.ask(Ask::Cancel(CancelParams {
        operation: "fedcba9876543210-4".to_string(),
        preview: false,
        accept: Accept::Nothing,
    }));
    assert_eq!(reason(&unknown), "earlier_run");
    assert_eq!(unknown["error"]["data"]["category"], "not_found");
}

#[test]
fn the_revision_moves_only_when_the_state_changes() {
    let mut rig = Rig::new();
    let state = rig.hub.state();
    rig.hub.publish();
    assert_eq!(state.borrow().state_revision, 1);
    rig.running();
    rig.hub.publish();
    assert_eq!(state.borrow().state_revision, 2);
    assert_eq!(state.borrow().operations.len(), 1);
    rig.hub.publish();
    assert_eq!(state.borrow().state_revision, 2);
    assert_eq!(rig.ask(Ask::Status)["result"]["state_revision"], 2);
}

#[tokio::test(start_paused = true)]
async fn only_a_runtime_failure_advances_a_waiting_restart_to_its_start() {
    use crewshed_client::error::ReasonCode;
    use crewshed_client::loss::RunnerRef;
    use runners::Event;

    for event in [
        None,
        Some(ReasonCode::Slept),
        Some(ReasonCode::NetworkChanged),
        Some(ReasonCode::OperationFailed),
    ] {
        for action in ["runners.stop", "runners.restart", "core.stop"] {
            let folder = Folder::new();
            folder.write("config.toml", TWO_POOLS);
            let mut rig = Rig::new();
            rig.hub.configured = configured(&folder);
            let fleet = &mut rig.hub.fleet;
            fleet.active = true;
            fleet.since = Some(SystemTime::now());
            fleet.profile = Some(Profile::Axpc);
            let slot = RunnerRef {
                pool: "d".to_string(),
                slot: 1,
            };
            fleet.loss.runners.push(slot.clone());
            fleet.loss.running_jobs.push(slot.clone());
            let params = StopParams {
                mode: StopMode::AfterJobs,
                accept: Accept::Any,
                ..StopParams::default()
            };
            let answer = match action {
                "runners.stop" => rig.ask(Ask::StopRunners(params)),
                "core.stop" => rig.ask(Ask::Stop(params)),
                _ => {
                    rig.send(Ask::Restart(params));
                    let loaded = rig.hub.fleet.reading.join_next().await.unwrap();
                    rig.hub.loaded(loaded);
                    rig.hub.event(Event::Checked(Ok(vec![slot.clone()])));
                    rig.answered().unwrap()
                }
            };
            assert!(rig.hub.fleet.draining, "{answer}");
            let id = answer["result"]["operation"]["id"]
                .as_str()
                .unwrap()
                .to_string();
            let cause = if let Some(signal) = event {
                rig.hub.event(Event::Signal(signal));
                assert!(rig.hub.fleet.stopping);
                None
            } else {
                Some((ReasonCode::OperationFailed, SystemTime::now()))
            };
            let flow = rig.hub.event(Event::Ended(cause));
            assert_eq!(flow == Flow::End, action == "core.stop");
            assert!(rig.hub.fleet.deadline().is_none());
            let returning = action == "runners.restart" && event.is_none();
            assert_eq!(rig.hub.fleet.launch, returning);
            if returning {
                rig.hub.event(Event::Started);
            }
            let finished = rig.ask(Ask::Get(id));
            let op = &finished["result"]["operation"];
            if let Some(signal) = event
                && action == "runners.restart"
            {
                assert_eq!(op["state"], "failed");
                assert_eq!(op["error"]["reason"], json!(signal));
            } else {
                assert_eq!(op["state"], "succeeded", "{op}");
            }
            assert_eq!(op["result"]["failed_jobs"], json!([slot]), "{op}");
        }
    }
}

#[tokio::test]
async fn only_four_inspections_start_before_the_others_queue() {
    let mut rig = Rig::new();
    for _ in 0..36 {
        rig.send(Ask::Inspect(None));
        rig.hub.start_inspections(Profile::Axpc);
    }
    assert_eq!(rig.hub.inspections.len(), 4);
    assert_eq!(rig.hub.inspection_calls.len(), 32);
}

#[test]
fn an_immediate_reload_publishes_its_revision_even_with_identical_rendered_times() {
    use crewshed_client::state::LastApply;
    let mut rig = Rig::new();
    let hub = &mut rig.hub;
    let last = LastApply {
        revision: hub.configured.revision.clone().unwrap(),
        at: "2026-01-01T00:00:00.000Z".into(),
        outcome: "applied".into(),
        reason: None,
    };
    hub.writes.last = Some(last.clone());
    hub.publish();
    for _ in 0..2 {
        let before = hub.revision();
        let id = hub
            .operations
            .start("config.reload", client("test"), None, SystemTime::now());
        hub.fleet.apply_id = Some(id.clone());
        hub.finish_write(None, None);
        // force the same millisecond in both snapshots.
        hub.writes.last = Some(last.clone());
        hub.publish();
        assert_eq!(hub.revision(), before + 1);
        assert_eq!(
            hub.operations.find(&id).unwrap().state_revision,
            Some(hub.revision())
        );
        hub.publish();
        assert_eq!(hub.revision(), before + 1);
    }
}

#[tokio::test]
async fn a_save_survives_every_stage_of_a_delayed_restart() {
    use crewshed_client::loss::RunnerRef;
    use runners::Event;

    for stage in ["reading", "checking", "waiting", "launching"] {
        let folder = Folder::new();
        folder.write("config.toml", TWO_POOLS);
        let mut rig = Rig::new();
        rig.hub.configured = configured(&folder);
        let fleet = &mut rig.hub.fleet;
        fleet.active = true;
        fleet.since = Some(SystemTime::now());
        fleet.profile = Some(Profile::Axpc);
        let slot = RunnerRef {
            pool: "d".into(),
            slot: 1,
        };
        fleet.loss.runners.push(slot.clone());
        fleet.loss.running_jobs.push(slot.clone());
        rig.send(Ask::Restart(StopParams {
            mode: StopMode::AfterJobs,
            accept: Accept::Any,
            ..StopParams::default()
        }));
        if stage != "reading" {
            let result = rig.hub.fleet.reading.join_next().await.unwrap();
            rig.hub.loaded(result);
        }
        if matches!(stage, "waiting" | "launching") {
            rig.hub.event(Event::Checked(Ok(vec![slot.clone()])));
            assert!(rig.hub.fleet.draining);
        }
        rig.send(Ask::Setting(
            serde_json::from_value(json!({"key":"keep_awake","value":false})).unwrap(),
        ));
        assert!(rig.hub.setting.is_some(), "{stage}");
        if stage == "launching" {
            rig.hub.event(Event::Ended(None));
        }
        let result = settings::finished(&mut rig.hub.setting).await;
        rig.hub.setting_finished(result);
        let saved = configured(&folder);
        assert_ne!(
            saved.revision,
            Some(crewshed_config::inspect::revision(TWO_POOLS.as_bytes()))
        );
        if stage == "reading" {
            let result = rig.hub.fleet.reading.join_next().await.unwrap();
            rig.hub.loaded(result);
        }
        if matches!(stage, "reading" | "checking") {
            rig.hub.event(Event::Checked(Ok(vec![slot])));
        }
        if stage != "launching" {
            rig.hub.event(Event::Ended(None));
        }
        assert!(rig.hub.fleet.launch, "{stage}");
        rig.hub.publish();
        assert_eq!(rig.hub.configured.revision, saved.revision, "{stage}");
        assert!(
            !rig.hub.state().borrow().settings.unwrap().keep_awake.on,
            "{stage}"
        );
    }
}
