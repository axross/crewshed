// a release build takes no test root, so these tests are a debug build's
#![cfg(debug_assertions)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

#[path = "../../client/tests/support/schema.rs"]
mod schema;

fn matches_pattern(pattern: &str, _: &str) -> bool {
    panic!("a result schema must not restrict text to a pattern: {pattern}")
}

fn catalogue() -> &'static Value {
    static PRINTED: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    PRINTED.get_or_init(|| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"))
            .args(["--json", "describe"])
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice(&output.stdout).unwrap()
    })
}

#[track_caller]
fn valid(name: &str, document: &Value) {
    let schema = if name == "error" {
        &catalogue()["error"]
    } else {
        &catalogue()["commands"][name]
    };
    if let Err(why) = schema::wrong(schema, schema, document) {
        panic!("{name}: {why}");
    }
}

#[test]
fn describe_prints_its_own_schema_without_looking_for_a_core() {
    valid("describe", catalogue());
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"))
        .args(["--test-root", "unread", "--test-account-unread", "describe"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        *catalogue()
    );
}

use std::time::Duration;

#[cfg(unix)]
use common::Over;
use common::{Rig, can_start, until};
#[cfg(unix)]
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::lock::{self, Lock};
use crewshed_client::params::MAX_REQUEST_KEY_CHARS;
use serde_json::{Value, json};

const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";

fn core_is_gone(rig: &Rig) -> bool {
    !lock::is_held(&rig.places, Lock::Core).unwrap_or(true)
}

const LOG: &str = "crewshed-99991231235959999-1.log";

fn private_log(rig: &Rig, name: &str, text: &str) {
    let folder = rig.places.log_directory();
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join(name), text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(folder.join(name), std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }
}

#[test]
fn offline_logs_are_private_and_keep_the_line_breaks_in_both_formats() {
    let rig = Rig::new();
    let human = |args: &[&str]| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
        command
            .arg("--test-root")
            .arg(&rig.root)
            .arg("logs")
            .args(args);
        let ran = common::ran(&mut command);
        assert_eq!(ran.code, 0, "{ran:?}");
        assert!(!ran.err.contains(PLANTED));
        ran.out
    };
    let path = rig.run(&["logs", "path"]);
    valid("logs path", &path.document());
    assert_eq!(path.document()["path"], json!(rig.places.log_directory()));
    assert_eq!(
        human(&["path"]),
        format!("{}\n", rig.places.log_directory().display())
    );
    assert!(human(&["list"]).is_empty());
    assert!(human(&["show"]).is_empty());
    assert_eq!(
        rig.run(&["logs", "show"]).document(),
        json!({"log":null,"lines":""})
    );
    assert!(!rig.places.log_directory().exists());
    let refusal = rig.run(&["logs", "show", PLANTED]);
    assert!(!refusal.err.contains(PLANTED));
    assert_eq!(
        refusal.refused(9, "invalid_parameter")["place"],
        "params.log"
    );
    valid(
        "error",
        &rig.run(&["logs", "show", LOG]).refused(10, "unknown_log"),
    );
    private_log(&rig, LOG, &format!("label_{PLANTED}\x1b[0m\n\nsecond\n"));
    private_log(&rig, "app-99991231235959999-1.log", "app\n");
    let expected = "<masked>�[0m\n\nsecond\n";
    let listed = rig.run(&["logs", "list"]);
    valid("logs list", &listed.document());
    assert_eq!(listed.document(), json!({"logs":[LOG]}));
    assert_eq!(human(&["list"]), format!("{LOG}\n"));
    let read = rig.run(&["logs", "show"]);
    assert!(!read.err.contains(PLANTED));
    valid("logs show", &read.document());
    assert_eq!(read.document(), json!({"log":LOG,"lines":expected}));
    assert!(read.err.contains("offline"));
    assert_eq!(human(&["show", LOG]), expected);
    std::fs::hard_link(
        rig.places.log_directory().join(LOG),
        rig.root.join("outside"),
    )
    .unwrap();
    rig.run(&["logs", "show", LOG]).refused(10, "unknown_log");
    rig.launched_nothing();
}

#[test]
fn invalid_log_text_fails_without_returning_a_prefix_online_or_offline() {
    let rig = Rig::new();
    private_log(&rig, LOG, "");
    std::fs::write(rig.places.log_directory().join(LOG), b"partial-secret\xff").unwrap();
    let check = |offline| {
        let result = rig.run(&["logs", "show", LOG]);
        let error = result.refused(13, "operation_failed");
        valid("error", &error);
        assert_eq!(error["category"], "failed");
        assert_eq!(error["retry"], "after_change");
        assert!(
            error["next_step"]
                .as_str()
                .unwrap()
                .contains("crewshed logs path")
        );
        assert_eq!(result.err.contains("offline"), offline);
        assert!(!result.err.contains("partial-secret"));
    };
    check(true);
    rig.launched_nothing();
    if can_start() {
        rig.started();
        check(false);
    }
}

#[test]
fn the_active_log_wins_until_the_core_stops() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let started = rig.started();
    let before = rig.run(&["runners", "status"]).document();
    private_log(&rig, LOG, "later\n");
    let active = rig.run(&["logs", "show"]);
    assert_eq!(active.code, 0, "{active:?}");
    assert!(!active.err.contains("offline"));
    assert!(
        active.document()["lines"]
            .as_str()
            .unwrap()
            .contains("Logging to ")
    );
    let listed = rig.run(&["logs", "list"]);
    assert_eq!(
        listed.document()["logs"],
        json!([LOG, active.document()["log"]])
    );
    let named = rig.run(&["logs", "show", LOG]);
    assert_eq!(named.document(), json!({"log":LOG,"lines":"later\n"}));
    let after = rig.run(&["runners", "status"]).document();
    assert_eq!(after["run_id"], started["run_id"]);
    assert_eq!(before["runners"], after["runners"]);
    assert_eq!(rig.run(&["core", "stop"]).code, 0);
    until(Duration::from_secs(5), "core to stop", || {
        core_is_gone(&rig)
    });
    assert_eq!(rig.run(&["logs", "show"]).document(), named.document());
    assert!(core_is_gone(&rig));
}

#[test]
fn the_log_fits_but_its_response_envelope_does_not() {
    let rig = Rig::new();
    private_log(&rig, LOG, &"\\".repeat(8 * 1024 * 1024 - 1));
    let result = rig.run(&["logs", "show"]);
    let error = result.refused(13, "answer_too_large");
    assert!(
        error["next_step"]
            .as_str()
            .unwrap()
            .contains("crewshed logs path")
    );
    rig.launched_nothing();
}

#[cfg(unix)]
#[test]
fn a_silent_core_leaves_the_log_available_offline() {
    let rig = Rig::new();
    private_log(&rig, LOG, "available\n");
    let _silent = common::channel(&rig);
    let result = rig.run(&["logs", "show", LOG]);
    assert!(result.err.contains("offline"));
    assert_eq!(result.document()["lines"], "available\n");
    rig.launched_nothing();
}

#[test]
fn without_a_core_only_a_start_starts_one() {
    let rig = Rig::new();
    let status = rig.run(&["core", "status"]);
    let error = status.refused(3, "no_core");
    valid("error", &error);
    assert_eq!(error["category"], "core_not_running");
    assert_eq!(error["next_step"], "Run `crewshed core start`.");

    let stop = rig.run(&["core", "stop"]);
    assert_eq!(stop.code, 0, "{stop:?}");
    valid("core stop", &stop.document());
    assert_eq!(stop.document(), json!({ "core_running": false }));
    let preview = rig.run(&["core", "stop", "--preview"]);
    assert_eq!((preview.code, preview.document()), (0, stop.document()));

    let preview = rig.run(&["core", "start", "--preview"]);
    assert_eq!(preview.code, 0, "{preview:?}");
    valid("core start", &preview.document());
    let lost = preview.document();
    let lost = lost["preview"].as_object().unwrap();
    for (member, value) in lost {
        assert!(
            *value == json!([]) || *value == json!(false),
            "{member}: {value}"
        );
    }

    for args in [&["runners", "stop"][..], &["runners", "stop", "--preview"]] {
        let stopped = rig.run(args);
        valid("runners stop", &stopped.document());
        assert_eq!((stopped.code, stopped.document()), (0, stop.document()));
    }
    for args in [
        &["runners", "status"][..],
        &["runners", "status", "--follow"],
        &["operations", "list"],
        &["operations", "show", "absent"],
        &["operations", "follow", "absent"],
        &["operations", "cancel", "absent"],
        &["runners", "restart", "--preview"],
    ] {
        rig.run(args).refused(3, "no_core");
    }

    let version = rig.run(&["core", "version"]);
    assert_eq!(version.code, 0, "{version:?}");
    let version = version.document();
    valid("core version", &version);
    assert_eq!(version["command_line"], "0.0.0-dev");
    assert_eq!(version["core"], Value::Null);
    assert_eq!(version["unknown"]["reason"], "no_core");

    rig.launched_nothing();
    rig.started_nothing();
}

#[test]
fn a_status_and_a_version_say_what_runs() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let started = rig.started();
    let status = rig.run(&["core", "status"]).document();
    assert_eq!(status["run_id"], started["run_id"]);
    assert_eq!(status["core_version"], "0.0.0-dev");
    assert_eq!(status["activity"]["word"], "none");
    assert_eq!(status["runners"]["up"], 0);
    assert_eq!(status["runners"]["reason"]["code"], "no_configuration");
    let version = rig.run(&["core", "version"]).document();
    assert_eq!(
        version,
        json!({ "command_line": "0.0.0-dev", "core": "0.0.0-dev", "relation": "same" })
    );
}

#[test]
fn without_json_a_person_reads_the_result() {
    let rig = Rig::new();
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    command
        .arg("--test-root")
        .arg(&rig.root)
        .args(["core", "status"]);
    let status = common::ran(&mut command);
    assert_eq!(status.code, 3, "{status:?}");
    assert!(status.out.is_empty(), "{status:?}");
    assert!(
        status
            .err
            .contains("crewshed: no core runs\nRun `crewshed core start`."),
        "{status:?}"
    );
}

#[test]
fn a_stop_stops_the_core() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    let preview = rig.run(&["core", "stop", "--preview"]);
    assert_eq!(preview.code, 0, "{preview:?}");
    assert!(preview.document()["preview"].is_object());
    assert!(!core_is_gone(&rig));

    let stopped = rig.run(&["core", "stop", "--if-idle", "--request-key", "k"]);
    assert_eq!(stopped.code, 0, "{stopped:?}");
    let operation = &stopped.document()["operation"];
    assert_eq!(operation["method"], "core.stop");
    assert_eq!(operation["state"], "succeeded");
    assert_eq!(operation["origin"]["kind"], "command_line");
    // the command ends once the core is gone, so another can start at once
    assert!(core_is_gone(&rig));
    assert_eq!(rig.started()["started"], true);

    let stopped = rig.run(&["core", "stop", "--no-wait"]);
    assert_eq!(stopped.code, 0, "{stopped:?}");
    assert_eq!(stopped.document()["operation"]["method"], "core.stop");
    until(Duration::from_secs(20), "the core's end", || {
        core_is_gone(&rig)
    });
}

#[test]
fn a_core_of_another_version_is_used_and_named() {
    if !can_start() {
        return;
    }
    for (version, relation, word) in [
        ("0.0.0-alpha", "older", "is older than this command"),
        ("99.0.0", "newer", "is newer than this command"),
    ] {
        let rig = Rig::new();
        let version_arg = format!("--test-core-arg=--test-version={version}");
        let start = rig.run(&[&version_arg, "core", "start"]);
        assert_eq!(start.code, 0, "{start:?}");
        assert_eq!(start.document()["relation"], relation);
        assert!(start.err.contains(word), "{start:?}");
        for command in [&["core", "status"][..], &["core", "version"]] {
            let ran = rig.run(command);
            assert_eq!(ran.code, 0, "{ran:?}");
            assert!(ran.err.contains(word), "{ran:?}");
        }
        assert_eq!(rig.run(&["core", "version"]).document()["core"], version);
        assert_eq!(rig.run(&["core", "stop"]).code, 0);
    }
}

