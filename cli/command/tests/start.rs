//! finding and starting a core with the two real processes, against stand-ins: on
//! macOS by launchd, and on Windows by the two steps of a start there.
// a release build takes no test root, so these tests are a debug build's
#![cfg(debug_assertions)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Over, Ran, Rig, can_start};
use crewshed_client::lock::{self, Lock};
use crewshed_client::sandbox;

/// within which a refused or failed start is reported.
const REPORTED_WITHIN: Duration = Duration::from_secs(20);
/// within which a command ends that waits until the time of a start is over. that
/// time leaves a second of the 20, which a loaded computer spends on starting the
/// processes, so this only shows that the command ends; the client library's tests
/// show on a paused clock that a start reports within the 20.
const ENDS_WITHIN: Duration = Duration::from_secs(45);
/// within which a command answers that finds a running core and only reads.
const READS_WITHIN: Duration = Duration::from_secs(2);

#[test]
fn a_start_starts_one_core_and_the_next_finds_it() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let first = rig.started();
    assert_eq!(first["started"], true);
    assert_eq!(first["relation"], "same");
    let second = rig.started();
    assert_eq!(second["started"], false);
    assert_eq!(second["run_id"], first["run_id"]);

    let status = rig.run(&["core", "status"]);
    assert_eq!(status.code, 0, "{status:?}");
    assert_eq!(status.document()["run_id"], first["run_id"]);
    assert!(status.took < READS_WITHIN, "{status:?}");
    // no reason of an attempt is left, and on macOS no property list of a job
    let left = std::fs::read_dir(rig.places.attempts_directory())
        .unwrap()
        .count();
    assert_eq!(left, 0);
}

