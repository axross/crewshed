//! the exact JSON of representative messages of each kind, written and read back.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fmt::Debug;
use std::num::NonZeroU64;

use crewshed_client::envelope::{Id, JsonRpc, Notification, Outcome, Request, Response};
use crewshed_client::error::{ErrorData, Problem, ReasonCode, RpcError, StoreFault, code};
use crewshed_client::event::{self, Changes, Content, CoreEnding, Ended, Removals, Update};
use crewshed_client::loss::{Accept, Evidence, Loss, RunnerRef};
use crewshed_client::operation::{Operation, OperationState, Progress, Report};
use crewshed_client::params::{
    CancelParams, ClientInfo, HelloParams, RemoveTokenParams, SetTokenParams, StartParams,
    StopMode, StopParams, SubscribeParams, Topic,
};
use crewshed_client::result::{OneOperation, OrPreview, TokenChanged};
use crewshed_client::state::{
    Activity, Diagnostics, Leftover, Migration, OnDemand, PendingRegistration, Pool, Runner,
    Runners, State, StopReason,
};
use crewshed_client::token::{Owner, Token, TokenEntry, TokenError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// `value` is written as exactly `line`, and `line` is read as `value`.
fn exactly<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, line: &str) {
    assert_eq!(serde_json::to_string(value).unwrap(), line);
    assert_eq!(&serde_json::from_str::<T>(line).unwrap(), value);
}

fn pool_ref(slot: u32) -> RunnerRef {
    RunnerRef {
        pool: "web".to_string(),
        slot,
    }
}

#[test]
fn a_request() {
    let exactly = |request: &Request, line: &str| {
        assert_eq!(serde_json::to_string(request).unwrap(), line);
        assert_eq!(&Request::read(line).unwrap(), request);
    };
    exactly(
        &Request {
            jsonrpc: JsonRpc::V2,
            id: Some(Id::Number(1.into())),
            method: "core.hello".to_string(),
            params: Some(
                serde_json::to_value(HelloParams {
                    versions: vec![3],
                    client: ClientInfo {
                        kind: "command_line".to_string(),
                        name: "crewshed".to_string(),
                        version: "1.2.3".to_string(),
                    },
                })
                .unwrap(),
            ),
        },
        concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"core.hello","params":"#,
            r#"{"client":{"kind":"command_line","name":"crewshed","version":"1.2.3"},"versions":[3]}}"#
        ),
    );
    exactly(
        &Request {
            jsonrpc: JsonRpc::V2,
            id: Some(Id::Text("a".to_string())),
            method: "core.ping".to_string(),
            params: None,
        },
        r#"{"jsonrpc":"2.0","id":"a","method":"core.ping"}"#,
    );
}

#[test]
fn the_parameters_a_client_writes() {
    exactly(&StopParams::default(), "{}");
    exactly(
        &StopParams {
            mode: StopMode::AfterJobs,
            wait_limit_seconds: NonZeroU64::new(600),
            preview: true,
            accept: Accept::Any,
            request_key: Some("k".to_string()),
        },
        concat!(
            r#"{"mode":"after_jobs","wait_limit_seconds":600,"preview":true,"#,
            r#""accept":"any","request_key":"k"}"#
        ),
    );
    exactly(&StartParams::default(), "{}");
    exactly(
        &SubscribeParams {
            topic: Topic::State,
            log: None,
        },
        r#"{"topic":"state"}"#,
    );
    exactly(
        &CancelParams {
            operation: "r-1".to_string(),
            preview: false,
            accept: Accept::MaxFailedJobs(2),
        },
        r#"{"operation":"r-1","accept":{"max_failed_jobs":2}}"#,
    );
    exactly(
        &SetTokenParams {
            owner: Owner::Repository("o/r".to_string()),
            token: Token::new("fake-token".to_string()),
        },
        r#"{"repository":"o/r","token":"fake-token"}"#,
    );
    exactly(
        &RemoveTokenParams {
            owner: Owner::Organization("o".to_string()),
            preview: false,
            accept: Accept::Loss(Loss {
                tokens: vec![Owner::Organization("o".to_string())],
                ..Loss::default()
            }),
        },
        concat!(
            r#"{"organization":"o","accept":{"loss":{"runners":[],"running_jobs":[],"#,
            r#""unknown_jobs":[],"build":false,"start":false,"tokens":[{"organization":"o"}],"#,
            r#""evidence":[]}}}"#
        ),
    );
    assert_eq!(
        serde_json::to_value(Accept::Nothing).unwrap(),
        json!("none")
    );
}