#[test]
fn a_wrong_or_later_command_has_its_exit_code_and_starts_no_core() {
    let rig = Rig::new();
    for command in [
        &["core", "nothing"][..],
        &["tokens", "set", PLANTED],
        &["tokens", "verify", PLANTED],
        &["settings", "set"],
        &["settings", "set", PLANTED, "on"],
        &["settings", "set", "keep_awake", PLANTED],
        &["settings", "unset", PLANTED],
        &["config", "create"],
        &["config", "create", "-", "--revision", PLANTED],
        &["config", "apply", PLANTED],
        &["config", "reload", PLANTED],
        &["config", "reload", "--request-key", ""],
        &["config", "set"],
        &["config", "set", PLANTED],
        &["config", "add-pool", "pool", PLANTED],
        &["runners", "start", PLANTED],
        &["runners", "stop", "--max-failed-jobs", PLANTED],
        &["core", "stop", "--wait-limit", "1m"],
        &["core", "status", PLANTED],
        &["core", PLANTED],
        &["core", "stop", "--wait-limit", PLANTED, "--after-jobs"],
    ] {
        let ran = rig.run(command);
        ran.refused(2, "invalid_arguments");
        assert!(!ran.err.contains(PLANTED), "{ran:?}");
    }
    let ran = rig.run(&["images", "build", PLANTED]);
    ran.refused(15, "unknown_method");
    assert!(!ran.err.contains(PLANTED), "{ran:?}");
    rig.run(&["images", "cancel", PLANTED])
        .refused(15, "unknown_method");
    rig.run(&["host", "check", PLANTED])
        .refused(2, "invalid_arguments");
    let ran = rig.run(&["logs", "show", PLANTED, "--follow"]);
    ran.refused(9, "invalid_parameter");
    assert!(!ran.err.contains(PLANTED));
    rig.started_nothing();
}

/// each `core` command that takes a request key refuses one that no core takes.
fn request_keys_are_refused(rig: &Rig) {
    // a letter that the answers have no run of
    let long = "q".repeat(MAX_REQUEST_KEY_CHARS + 1);
    for verb in ["start", "stop"] {
        for key in ["", &long] {
            let ran = rig.run(&["core", verb, "--request-key", key]);
            let error = ran.refused_with(
                2,
                "invalid_arguments",
                "Give --request-key a key of 1 to 200 characters.",
            );
            assert_eq!(
                error["message"],
                "the key of --request-key is empty or has more than 200 characters"
            );
            assert!(!ran.err.contains("qqqq"), "{ran:?}");
        }
    }
}

#[test]
fn a_request_key_that_no_core_takes_is_a_usage_error_with_and_without_a_core() {
    let rig = Rig::new();
    request_keys_are_refused(&rig);
    rig.launched_nothing();
    rig.started_nothing();
    if !can_start() {
        return;
    }
    rig.started();
    request_keys_are_refused(&rig);
    assert!(!core_is_gone(&rig));
}

#[test]
fn nothing_keeps_a_token_that_was_given_by_mistake() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    for command in [
        &["core", "status", PLANTED][..],
        &["tokens", "set", PLANTED],
        &["runners", "start", PLANTED],
        &["runners", "stop", "--max-failed-jobs", PLANTED],
        &["core", "stop", "--request-key", PLANTED, "--preview"],
    ] {
        let ran = rig.run(command);
        assert!(
            !ran.out.contains(PLANTED) && !ran.err.contains(PLANTED),
            "{ran:?}"
        );
    }
    assert!(!rig.logs().contains(PLANTED));
}

#[cfg(unix)]
struct Reap<'a>(&'a mut std::process::Child);

#[cfg(unix)]
impl Drop for Reap<'_> {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(unix)]
fn interrupted(rig: &Rig, args: &[&str], ready: &dyn Fn() -> bool) -> common::Ran {
    use std::process::{Command, Stdio};

    use common::Ran;

    let mut child = rig
        .command(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let guard = Reap(&mut child);
    until(Duration::from_secs(20), "the wait", ready);
    // the command takes the signal once its runtime runs, a moment after its start
    std::thread::sleep(Duration::from_millis(500));
    let kill = Command::new("/bin/kill")
        .args(["-INT", &guard.0.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    until(Duration::from_secs(5), "exit after SIGINT", || {
        guard.0.try_wait().unwrap().is_some()
    });
    drop(guard);
    Ran::of(&child.wait_with_output().unwrap(), Duration::ZERO)
}

#[cfg(unix)]
#[test]
fn an_interrupt_ends_offline_show_and_check_while_the_file_stalls() {
    use std::process::{Command, Stdio};

    for verb in ["show", "check"] {
        let rig = Rig::new();
        let fifo = rig.root.join("config.toml");
        let opened = rig.root.join("opened");
        assert!(
            Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        // opening the writer confirms the command reached the FIFO. keep it open
        // without sending bytes or EOF until the command has exited.
        let mut writer = Command::new("/bin/sh")
            .args(["-ec", r#"exec 3>"$1"; : >"$2"; read -r hold"#, "writer"])
            .arg(&fifo)
            .arg(&opened)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let _writer = Reap(&mut writer);
        let ran = interrupted(&rig, &["config", verb], &|| opened.exists());
        assert_eq!(ran.code, 130, "{verb}: {ran:?}");
        assert!(ran.err.contains("interrupted"), "{verb}: {ran:?}");
        assert!(ran.out.is_empty(), "{verb}: {ran:?}");
        rig.launched_nothing();
    }
}

#[cfg(unix)]
#[test]
fn an_interrupted_wait_never_prints_an_unverified_operation_argument() {
    use std::io::{BufRead, BufReader, Write};
    for (verb, method) in [
        ("cancel", "operations.cancel"),
        ("follow", "operations.get"),
    ] {
        let rig = Rig::new();
        let listener = common::channel(&rig);
        let (sent, received) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            stream.read_line(&mut line).unwrap();
            let hello: Value = serde_json::from_str(&line).unwrap();
            let answer = json!({"jsonrpc":"2.0","id":hello["id"],"result":{
                "version":3,"core_version":"0.0.0-dev","run_id":"0","methods":[method],"topics":[]
            }});
            writeln!(stream.get_mut(), "{answer}").unwrap();
            line.clear();
            stream.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(asked["method"], method);
            assert_eq!(asked["params"]["operation"], PLANTED);
            sent.send(()).unwrap();
            std::io::copy(&mut stream, &mut std::io::sink()).unwrap();
        });
        let ran = interrupted(&rig, &["operations", verb, PLANTED], &|| {
            received.try_recv().is_ok()
        });
        server.join().unwrap();
        assert_eq!(ran.code, 130);
        assert!(ran.err.contains("interrupted"));
        assert!(!ran.err.contains(PLANTED) && !ran.out.contains(PLANTED));
    }
}

#[cfg(unix)]
#[test]
fn an_interrupted_cancel_without_progress_names_only_a_matching_operation() {
    use std::io::{BufRead, BufReader, Write};

    for (version, topics, argument) in [
        (5, json!(["state"]), "0-1"),
        (3, json!([]), "0-1"),
        (5, json!([]), PLANTED),
    ] {
        let rig = Rig::new();
        let listener = common::channel(&rig);
        let (sent, received) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let mut read = |method: &str, result: Option<Value>| {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(asked["method"], method);
                if method != "core.hello" {
                    assert_eq!(asked["params"]["operation"], argument);
                }
                if let Some(result) = result {
                    let reply = json!({"jsonrpc":"2.0","id":asked["id"],"result":result});
                    writeln!(stream.get_mut(), "{reply}").unwrap();
                }
            };
            read(
                "core.hello",
                Some(json!({
                    "version":version,"core_version":"0.0.0-dev","run_id":"0",
                    "methods":["operations.cancel","operations.get"],"topics":topics
                })),
            );
            read("operations.cancel", None);
            read(
                "operations.get",
                Some(json!({"operation":{
                    "id":"0-1","method":"runners.start","state":"running",
                    "origin":{"kind":"command_line","name":"crewshed","version":"0.0.0-dev"},
                    "started_at":"2026-01-01T00:00:00Z"
                }})),
            );
            sent.send(()).unwrap();
            std::io::copy(&mut stream, &mut std::io::sink()).unwrap();
        });
        let ran = interrupted(&rig, &["operations", "cancel", argument], &|| {
            received.try_recv().is_ok()
        });
        server.join().unwrap();
        assert_eq!(ran.code, 130);
        assert_eq!(ran.err.contains("operation 0-1"), argument == "0-1");
        assert!(!ran.err.contains(PLANTED) && !ran.out.contains(PLANTED));
    }
}

#[cfg(unix)]
#[test]
fn an_interrupted_wait_ends_with_130() {
    if !can_start() {
        return;
    }
    // a start that waits for a core that does not answer
    let rig = Rig::new();
    let ran = interrupted(
        &rig,
        &["--test-core-arg=--test-silent", "core", "start"],
        &|| !core_is_gone(&rig),
    );
    assert_eq!(ran.code, 130, "{ran:?}");
    assert!(ran.err.contains("interrupted"), "{ran:?}");

    let rig = Rig::new();
    token_configuration(&rig);
    assert_eq!(
        piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED).code,
        0
    );
    let gate = rig.root.join("hold-start");
    std::fs::write(&gate, "").unwrap();
    let running = || rig.run(&["operations", "list"]).document()["operations"][0].clone();
    let ran = interrupted(&rig, &["runners", "start"], &|| {
        running()["state"] == "running"
    });
    let id = running()["id"].as_str().unwrap().to_string();
    assert_eq!(ran.code, 130, "{ran:?}");
    assert!(ran.err.contains(&id), "{ran:?}");
    std::fs::remove_file(gate).unwrap();
    let done = rig.run(&["operations", "follow", &id]);
    assert_eq!(done.code, 0, "{done:?}");
    assert_eq!(done.document()["operation"]["state"], "succeeded");
    assert_eq!(rig.run(&["core", "stop", "--yes"]).code, 0);
    drop(rig);

    // a stop that waits for the core to be gone: the operation is named
    let rig = Rig::new();
    let linger = rig.run(&["--test-core-arg=--test-linger=5000", "core", "start"]);
    assert_eq!(linger.code, 0, "{linger:?}");
    let ran = interrupted(&rig, &["core", "stop"], &|| {
        rig.logs().contains("The core has stopped.")
    });
    assert_eq!(ran.code, 130, "{ran:?}");
    assert!(ran.err.contains("operation "), "{ran:?}");
    until(Duration::from_secs(20), "the core's end", || {
        core_is_gone(&rig)
    });
}

/// plays a core that answers the handshake and, asked to stop, writes `last` and ends
/// the connection. on a second look the same core still answers, on a third a new one does.
#[cfg(unix)]
fn a_core_that_ends_a_stop_with(
    rig: &Rig,
    last: impl Into<String>,
    replace: bool,
) -> std::sync::mpsc::Receiver<()> {
    use std::io::{BufRead, BufReader, Write};

    let last = last.into();
    let listener = common::channel(rig);
    let (seen, replacement) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (look, run) in ["0", "0", "1"].into_iter().enumerate() {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            let _ = stream.read_line(&mut line);
            let hello: Value = serde_json::from_str(&line).unwrap();
            if run == "1" {
                let _ = seen.send(());
            }
            let answer = json!({"jsonrpc": "2.0", "id": hello["id"], "result": {
                "version": 3, "core_version": "0.0.0-dev", "run_id": run,
                "methods": ["core.stop"], "topics": []}});
            let _ = writeln!(stream.get_mut(), "{answer}");
            if look != 0 {
                continue;
            }
            line.clear();
            let _ = stream.read_line(&mut line);
            let _ = stream.get_mut().write_all(last.as_bytes());
            if !replace {
                return;
            }
        }
    });
    replacement
}

#[cfg(unix)]
#[test]
fn a_lost_wait_reconnects_without_repeating_the_stop() {
    use std::io::{BufRead, BufReader, Write};

    let rig = Rig::new();
    let listener = common::channel(&rig);
    let server = std::thread::spawn(move || {
        for attempt in 1..=2 {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let mut request = |method: &str, result: Option<Value>| {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(asked["method"], method);
                if let Some(result) = result {
                    let reply = json!({"jsonrpc":"2.0", "id":asked["id"], "result":result});
                    writeln!(stream.get_mut(), "{reply}").unwrap();
                }
                asked["params"].clone()
            };
            request(
                "core.hello",
                Some(json!({
                    "version":3, "core_version":"0.0.0-dev", "run_id":"0",
                    "methods":["runners.stop", "operations.wait"], "topics":[]
                })),
            );
            let mut result = json!({"operation":{
                "id":"0-1", "method":"runners.stop", "state":"running",
                "origin":{"kind":"command_line", "name":"crewshed", "version":"0.0.0-dev"},
                "started_at":"2026-01-01T00:00:00Z"
            }});
            let answer = if attempt == 1 {
                request("runners.stop", Some(result));
                None
            } else {
                result["operation"]["state"] = json!("succeeded");
                result["operation"]["finished_at"] = json!("2026-01-01T00:00:01Z");
                result["operation"]["state_revision"] = json!(1);
                Some(result)
            };
            assert_eq!(
                request("operations.wait", answer),
                json!({"operation":"0-1"})
            );
        }
    });
    let stopped = rig.run(&["runners", "stop", "--yes"]);
    assert_eq!(stopped.code, 0, "{stopped:?}");
    assert_eq!(stopped.document()["operation"]["state"], "succeeded");
    server.join().unwrap();
}