/// whichever of two clients gets the start lock starts the core, and the other finds
/// it.
#[test]
fn two_starts_at_the_same_moment_leave_one_core() {
    if !can_start() {
        return;
    }
    for round in 0..10 {
        let rig = Rig::new();
        let both: Vec<_> = (0..2)
            .map(|_| {
                rig.command(&["core", "start"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let both: Vec<Ran> = both
            .into_iter()
            .map(|child| Ran::of(&child.wait_with_output().unwrap(), Duration::ZERO))
            .collect();
        for ran in &both {
            assert_eq!(ran.code, 0, "round {round}: {both:?}");
        }
        let (first, second) = (both[0].document(), both[1].document());
        assert_eq!(first["run_id"], second["run_id"], "round {round}");
        assert_ne!(
            first["started"], second["started"],
            "round {round}: {both:?}"
        );
    }
}

/// a look takes the machine's lock for a moment, and the core holds that lock before
/// it answers: neither may read as a fault or as another user's core.
#[test]
fn a_client_that_looks_while_a_core_starts_sees_no_false_answer() {
    if !can_start() {
        return;
    }
    for round in 0..5 {
        let rig = Rig::new();
        let over = Arc::new(AtomicBool::new(false));
        let looker = {
            let (over, places) = (Arc::clone(&over), rig.places.clone());
            std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                let finder = crewshed_client::find::Finder {
                    places,
                    client: crewshed_client::params::ClientInfo {
                        kind: "command_line".to_string(),
                        name: "test".to_string(),
                        version: "1".to_string(),
                    },
                    core: common::core_program(),
                    answers: crewshed_client::find::Answers {
                        sandbox: Some(sandbox::Sandbox::Outside),
                        ..Default::default()
                    },
                };
                let mut seen = false;
                while !over.load(Ordering::SeqCst) {
                    match runtime.block_on(finder.find()) {
                        Ok(Some(_)) => seen = true,
                        Ok(None) => assert!(!seen, "the core was there and is not"),
                        Err(error) => panic!("a look failed: {}", error.message),
                    }
                }
            })
        };
        let ends = Over(&over);
        let started = rig.started();
        drop(ends);
        looker.join().unwrap_or_else(|_| panic!("round {round}"));
        assert_eq!(started["started"], true);
    }
}

#[test]
fn a_core_that_refuses_leaves_the_reason_which_the_client_shows() {
    if !can_start() {
        return;
    }
    let store = if cfg!(target_os = "macos") {
        "Unlock the login keychain in Keychain Access, then start the core again."
    } else if cfg!(windows) {
        "Make sure that the Credential Manager of this user works, then start the core again."
    } else {
        "Run the core on Windows or macOS."
    };
    let outside = "Start the core outside the sandbox with `crewshed core start`.";
    let ordinary = "Run `crewshed core start` in an ordinary terminal.";
    for (core_args, code, reason, next_step) in [
        (&["--test-store=unusable"][..], 12, "store_failed", store),
        (&["--test-sandbox=inside"], 4, "sandboxed", outside),
        (&["--test-elevated=yes"], 6, "cannot_drop_rights", ordinary),
        (&["--test-sandbox=failed"], 4, "sandboxed", outside),
    ] {
        let rig = Rig::new();
        let args: Vec<String> = core_args
            .iter()
            .map(|arg| format!("--test-core-arg={arg}"))
            .collect();
        let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
        args.extend(["core", "start"]);
        let ran = rig.run(&args);
        ran.refused_with(code, reason, next_step);
        assert!(ran.took < REPORTED_WITHIN, "{ran:?}");
        // the reason is removed once it has served
        let left = std::fs::read_dir(rig.places.attempts_directory())
            .unwrap()
            .count();
        assert_eq!(left, 0);
        assert!(!lock::is_held(&rig.places, Lock::Core).unwrap());
    }
}

#[test]
fn a_core_that_ends_while_it_starts_is_reported_with_its_log() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let ran = rig.run(&["--test-core-arg=--test-crash", "core", "start"]);
    let error = ran.refused_with(
        13,
        "core_ended",
        "Run `crewshed core status` in a moment. If no core runs, read the core's log, then \
         run `crewshed core start` again.",
    );
    let logs = rig.places.log_directory().display().to_string();
    assert!(
        error["message"].as_str().unwrap().contains(&logs),
        "{error}"
    );
    assert!(ran.took < ENDS_WITHIN, "{ran:?}");
}

/// the next step where a core of this user does not answer.
const TRY_AGAIN: &str =
    "Try again in a moment, and if it still does not answer then, end the core's process.";

/// the process that the message of an error names.
#[track_caller]
fn named_process(error: &serde_json::Value) -> u32 {
    let message = error["message"].as_str().unwrap();
    message
        .split_once("(process ")
        .and_then(|(_, rest)| rest.split_once(')'))
        .and_then(|(number, _)| number.parse().ok())
        .unwrap_or_else(|| panic!("no process is named: {message}"))
}

#[test]
fn a_core_of_this_user_that_does_not_answer_is_said_and_none_is_started() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let silent = "--test-core-arg=--test-silent";
    let first = rig.run(&[silent, "core", "start"]);
    let process = named_process(&first.refused_with(11, "core_silent", TRY_AGAIN));
    assert!(first.took < ENDS_WITHIN, "{first:?}");
    std::fs::remove_dir_all(rig.places.attempts_directory()).unwrap();

    // each later command names the same process. on Windows the first one takes the
    // channel's only instance, so the later ones learn it from the core's lock
    for command in [
        &["core", "start"][..],
        &["core", "status"],
        &["core", "stop"],
    ] {
        let ran = rig.run(command);
        let error = ran.refused_with(11, "core_silent", TRY_AGAIN);
        assert_eq!(named_process(&error), process);
        assert!(ran.took < ENDS_WITHIN, "{ran:?}");
    }
    // one core, of the first start
    rig.launched_nothing();
    assert_eq!(rig.logs().matches("Logging to").count(), 1);
}

