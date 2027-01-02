use super::*;

const COMMAND: &str = "diagnostics collect";

#[test]
fn offline_preview_refusal_and_invalid_arguments_never_launch_a_core() {
    let rig = Rig::new();
    let help = rig.run(&["diagnostics", "collect", "--help"]);
    assert_eq!(help.code, 0);
    for option in [
        "--preview",
        "--yes",
        "--max-failed-jobs",
        "--request-key",
        "--no-wait",
    ] {
        assert!(help.out.contains(option), "{help:?}");
    }
    let preview = rig.run(&["diagnostics", "collect", "--preview", "--yes"]);
    valid("error", &preview.refused(3, "no_core"));
    let refusal = piped(
        &rig,
        &["diagnostics", "collect", "--max-failed-jobs", "0"],
        "yes\n",
    );
    valid("error", &refusal.refused(5, "not_confirmed"));
    for key in ["", &"x".repeat(MAX_REQUEST_KEY_CHARS + 1)] {
        rig.run(&["diagnostics", "collect", "--yes", "--request-key", key])
            .refused(2, "invalid_arguments");
    }
    rig.launched_nothing();
    rig.started_nothing();
}

#[test]
fn accepted_collection_starts_a_test_core_and_empty_work_succeeds() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let key = "x".repeat(MAX_REQUEST_KEY_CHARS);
    let args = ["diagnostics", "collect", "--yes", "--request-key", &key];
    let first = rig.run(&args);
    assert_eq!(first.code, 0, "{first:?}");
    assert!(first.err.is_empty(), "{first:?}");
    let done = first.document();
    valid(COMMAND, &done);
    assert_eq!(done["operation"]["method"], "diagnostics.collect");
    assert_eq!(done["operation"]["state"], "succeeded");
    assert_eq!(
        done["operation"]["result"],
        json!({"pools":[],"stop_failed":false})
    );
    assert_eq!(rig.run(&args).document(), done);
    let preview = rig.run(&["diagnostics", "collect", "--preview"]);
    valid(COMMAND, &preview.document());
    assert_eq!(preview.document()["preview"]["evidence"], json!([]));
    let empty = rig.run(&["diagnostics", "collect"]);
    assert_eq!(empty.code, 0, "{empty:?}");
    assert_ne!(empty.document()["operation"]["id"], done["operation"]["id"]);
}