#[cfg(unix)]
#[test]
fn a_stop_recognizes_a_new_core_that_took_the_lock_between_looks() {
    let ending = "{\"jsonrpc\":\"2.0\",\"method\":\"core.ending\",\"params\":{}}\n";
    let done = json!({"operation": {
        "id": "0-1", "method": "core.stop", "state": "succeeded",
        "origin": {"kind": "command_line", "name": "crewshed", "version": "0.0.0-dev"},
        "started_at": "2026-01-01T00:00:00Z", "finished_at": "2026-01-01T00:00:01Z",
        "state_revision": 1
    }});
    let answer = json!({"jsonrpc": "2.0", "id": 2, "result": done});
    let answered = format!("{answer}\n{ending}");
    for last in [answered.as_str(), ending, ""] {
        let rig = Rig::new();
        let replacement = a_core_that_ends_a_stop_with(&rig, last, true);
        // the lock never looks free to the client, even when the run changes
        let _held = lock::try_take(&rig.places, Lock::Core).unwrap().unwrap();
        let ran = rig.run(&["core", "stop"]);
        assert!(replacement.try_recv().is_ok(), "{ran:?}");
        if last.is_empty() {
            ran.refused(16, "answer_lost");
        } else if last == answered {
            assert_eq!(ran.code, 0, "{ran:?}");
            assert_eq!(ran.document(), done);
        } else {
            assert_eq!(ran.code, 0, "{ran:?}");
            assert_eq!(ran.document(), json!({ "core_running": true }));
            assert!(ran.err.contains("details are missing"), "{ran:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn each_category_prints_a_command_error_and_has_its_own_exit_code() {
    use ReasonCode::*;
    for (code, reason) in [
        (1, CoreFault),
        (2, InvalidArguments),
        (3, NoCore),
        (4, AccessDenied),
        (5, NotConfirmed),
        (6, JobsRunning),
        (7, Busy),
        (8, RequestKeyReused),
        (9, InvalidParameter),
        (10, UnknownOperation),
        (11, DockerUnreachable),
        (12, TokenMissing),
        (13, OperationFailed),
        (14, Cancelled),
        (15, UnknownMethod),
        (16, AnswerLost),
    ] {
        let rig = Rig::new();
        let refusal = RpcError::of(reason, "the stand-in refuses", "Ask for something else.");
        let answer = json!({"jsonrpc": "2.0", "id": 2, "error": refusal});
        a_core_that_ends_a_stop_with(&rig, format!("{answer}\n"), false);
        let ran = rig.run(&["core", "stop"]);
        let error = ran.refused_with(
            code,
            json!(reason).as_str().unwrap(),
            "Ask for something else.",
        );
        assert_eq!(error["category"], json!(reason.category()));
        valid("error", &error);
    }
}

#[cfg(unix)]
#[test]
fn a_lost_answer_of_a_stop_is_done_only_where_the_core_said_that_it_ends() {
    let rig = Rig::new();
    a_core_that_ends_a_stop_with(&rig, "", false);
    let ran = rig.run(&["core", "stop"]);
    let error = ran.refused(16, "answer_lost");
    assert_eq!(error["category"], "outcome_unknown");

    let ending = "{\"jsonrpc\":\"2.0\",\"method\":\"core.ending\",\"params\":{}}\n";
    let rig = Rig::new();
    a_core_that_ends_a_stop_with(&rig, ending, false);
    let ran = rig.run(&["core", "stop"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.document(), json!({ "core_running": false }));
    assert!(ran.err.contains("details are missing"), "{ran:?}");

    // a preview asked for no stop, so a core that ends meanwhile says nothing of it
    let rig = Rig::new();
    a_core_that_ends_a_stop_with(&rig, ending, false);
    let ran = rig.run(&["core", "stop", "--preview"]);
    ran.refused_with(
        11,
        "core_silent",
        "Try again, and if it goes on, end the core's process.",
    );
}

#[cfg(unix)]
#[test]
fn a_start_while_a_core_stops_waits_for_it_and_starts_one() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use crewshed_client::error::{ReasonCode, RpcError};

    if !can_start() {
        return;
    }
    let rig = Rig::new();
    lock::prepare(&rig.places).unwrap();
    let stopping = lock::try_take(&rig.places, Lock::Core).unwrap().unwrap();
    let listener = UnixListener::bind(rig.places.socket_path()).unwrap();
    listener.set_nonblocking(true).unwrap();
    let (over, refused) = (AtomicBool::new(false), AtomicU32::new(0));
    let refusal = RpcError::of(ReasonCode::CoreStopping, "the core is stopping", "Wait.");
    let answer = json!({"jsonrpc": "2.0", "id": null, "error": refusal});

    let ran = std::thread::scope(|scope| {
        let (over, refused) = (&over, &refused);
        let serving = scope.spawn(move || {
            while !over.load(Ordering::SeqCst) {
                let Ok((stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let mut stream = BufReader::new(stream);
                let mut hello = String::new();
                let _ = stream.read_line(&mut hello);
                let _ = writeln!(stream.get_mut(), "{answer}");
                refused.fetch_add(1, Ordering::SeqCst);
            }
        });
        let serves = Over(over);
        rig.run(&["core", "status"]).refused(6, "core_stopping");
        let start = scope.spawn(|| rig.run(&["core", "start"]));
        until(Duration::from_secs(30), "the start's looks", || {
            refused.load(Ordering::SeqCst) >= 4 || start.is_finished()
        });
        // it waits for the stopping core, and starts none beside it
        rig.launched_nothing();
        drop(serves);
        serving.join().unwrap();
        std::fs::remove_file(rig.places.socket_path()).unwrap();
        drop(stopping);
        start.join().unwrap()
    });
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.document()["started"], true);
}

#[test]
fn only_a_start_fails_where_the_commands_own_place_cannot_be_read() {
    let rig = Rig::new();
    let unread = |args: &[&str]| {
        let mut all = vec!["--test-place-unread"];
        all.extend(args);
        rig.run(&all)
    };
    unread(&["core", "status"]).refused(3, "no_core");
    let stop = unread(&["core", "stop"]);
    assert_eq!(stop.code, 0, "{stop:?}");
    let error = unread(&["core", "start"]).refused(13, "operation_failed");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("own place cannot be read"), "{message}");
    rig.started_nothing();
}

/// the client reads nothing of that folder.
#[cfg(target_os = "macos")]
#[test]
fn an_unusable_temporary_folder_blocks_nothing() {
    let rig = Rig::new();
    let mut command = rig.command(&["core", "status"]);
    command.env("TMPDIR", rig.root.join("no-such-folder"));
    common::ran(&mut command).refused(3, "no_core");
}

#[cfg(unix)]
#[test]
fn blocked_access_is_said_with_what_to_allow() {
    use std::os::unix::fs::PermissionsExt;

    let rig = Rig::new();
    let channel = rig.places.channel_directory();
    std::fs::create_dir(channel).unwrap();
    std::fs::set_permissions(channel, std::fs::Permissions::from_mode(0o755)).unwrap();
    let private = format!(
        "Make {} a folder of your own, not a link, with mode 0700, then run the command again.",
        rig.places.folder().display()
    );
    rig.access_is_blocked(&private);
}

#[cfg(target_os = "macos")]
#[test]
fn a_sandbox_that_blocks_the_channel_is_named_with_what_to_do() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    let socket = rig.places.socket_path().display().to_string();
    let profile = format!(
        "(version 1)(allow default)\
         (deny network-outbound (remote unix-socket (path-literal \"{socket}\")))"
    );
    let sandboxed = |args: &[&str]| {
        let command = rig.command(args);
        let mut sandboxed = std::process::Command::new("/usr/bin/sandbox-exec");
        sandboxed
            .args(["-p", &profile])
            .arg(command.get_program())
            .args(command.get_args())
            .stdin(std::process::Stdio::null());
        common::ran(&mut sandboxed)
    };
    let look = format!(
        "Run this command outside the sandbox, or allow it to connect to the core's channel, \
         {socket}."
    );
    for command in [
        &["core", "status"][..],
        &["core", "stop"],
        &["core", "stop", "--preview"],
        &["core", "start", "--preview"],
    ] {
        let error = sandboxed(command).refused_with(4, "sandboxed", &look);
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("cannot tell whether"), "{message}");
    }

    let error = sandboxed(&["core", "start"]).refused_with(
        4,
        "sandboxed",
        "Start the core outside the sandbox with `crewshed core start`.",
    );
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("cannot tell whether"), "{message}");

    let version = sandboxed(&["core", "version"]);
    assert_eq!(version.code, 0, "{version:?}");
    let unknown = &version.document()["unknown"];
    assert_eq!(unknown["reason"], "sandboxed");
    assert_eq!(unknown["next_step"], look.as_str());
}

#[test]
fn a_version_is_said_where_the_account_cannot_be_read() {
    let rig = Rig::new();
    let ran = rig.run(&["--test-account-unread", "core", "status"]);
    let error = ran.refused(4, "access_denied");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("cannot tell whether"), "{message}");
    let next_step = error["next_step"].as_str().unwrap();
    assert!(next_step.contains("outside the sandbox"), "{next_step}");

    let ran = rig.run(&["--test-account-unread", "core", "version"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let document = ran.document();
    assert_eq!(document["command_line"], "0.0.0-dev");
    assert_eq!(document["core"], Value::Null);
    assert_eq!(document["unknown"]["reason"], "access_denied");

    let mut words = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    words
        .arg("--test-root")
        .arg(&rig.root)
        .args(["--test-account-unread", "core", "version"])
        .stdin(std::process::Stdio::null());
    let ran = common::ran(&mut words);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.starts_with("crewshed 0.0.0-dev"), "{ran:?}");
    assert!(ran.out.contains("core not known"), "{ran:?}");
    rig.started_nothing();
}

fn piped(rig: &Rig, args: &[&str], text: &str) -> common::Ran {
    use std::io::Write;
    use std::process::Stdio;
    let began = std::time::Instant::now();
    let mut child = rig
        .command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let ran = common::Ran::of(&child.wait_with_output().unwrap(), began.elapsed());
    assert!(!ran.err.contains(PLANTED) && !ran.out.contains(PLANTED));
    ran
}

fn token_configuration(rig: &Rig) {
    let (host, vm) = if cfg!(target_os = "macos") {
        (
            "routing_label = \"axmc\"\n[budget]\ncpus = 8\nmemory_gb = 32\ndisk_gb = 300",
            "os = \"linux\"\ndisk_gb = 40",
        )
    } else {
        (
            "routing_label = \"axpc\"\nimage_name = \"actions-runner:local\"",
            "",
        )
    };
    let config = format!(
        r#"schema_version = 1
{host}
[[pool]]
name = "repo"
repository = "O/R"
runners = 1
labels = ["repo-only"]
{vm}
[[pool]]
name = "org"
organization = "O"
runner_group = "private"
runners = 1
labels = ["org-only"]
{vm}
"#
    );
    std::fs::write(rig.root.join("config.toml"), config).unwrap();
}

#[test]
fn diagnostic_paths_need_no_core_or_existing_destination() {
    let rig = Rig::new();
    let file = rig.root.join("config.toml");
    let paths = || {
        let result = rig.run(&["diagnostics", "path"]);
        assert_eq!(result.code, 0, "{result:?}");
        assert!(result.err.is_empty());
        valid("diagnostics path", &result.document());
        result.document()
    };
    assert_eq!(paths(), json!({"pools":[]}));
    assert!(!file.exists());
    token_configuration(&rig);
    assert_eq!(paths(), json!({"pools":[]}));
    let directory = if cfg!(target_os = "macos") {
        rig.root.join("absent")
    } else {
        std::path::PathBuf::from(r"C:\absent")
    };
    let config = std::fs::read_to_string(&file).unwrap();
    let diagnostic = format!(
        "{config}diagnostics = true\ndiagnostic_directory = '{}'\n",
        directory.display()
    );
    std::fs::write(&file, &diagnostic).unwrap();
    assert_eq!(
        paths(),
        json!({"pools":[{"pool":"org","directory":directory}]})
    );
    assert_eq!(
        diagnostic_words(&rig, "path"),
        format!("org  {}\n", directory.display())
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), diagnostic);
    if cfg!(target_os = "macos") {
        assert!(!directory.exists());
    }
    std::fs::write(&file, diagnostic.replace("absent", PLANTED)).unwrap();
    assert!(!paths().to_string().contains(PLANTED));
    std::fs::write(&file, PLANTED).unwrap();
    let invalid = rig.run(&["diagnostics", "path"]);
    valid("error", &invalid.refused(9, "config_invalid"));
    assert!(!invalid.err.contains(PLANTED));
    rig.run(&["diagnostics", "list"]).refused(3, "no_core");
    rig.run(&["diagnostics", "collect"])
        .refused(15, "unknown_method");
    rig.launched_nothing();
    rig.started_nothing();
}