/// a lock that says "a core of this user" without any channel, as a core has for a
/// moment at each end of its life.
#[test]
fn a_held_lock_of_this_users_core_starts_none() {
    let rig = Rig::new();
    lock::prepare(&rig.places).unwrap();
    let _held = lock::try_take(&rig.places, Lock::Core).unwrap().unwrap();
    for command in [&["core", "start"][..], &["core", "status"]] {
        let ran = rig.run(command);
        ran.refused_with(11, "core_silent", TRY_AGAIN);
        assert!(ran.took < ENDS_WITHIN, "{ran:?}");
    }
    // where no process is known, on Windows, another program can hold the lock
    #[cfg(windows)]
    {
        std::fs::remove_file(rig.places.core_process_file()).unwrap();
        rig.run(&["core", "status"]).refused_with(
            11,
            "core_silent",
            "Try again in a moment, and if it still does not answer then, end the core's \
             process, or restart the computer to end a program that took the name.",
        );
    }
    rig.launched_nothing();
    rig.started_nothing();
}

/// a core that a command started so late would be given up as silent long before a
/// start is over.
#[test]
fn a_start_that_waited_long_for_an_ending_core_starts_none() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let first = rig.run(&["--test-core-arg=--test-linger=14000", "core", "start"]);
    assert_eq!(first.code, 0, "{first:?}");
    let stopped = rig.run(&["core", "stop", "--no-wait"]);
    assert_eq!(stopped.code, 0, "{stopped:?}");
    let logs = || {
        std::fs::read_dir(rig.places.log_directory())
            .unwrap()
            .count()
    };
    let before = logs();
    std::fs::remove_dir_all(rig.places.attempts_directory()).unwrap();

    let ran = rig.run(&["core", "start"]);
    // which of the two it says depends on whether the core still answered at the first
    // look
    let reason = ran.error()["reason"].clone();
    assert!(
        (reason == "busy" && ran.code == 7) || (reason == "core_stopping" && ran.code == 6),
        "{ran:?}"
    );
    assert!(ran.took < ENDS_WITHIN, "{ran:?}");
    rig.launched_nothing();
    assert_eq!(logs(), before, "a core opened a log");

    assert_eq!(rig.started()["started"], true);
}

/// a start whose own core lost the lock of the user's core to another, of no start of
/// its, which holds that lock and serves no channel until `channel` is there.
struct LostLock {
    start: Child,
    other: Killed,
    channel: PathBuf,
}

