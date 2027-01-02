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
        with_peer(env!("CARGO_PKG_VERSION"), replies, |rig, _| {
            let mut command = if json {
                rig.command(&[])
            } else {
                let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
                command.arg("--test-root").arg(&rig.root);
                command
            };
            command.args(["diagnostics", "collect"]).args(args);
            common::ran(&mut command)
        })
    }

    fn with_peer(
        version: &str,
        replies: Vec<(&str, Value, Value)>,
        client: impl FnOnce(&Rig, std::sync::mpsc::Receiver<()>) -> common::Ran,
    ) -> common::Ran {
        let rig = Rig::new();
        let listener = common::channel(&rig);
        let (waiting, ready) = std::sync::mpsc::channel();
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
                    if response.is_null() {
                        assert_eq!(method, "operations.wait");
                        waiting.send(()).unwrap();
                        return;
                    }
                    response["jsonrpc"] = json!("2.0");
                    response["id"] = asked["id"].clone();
                    writeln!(stream.get_mut(), "{response}").unwrap();
                };
                reply(
                    "core.hello",
                    None,
                    json!({"result":{
                        "version":3,"core_version":version,"run_id":"r",
                        "methods":["diagnostics.collect","operations.wait"],"topics":[]
                    }}),
                );
                for (method, params, response) in replies {
                    reply(method, Some(params), response);
                }
                assert_eq!(stream.read_line(&mut String::new()).unwrap(), 0);
            });
            let ran = client(&rig, ready);
            server.join().unwrap();
            ran
        })
    }

    const METHOD: &str = "diagnostics.collect";

    #[test]
    fn a_compatible_older_core_is_announced_even_when_json_requires_one_error() {
        for preview in [true, false] {
            let (option, params, result) = if preview {
                ("--preview", json!({"preview":true}), json!({"preview":{}}))
            } else {
                let mut done = running();
                done["operation"]["state"] = json!("succeeded");
                done["operation"]["result"] = json!({"stop_failed":false,"pools":[]});
                ("--yes", json!({"accept":"any"}), done)
            };
            let ran = with_peer(
                "0.0.0-0",
                vec![(METHOD, params, json!({"result":result}))],
                |rig, _| rig.run(&["diagnostics", "collect", option]),
            );
            assert_eq!(ran.code, 0, "{ran:?}");
            valid(COMMAND, &ran.document());
            assert!(ran.err.contains("older than this command"), "{ran:?}");
        }
        let error = RpcError::of(
            ReasonCode::OperationFailed,
            "cannot collect",
            "Check the host.",
        );
        let ran = with_peer(
            "0.0.0-0",
            vec![(METHOD, json!({"accept":"any"}), json!({"error":error}))],
            |rig, _| rig.run(&["diagnostics", "collect", "--yes"]),
        );
        assert_eq!(ran.code, 13, "{ran:?}");
        let error: Value = serde_json::from_str(&ran.err).unwrap();
        valid("error", &error);
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("cannot collect") && message.contains("older than this command"));
    }

    #[test]
    fn an_interrupted_json_wait_announces_the_older_core_before_the_operation_id() {
        let replies = vec![
            (METHOD, json!({"accept":"any"}), json!({"result":running()})),
            ("operations.wait", json!({"operation":"r-1"}), Value::Null),
        ];
        let ran = with_peer("0.0.0-0", replies, |rig, ready| {
            interrupted(
                rig,
                &["--test-place-unread", "diagnostics", "collect", "--yes"],
                &|| ready.try_recv().is_ok(),
            )
        });
        assert_eq!(ran.code, 130, "{ran:?}");
        assert!(ran.out.is_empty(), "{ran:?}");
        let mut lines = ran.err.lines();
        assert!(
            lines.next().unwrap().contains("older than this command"),
            "{ran:?}"
        );
        assert_eq!(
            lines.next(),
            Some("crewshed: interrupted; operation r-1 goes on")
        );
        assert_eq!(lines.next(), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn confirming_on_a_terminal_retries_once_with_the_exact_loss_and_key() {
        use std::process::{Command, Stdio};
        use std::time::Instant;

        let refusal = |room: bool| {
            let mut error =
                RpcError::of(ReasonCode::LossNotAccepted, "confirm", "Check the preview.");
            error.data.preview = Some(Box::new(
                serde_json::from_value(json!({
                    "evidence":[{"pool":"build","name":"vm"}],
                    "export_room":[{"pool":"build","room":room}]
                }))
                .unwrap(),
            ));
            error
        };
        let first = refusal(true);
        let retry = json!({"request_key":"k","accept":{"loss":first.data.preview}});
        let replies = vec![
            (METHOD, json!({"request_key":"k"}), json!({"error":first})),
            (METHOD, retry, json!({"error":refusal(false)})),
        ];
        let ran = with_peer(env!("CARGO_PKG_VERSION"), replies, |rig, _| {
            let began = Instant::now();
            let mut child = Command::new("/usr/bin/script")
                .args([
                    "-q",
                    "/dev/null",
                    env!("CARGO_BIN_EXE_crewshed"),
                    "--test-root",
                ])
                .arg(&rig.root)
                .args([
                    "--test-place-unread",
                    "diagnostics",
                    "collect",
                    "--request-key",
                    "k",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            writeln!(child.stdin.as_mut().unwrap(), "yes").unwrap();
            while child.try_wait().unwrap().is_none() {
                if began.elapsed() > Duration::from_secs(15) {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("collection prompt did not finish");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            common::Ran::of(&child.wait_with_output().unwrap(), began.elapsed())
        });
        assert_eq!(ran.code, 5, "{ran:?}");
        assert_eq!(
            ran.out.matches("Proceed with diagnostics.collect?").count(),
            1
        );
        assert!(
            ran.out.contains("available") && ran.out.contains("insufficient"),
            "{ran:?}"
        );
    }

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