fn diagnostic_words(rig: &Rig, verb: &str) -> String {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    command
        .arg("--test-root")
        .arg(&rig.root)
        .args(["--test-elevated", "no", "diagnostics", verb]);
    let ran = common::ran(&mut command);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.err.is_empty());
    ran.out
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn diagnostic_listing_counts_partial_bundles_and_refuses_unsafe_sinks_without_writing() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let file = rig.root.join("config.toml");
    let directory = rig.root.join("sink");
    let config = std::fs::read_to_string(&file).unwrap();
    let text = format!(
        "{config}diagnostics = true\ndiagnostic_directory = '{}'\n",
        directory.display()
    );
    std::fs::write(&file, &text).unwrap();
    let started = rig.started();
    let before = rig.run(&["runners", "status"]).document();
    let check = |bundles: Option<u32>, remaining: Option<u32>| {
        let listed = rig.run(&["diagnostics", "list"]);
        assert_eq!(listed.code, 0, "{listed:?}");
        assert!(listed.err.is_empty());
        valid("diagnostics list", &listed.document());
        assert_eq!(
            listed.document(),
            json!({"pools":[{
                "pool":"org","directory":directory,"retained":[],"bundles":bundles,"remaining":remaining
            }]})
        );
    };
    check(None, None);
    assert!(!directory.exists());
    assert_eq!(
        diagnostic_words(&rig, "list"),
        format!(
            "org  {}  bundles unknown  remaining unknown\n",
            directory.display()
        )
    );
    std::fs::create_dir(&directory).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
        check(None, None);
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    check(Some(0), Some(10));
    std::fs::create_dir(directory.join("other-bundle-0")).unwrap();
    let partial = directory.join("org-bundle-private");
    std::fs::create_dir(&partial).unwrap();
    let marker = partial.join("private");
    std::fs::write(&marker, PLANTED).unwrap();
    check(Some(1), Some(9));
    for i in 1..10 {
        std::fs::create_dir(directory.join(format!("org-bundle-{i}"))).unwrap();
    }
    check(Some(10), Some(0));
    assert_eq!(
        diagnostic_words(&rig, "list"),
        format!("org  {}  bundles 10  remaining 0\n", directory.display())
    );
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 11);
    assert_eq!(std::fs::read_to_string(marker).unwrap(), PLANTED);
    assert_eq!(std::fs::read_to_string(file).unwrap(), text);
    let after = rig.run(&["runners", "status"]).document();
    assert_eq!(after["run_id"], started["run_id"]);
    assert_eq!(before["runners"], after["runners"]);
    let logs = rig.logs();
    assert!(!logs.contains(PLANTED) && !logs.contains("org-bundle-private"));
}

#[test]
fn listing_or_previewing_preferences_starts_nothing() {
    let rig = Rig::new();
    for args in [
        &["settings", "list"][..],
        &["settings", "set", "keep_awake", "off", "--preview"],
        &["settings", "unset", "keep_awake", "--preview"],
    ] {
        rig.run(args).refused(3, "no_core");
    }
    rig.started_nothing();
}

#[test]
fn settings_round_trip_explicit_values_and_defaults_without_starting_runners() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let path = rig.root.join("config.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("{config}\n[lifecycle]\nstart_runners_on_launch = true\n"),
    )
    .unwrap();
    for (key, default) in [
        ("start_at_login", false),
        ("keep_awake", true),
        ("stop_on_network_change", true),
        ("resume_after_stop", false),
    ] {
        for (value, on) in [(Some("on"), true), (Some("off"), false), (None, default)] {
            let (command, ran) = match value {
                Some(word) => ("settings set", rig.run(&["settings", "set", key, word])),
                None => ("settings unset", rig.run(&["settings", "unset", key])),
            };
            assert_eq!(ran.code, 0, "{ran:?}");
            if key == "start_at_login" && value == Some("on") {
                assert!(ran.err.contains("started a core"), "{ran:?}");
            }
            let changed = ran.document();
            valid(command, &changed);
            assert_eq!(
                changed["settings"][key],
                json!({"on":on,"defaulted":value.is_none()})
            );
            assert_eq!(changed["login_entry"]["state"], "unverified");
            let listed = rig.run(&["settings", "list"]);
            assert_eq!(listed.code, 0, "{listed:?}");
            let view = listed.document();
            valid("settings list", &view);
            let state = rig.run(&["runners", "status"]).document();
            assert_eq!(state["runners"]["running"], false);
            assert_eq!(state["state_revision"], changed["state_revision"]);
            for field in ["settings", "login_entry"] {
                assert_eq!(view[field], changed[field]);
                assert_eq!(state[field], changed[field]);
            }
            let saved = std::fs::read_to_string(&path).unwrap();
            assert!(saved.contains("start_runners_on_launch = true"));
            match value {
                Some(_) => assert!(saved.contains(&format!("{key} = {on}")), "{saved}"),
                None => assert!(!saved.contains(key), "{saved}"),
            }
        }
    }
    let mut terminal = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    terminal
        .arg("--test-root")
        .arg(&rig.root)
        .args(["--test-elevated", "no", "settings", "list"]);
    let result = common::ran(&mut terminal);
    assert_eq!(result.code, 0, "{result:?}");
    for phrase in ["keep_awake: on (default)", "unverified", "has not checked"] {
        assert!(result.out.contains(phrase), "{result:?}");
    }
}

#[test]
fn settings_writes_wait_for_reload_even_after_reading_the_competing_file() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let path = rig.root.join("config.toml");
    let original = std::fs::read_to_string(&path).unwrap();
    let started = rig.run(&["settings", "unset", "keep_awake"]);
    assert_eq!(started.code, 0, "{started:?}");
    assert!(started.err.contains("started a core"));
    let before = std::fs::read_to_string(&path).unwrap();
    let preview = ["settings", "set", "keep_awake", "off", "--preview"];
    let predicted = rig.run(&preview);
    assert_eq!(predicted.code, 0, "{predicted:?}");
    valid("settings set", &predicted.document());
    assert!(predicted.document()["preview"].is_object());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    let competing = format!("{original}\n[lifecycle]\nkeep_awake = false\n");
    std::fs::write(&path, &competing).unwrap();
    let set = ["settings", "set", "keep_awake", "on", "--yes"];
    for read in [
        ["config", "show"],
        ["config", "check"],
        ["tokens", "list"],
        ["settings", "list"],
    ] {
        let result = rig.run(&read);
        assert_eq!(result.code, 0, "{result:?}");
        if read == ["settings", "list"] {
            assert_eq!(result.document()["settings"]["keep_awake"]["on"], true);
        }
        rig.run(&set).refused(8, "config_changed");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), competing);
    }
    rig.run(&preview).refused(8, "config_changed");
    rig.run(&["settings", "unset", "keep_awake"])
        .refused(8, "config_changed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), competing);
    std::fs::write(&path, "schema_version = 999\n").unwrap();
    let failed = rig.run(&["runners", "start"]);
    assert_eq!(failed.code, 9, "{failed:?}");
    assert_eq!(failed.error()["reason"], "config_invalid");
    for text in ["schema_version = 999\n", competing.as_str()] {
        std::fs::write(&path, text).unwrap();
        rig.run(&preview).refused(8, "config_changed");
        rig.run(&set).refused(8, "config_changed");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
    assert_eq!(rig.run(&["config", "reload"]).code, 0);
    assert_eq!(
        rig.run(&["settings", "list"]).document()["settings"]["keep_awake"]["on"],
        false
    );
    assert_eq!(rig.run(&set).code, 0);
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("keep_awake = true")
    );
}

#[test]
fn token_commands_that_cannot_change_anything_start_nothing() {
    let rig = Rig::new();
    rig.run(&["tokens", "list"]).refused(3, "no_core");
    rig.run(&["tokens", "verify"]).refused(3, "no_core");
    rig.run(&["tokens", "verify", "--repository", "o/r"])
        .refused(3, "no_core");
    rig.run(&[
        "tokens",
        "remove",
        "--repository",
        "o/r",
        "--preview",
        "--yes",
    ])
    .refused(3, "no_core");
    let error = rig
        .run(&["tokens", "remove", "--repository", "o/r"])
        .refused(5, "not_confirmed");
    assert_eq!(error["preview"]["tokens"], json!([{"repository":"o/r"}]));
    for invalid in [
        &["tokens", "set"][..],
        &[
            "tokens",
            "set",
            "--organization",
            "o",
            "--repository",
            "o/r",
        ],
        &["tokens", "set", "--organization", "o", "--token", PLANTED],
        &[
            "tokens",
            "verify",
            "--organization",
            "o",
            "--repository",
            "o/r",
        ],
        &["tokens", "verify", "--repository", "o/.."],
        &["tokens", "verify", "--token", PLANTED],
        &["tokens", "remove", "--yes"],
    ] {
        let ran = rig.run(invalid);
        ran.refused(2, "invalid_arguments");
        assert!(!ran.err.contains(PLANTED));
    }
    for token in ["  \n", &PLANTED.repeat(40)] {
        piped(&rig, &["tokens", "set", "--organization", "o"], token).refused(9, "token_invalid");
    }
    rig.launched_nothing();
    rig.started_nothing();
}

#[test]
fn verification_returns_all_checks_and_keeps_stored_tokens_private() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    let verify = || rig.run(&["tokens", "verify"]);
    verify().refused(9, "no_configuration");
    let outside = rig.run(&["tokens", "verify", "--organization", "outside"]);
    assert_eq!(outside.code, 12);
    assert_eq!(outside.document()["tokens"][0]["organization"], "outside");
    assert_eq!(outside.error()["reason"], "token_missing");
    token_configuration(&rig);
    let missing = verify();
    assert_eq!(missing.code, 12, "{missing:?}");
    assert_eq!(missing.error()["reason"], "token_missing");
    valid("error", &missing.error());
    let document = missing.document();
    valid("tokens verify", &document);
    let rows = document["tokens"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["repository"], "o/r");
    assert_eq!(rows[1]["organization"], "o");
    assert!(rows[1].get("workflows").is_none());
    for row in rows {
        assert_eq!(row["runners"]["reason"], "token_missing");
        assert_eq!(row["registration_write"], "unverified");
    }
    let set = piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED);
    assert_eq!(set.code, 0);
    let named = rig.run(&["tokens", "verify", "--repository", "o/r"]);
    assert_eq!(named.code, 11, "{named:?}");
    assert_eq!(named.error()["reason"], "github_unreachable");
    assert_eq!(
        named.document()["tokens"][0]["workflows"]["state"],
        "not_checked"
    );
    let mixed = verify();
    assert_eq!(mixed.code, 12, "{mixed:?}");
    assert_eq!(mixed.error()["reason"], "token_missing");
    assert_eq!(
        mixed.document()["tokens"][0]["runners"]["state"],
        "inconclusive"
    );
    assert_eq!(mixed.document()["tokens"][1]["runners"]["state"], "failed");
    for ran in [set, named, mixed] {
        assert!(!ran.out.contains(PLANTED) && !ran.err.contains(PLANTED));
    }
    assert!(!rig.logs().contains(PLANTED));
}

#[test]
fn token_commands_use_the_latest_file_but_make_changes_even_without_one() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let set = piped(
        &rig,
        &["tokens", "set", "--repository", "o/r"],
        &format!("{PLANTED}\r\n"),
    );
    assert_eq!(set.code, 0, "{set:?}");
    assert!(set.err.contains("started a core"));
    assert_eq!(set.document()["repository"], "o/r");
    let list = || rig.run(&["tokens", "list"]);
    list().refused(9, "no_configuration");
    token_configuration(&rig);
    let listed = list();
    assert_eq!(listed.code, 0, "{listed:?}");
    assert!(listed.err.contains("cannot be shown"));
    assert!(listed.took < Duration::from_secs(2));
    assert_eq!(
        listed.document()["tokens"],
        json!([
            {"repository":"o/r","has_token":true,"pools":["repo"]},
            {"organization":"o","has_token":false,"pools":["org"]}
        ])
    );
    let set = piped(&rig, &["tokens", "set", "--organization", "o"], PLANTED);
    assert_eq!(set.code, 0, "{set:?}");
    assert!(!set.err.contains("started a core"));
    let preview = rig.run(&["tokens", "remove", "--organization", "o", "--preview"]);
    assert_eq!(
        preview.document()["preview"]["tokens"],
        json!([{"organization":"o"}])
    );
    rig.run(&["tokens", "remove", "--organization", "o"])
        .refused(5, "not_confirmed");
    assert_eq!(list().document()["tokens"][1]["has_token"], true);
    let removed = rig.run(&[
        "tokens",
        "remove",
        "--organization",
        "O",
        "--yes",
        "--max-failed-jobs",
        "0",
    ]);
    assert_eq!(removed.code, 0, "{removed:?}");
    assert_eq!(list().document(), listed.document());
    let config = rig.root.join("config.toml");
    let valid = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("{PLANTED} = 1\n{valid}")).unwrap();
    let invalid = list();
    let error = invalid.refused(9, "config_invalid");
    assert!(error["problems"].to_string().contains("unknown key"));
    assert!(!invalid.err.contains(PLANTED));
    assert!(!rig.logs().contains(PLANTED));
}