#[test]
fn an_answer_with_a_result() {
    let preview: OrPreview<OneOperation> = OrPreview::Preview {
        preview: Loss {
            runners: vec![pool_ref(1)],
            running_jobs: vec![pool_ref(1)],
            start: true,
            evidence: vec![Evidence {
                pool: "web".to_string(),
                name: "runner-web-1".to_string(),
            }],
            ..Loss::default()
        },
    };
    exactly(
        &preview,
        concat!(
            r#"{"preview":{"runners":[{"pool":"web","slot":1}],"#,
            r#""running_jobs":[{"pool":"web","slot":1}],"unknown_jobs":[],"build":false,"#,
            r#""start":true,"tokens":[],"evidence":[{"pool":"web","name":"runner-web-1"}]}}"#
        ),
    );
    exactly(
        &Response {
            jsonrpc: JsonRpc::V2,
            id: Some(Id::Number(2.into())),
            outcome: Outcome::Result(json!({})),
        },
        r#"{"jsonrpc":"2.0","id":2,"result":{}}"#,
    );
    exactly(
        &TokenChanged {
            owner: Owner::Repository("o/r".to_string()),
            state_revision: 7,
        },
        r#"{"repository":"o/r","state_revision":7}"#,
    );
    exactly(
        &TokenEntry {
            owner: Owner::Organization("o".to_string()),
            has_token: true,
            token_error: Some(TokenError {
                reason: ReasonCode::TokenUnreadable.into(),
                next_step: "Set the token again.".to_string(),
            }),
            pools: vec!["web".to_string()],
        },
        concat!(
            r#"{"organization":"o","has_token":true,"token_error":"#,
            r#"{"reason":"token_unreadable","next_step":"Set the token again."},"pools":["web"]}"#
        ),
    );
}

#[test]
fn an_answer_with_an_error() {
    // the form of the protocol page: the place is there also when it is null.
    exactly(
        &Response {
            jsonrpc: JsonRpc::V2,
            id: None,
            outcome: Outcome::Error(Box::new(RpcError {
                code: code::SERVER_ERROR,
                message: "busy".to_string(),
                data: ErrorData {
                    next_step: Some("Wait.".to_string()),
                    ..ErrorData::new(ReasonCode::Busy)
                },
            })),
        },
        concat!(
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32000,"message":"busy","data":"#,
            r#"{"category":"busy","reason":"busy","retry":"later","place":null,"next_step":"Wait."}}}"#
        ),
    );
    exactly(
        &ErrorData {
            problems: Some(vec![Problem {
                path: Some("pool[1]".to_string()),
                line: Some(4),
                message: "an unknown key".to_string(),
            }]),
            problems_omitted: Some(0),
            ..ErrorData::new(ReasonCode::ConfigInvalid)
        },
        concat!(
            r#"{"category":"invalid_input","reason":"config_invalid","retry":"after_change","#,
            r#""place":null,"next_step":null,"problems":[{"path":"pool[1]","line":4,"#,
            r#""message":"an unknown key"}],"problems_omitted":0}"#
        ),
    );
    exactly(
        &ErrorData {
            store: Some(StoreFault {
                kind: "needs_user".to_string(),
                code: Some(-25308),
            }),
            ..ErrorData::new(ReasonCode::StoreFailed)
        },
        concat!(
            r#"{"category":"credential","reason":"store_failed","retry":"after_change","#,
            r#""place":null,"next_step":null,"store":{"kind":"needs_user","code":-25308}}"#
        ),
    );
}