#[cfg(unix)]
mod peer {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    fn run(args: &[&str], json: bool, replies: Vec<(&str, Value, Value)>) -> common::Ran {
        let rig = Rig::new();
        let listener = common::channel(&rig);
        let mut command = if json {
            rig.command(&[])
        } else {
            let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
            command.arg("--test-root").arg(&rig.root);
            command
        };
        command.args(["diagnostics", "collect"]).args(args);
        std::thread::scope(|scope| {
            let server = scope.spawn(move || {
                listener.set_nonblocking(true).unwrap();
                let mut connected = None;
                until(
                    Duration::from_secs(10),
                    "collection client to connect",
                    || {
                        match listener.accept() {
                            Ok((stream, _)) => connected = Some(stream),
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                return false;
                            }
                            Err(error) => panic!("{error}"),
                        }
                        true
                    },
                );
                let stream = connected.unwrap();
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut stream = BufReader::new(stream);
                let mut reply = |method: &str, expected: Option<Value>, mut response: Value| {
                    let mut line = String::new();
                    stream.read_line(&mut line).unwrap();
                    let asked: Value = serde_json::from_str(&line).unwrap();
                    assert_eq!(asked["method"], method);
                    if let Some(expected) = expected {
                        assert_eq!(asked["params"], expected);
                    }
                    response["jsonrpc"] = json!("2.0");
                    response["id"] = asked["id"].clone();
                    writeln!(stream.get_mut(), "{response}").unwrap();
                };
                reply(
                    "core.hello",
                    None,
                    json!({"result":{
                        "version":3,"core_version":env!("CARGO_PKG_VERSION"),"run_id":"r",
                        "methods":["diagnostics.collect","operations.wait"],"topics":[]
                    }}),
                );
                for (method, params, response) in replies {
                    reply(method, Some(params), response);
                }
                assert_eq!(stream.read_line(&mut String::new()).unwrap(), 0);
            });
            let ran = common::ran(&mut command);
            server.join().unwrap();
            ran
        })
    }

    const METHOD: &str = "diagnostics.collect";

    fn running() -> Value {
        json!({"operation":{
            "id":"r-1","method":METHOD,"state":"running",
            "origin":{"kind":"command_line","name":"crewshed","version":"0.0.0-dev"},
            "started_at":"2026-01-01T00:00:00Z",
            "progress":{"message":"Collecting retained evidence."}
        }})
    }

    #[test]
    fn no_wait_prints_the_running_operation_and_sends_no_wait_request() {
        let ran = run(
            &[
                "--yes",
                "--max-failed-jobs",
                "0",
                "--no-wait",
                "--request-key",
                "k",
            ],
            true,
            vec![(
                METHOD,
                json!({"accept":{"max_failed_jobs":0},"request_key":"k"}),
                json!({"result":running()}),
            )],
        );
        assert_eq!(ran.code, 0, "{ran:?}");
        assert!(ran.err.is_empty());
        valid(COMMAND, &ran.document());
        assert_eq!(ran.document(), running());
    }

    #[test]
    fn preview_shows_room_and_noninteractive_refusal_never_retries() {
        for (room, word) in [
            (json!(true), "available"),
            (json!(false), "insufficient"),
            (Value::Null, "unknown"),
        ] {
            let loss = json!({"evidence":[{"pool":"build","name":"vm"}],
                "export_room":[{"pool":"build","room":room}]});
            let preview = || {
                vec![(
                    METHOD,
                    json!({"preview":true}),
                    json!({"result":{"preview":loss}}),
                )]
            };
            let shown = run(&["--preview"], false, preview());
            assert_eq!(shown.code, 0, "{shown:?}");
            for text in ["vm", "build", word, "removal even if export fails"] {
                assert!(shown.out.contains(text), "{shown:?}");
            }
            let value = run(&["--preview"], true, preview()).document();
            valid(COMMAND, &value);
            let mut error =
                RpcError::of(ReasonCode::LossNotAccepted, "confirm", "Check the preview.");
            error.data.preview = Some(Box::new(serde_json::from_value(loss).unwrap()));
            let refusal = run(&[], true, vec![(METHOD, json!({}), json!({"error":error}))]);
            let data = refusal.refused(5, "not_confirmed");
            valid("error", &data);
            assert_eq!(data["preview"], value["preview"]);
            assert_eq!(data["preview"]["export_room"][0]["room"], room);
        }
    }

    fn failed(export: &str, removed: bool, stop_failed: bool, json: bool) -> common::Ran {
        let mut done = running();
        let operation = &mut done["operation"];
        operation["state"] = json!("failed");
        operation["finished_at"] = json!("2026-01-01T00:00:01Z");
        operation["state_revision"] = json!(3);
        operation["error"] = json!({"category":"failed","reason":"operation_failed","retry":"after_change",
            "place":null,"next_step":"Review each outcome."});
        let written = u32::from(matches!(export, "complete" | "gap"));
        operation["result"] = json!({"stop_failed":stop_failed,"pools":[{"pool":"build","written":written,
            "removed":u32::from(removed),"outcomes":[{"name":"vm","export":export,"removed":removed}]}]});
        run(
            &["--yes"],
            json,
            vec![
                (METHOD, json!({"accept":"any"}), json!({"result":running()})),
                (
                    "operations.wait",
                    json!({"operation":"r-1"}),
                    json!({"result":done}),
                ),
            ],
        )
    }

    #[test]
    fn every_collection_failure_keeps_the_operation_alongside_one_error() {
        for (export, removed, stop_failed) in [
            ("gap", true, false),
            ("failed", true, false),
            ("skipped", true, false),
            ("sink_full", true, false),
            ("manual_recovery", false, false),
            ("complete", false, false),
            ("already_exported", false, false),
            ("complete", true, true),
        ] {
            let ran = failed(export, removed, stop_failed, true);
            assert_eq!(ran.code, 13, "{ran:?}");
            let error: Value = serde_json::from_str(&ran.err).unwrap();
            valid("error", &error);
            assert_eq!(error["category"], "failed");
            assert_eq!(error["reason"], "operation_failed");
            assert_eq!(error["retry"], "after_change");
            let value = ran.document();
            valid(COMMAND, &value);
            assert_eq!(value["operation"]["state"], "failed");
            assert_eq!(value["operation"]["result"]["stop_failed"], stop_failed);
            let pool = &value["operation"]["result"]["pools"][0];
            assert_eq!(pool["pool"], "build");
            assert_eq!(
                pool["outcomes"],
                json!([{"name":"vm","export":export,"removed":removed}])
            );
        }
    }

    #[test]
    fn a_masked_target_cannot_be_confirmed_and_an_unknown_export_is_safe_to_print() {
        let ran = run(
            &["--preview"],
            true,
            vec![(
                METHOD,
                json!({"preview":true}),
                json!({"result":{"preview":{"evidence":[{"pool":"build","name":PLANTED}]}}}),
            )],
        );
        assert_ne!(ran.code, 0);
        assert!(ran.out.is_empty());
        assert!(!ran.err.contains(PLANTED));
        let ran = failed(PLANTED, true, false, true);
        assert_eq!(ran.code, 13);
        assert!(!ran.out.contains(PLANTED));
        assert!(!ran.err.contains(PLANTED));
        valid(COMMAND, &ran.document());
    }

    #[test]
    fn a_person_sees_totals_and_each_outcome_without_terminal_controls() {
        let ran = failed("future\x1b[31m", true, true, false);
        assert_eq!(ran.code, 13, "{ran:?}");
        for text in [
            "build",
            "Bundles written 0",
            "Targets removed 1",
            "batch stop failed",
            "vm",
            "future",
            "Removed yes",
        ] {
            assert!(ran.out.contains(text), "{ran:?}");
        }
        assert!(!ran.out.contains('\x1b'));
        assert!(ran.err.contains("Review each outcome."));
    }
}