#[test]
fn token_removal_with_consent_starts_a_core_and_an_unreadable_token_can_be_repaired() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let start = rig.run(&[
        "--test-core-arg=--test-store=unreadable",
        "tokens",
        "remove",
        "--organization",
        "o",
        "--yes",
    ]);
    assert_eq!(start.code, 0, "{start:?}");
    assert!(start.err.contains("started a core"));
    let status = || rig.run(&["core", "status"]).document();
    let before = status();
    let verified = rig.run(&["tokens", "verify", "--repository", "o/r"]);
    assert_eq!(verified.code, 12, "{verified:?}");
    assert_eq!(verified.error()["reason"], "token_unreadable");
    let check = &verified.document()["tokens"][0]["runners"];
    assert_eq!(check["reason"], "token_unreadable");
    assert!(check["next_step"].as_str().unwrap().contains("tokens set"));
    let repo = || rig.run(&["tokens", "list"]).document()["tokens"][0].clone();
    let entry = repo();
    assert_eq!(entry["has_token"], true);
    assert_eq!(entry["token_error"]["reason"], "token_unreadable");
    assert!(
        entry["token_error"]["next_step"]
            .as_str()
            .unwrap()
            .contains("tokens set")
    );
    let repair = piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED);
    assert_eq!(repair.code, 0, "{repair:?}");
    let after = status();
    assert_eq!(after["run_id"], before["run_id"]);
    assert_eq!(after["state_revision"], repair.document()["state_revision"]);
    assert_ne!(after["state_revision"], before["state_revision"]);
    assert_eq!(
        repo(),
        json!({"repository":"o/r","has_token":true,"pools":["repo"]})
    );
    assert!(!rig.logs().contains(PLANTED));
}

#[cfg(unix)]
#[test]
fn reads_share_one_deadline_with_discovery_and_writes_keep_waiting() {
    use std::io::{BufRead, BufReader, Write};
    for (args, method, preview) in [
        (&["tokens", "list"][..], "tokens.list", false),
        (&["settings", "list"], "settings.get", false),
        (
            &["settings", "unset", "keep_awake", "--preview"],
            "settings.set",
            true,
        ),
        (
            &["tokens", "remove", "--organization", "o", "--preview"],
            "tokens.remove",
            true,
        ),
        (
            &["tokens", "remove", "--organization", "o", "--yes"],
            "tokens.remove",
            false,
        ),
    ] {
        let rig = Rig::new();
        let listener = common::channel(&rig);
        let serving = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            stream.read_line(&mut line).unwrap();
            let hello: Value = serde_json::from_str(&line).unwrap();
            let answer = json!({"jsonrpc": "2.0", "id": hello["id"], "result": {
                "version": 3, "core_version": "0.0.0-dev", "run_id": "a",
                "methods": [method], "topics": []}});
            std::thread::sleep(Duration::from_secs(1));
            writeln!(stream.get_mut(), "{answer}").unwrap();
            line.clear();
            stream.read_line(&mut line).unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(request["method"], method);
            if preview {
                assert_eq!(request["params"]["preview"], true);
            }
            std::thread::sleep(Duration::from_millis(1250));
            let answer = json!({"jsonrpc":"2.0","id":request["id"],"result":{
                "organization":"o","state_revision":2
            }});
            let _ = writeln!(stream.get_mut(), "{answer}");
        });
        let ran = rig.run(args);
        serving.join().unwrap();
        if preview || method != "tokens.remove" {
            let error = ran.refused(11, "core_silent");
            assert_eq!(error["retry"], "later");
            assert!(ran.took < Duration::from_secs(2), "{ran:?}");
        } else {
            assert_eq!(ran.code, 0, "{ran:?}");
            assert_eq!(ran.document()["state_revision"], 2);
        }
    }
}

#[test]
fn starting_runners_finds_a_core_even_when_the_configuration_is_missing_or_invalid() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let failed = |ran: &common::Ran, reason: &str| {
        assert_eq!(ran.code, 9, "{ran:?}");
        assert_eq!(ran.error()["reason"], reason);
        let result = ran.document();
        assert_eq!(result["operation"]["state"], "failed");
        assert_eq!(result["operation"]["error"]["reason"], reason);
    };
    let start = rig.run(&["runners", "start"]);
    failed(&start, "no_configuration");
    assert!(start.err.contains("started a core"), "{start:?}");
    let run = rig.run(&["core", "status"]).document()["run_id"].clone();
    std::fs::write(rig.root.join("config.toml"), format!("{PLANTED} = 1\n")).unwrap();
    let invalid = rig.run(&["runners", "start"]);
    failed(&invalid, "config_invalid");
    let result = invalid.document();
    let id = result["operation"]["id"].as_str().unwrap();
    let shown = rig.run(&["operations", "show", id]);
    assert_eq!((shown.code, shown.document()), (0, result.clone()));
    let followed = rig.run(&["operations", "follow", id]);
    failed(&followed, "config_invalid");
    assert_eq!(followed.document(), result);
    let state = rig.run(&["runners", "status"]);
    assert_eq!(state.document()["run_id"], run);
    assert_eq!(state.document()["configuration"]["status"], "invalid");
    assert!(
        !invalid.err.contains(PLANTED)
            && !state.out.contains(PLANTED)
            && !rig.logs().contains(PLANTED)
    );
}

#[test]
fn stopping_while_runners_start_reports_the_cancelled_operation() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    assert_eq!(
        piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED).code,
        0
    );
    std::fs::write(rig.root.join("hold-start"), "").unwrap();
    let start = rig.run(&["runners", "start", "--no-wait"]).document();
    assert_eq!(start["operation"]["state"], "running");
    let preview = rig.run(&["runners", "stop", "--preview"]).document();
    assert_eq!(preview["preview"]["start"], true);
    let stop = rig.run(&["runners", "stop", "--yes"]);
    assert_eq!(stop.code, 0, "{stop:?}");
    let id = start["operation"]["id"].as_str().unwrap();
    let shown = rig.run(&["operations", "show", id]);
    assert_eq!(shown.code, 0, "{shown:?}");
    assert_eq!(shown.document()["operation"]["state"], "cancelled");
    let followed = rig.run(&["operations", "follow", id]);
    assert_eq!(followed.code, 14, "{followed:?}");
    assert_eq!(followed.error()["reason"], "cancelled");
    assert_eq!(followed.document(), shown.document());
}

#[test]
fn a_command_only_session_follows_runners_and_stops_them_within_the_accepted_loss() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let set = piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED);
    assert_eq!(set.code, 0, "{set:?}");

    let mut follow = rig
        .command(&["runners", "status", "--follow"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = follow.stdout.take().unwrap();
    let (sender, updates) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let line = line.unwrap();
            assert!(!line.contains(PLANTED));
            sender
                .send(serde_json::from_str::<Value>(&line).unwrap())
                .unwrap();
        }
    });
    let next = || updates.recv_timeout(Duration::from_secs(10)).unwrap();
    let first = next();
    valid("runners status --follow", &first);
    assert_eq!(first["topic"], "state");
    assert_eq!(first["snapshot"]["runners"]["running"], false);
    let args = ["runners", "start", "--request-key", "first", "--no-wait"];
    let start = rig.run(&args);
    assert_eq!(start.code, 0, "{start:?}");
    let id = start.document()["operation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let done = rig.run(&["operations", "follow", &id]);
    assert_eq!(done.code, 0, "{done:?}");
    let operation = done.document();
    assert_eq!(operation["operation"]["state"], "succeeded");
    assert_eq!(operation["operation"]["id"], id);
    assert_eq!(rig.run(&args).document(), operation);
    assert_eq!(rig.run(&["operations", "show", &id]).document(), operation);
    assert_eq!(
        rig.run(&["operations", "list"]).document()["operations"],
        json!([operation["operation"]])
    );
    rig.run(&["runners", "stop", "--yes", "--request-key", "first"])
        .refused(8, "request_key_reused");
    let mut revision = first["state_revision"].clone();
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    loop {
        let update = next();
        valid("runners status --follow", &update);
        assert_eq!(update["subscription"], first["subscription"]);
        if update["snapshot"].is_null() {
            assert_eq!(update["previous_state_revision"], revision);
        }
        revision = update["state_revision"].clone();
        if update["changed"]["runners"]["up"] == 1 || update["snapshot"]["runners"]["up"] == 1 {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
    }

    let state = rig.run(&["runners", "status"]);
    assert!(state.took < Duration::from_secs(2), "{state:?}");
    assert!(!state.out.contains(PLANTED));
    let state = state.document();
    assert!(
        state["pools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|pool| pool["name"] == "repo" && pool["runners"][0]["slot"] == 1)
    );
    let job = json!([{"pool":"repo","slot":1}]);
    until(Duration::from_secs(10), "the stand-in job", || {
        rig.run(&["runners", "stop", "--preview"]).document()["preview"]["running_jobs"] == job
    });
    for subject in ["runners", "core"] {
        let preview = rig.run(&[subject, "stop", "--preview", "--yes"]);
        assert_eq!(preview.code, 0, "{preview:?}");
        assert_eq!(preview.document()["preview"]["running_jobs"], job);
        let refusal = piped(&rig, &[subject, "stop"], "yes\n").refused(5, "not_confirmed");
        assert_eq!(refusal["preview"], preview.document()["preview"]);
        let refused = rig
            .run(&[subject, "stop", "--yes", "--max-failed-jobs", "0"])
            .refused(5, "loss_not_accepted");
        assert_eq!(refused["preview"]["running_jobs"], job);
        rig.run(&[subject, "stop", "--if-idle", "--yes"])
            .refused(6, "jobs_running");
    }
    rig.run(&["core", "stop", "--if-idle", "--yes"])
        .refused(6, "jobs_running");
    assert_eq!(
        rig.run(&["runners", "status"]).document()["runners"]["up"],
        1
    );
    let stopped = rig.run(&["runners", "stop", "--yes", "--max-failed-jobs", "1"]);
    assert_eq!(stopped.code, 0, "{stopped:?}");
    assert_eq!(
        stopped.document()["operation"]["result"]["failed_jobs"],
        job
    );
    assert_eq!(
        rig.run(&["runners", "status"]).document()["runners"]["wanted"],
        false
    );
    assert_eq!(rig.run(&["core", "stop"]).code, 0);
    until(Duration::from_secs(5), "the end of the follow", || {
        follow.try_wait().unwrap().is_some()
    });
    let followed = common::Ran::of(&follow.wait_with_output().unwrap(), Duration::ZERO);
    followed.refused(3, "no_core");
    reader.join().unwrap();
    assert!(!rig.logs().contains(PLANTED));
}

#[test]
fn a_restart_starts_a_missing_core_but_its_preview_does_not() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.run(&["runners", "restart", "--preview"])
        .refused(3, "no_core");
    rig.launched_nothing();
    let restart = rig.run(&["runners", "restart"]);
    assert_eq!(restart.code, 9, "{restart:?}");
    assert!(restart.err.contains("started a core"));
    valid("error", &restart.error());
    valid("core status", &rig.run(&["core", "status"]).document());
    assert_eq!(rig.run(&["core", "stop"]).code, 0);
}

#[test]
fn cancelling_a_pending_start_requires_confirmation_then_waits_for_the_result() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    valid(
        "tokens set",
        &piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED).document(),
    );
    std::fs::write(rig.root.join("hold-start"), "").unwrap();
    let start = rig.run(&["runners", "start", "--no-wait"]).document();
    valid("runners start", &start);
    let id = start["operation"]["id"].as_str().unwrap();
    let preview = rig
        .run(&["operations", "cancel", id, "--preview"])
        .document();
    valid("operations cancel", &preview);
    assert_eq!(preview["preview"]["start"], true);
    let refusal = rig
        .run(&["operations", "cancel", id])
        .refused(5, "not_confirmed");
    valid("error", &refusal);
    assert_eq!(preview["preview"], refusal["preview"]);
    let cancelled = rig.run(&["operations", "cancel", id, "--yes"]);
    assert_eq!(cancelled.code, 0, "{cancelled:?}");
    valid("operations cancel", &cancelled.document());
    assert_eq!(cancelled.document()["operation"]["state"], "cancelled");
    rig.run(&["operations", "cancel", id, "--yes"])
        .refused(6, "not_cancellable");
    assert_eq!(rig.run(&["core", "stop"]).code, 0);
}

