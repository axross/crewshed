//! the `core` commands as real processes against a real core: their documents, their
//! exit codes, and which of them start a core.
// a release build takes no test root, so these tests are a debug build's
#![cfg(debug_assertions)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::time::Duration;

#[cfg(unix)]
use common::Over;
use common::{Rig, can_start, until};
use crewshed_client::lock::{self, Lock};
use serde_json::{Value, json};

const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";

fn core_is_gone(rig: &Rig) -> bool {
    !lock::is_held(&rig.places, Lock::Core).unwrap_or(true)
}

/// of the `core` commands, `start` alone starts a core.
#[test]
fn without_a_core_only_a_start_starts_one() {
    let rig = Rig::new();
    let status = rig.run(&["core", "status"]);
    let error = status.refused(3, "no_core");
    assert_eq!(error["category"], "core_not_running");
    assert_eq!(error["next_step"], "Run `crewshed core start`.");

    let stop = rig.run(&["core", "stop"]);
    assert_eq!(stop.code, 0, "{stop:?}");
    assert_eq!(stop.document(), json!({ "core_running": false }));
    let preview = rig.run(&["core", "stop", "--preview"]);
    assert_eq!((preview.code, preview.document()), (0, stop.document()));

    let preview = rig.run(&["core", "start", "--preview"]);
    assert_eq!(preview.code, 0, "{preview:?}");
    let lost = preview.document();
    let lost = lost["preview"].as_object().unwrap();
    for (member, value) in lost {
        assert!(
            *value == json!([]) || *value == json!(false),
            "{member}: {value}"
        );
    }

    let version = rig.run(&["core", "version"]);
    assert_eq!(version.code, 0, "{version:?}");
    let version = version.document();
    assert_eq!(version["command_line"], "0.0.0-dev");
    assert_eq!(version["core"], Value::Null);
    assert_eq!(version["unknown"]["reason"], "no_core");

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

/// without `--json`, a result is words on standard output and a message is on
/// standard error.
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
        &["core", "stop", "--wait-limit", "1m"],
        &["core", "status", PLANTED],
        &["core", PLANTED],
        &["core", "stop", "--wait-limit", PLANTED, "--after-jobs"],
    ] {
        let ran = rig.run(command);
        ran.refused(2, "invalid_arguments");
        assert!(!ran.err.contains(PLANTED), "{ran:?}");
    }
    for command in [
        &["runners", "start"][..],
        &["tokens", "set", PLANTED],
        &["config", "show"],
        &["describe"],
    ] {
        let ran = rig.run(command);
        ran.refused(15, "unknown_method");
        assert!(!ran.err.contains(PLANTED), "{ran:?}");
    }
    rig.started_nothing();
}

/// an error that the core answers ends the command with its category's code.
#[test]
fn an_answer_of_the_core_that_is_an_error_has_its_exit_code() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    let long = "k".repeat(201);
    let ran = rig.run(&["core", "stop", "--request-key", &long]);
    ran.refused(9, "invalid_parameter");
    assert!(!ran.err.contains(&long), "{ran:?}");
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

/// an interrupted wait ends with 130, and what it waited for goes on.
#[cfg(unix)]
#[test]
fn an_interrupted_wait_ends_with_130() {
    use std::process::{Command, Stdio};

    use common::Ran;

    if !can_start() {
        return;
    }
    let interrupted = |rig: &Rig, args: &[&str], ready: &dyn Fn() -> bool| {
        let child = rig
            .command(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        until(Duration::from_secs(20), "the wait", ready);
        // the command takes the signal once its runtime runs, a moment after its start
        std::thread::sleep(Duration::from_millis(500));
        let kill = Command::new("/bin/kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(kill.success());
        Ran::of(&child.wait_with_output().unwrap(), Duration::ZERO)
    };

    // a start that waits for a core that does not answer
    let rig = Rig::new();
    let ran = interrupted(
        &rig,
        &["--test-core-arg=--test-silent", "core", "start"],
        &|| !core_is_gone(&rig),
    );
    assert_eq!(ran.code, 130, "{ran:?}");
    assert!(ran.err.contains("interrupted"), "{ran:?}");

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

/// plays a core that answers the handshake and, asked to stop, says `last` and ends
/// the connection without an answer.
#[cfg(unix)]
fn a_core_that_loses_its_answer(rig: &Rig, last: &'static str) {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::UnixListener;

    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(rig.places.channel_directory())
        .unwrap();
    let listener = UnixListener::bind(rig.places.socket_path()).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            let _ = stream.read_line(&mut line);
            let hello: Value = serde_json::from_str(&line).unwrap();
            let answer = json!({"jsonrpc": "2.0", "id": hello["id"], "result": {
                "version": 3, "core_version": "0.0.0-dev", "run_id": "0",
                "methods": ["core.stop"], "topics": []}});
            let _ = writeln!(stream.get_mut(), "{answer}");
            line.clear();
            let _ = stream.read_line(&mut line);
            let _ = stream.get_mut().write_all(last.as_bytes());
        }
    });
}

