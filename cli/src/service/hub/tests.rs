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

#[test]
fn a_client_that_leaves_only_cancels_queued_token_reads() {
    use crewshed_client::params::RemoveTokenParams;
    use crewshed_client::token::Owner;

    let mut rig = Rig::new();
    rig.send(Ask::Tokens(tokens::Request::List));
    for preview in [true, false] {
        rig.send(Ask::Tokens(tokens::Request::Remove(RemoveTokenParams {
            owner: Owner::Organization("o".into()),
            accept: Accept::Any,
            preview,
        })));
    }
    rig.hub.take(ToHub::Left);
    assert_eq!(rig.hub.token_calls.len(), 3);
    drop(rig.answers);
    rig.hub.take(ToHub::Left);
    assert_eq!(rig.hub.token_calls.len(), 1);
    assert!(matches!(
        rig.hub.token_calls.front(),
        Some((
            tokens::Request::Remove(RemoveTokenParams { preview: false, .. }),
            _
        ))
    ));
}