#[test]
fn an_operation() {
    let operation = Operation {
        id: "run-1".to_string(),
        method: "runners.stop".to_string(),
        origin: ClientInfo {
            kind: "command_line".to_string(),
            name: "crewshed".to_string(),
            version: "1".to_string(),
        },
        started_at: "2026-01-02T03:04:05Z".to_string(),
        finished_at: Some("2026-01-02T03:04:06Z".to_string()),
        state: OperationState::Succeeded,
        mode: Some("now".to_string()),
        deadline: None,
        progress: Some(Progress {
            message: "stopped".to_string(),
        }),
        result: Some(Report {
            removed: None,
            pools: None,
            stop_failed: None,
            revision: None,
            applied: None,
            failed_jobs: Some(vec![pool_ref(2)]),
            leftovers: Some(vec![Leftover {
                kind: "container".to_string(),
                name: "c".to_string(),
            }]),
        }),
        error: None,
        cancelled_by: None,
        state_revision: Some(9),
    };
    exactly(
        &OneOperation { operation },
        concat!(
            r#"{"operation":{"id":"run-1","method":"runners.stop","#,
            r#""origin":{"kind":"command_line","name":"crewshed","version":"1"},"#,
            r#""started_at":"2026-01-02T03:04:05Z","finished_at":"2026-01-02T03:04:06Z","#,
            r#""state":"succeeded","mode":"now","progress":{"message":"stopped"},"#,
            r#""result":{"failed_jobs":[{"pool":"web","slot":2}],"#,
            r#""leftovers":[{"kind":"container","name":"c"}]},"state_revision":9}}"#
        ),
    );
}

#[test]
fn a_notification_of_each_method() {
    let changes = Update {
        subscription: "s1".to_string(),
        topic: "state".to_string(),
        state_revision: 8,
        content: Content::Changes {
            previous_state_revision: 7,
            changed: Box::new(Changes {
                activity: Some(Activity {
                    word: "none".to_string(),
                    since: "2026-01-02T03:04:05Z".to_string(),
                    operation: None,
                }),
                runners: Some(Runners {
                    running: false,
                    wanted: false,
                    up: 0,
                    slots: 1,
                    reason: Some(StopReason {
                        code: "by_you".to_string(),
                        message: "stopped".to_string(),
                    }),
                    restart_due: None,
                }),
                pools: vec![Pool {
                    name: "web".to_string(),
                    repository: Some("o/r".to_string()),
                    organization: None,
                    runner_group: None,
                    state: "stopped".to_string(),
                    reason: None,
                    has_token: true,
                    runners_up: 0,
                    slots: 1,
                    runners: vec![Runner {
                        slot: 1,
                        state: "stopped".to_string(),
                        workload: None,
                        workload_kind: None,
                        registered_name: None,
                        reason: None,
                        since: "2026-01-02T03:04:05Z".to_string(),
                    }],
                    labels: Some(vec!["self-hosted".to_string()]),
                    diagnostics: None,
                    on_demand: None,
                }],
                leftovers: Some(Vec::new()),
                ..Changes::default()
            }),
            removed: Removals {
                pools: vec!["old".to_string()],
                ..Removals::default()
            },
        },
    };
    let notification = Notification {
        jsonrpc: JsonRpc::V2,
        method: event::UPDATE.to_string(),
        params: serde_json::to_value(&changes).unwrap(),
    };
    let read: Notification =
        serde_json::from_str(&serde_json::to_string(&notification).unwrap()).unwrap();
    assert_eq!(read, notification);
    exactly(
        &changes,
        concat!(
            r#"{"subscription":"s1","topic":"state","state_revision":8,"#,
            r#""previous_state_revision":7,"changed":{"#,
            r#""activity":{"word":"none","since":"2026-01-02T03:04:05Z"},"#,
            r#""runners":{"running":false,"wanted":false,"up":0,"slots":1,"#,
            r#""reason":{"code":"by_you","message":"stopped"}},"#,
            r#""pools":[{"name":"web","repository":"o/r","state":"stopped","reason":null,"#,
            r#""has_token":true,"runners_up":0,"slots":1,"runners":[{"slot":1,"#,
            r#""state":"stopped","workload":null,"reason":null,"#,
            r#""since":"2026-01-02T03:04:05Z"}],"labels":["self-hosted"],"#,
            r#""diagnostics":null}],"leftovers":[]},"#,
            r#""removed":{"pools":["old"],"images":[],"operations":[],"repositories":[],"organizations":[]}}"#
        ),
    );
    exactly(
        &Notification {
            jsonrpc: JsonRpc::V2,
            method: event::ENDED.to_string(),
            params: serde_json::to_value(Ended {
                subscription: "s1".to_string(),
                reason: "too_large".to_string(),
            })
            .unwrap(),
        },
        concat!(
            r#"{"jsonrpc":"2.0","method":"events.ended","#,
            r#""params":{"reason":"too_large","subscription":"s1"}}"#
        ),
    );
    exactly(
        &Notification {
            jsonrpc: JsonRpc::V2,
            method: event::CORE_ENDING.to_string(),
            params: serde_json::to_value(CoreEnding {
                reason: "stopped".to_string(),
            })
            .unwrap(),
        },
        r#"{"jsonrpc":"2.0","method":"core.ending","params":{"reason":"stopped"}}"#,
    );
}