/// a stop whose answer is lost is done only where the core said that it ends; else
/// nothing says what became of it.
#[cfg(unix)]
#[test]
fn a_lost_answer_of_a_stop_is_done_only_where_the_core_said_that_it_ends() {
    let rig = Rig::new();
    a_core_that_loses_its_answer(&rig, "");
    let ran = rig.run(&["core", "stop"]);
    let error = ran.refused(16, "answer_lost");
    assert_eq!(error["category"], "outcome_unknown");

    let rig = Rig::new();
    a_core_that_loses_its_answer(
        &rig,
        "{\"jsonrpc\":\"2.0\",\"method\":\"core.ending\",\"params\":{}}\n",
    );
    let ran = rig.run(&["core", "stop"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.document(), json!({ "core_running": false }));
    assert!(ran.err.contains("details are missing"), "{ran:?}");

    // a preview asked for no stop, so a core that ends meanwhile says nothing of it
    let rig = Rig::new();
    a_core_that_loses_its_answer(
        &rig,
        "{\"jsonrpc\":\"2.0\",\"method\":\"core.ending\",\"params\":{}}\n",
    );
    let ran = rig.run(&["core", "stop", "--preview"]);
    ran.refused(11, "core_silent");
}

/// a start that meets a core which stops waits until it is gone, and starts one; a
/// status says what it met.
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

/// the client reads nothing of the temporary folder, so one that cannot be used
/// blocks nothing.
#[cfg(target_os = "macos")]
#[test]
fn an_unusable_temporary_folder_blocks_nothing() {
    let rig = Rig::new();
    let mut command = rig.command(&["core", "status"]);
    command.env("TMPDIR", rig.root.join("no-such-folder"));
    common::ran(&mut command).refused(3, "no_core");
}

/// a channel that this command may not use does not say whether a core runs.
#[cfg(unix)]
#[test]
fn blocked_access_is_said_with_what_to_allow() {
    use std::os::unix::fs::PermissionsExt;

    let rig = Rig::new();
    let channel = rig.places.channel_directory();
    std::fs::create_dir(channel).unwrap();
    std::fs::set_permissions(channel, std::fs::Permissions::from_mode(0o755)).unwrap();
    for command in [
        &["core", "status"][..],
        &["core", "start"],
        &["core", "stop"],
    ] {
        let ran = rig.run(command);
        let error = ran.refused(4, "access_denied");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("cannot tell whether"), "{message}");
        let private = error["next_step"].as_str().unwrap();
        assert!(private.contains("mode 0700"), "{private}");
    }
    rig.launched_nothing();
    rig.started_nothing();
}

/// inside a sandbox that keeps a command from the channel of a core that runs, each
/// command says that it cannot tell whether one does, and only a start says to start
/// the core outside; the others name what to allow.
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
    let outside = |next_step: &Value| {
        let next_step = next_step.as_str().unwrap();
        assert!(next_step.contains("outside the sandbox"), "{next_step}");
        next_step.to_string()
    };

    for command in [
        &["core", "status"][..],
        &["core", "stop"],
        &["core", "stop", "--preview"],
        &["core", "start", "--preview"],
    ] {
        let error = sandboxed(command).refused(4, "sandboxed");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("cannot tell whether"), "{message}");
        let next_step = outside(&error["next_step"]);
        assert!(next_step.contains(&socket), "{next_step}");
        assert!(!next_step.contains("core start"), "{next_step}");
    }

    let error = sandboxed(&["core", "start"]).refused(4, "sandboxed");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("cannot tell whether"), "{message}");
    assert!(outside(&error["next_step"]).contains("`crewshed core start`"));

    let version = sandboxed(&["core", "version"]);
    assert_eq!(version.code, 0, "{version:?}");
    let unknown = &version.document()["unknown"];
    assert_eq!(unknown["reason"], "sandboxed");
    assert!(outside(&unknown["next_step"]).contains(&socket));
}

/// where the account cannot be read, no command knows where the core is, and
/// `core version` still says its own version.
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