#[test]
fn a_wait_can_be_cancelled_and_a_bounded_restart_returns_to_work() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let run = |args: &[&str]| {
        let ran = rig.run(args);
        assert_eq!(ran.code, 0, "{args:?}: {ran:?}");
        let result = ran.document();
        valid(&args[..2].join(" "), &result);
        assert!(!ran.out.contains(PLANTED) && !ran.err.contains(PLANTED));
        result
    };
    run(&["core", "start"]);
    let missing = rig.run(&["operations", "cancel", PLANTED]);
    valid("error", &missing.refused(10, "unknown_operation"));
    assert!(!missing.err.contains(PLANTED));
    valid(
        "tokens set",
        &piped(&rig, &["tokens", "set", "--repository", "o/r"], PLANTED).document(),
    );
    run(&["tokens", "list"]);
    run(&["runners", "start"]);
    let job = json!([{"pool":"repo","slot":1}]);
    let busy = || {
        until(Duration::from_secs(10), "stand-in job", || {
            run(&["runners", "stop", "--preview"])["preview"]["running_jobs"] == job
        })
    };
    busy();
    for (subject, verb) in [
        ("runners", "stop"),
        ("runners", "restart"),
        ("core", "stop"),
    ] {
        rig.run(&[subject, verb, "--if-idle", "--yes"])
            .refused(6, "jobs_running");
        let preview = run(&[subject, verb, "--after-jobs", "--preview"]);
        assert_eq!(preview["preview"]["running_jobs"], json!([]));
        let bounded = run(&[
            subject,
            verb,
            "--after-jobs",
            "--wait-limit",
            "1s",
            "--preview",
        ]);
        assert_eq!(bounded["preview"]["running_jobs"], job);
        rig.run(&[
            subject,
            verb,
            "--after-jobs",
            "--wait-limit",
            "1s",
            "--yes",
            "--max-failed-jobs",
            "0",
        ])
        .refused(5, "loss_not_accepted");
        let waiting = run(&[subject, verb, "--after-jobs", "--yes", "--no-wait"]);
        let id = waiting["operation"]["id"].as_str().unwrap();
        assert_eq!(
            run(&["operations", "show", id])["operation"]["state"],
            "running"
        );
        assert_eq!(run(&["core", "status"])["activity"]["word"], "waiting");
        if subject == "core" {
            rig.run(&["runners", "stop", "--yes"])
                .refused(6, "stop_waiting");
        }
        let cancelled = run(&["operations", "cancel", id]);
        assert_eq!(cancelled["operation"]["state"], "cancelled");
        let followed = rig.run(&["operations", "follow", id]);
        assert_eq!(followed.code, 14, "{followed:?}");
        valid("operations follow", &followed.document());
        valid("error", &followed.error());
        assert_eq!(run(&["runners", "status"])["runners"]["up"], 1);
        busy();
    }
    run(&["operations", "list"]);
    let restart = run(&[
        "runners",
        "restart",
        "--after-jobs",
        "--wait-limit",
        "1s",
        "--yes",
        "--request-key",
        "again",
    ]);
    assert_eq!(restart["operation"]["result"]["failed_jobs"], job);
    busy();
    run(&["runners", "stop", "--yes"]);
    run(&["tokens", "remove", "--repository", "o/r", "--yes"]);
    run(&["core", "stop"]);
    assert!(!rig.logs().contains(PLANTED));
}

#[track_caller]
fn invalid_check(result: &common::Ran) -> Value {
    assert_eq!(result.code, 9, "{result:?}");
    let document = result.document();
    let error = result.error();
    assert_eq!(document["valid"], false);
    assert_eq!(error["reason"], "config_invalid");
    assert_eq!(error["problems"], document["problems"]);
    assert_eq!(error["problems_omitted"], document["problems_omitted"]);
    valid("config check", &document);
    valid("error", &error);
    document
}

#[test]
#[cfg(unix)]
fn waiting_for_a_cancelled_reload_keeps_the_saved_revision_and_pool_effects() {
    use std::io::{BufRead, BufReader, Write};

    for json in [true, false] {
        let rig = Rig::new();
        let listener = common::channel(&rig);
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut stream = BufReader::new(stream);
            let mut answer = |method: &str, result: Value| {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(asked["method"], method);
                let reply = json!({"jsonrpc":"2.0","id":asked["id"],"result":result});
                writeln!(stream.get_mut(), "{reply}").unwrap();
                asked["params"].clone()
            };
            answer(
                "core.hello",
                json!({
                    "version":3, "core_version":"0.0.0-dev", "run_id":"0",
                    "methods":["config.reload","operations.wait"],"topics":[]
                }),
            );
            let mut operation = json!({
                "id":"0-1","method":"config.reload","state":"running",
                "origin":{"kind":"command_line","name":"crewshed","version":"0.0.0-dev"},
                "started_at":"2026-01-01T00:00:00Z"
            });
            let params = answer(
                "config.reload",
                json!({
                    "revision":"rev","operation":operation,"repositories_released":["o/r"],
                    "effects":[{"pool":"web","change":"removed","runners_before":1,"runners_after":0,"stops_runners":true}]
                }),
            );
            assert_eq!(
                params,
                json!({"revision":"rev","request_key":"k","accept":{"max_failed_jobs":1}})
            );
            operation["state"] = json!("cancelled");
            operation["result"] =
                json!({"applied":false,"revision":"rev","failed_jobs":[{"pool":"web","slot":1}]});
            assert_eq!(
                answer("operations.wait", json!({"operation":operation})),
                json!({"operation":"0-1"})
            );
        });
        let args = [
            "config",
            "reload",
            "--revision",
            "rev",
            "--yes",
            "--max-failed-jobs",
            "1",
            "--request-key",
            "k",
        ];
        let ran = if json {
            rig.run(&args)
        } else {
            let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
            command.arg("--test-root").arg(&rig.root).args(args);
            common::ran(&mut command)
        };
        server.join().unwrap();
        assert_eq!(ran.code, 14, "{ran:?}");
        if json {
            let result = ran.document();
            valid("config reload", &result);
            valid("error", &ran.error());
            assert_eq!(ran.error()["reason"], "cancelled");
            assert_eq!(result["revision"], "rev");
            assert_eq!(result["operation"]["state"], "cancelled");
            assert_eq!(result["operation"]["result"]["applied"], false);
            assert_eq!(result["effects"][0]["pool"], "web");
            assert_eq!(result["repositories_released"], json!(["o/r"]));
        } else {
            for words in [
                "was cancelled",
                "Revision rev",
                "not applied",
                "web slot 1",
                "1 to 0 runners",
                "o/r",
            ] {
                assert!(ran.out.contains(words), "{words}: {ran:?}");
            }
        }
    }
}

#[test]
fn configuration_previews_and_unreadable_input_start_nothing() {
    let rig = Rig::new();
    rig.run(&["config", "set", "routing_label=test", "--preview"])
        .refused(3, "no_core");
    rig.run(&["config", "reload", "--preview"])
        .refused(3, "no_core");
    piped(&rig, &["config", "create", "-", "--preview"], "").refused(3, "no_core");
    let huge = "é".repeat(524_288) + "x";
    piped(&rig, &["config", "apply", "-", "--revision", "r"], &huge).refused(9, "config_invalid");
    let missing = rig.root.join(PLANTED);
    let refused = rig.run(&["config", "create", missing.to_str().unwrap()]);
    refused.refused(9, "config_invalid");
    assert!(!refused.err.contains(PLANTED));
    rig.launched_nothing();
    rig.started_nothing();
}

#[test]
fn one_edit_validates_the_whole_batch_and_retries_at_the_original_revision() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let path = rig.root.join("config.toml");
    let original = format!(
        "# keep this comment\n{}",
        std::fs::read_to_string(&path).unwrap()
    );
    std::fs::write(&path, &original).unwrap();
    let revision = crewshed_config::inspect::revision(original.as_bytes());
    let args = [
        "config",
        "set",
        "--pool",
        "repo",
        "name=renamed",
        "organization=Other",
        "runner_group=private",
        "labels=first,second",
        "--unset",
        "repository",
        "--request-key",
        "convert",
        "--revision",
        &revision,
        "--no-wait",
    ];
    let saved = rig.run(&args);
    assert_eq!(saved.code, 0, "{saved:?}");
    assert!(saved.err.contains("started a core"));
    let result = saved.document();
    valid("config set", &result);
    assert_eq!(result["operation"]["method"], "config.edit");
    assert_eq!(result["operation"]["state"], "succeeded");
    assert_ne!(result["revision"], revision);
    assert_eq!(rig.run(&args).document(), result);
    let changed = std::fs::read_to_string(&path).unwrap();
    assert!(changed.contains("# keep this comment"));
    let read = rig.run(&["config", "show"]).document();
    assert_eq!(read["revision"], result["revision"]);
    let pool = &read["pools"][0];
    assert_eq!(pool["name"], "renamed");
    assert_eq!(pool["organization"], "Other");
    assert_eq!(pool["labels"], json!(["first", "second"]));
    assert!(pool.get("repository").is_none());

    rig.run(&[
        "config",
        "unset",
        "labels",
        "--pool",
        "renamed",
        "--revision",
        &revision,
    ])
    .refused(8, "config_changed");
    rig.run(&[
        "config",
        "set",
        "--pool",
        "renamed",
        "labels=changed",
        "runners=0",
    ])
    .refused(9, "config_invalid");
    rig.run(&["config", "set", "lifecycle.keep_awake=true"])
        .refused(6, "use_settings");
    rig.run(&["config", "unset", "schema_version"])
        .refused(6, "fixed_key");
    let preview = rig.run(&[
        "config",
        "unset",
        "--pool",
        "renamed",
        "labels",
        "--preview",
    ]);
    valid("config unset", &preview.document());
    assert!(preview.document()["preview"].is_object());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);
    let unset = rig.run(&["config", "unset", "--pool", "renamed", "labels"]);
    assert_eq!(unset.code, 0, "{unset:?}");
    valid("config unset", &unset.document());
    assert!(
        rig.run(&["config", "show"]).document()["pools"][0]
            .get("labels")
            .is_none()
    );
}

#[test]
fn pool_and_volume_commands_use_names_and_report_the_saved_change() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let mut add = vec![
        "config",
        "add-pool",
        "extra",
        "repository=Other/New",
        "runners=1",
        "labels=only-extra",
    ];
    if cfg!(target_os = "macos") {
        add.push("disk_gb=40");
    }
    let added = rig.run(&add);
    assert_eq!(added.code, 0, "{added:?}");
    valid("config add-pool", &added.document());
    let read = || rig.run(&["config", "show"]).document()["pools"].clone();
    assert_eq!(read()[2]["name"], "extra");
    let volume = rig.run(&["config", "add-volume", "extra", "cache", "/cache"]);
    if cfg!(target_os = "macos") {
        volume.refused(9, "config_invalid");
    } else {
        assert_eq!(volume.code, 0, "{volume:?}");
        valid("config add-volume", &volume.document());
        assert_eq!(read()[2]["volumes"][0]["mount_path"], "/cache");
        let removed = rig.run(&["config", "remove-volume", "extra", "cache"]);
        assert_eq!(removed.code, 0, "{removed:?}");
        valid("config remove-volume", &removed.document());
        assert!(read()[2]["volumes"][0].is_null());
    }
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    command.arg("--test-root").arg(&rig.root).args([
        "--test-elevated",
        "no",
        "config",
        "set",
        "routing_label=updated",
    ]);
    let terminal = common::ran(&mut command);
    assert_eq!(terminal.code, 0, "{terminal:?}");
    assert!(
        terminal.out.contains("Configuration applied."),
        "{terminal:?}"
    );
    assert!(terminal.out.contains("Revision"), "{terminal:?}");
    let missing = rig.run(&["config", "remove-volume", "extra", "cache"]);
    valid("error", &missing.refused(10, "unknown_volume"));
    let removed = rig.run(&["config", "remove-pool", "extra"]);
    assert_eq!(removed.code, 0, "{removed:?}");
    valid("config remove-pool", &removed.document());
    let missing = rig.run(&["config", "remove-pool", "extra"]);
    valid("error", &missing.refused(10, "unknown_pool"));
    assert_eq!(read().as_array().unwrap().len(), 2);
}

