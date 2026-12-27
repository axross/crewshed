//! a start on Windows from a job that ends its members when it closes, as a terminal
//! or a tool has one, with and without permission to leave the job.
//!
//! cargo runs a test in such a job of its own, which lets nothing leave. the test
//! that a core outlives its job is therefore ignored under cargo, and CI has
//! `tests/ci/core-leaves-its-job.ps1` start this file's executable outside every
//! such job, the runner's own too.
#![cfg(all(windows, debug_assertions))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::ffi::OsStr;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::Stdio;
use std::time::Duration;

use common::{Ran, Rig};
use crewshed_client::error::ReasonCode;
use crewshed_client::{lock, rights};
use interprocess::os::windows::ToWtf16;
use interprocess::os::windows::named_pipe::{PipeListenerOptions, pipe_mode};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use win32job::{ExtendedLimitInfo, Job};
use winsafe::{self as w, co};

/// runs `core start` in `jobs`, each inside the one before it: the command waits for a
/// byte, so that it is in the jobs before it starts anything.
fn started_in(rig: &Rig, jobs: &[&Job]) -> Ran {
    let mut child = rig
        .command(&["--test-gate", "core", "start"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for job in jobs {
        job.assign_process(child.as_raw_handle() as isize).unwrap();
    }
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    Ran::of(&child.wait_with_output().unwrap(), Duration::ZERO)
}

/// a job that ends its members when it closes, and lets them leave if `leave`.
fn job(leave: bool) -> Job {
    let mut limits = ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    if leave {
        limits.limit_breakaway_ok();
    }
    Job::create_with_limit_info(&limits).unwrap()
}

/// the next step where a job lets nothing leave.
const ANOTHER_TERMINAL: &str = "Start the core from another terminal with `crewshed core start`.";

/// a rig whose starts leave jobs as they do outside the tests.
fn leaving() -> Rig {
    let mut rig = Rig::new();
    rig.leaves_jobs = true;
    rig
}

#[test]
#[ignore = "cargo's job lets nothing leave: run this file's executable itself"]
fn a_core_leaves_a_job_that_lets_it_and_outlives_the_job() {
    let rig = leaving();
    let job = job(true);
    let ran = started_in(&rig, &[&job]);
    assert!(
        !ran.err.contains("job_forbids_breakaway"),
        "a job around this test lets nothing leave, so it cannot show that a core \
         leaves its job. run this executable itself, outside cargo and every such \
         job: {ran:?}"
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    let run_id = ran.document()["run_id"].clone();
    // closing the job ends every process that is still in it
    drop(job);
    std::thread::sleep(Duration::from_secs(1));
    let status = rig.run(&["core", "status"]);
    assert_eq!(status.code, 0, "{status:?}");
    assert_eq!(status.document()["run_id"], run_id);
}

#[test]
fn a_job_that_lets_nothing_leave_is_said_and_no_core_is_started() {
    let rig = leaving();
    let ran = started_in(&rig, &[&job(false)]);
    ran.refused_with(6, "job_forbids_breakaway", ANOTHER_TERMINAL);
    rig.started_nothing();
}

/// the first step leaves the inner job and stays in the outer one, with no error
/// from Windows.
#[test]
fn a_job_around_one_that_lets_leave_is_said_and_no_core_is_started() {
    let rig = leaving();
    let (outer, inner) = (job(false), job(true));
    let ran = started_in(&rig, &[&outer, &inner]);
    ran.refused_with(6, "job_forbids_breakaway", ANOTHER_TERMINAL);
    rig.started_nothing();
}

/// the first step has no console, so why it could not go on reaches the client by
/// file, in the test's folder.
#[test]
fn the_first_steps_own_reason_is_the_one_reported() {
    let rig = Rig::new();
    let ran = rig.run(&["--test-core-arg=--test-first-step-fails", "core", "start"]);
    let error = ran.refused(13, "operation_failed");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("the test says that the first step fails"),
        "{message}"
    );
    rig.started_nothing();
}

/// a first step that goes on after the client's time may still start a core, so the
/// client says neither that it failed nor that a core ended.
#[test]
fn a_first_step_that_does_not_end_in_time_is_said_to_be_under_way() {
    let rig = Rig::new();
    let ran = rig.run(&["--test-core-arg=--test-first-step-hangs", "core", "start"]);
    let error = ran.refused(7, "busy");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("may still come up"), "{message}");
}

#[test]
fn a_core_started_by_a_program_of_low_priority_has_the_normal_one() {
    let rig = Rig::new();
    let mut command = rig.command(&["core", "start"]);
    command.creation_flags(co::PRIORITY_CLASS::BELOW_NORMAL.raw());
    let ran = common::ran(&mut command);
    assert_eq!(ran.code, 0, "{ran:?}");
    let core = lock::core_process(&rig.places).unwrap();
    let process =
        w::HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, core).unwrap();
    assert_eq!(
        process.GetPriorityClass().unwrap(),
        co::PRIORITY_CLASS::NORMAL
    );
}

/// a pipe of the channel's name that admits nobody stands for a system that keeps a
/// command from the channel.
#[test]
fn blocked_access_is_said_with_what_to_allow() {
    let rig = Rig::new();
    // a list of who may open it, with nobody on it
    let nobody = OsStr::new("D:P").to_wtf_16().unwrap();
    let _closed = PipeListenerOptions::new()
        .path(OsStr::new(
            &rig.places.control_pipe_name(&common::user_sid()),
        ))
        .security_descriptor(Some(SecurityDescriptor::deserialize(&nobody).unwrap()))
        .create_duplex::<pipe_mode::Bytes>()
        .unwrap();
    let allow = format!(
        "Allow this command to use {}.",
        rig.places.channel_address()
    );
    rig.access_is_blocked(&allow);
}

#[test]
fn a_terminal_with_administrator_rights_starts_no_core() {
    let rig = Rig::new();
    let ran = rig.run(&["--test-elevated", "yes", "core", "start"]);
    ran.refused_with(
        6,
        "cannot_drop_rights",
        "Run `crewshed core start` in an ordinary terminal.",
    );
    rig.started_nothing();
}

/// nothing stands in for the system's answer here, and the core that the command
/// would start is told that it has no such rights, so the refusal is the command
/// line's own.
#[test]
#[ignore = "needs a process with administrator rights, as CI's Windows machines have"]
fn a_command_line_that_finds_administrator_rights_starts_no_core() {
    let own = rights::refuse_administrator(None).map_err(|refusal| refusal.reason);
    assert_eq!(
        own,
        Err(ReasonCode::CannotDropRights),
        "this test needs administrator rights"
    );
    let mut rig = Rig::new();
    rig.reads_rights = true;
    rig.run(&["core", "start"]).refused_with(
        6,
        "cannot_drop_rights",
        "Run `crewshed core start` in an ordinary terminal.",
    );
    rig.started_nothing();
}