fn a_start_that_lost_the_lock(rig: &Rig) -> LostLock {
    let (locks, channel) = (rig.root.join("gate-locks"), rig.root.join("gate-channel"));
    let waiting = |gate: &Path| {
        let mut file = gate.as_os_str().to_owned();
        file.push(".waiting");
        PathBuf::from(file).exists()
    };
    let gated = format!("--test-core-arg=--test-gate-locks={}", locks.display());
    let mut start = rig
        .command(&[&gated, "core", "start"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    common::until(Duration::from_secs(30), "the started core's wait", || {
        waiting(&locks)
    });
    // the other core takes the locks first
    let other = Killed(
        Command::new(common::core_program())
            .arg("--test-root")
            .arg(&rig.root)
            .args(["--test-elevated", "no", "--test-lifetime", "120"])
            .arg("--test-gate-channel")
            .arg(&channel)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    common::until(Duration::from_secs(30), "the other core's locks", || {
        waiting(&channel)
    });
    std::fs::write(&locks, "").unwrap();
    // longer than a core tries for a lock before it leaves its reason
    std::thread::sleep(Duration::from_secs(4));
    assert!(start.try_wait().unwrap().is_none(), "the start gave up");
    LostLock {
        start,
        other,
        channel,
    }
}

#[test]
fn a_start_whose_core_loses_the_lock_waits_for_the_core_that_has_it() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let lost = a_start_that_lost_the_lock(&rig);
    std::fs::write(&lost.channel, "").unwrap();
    let ran = Ran::of(&lost.start.wait_with_output().unwrap(), Duration::ZERO);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.document()["started"], false);
    drop(lost.other);
}

#[test]
fn a_second_core_is_not_started_late() {
    if !can_start() {
        return;
    }
    let rig = Rig::new();
    let mut lost = a_start_that_lost_the_lock(&rig);
    std::thread::sleep(Duration::from_secs(8));
    assert!(
        lost.start.try_wait().unwrap().is_none(),
        "the start gave up"
    );
    drop(lost.other);
    let ran = Ran::of(&lost.start.wait_with_output().unwrap(), Duration::ZERO);
    ran.refused(7, "busy");
}

/// a process that a test started itself, which is ended with the test.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        // one that has ended is not an error here
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// holds the computer's lock as another program does, for as long as what this gives
/// lives.
#[cfg(unix)]
fn hold_the_computers_lock(rig: &Rig) -> std::fs::File {
    let file = std::fs::File::create(rig.places.lock_file()).unwrap();
    file.lock().unwrap();
    file
}

#[cfg(windows)]
fn hold_the_computers_lock(rig: &Rig) -> common::Pipe {
    common::pipe(&rig.places.lock_pipe_name())
}

#[test]
fn a_computers_lock_that_another_holds_is_said_and_no_core_is_started() {
    let rig = Rig::new();
    let _held = hold_the_computers_lock(&rig);
    for command in [&["core", "start"][..], &["core", "status"]] {
        let ran = rig.run(command);
        ran.refused_with(
            6,
            "other_user",
            "End the program that holds it first: another user's core, or another Crewshed \
             program.",
        );
        assert!(ran.took < REPORTED_WITHIN, "{ran:?}");
    }
    rig.launched_nothing();
    rig.started_nothing();
}

/// answers a hello of version 3 as the agent of the app does today, with an error of
/// version 2.
fn answer_as_the_gui(stream: impl std::io::Read + std::io::Write) {
    use std::io::{BufRead, BufReader};

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let _ = reader.read_line(&mut line);
    let _ = reader.get_mut().write_all(
        b"{\"type\":\"error\",\"error\":{\"code\":\"unsupported_protocol\",\
          \"message\":\"no\"}}\n",
    );
}

#[cfg(unix)]
fn serve_as_the_gui(rig: &Rig) {
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::UnixListener;

    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(rig.places.channel_directory())
        .unwrap();
    let listener = UnixListener::bind(rig.places.socket_path()).unwrap();
    std::thread::spawn(move || listener.incoming().flatten().for_each(answer_as_the_gui));
}

#[cfg(windows)]
fn serve_as_the_gui(rig: &Rig) {
    let listener = common::pipe(&rig.places.control_pipe_name(&common::user_sid()));
    std::thread::spawn(move || listener.incoming().flatten().for_each(answer_as_the_gui));
}

#[test]
fn the_current_guis_agent_is_named_and_no_core_is_started() {
    let rig = Rig::new();
    let _held = hold_the_computers_lock(&rig);
    serve_as_the_gui(&rig);
    for command in [
        &["core", "start"][..],
        &["core", "status"],
        &["core", "stop"],
    ] {
        let ran = rig.run(command);
        ran.refused_with(6, "current_gui", "Quit the Crewshed app.");
        assert!(ran.took < REPORTED_WITHIN, "{ran:?}");
    }
    rig.launched_nothing();
    assert!(!rig.places.log_directory().exists());
}

#[test]
fn inside_a_sandbox_no_core_is_started_and_none_is_said_to_be_missing() {
    let rig = Rig::new();
    for answer in ["inside", "failed"] {
        for command in [
            &["core", "start"][..],
            &["core", "status"],
            &["core", "stop"],
        ] {
            let mut args = vec!["--test-sandbox", answer];
            args.extend(command);
            let next_step = if command == ["core", "start"] {
                "Start the core outside the sandbox with `crewshed core start`.".to_string()
            } else {
                format!(
                    "Run this command outside the sandbox, or allow it to connect to the \
                     core's channel, {}.",
                    rig.places.channel_address()
                )
            };
            rig.run(&args).refused_with(4, "sandboxed", &next_step);
        }
    }
    rig.launched_nothing();
    rig.started_nothing();
}

/// the real check of macOS, inside a sandbox that denies one thing that no command
/// needs. a sandbox that denies nothing lets another be applied, so it is not seen;
/// launchd then refuses the job.
#[cfg(target_os = "macos")]
#[test]
fn a_real_sandbox_of_macos_is_found() {
    let rig = Rig::new();
    let command = rig.command(&["core", "start"]);
    let mut sandboxed = std::process::Command::new("/usr/bin/sandbox-exec");
    sandboxed
        .args([
            "-p",
            "(version 1)(allow default)(deny file-write* (literal \"/private/tmp/nothing-there\"))",
        ])
        .arg(command.get_program())
        .args(command.get_args())
        .stdin(Stdio::null());
    common::ran(&mut sandboxed).refused_with(
        4,
        "sandboxed",
        "Start the core outside the sandbox with `crewshed core start`.",
    );
    rig.launched_nothing();
    rig.started_nothing();
}

#[cfg(target_os = "macos")]
#[test]
fn without_a_user_at_the_screen_no_core_is_started() {
    let rig = Rig::new();
    let ran = rig.run(&["--test-signed-in", "no", "core", "start"]);
    ran.refused_with(
        6,
        "not_signed_in",
        "Sign in at the screen, then run `crewshed core start`.",
    );
    assert!(ran.took < REPORTED_WITHIN, "{ran:?}");
    rig.started_nothing();
}

#[cfg(target_os = "macos")]
#[test]
fn a_core_is_a_job_of_launchd_and_an_old_job_is_removed() {
    use common::{domain, jobs, launchctl, until};

    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    let running = jobs(&rig.places);
    let [(pid, first)] = running.as_slice() else {
        panic!("{running:?}");
    };
    assert_ne!(*pid, 0);
    let printed = launchctl(&["print", &format!("{}/{first}", domain())]);
    let folder = rig.places.folder().display().to_string();
    for expected in [
        "exit timeout = 30",
        "spawn type = interactive",
        "PATH => /opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin",
        &format!("working directory = {folder}"),
    ] {
        assert!(printed.contains(expected), "{expected}: {printed}");
    }
    assert!(!printed.contains("LaunchAgents"), "{printed}");
    let group = |pid: String| {
        let output = std::process::Command::new("/bin/ps")
            .args(["-o", "pgid=", "-p", &pid])
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    assert_ne!(
        group(pid.to_string()),
        group(std::process::id().to_string())
    );

    assert_eq!(rig.run(&["core", "stop"]).code, 0);
    // launchd keeps the job, with no process
    until(Duration::from_secs(10), "the job's end", || {
        jobs(&rig.places) == [(0, first.clone())]
    });
    // a job of these places that still runs, which no start may remove
    let kept = format!("{}0-0", rig.places.job_prefix());
    launchctl(&["submit", "-l", &kept, "--", "/bin/sleep", "60"]);
    until(Duration::from_secs(10), "the other job", || {
        jobs(&rig.places)
            .iter()
            .any(|(pid, label)| *label == kept && *pid != 0)
    });

    rig.started();
    let now = jobs(&rig.places);
    assert!(now.iter().all(|(_, label)| label != first), "{now:?}");
    assert!(
        now.iter().any(|(pid, label)| *label == kept && *pid != 0),
        "{now:?}"
    );
    assert_eq!(now.len(), 2, "{now:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_core_that_launchd_ends_stops_cleanly() {
    use common::{domain, jobs, launchctl, until};

    if !can_start() {
        return;
    }
    let rig = Rig::new();
    rig.started();
    let (_, label) = jobs(&rig.places).remove(0);
    launchctl(&["bootout", &format!("{}/{label}", domain())]);
    until(Duration::from_secs(30), "the core's end", || {
        !lock::is_held(&rig.places, Lock::Core).unwrap()
    });
    let log = rig.logs();
    assert!(log.contains("The system asks the core to end."), "{log}");
    assert!(log.contains("The core has stopped."), "{log}");
    rig.run(&["core", "status"]).refused(3, "no_core");
}