/// the snapshot of version 2 writes these `null` where there is nothing, and leaves
/// out the others and an empty list of registrations.
#[test]
fn the_fields_taken_over_from_the_snapshot_are_written_as_today() {
    exactly(
        &Migration {
            state: "pending".to_string(),
            at: None,
            reason: None,
        },
        r#"{"state":"pending","at":null,"reason":null}"#,
    );
    exactly(
        &Diagnostics {
            limit: 1,
            written: 0,
            in_sink: None,
            containers: Vec::new(),
            findings: Vec::new(),
            manual_recovery: Vec::new(),
        },
        concat!(
            r#"{"limit":1,"written":0,"in_sink":null,"containers":[],"findings":[],"#,
            r#""manual_recovery":[]}"#
        ),
    );
    exactly(
        &PendingRegistration {
            slot: 1,
            runner_id: None,
            name: "n".to_string(),
        },
        r#"{"slot":1,"runner_id":null,"name":"n"}"#,
    );
    exactly(
        &OnDemand {
            name: "s".to_string(),
            state: "listening".to_string(),
            status: None,
            refused_host: None,
            reason: None,
            store_error_kind: None,
            store_error_code: None,
            cleanup_incomplete: false,
            registrations: Vec::new(),
        },
        r#"{"name":"s","state":"listening","cleanup_incomplete":false}"#,
    );
}

#[test]
fn direct_and_subscribed_snapshots_round_trip_with_or_without_settings() {
    let line = json!({
        "subscription": "s1",
        "topic": "state",
        "state_revision": 1,
        "snapshot": {
            "state_revision": 1,
            "run_id": "r",
            "core_version": "1",
            "activity": {"word": "none", "since": "2026-01-02T03:04:05Z"},
            "runners": {"running": false, "wanted": false, "up": 0, "slots": 0},
            "settings": {
                "start_at_login": {"on": false, "defaulted": true},
                "keep_awake": {"on": true, "defaulted": false},
                "stop_on_network_change": {"on": true, "defaulted": true},
                "resume_after_stop": {"on": false, "defaulted": false}
            },
            "login_entry": {"state": "unverified"},
            "configuration": {
                "path": "/c/config.toml",
                "status": "missing",
                "problems": [],
                "problems_omitted": 0
            },
            "repositories": [],
            "organizations": [],
            "pools": [],
            "images": [],
            "leftovers": [],
            "operations": []
        }
    });
    let mut without_images = line["snapshot"].clone();
    without_images.as_object_mut().unwrap().remove("images");
    let read: State = serde_json::from_value(without_images).unwrap();
    assert!(read.images.is_empty());
    let mut earlier = line.clone();
    let fields = earlier["snapshot"].as_object_mut().unwrap();
    fields.remove("settings");
    fields.remove("login_entry");
    for (message, has_settings) in [(line, true), (earlier, false)] {
        let state: State = serde_json::from_value(message["snapshot"].clone()).unwrap();
        assert_eq!(state.settings_view().is_some(), has_settings);
        assert_eq!(serde_json::to_value(&state).unwrap(), message["snapshot"]);
        let update: Update = serde_json::from_value(message.clone()).unwrap();
        let Content::Snapshot { snapshot } = &update.content else {
            panic!("{update:?}");
        };
        assert_eq!(snapshot.configuration.status, "missing");
        assert_eq!(snapshot.as_ref(), &state);
        assert_eq!(serde_json::to_value(&update).unwrap(), message);
    }
}