#[test]
fn a_first_configuration_can_be_replaced_and_reloaded_without_starting_runners() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let path = rig.root.join("config.toml");
    let proposal = rig.root.join("proposal.toml");
    std::fs::rename(&path, &proposal).unwrap();
    let original = std::fs::read_to_string(&proposal).unwrap();
    let create = || rig.run(&["config", "create", proposal.to_str().unwrap()]);
    let created = create();
    assert_eq!(created.code, 0, "{created:?}");
    assert!(created.err.contains("started a core"));
    let document = created.document();
    valid("config create", &document);
    assert_eq!(document["operation"]["state"], "succeeded");
    assert_eq!(document["operation"]["result"]["applied"], true);
    let revision = document["revision"].as_str().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    create().refused(8, "file_exists");
    let replacement = original.replace("O/R", "O/New");
    let apply = ["config", "apply", "-", "--revision", revision];
    let mut preview = apply.to_vec();
    preview.push("--preview");
    let predicted = piped(&rig, &preview, &replacement);
    assert_eq!(predicted.code, 0, "{predicted:?}");
    valid("config apply", &predicted.document());
    assert!(predicted.document()["preview"].is_object());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    let mut keyed = apply.to_vec();
    keyed.extend(["--request-key", "update", "--no-wait"]);
    let saved = piped(&rig, &keyed, &replacement);
    assert_eq!(saved.code, 0, "{saved:?}");
    let applied = saved.document();
    valid("config apply", &applied);
    assert_ne!(applied["revision"], revision);
    assert_eq!(
        applied["operation"]["result"]["revision"],
        applied["revision"]
    );
    assert_eq!(
        applied["repositories_released"].as_array().unwrap().len(),
        1
    );
    assert!(!applied["effects"].as_array().unwrap().is_empty());
    assert_eq!(piped(&rig, &keyed, &replacement).document(), applied);
    piped(&rig, &keyed, &original).refused(8, "request_key_reused");
    piped(&rig, &apply, &original).refused(8, "config_changed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), replacement);
    std::fs::write(&path, &original).unwrap();
    rig.run(&[
        "config",
        "reload",
        "--revision",
        applied["revision"].as_str().unwrap(),
    ])
    .refused(8, "config_changed");
    let reloaded = rig.run(&["config", "reload"]);
    assert_eq!(reloaded.code, 0, "{reloaded:?}");
    let result = reloaded.document();
    valid("config reload", &result);
    assert_eq!(result["revision"], revision);
    assert_eq!(result["operation"]["result"]["applied"], true);
    let state = rig.run(&["runners", "status"]).document();
    assert_eq!(state["runners"]["running"], false);
    assert_eq!(state["configuration"]["revision"], revision);
    assert_eq!(state["configuration"]["last_apply"]["outcome"], "applied");
    let invalid = format!("{PLANTED} = 1\n{original}");
    std::fs::write(&path, &invalid).unwrap();
    let refused = rig.run(&["config", "reload"]);
    let error = refused.refused(9, "config_invalid");
    assert!(!error["problems"].as_array().unwrap().is_empty());
    assert!(!refused.err.contains(PLANTED));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
    assert_eq!(
        rig.run(&["runners", "status"]).document()["configuration"]["revision"],
        revision
    );
    assert!(!rig.logs().contains(PLANTED));
}

#[test]
fn offline_show_and_check_read_disk_file_and_stdin_without_starting_a_core() {
    let rig = Rig::new();
    let show = || rig.run(&["config", "show"]);
    let check = || rig.run(&["config", "check"]);
    let missing = show();
    assert_eq!(missing.code, 0);
    assert_eq!(missing.document()["status"], "missing");
    valid("config show", &missing.document());
    assert_eq!(check().code, 9);
    let path = rig.root.join("config.toml");
    assert!(!path.exists());
    token_configuration(&rig);
    let original = std::fs::read_to_string(&path).unwrap();
    let shown = show();
    assert_eq!(shown.code, 0, "{shown:?}");
    let document = shown.document();
    valid("config show", &document);
    assert_eq!(document["status"], "valid");
    assert!(document["revision"].is_string());
    assert_eq!(document["pools"][0]["name"], "repo");
    let proposal = rig.root.join("proposal.toml");
    std::fs::write(&proposal, &original).unwrap();
    for result in [
        check(),
        rig.run(&["config", "check", proposal.to_str().unwrap()]),
        piped(&rig, &["config", "check", "-"], &original),
    ] {
        assert_eq!(result.code, 0, "{result:?}");
        let document = result.document();
        valid("config check", &document);
        assert_eq!(document["valid"], true);
        assert_eq!(document.get("effects"), Some(&Value::Null));
        assert_eq!(document.get("repositories_released"), Some(&Value::Null));
    }
    let invalid = piped(&rig, &["config", "check", "-"], &format!("{PLANTED} = ["));
    invalid_check(&invalid);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    assert_eq!(std::fs::read_to_string(&proposal).unwrap(), original);
    rig.launched_nothing();
    rig.started_nothing();
}

#[test]
fn error_and_result_keep_the_same_hundred_of_101_problems_online_and_offline() {
    let rig = Rig::new();
    token_configuration(&rig);
    let original = std::fs::read_to_string(rig.root.join("config.toml")).unwrap();
    let keys = (0..101)
        .map(|i| format!("{PLANTED}{i} = 1\n"))
        .collect::<String>();
    let text = format!("{keys}{original}");
    let check = || {
        let result = piped(&rig, &["config", "check", "-"], &text);
        let document = invalid_check(&result);
        assert_eq!(document["problems"].as_array().unwrap().len(), 100);
        assert_eq!(document["problems_omitted"], 1);
        assert_eq!(
            std::fs::read_to_string(rig.root.join("config.toml")).unwrap(),
            original
        );
        document
    };
    let offline = check();
    assert!(offline["effects"].is_null());
    rig.launched_nothing();
    rig.started_nothing();
    if can_start() {
        rig.started();
        let online = check();
        assert!(online["effects"].is_array());
        assert_eq!(offline["problems"], online["problems"]);
    }
}

#[cfg(unix)]
#[test]
fn configuration_commands_warn_and_use_disk_when_a_core_never_answers() {
    for verb in ["show", "check"] {
        let rig = Rig::new();
        token_configuration(&rig);
        let _silent = common::channel(&rig);
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
        command
            .arg("--test-root")
            .arg(&rig.root)
            .args(["config", verb])
            .stdin(std::process::Stdio::null());
        let result = common::ran(&mut command);
        assert_eq!(result.code, 0, "{result:?}");
        assert!(result.err.contains("offline"), "{result:?}");
        if verb == "show" {
            assert!(
                result.out.contains("Revision") && result.out.contains("repo"),
                "{result:?}"
            );
        } else {
            assert!(
                result.out.contains("Valid configuration.")
                    && result
                        .out
                        .contains("Effects on running pools are unavailable."),
                "{result:?}"
            );
        }
        rig.launched_nothing();
    }
}

#[test]
fn inherited_labels_cannot_push_the_first_hundred_problems_over_the_answer_limit() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let (host, disk) = if cfg!(target_os = "macos") {
        (
            "[budget]\ncpus = 64\nmemory_gb = 256\ndisk_gb = 2000",
            "disk_gb = 40",
        )
    } else {
        ("image_name = 'actions-runner:local'", "")
    };
    let label = "a".repeat(200_000);
    let mut text = format!("schema_version = 1\nrouting_label = '{label}'\n{host}\n");
    for index in 1..=15 {
        text.push_str(&format!(
            "[[pool]]\nname = 'p{index:02}'\nrepository = 'o/r'\nrunners = 1\n{disk}\n"
        ));
    }
    let check = |online: bool| {
        let result = piped(&rig, &["config", "check", "-"], &text);
        let document = invalid_check(&result);
        assert_eq!(document["effects"].is_array(), online);
        assert_eq!(document["problems_omitted"], 5);
        assert_eq!(document["problems"].as_array().unwrap().len(), 100);
        assert!(!result.out.contains(&label));
        document["problems"].clone()
    };
    let offline = check(false);
    rig.started();
    let online = check(true);
    assert_eq!(offline, online);
    assert_eq!(rig.run(&["core", "status"]).code, 0);
}

#[test]
fn online_and_offline_checks_keep_the_same_collision_prefix_and_leave_the_host_alone() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    token_configuration(&rig);
    let path = rig.root.join("config.toml");
    let original = std::fs::read_to_string(&path).unwrap();
    let mut parts = original.split("[[pool]]");
    let header = parts.next().unwrap();
    let pool = parts.next().unwrap();
    let count = 2_000;
    let proposal = format!("{header}{}", format!("[[pool]]{pool}").repeat(count));
    assert!(proposal.len() as u64 <= crewshed_config::MAX_CONFIG_BYTES);
    let check = || piped(&rig, &["config", "check", "-"], &proposal);
    let offline = check();
    let first = invalid_check(&offline);
    assert_eq!(first["problems"].as_array().unwrap().len(), 100);
    assert_eq!(first["problems"][0]["path"], "pool[1].name");
    assert_eq!(first["problems"][1]["path"], "pool[1].labels");
    let over_budget = if cfg!(target_os = "macos") { 3 } else { 0 };
    assert_eq!(
        first["problems_omitted"],
        count * (count - 1) + over_budget - 100
    );
    let shown = rig.run(&["config", "show"]).document();
    rig.started();
    let status = || rig.run(&["runners", "status"]).document();
    let before = status();
    let online_show = rig.run(&["config", "show"]);
    assert!(!online_show.err.contains("offline"));
    assert_eq!(shown, online_show.document());
    let valid_file = rig.run(&["config", "check"]);
    assert_eq!(valid_file.code, 0, "{valid_file:?}");
    assert!(valid_file.document()["effects"].is_array());
    let online = check();
    assert!(!online.err.contains("offline"), "{online:?}");
    let second = invalid_check(&online);
    assert_eq!(first["problems"], second["problems"]);
    assert_eq!(first["problems_omitted"], second["problems_omitted"]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    let after = status();
    assert_eq!(before["run_id"], after["run_id"]);
    assert_eq!(before["pools"], after["pools"]);
}

#[cfg(unix)]
#[test]
fn incompatible_core_gets_no_proposed_file() {
    use std::io::{BufRead, BufReader, Write};
    let rig = Rig::new();
    token_configuration(&rig);
    let listener = common::channel(&rig);
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line).unwrap();
        let hello: Value = serde_json::from_str(&line).unwrap();
        let answer = json!({"jsonrpc":"2.0","id":hello["id"],"result":{
            "version":5,"core_version":"0.0.0-dev","run_id":"a","methods":["config.check"],"topics":[]
        }});
        writeln!(stream.get_mut(), "{answer}").unwrap();
        assert_eq!(stream.read_line(&mut line).unwrap(), 0);
    });
    let result = piped(&rig, &["config", "check", "-"], "x = [");
    server.join().unwrap();
    assert_eq!(result.code, 9, "{result:?}");
    assert!(result.err.contains("offline"));
    assert_eq!(result.document().get("effects"), Some(&Value::Null));
    rig.launched_nothing();
}

struct LogFollow {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl LogFollow {
    fn start(mut command: std::process::Command) -> Self {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;

        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            lines,
            reader: Some(reader),
        }
    }

    fn line(&self) -> String {
        let line = self.lines.recv_timeout(Duration::from_secs(15)).unwrap();
        assert!(!line.contains(PLANTED));
        line
    }

    fn update(&self) -> Value {
        let update: Value = serde_json::from_str(&self.line()).unwrap();
        valid("logs show --follow", &update);
        assert_eq!(update["topic"], "logs");
        update
    }

    fn finish(&mut self) -> common::Ran {
        use std::io::Read;

        until(Duration::from_secs(20), "log follower to exit", || {
            self.child.try_wait().unwrap().is_some()
        });
        self.reader.take().unwrap().join().unwrap();
        let mut err = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut err)
            .unwrap();
        assert!(!err.contains(PLANTED));
        common::Ran {
            code: self.child.wait().unwrap().code().unwrap(),
            out: self.lines.try_iter().collect(),
            err,
            took: Duration::ZERO,
        }
    }
}

impl Drop for LogFollow {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[test]
fn a_named_follow_prints_only_its_file_and_reports_removal_in_both_formats() {
    let rig = Rig::new();
    let first = "crewshed-20261227000000000-1.log";
    let args = ["logs", "show", first, "--follow"];
    rig.run(&args).refused(10, "unknown_log");
    private_log(&rig, first, "first\n");
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    command.arg("--test-root").arg(&rig.root).args(args);
    let mut human = LogFollow::start(command);
    let mut json = LogFollow::start(rig.command(&args));
    assert_eq!(human.line(), "first");
    let initial = json.update();
    assert_eq!(
        initial,
        json!({"subscription":"local","topic":"logs","log":first,"lines":"first\n","replace":true})
    );
    private_log(&rig, LOG, "another\n");
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(rig.places.log_directory().join(first))
        .unwrap()
        .write_all(format!("label_{PLANTED}\n").as_bytes())
        .unwrap();
    assert_eq!(human.line(), "<masked>");
    let added = json.update();
    assert_eq!(added["log"], first);
    assert_eq!(added["lines"], "<masked>\n");
    assert_eq!(added["replace"], false);
    std::fs::remove_file(rig.places.log_directory().join(first)).unwrap();
    let error = json.finish().refused(10, "unknown_log");
    valid("error", &error);
    let ran = human.finish();
    assert_eq!(ran.code, 10);
    assert!(ran.out.is_empty());
    assert!(ran.err.contains("crewshed logs list"));
    rig.launched_nothing();
}

#[test]
fn a_named_follow_rejects_a_same_name_replacement_after_stopping() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    private_log(&rig, LOG, "original\n");
    let mut follow = LogFollow::start(rig.command(&["logs", "show", LOG, "--follow"]));
    let first = follow.update();
    assert_ne!(first["subscription"], "local");
    assert_eq!(first["lines"], "original\n");
    assert_eq!(rig.run(&["core", "stop"]).code, 0);
    let folder = rig.places.log_directory();
    std::fs::rename(folder.join(LOG), folder.join("old")).unwrap();
    private_log(&rig, LOG, "replacement\n");
    follow.finish().refused(10, "unknown_log");
}

#[cfg(unix)]
#[test]
fn the_first_snapshot_excludes_earlier_rotations_even_after_a_disconnect() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;

    let rig = Rig::new();
    let listener = common::channel(&rig);
    listener.set_nonblocking(true).unwrap();
    let subscribe = || {
        let mut accepted = None;
        until(Duration::from_secs(10), "a subscriber", || {
            accepted = listener.accept().ok();
            accepted.is_some()
        });
        let (stream, _) = accepted.unwrap();
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut stream = BufReader::new(stream);
        for (method, result) in [
            (
                "core.hello",
                json!({
                    "version":3,"core_version":"0.0.0-dev","run_id":"0",
                    "methods":["events.subscribe"],"topics":["logs"]
                }),
            ),
            ("events.subscribe", json!({"subscription":"s1"})),
        ] {
            let mut line = String::new();
            stream.read_line(&mut line).unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(request["method"], method);
            let answer = json!({"jsonrpc":"2.0","id":request["id"],"result":result});
            writeln!(stream.get_mut(), "{answer}").unwrap();
        }
        stream.into_inner()
    };
    let send = |mut stream: &UnixStream, lines: &str, replace: bool| {
        let frame = json!({"jsonrpc":"2.0","method":"events.update","params":{
            "subscription":"s1","topic":"logs","log":LOG,"lines":lines,"replace":replace
        }});
        writeln!(stream, "{frame}").unwrap();
    };
    private_log(&rig, "crewshed-20261227000000000-1.log", "A\n");
    let follow = LogFollow::start(rig.command(&["logs", "show", "--follow"]));
    let first = subscribe();
    private_log(&rig, "crewshed-20261228000000000-1.log", "B\n");
    private_log(&rig, LOG, "C\n");
    send(&first, "C\n", true);
    assert_eq!(follow.update()["lines"], "C\n");
    drop(first);
    std::fs::OpenOptions::new()
        .append(true)
        .open(rig.places.log_directory().join(LOG))
        .unwrap()
        .write_all(b"tail\n")
        .unwrap();
    let local = follow.update();
    assert_eq!(local["subscription"], "local");
    assert_eq!(local["lines"], "tail\n");
    let again = subscribe();
    send(&again, "C\ntail\n", true);
    send(&again, "connected\n", false);
    let resumed = follow.update();
    assert_eq!(resumed["subscription"], "s1");
    assert_eq!(resumed["lines"], "connected\n");
    assert_eq!(resumed["replace"], false);
}

#[test]
fn a_follow_waits_without_starting_a_core_and_refuses_an_oversized_event() {
    let rig = Rig::new();
    let folder = rig.places.log_directory();
    private_log(&rig, "prepared", "first\n");
    let mut follow = LogFollow::start(rig.command(&["logs", "show", "--follow"]));
    assert_eq!(
        follow.update(),
        json!({"subscription":"local","topic":"logs","log":null,"lines":"","replace":true})
    );
    std::fs::rename(folder.join("prepared"), folder.join(LOG)).unwrap();
    let first = follow.update();
    assert_eq!(first["log"], LOG);
    assert_eq!(first["lines"], "first\n");
    private_log(&rig, "prepared", &"\\".repeat(8 * 1024 * 1024 - 5));
    std::fs::rename(
        folder.join("prepared"),
        folder.join("crewshed-99991231235959999-2.log"),
    )
    .unwrap();
    let error = follow.finish().refused(13, "answer_too_large");
    assert!(
        error["next_step"]
            .as_str()
            .unwrap()
            .contains("crewshed logs path")
    );
    rig.launched_nothing();
}

#[test]
fn a_log_follow_crosses_a_stop_and_restart_without_replaying_the_old_file() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let started = rig.started();
    let follow = LogFollow::start(rig.command(&["logs", "show", "--follow"]));
    let first = follow.update();
    assert_ne!(first["subscription"], "local");
    assert!(first["lines"].as_str().unwrap().contains("Logging to "));
    let previous = first["log"].as_str().unwrap();
    assert_eq!(rig.run(&["core", "stop"]).code, 0);
    until(Duration::from_secs(5), "core to stop", || {
        core_is_gone(&rig)
    });
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(rig.places.log_directory().join(previous))
        .unwrap()
        .write_all(b"last line\n")
        .unwrap();
    let restarted = rig.started();
    assert_ne!(started["run_id"], restarted["run_id"]);
    let mut lines = String::new();
    let active = loop {
        let update = follow.update();
        if update["log"] != previous {
            assert_eq!(update["replace"], true);
            assert!(update["lines"].as_str().unwrap().contains("Logging to "));
            break update["log"].as_str().unwrap().to_owned();
        }
        assert_eq!(update["replace"], false);
        lines.push_str(update["lines"].as_str().unwrap());
    };
    assert_eq!(lines.matches("last line").count(), 1);
    assert!(!lines.contains("Logging to "));
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(rig.places.log_directory().join(&active))
        .unwrap();
    until(
        Duration::from_secs(12),
        "an append from the restarted core",
        || {
            file.write_all(b"after restart\n").unwrap();
            let update = follow.update();
            assert_eq!(update["log"], active);
            assert_eq!(update["replace"], false);
            let text = update["lines"].as_str().unwrap();
            assert!(!text.contains("Logging to "));
            update["subscription"] != "local" && text.contains("after restart")
        },
    );
    drop(file);
    let before = rig.run(&["runners", "status"]).document();
    #[cfg(unix)]
    let mut follow = follow;
    #[cfg(unix)]
    {
        assert!(
            std::process::Command::new("/bin/kill")
                .args(["-INT", &follow.child.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(follow.finish().code, 130);
    }
    drop(follow);
    let after = rig.run(&["runners", "status"]).document();
    assert_eq!(after["run_id"], restarted["run_id"]);
    assert_eq!(before["runners"], after["runners"]);
}

#[test]
fn host_check_and_images_list_ask_a_running_core_and_start_none() {
    let rig = Rig::new();
    for command in [["host", "check"], ["images", "list"]] {
        rig.run(&command).refused(3, "no_core");
    }
    rig.launched_nothing();
    rig.started_nothing();
    if !can_start() {
        return;
    }
    // a core of a test root asks only the programs in its `tools`, and there are none
    token_configuration(&rig);
    rig.started();
    let checked = rig.run(&["host", "check"]);
    assert_eq!(checked.code, 13, "{checked:?}");
    let (document, error) = (checked.document(), checked.error());
    assert_eq!(error["reason"], "check_failed", "{checked:?}");
    assert_eq!(document["passed"], false);
    assert!(
        document["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|check| check["outcome"] == "failed" && check["next_step"].is_string()),
        "{document}"
    );
    valid("host check", &document);
    valid("error", &error);

    let listed = rig.run(&["images", "list"]);
    assert_eq!(listed.code, 0, "{listed:?}");
    assert_eq!(listed.document()["images"][0]["presence"], "unknown");
    valid("images list", &listed.document());
}

/// plays a core of this version that serves `methods`, and answers each of the
/// `connections` with `result`.
#[cfg(unix)]
fn a_core_that_answers(
    rig: &Rig,
    methods: &[&str],
    result: Value,
    connections: usize,
) -> std::thread::JoinHandle<()> {
    use std::io::{BufRead, BufReader, Write};

    let listener = common::channel(rig);
    let methods = json!(methods);
    std::thread::spawn(move || {
        for _ in 0..connections {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            while stream.read_line(&mut line).is_ok_and(|read| read > 0) {
                let asked: Value = serde_json::from_str(&line).unwrap();
                let result = if asked["method"] == "core.hello" {
                    json!({
                        "version": 3, "core_version": env!("CARGO_PKG_VERSION"),
                        "run_id": "0", "methods": methods, "topics": []
                    })
                } else {
                    result.clone()
                };
                let reply = json!({"jsonrpc":"2.0","id":asked["id"],"result":result});
                let _ = writeln!(stream.get_mut(), "{reply}");
                line.clear();
            }
        }
    })
}

/// the command line at `rig` without `--json`.
#[cfg(unix)]
fn words(rig: &Rig, args: &[&str]) -> common::Ran {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
    command.arg("--test-root").arg(&rig.root).args(args);
    common::ran(&mut command)
}

#[cfg(unix)]
#[test]
fn a_host_check_with_warnings_only_succeeds_and_shows_each_next_step() {
    let rig = Rig::new();
    let result = json!({"passed": true, "checks": [
        {"check": "tart", "outcome": "passed", "message": "Tart runs."},
        {"check": "image", "name": "golden macOS VM", "outcome": "warning",
         "message": "The runner is old.", "next_step": "Build it again."},
    ]});
    let core = a_core_that_answers(&rig, &["host.check"], result.clone(), 2);
    let ran = rig.run(&["host", "check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.err.is_empty(), "{ran:?}");
    assert_eq!(ran.document(), result);
    valid("host check", &ran.document());
    let read = words(&rig, &["host", "check"]);
    assert_eq!(read.code, 0, "{read:?}");
    assert_eq!(
        read.out,
        "tart: passed. Tart runs.\n\
         image golden macOS VM: warning. The runner is old.\n  Next: Build it again.\n"
    );
    core.join().unwrap();
}

#[cfg(unix)]
#[test]
fn an_images_list_tells_each_presence_apart_and_says_each_warning_in_words() {
    let rig = Rig::new();
    let warned = |code: &str| json!({"code": code, "days": 40, "version": "2.0.0"});
    let codes = [
        "not_built_by_crewshed",
        "packages_old",
        "image_old",
        "runner_old",
        "runner_may_be_newer",
        "runner_age_unknown",
        "base_old",
    ];
    let image = |name: &str, presence: &str, warnings: Vec<Value>| {
        json!({"name": name, "kind": "golden_linux", "presence": presence,
               "lines": [{"name": "built", "value": "then"}], "warnings": warnings})
    };
    let result = json!({"images": [
        image("a", "present", codes.map(warned).to_vec()),
        image("b", "missing", vec![]),
        image("c", "unusable", vec![]),
        image("d", "unknown", vec![]),
    ]});
    let core = a_core_that_answers(&rig, &["images.list"], result.clone(), 2);
    let ran = rig.run(&["images", "list"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.document(), result);
    let read = words(&rig, &["images", "list"]);
    assert_eq!(read.code, 0, "{read:?}");
    for (name, presence) in [
        ("a", "present"),
        ("b", "missing"),
        ("c", "unusable"),
        ("d", "unknown"),
    ] {
        let row = format!("{name}  golden_linux  {presence}\n  built: then\n");
        assert!(read.out.contains(&row), "{read:?}");
    }
    assert_eq!(read.out.matches("  Warning: ").count(), codes.len());
    for code in codes {
        assert!(!read.out.contains(code), "not in words: {read:?}");
    }
    assert!(
        read.out
            .contains("its runner 2.0.0 was released 40 days ago"),
        "{read:?}"
    );
    core.join().unwrap();
}

#[cfg(unix)]
#[test]
fn a_core_that_does_not_serve_the_host_queries_is_not_asked() {
    let rig = Rig::new();
    let core = a_core_that_answers(&rig, &["core.status"], json!({}), 2);
    for command in [["host", "check"], ["images", "list"]] {
        rig.run(&command).refused(15, "core_too_old");
    }
    core.join().unwrap();
}