#[test]
fn a_value_a_client_reads_may_hold_fields_and_words_it_does_not_know() {
    let preview: OrPreview<OneOperation> = serde_json::from_value(json!({
        "preview": {
            "running_jobs": [{"pool": "web", "slot": 1, "later": 1}],
            "tokens": [{"repository": "o/r", "later": 1}],
            "later": true
        },
        "later": true
    }))
    .unwrap();
    assert!(matches!(preview, OrPreview::Preview { .. }));

    let entry: TokenEntry = serde_json::from_value(json!({
        "repository": "o/r", "has_token": true, "pools": [], "later": {},
        "token_error": {"reason": "a_later_reason", "next_step": "", "later": 1}
    }))
    .unwrap();
    assert_eq!(entry.owner, Owner::Repository("o/r".to_string()));

    let response: Response = serde_json::from_value(json!({
        "jsonrpc": "2.0", "id": 1, "later": 1,
        "error": {"code": -32000, "message": "m", "later": 1, "data": {
            "category": "refused", "reason": "a_later_reason", "retry": "no",
            "place": null, "next_step": null, "later": 1
        }}
    }))
    .unwrap();
    let Outcome::Error(error) = response.outcome else {
        panic!("an error");
    };
    assert_eq!(
        serde_json::to_value(&error.data.reason).unwrap(),
        "a_later_reason"
    );

    let operation: OneOperation = serde_json::from_value(json!({
        "operation": {
            "id": "1", "method": "images.build",
            "origin": {"kind": "gui", "name": "g", "version": "1", "later": 1},
            "started_at": "t", "state": "running", "mode": "a_later_mode",
            "progress": {"message": "m", "percent": 3},
            "result": {"images": []}
        }
    }))
    .unwrap();
    assert_eq!(operation.operation.mode.as_deref(), Some("a_later_mode"));

    let update: Update = serde_json::from_value(json!({
        "subscription": "s", "topic": "state", "state_revision": 2, "later": 1,
        "previous_state_revision": 1,
        "changed": {"later": 1, "activity": {"word": "a_later_word", "since": "t"}},
        "removed": {"later": []}
    }))
    .unwrap();
    assert!(matches!(update.content, Content::Changes { .. }));
}

#[test]
fn the_closed_sets_take_nothing_else() {
    let closed = |result: Result<Value, serde_json::Error>| assert!(result.is_err(), "{result:?}");
    fn read<T: DeserializeOwned + Serialize>(value: Value) -> Result<Value, serde_json::Error> {
        serde_json::from_value::<T>(value).and_then(|read| serde_json::to_value(read))
    }
    closed(read::<ErrorData>(json!({
        "category": "later", "reason": "busy", "retry": "no", "place": null, "next_step": null
    })));
    closed(read::<ErrorData>(json!({
        "category": "busy", "reason": "busy", "retry": "soon", "place": null, "next_step": null
    })));
    closed(read::<OneOperation>(json!({
        "operation": {
            "id": "1", "method": "m", "origin": {"kind": "k", "name": "n", "version": "v"},
            "started_at": "t", "state": "paused"
        }
    })));
    for accept in [
        json!("all"),
        json!({"max_cost": 1}),
        json!({"max_failed_jobs": "1"}),
    ] {
        closed(read::<Accept>(accept));
    }
}
