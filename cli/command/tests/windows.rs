//! a start on Windows from a job that ends its members when it closes, as a terminal
//! or a tool has one, with and without permission to leave the job.
#![cfg(all(windows, debug_assertions))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::process::Stdio;
use std::time::Duration;

use common::{Ran, Rig};
use win32job::{ExtendedLimitInfo, Job};

/// runs `core start` in `job`: the command waits for a byte, so that it is in the job
/// before it starts anything.
fn started_in(rig: &Rig, job: &Job) -> Ran {
    let mut child = rig
        .command(&["--test-gate", "core", "start"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    job.assign_process(child.as_raw_handle() as isize).unwrap();
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    Ran::of(&child.wait_with_output().unwrap(), Duration::ZERO)
}

#[test]
fn a_core_leaves_a_job_that_lets_it_and_outlives_the_job() {
    let rig = Rig::new();
    let mut limits = ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close().limit_breakaway_ok();
    let job = Job::create_with_limit_info(&limits).unwrap();
    let ran = started_in(&rig, &job);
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
    let rig = Rig::new();
    let mut limits = ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    let job = Job::create_with_limit_info(&limits).unwrap();
    let ran = started_in(&rig, &job);
    ran.refused(6, "job_forbids_breakaway");
    rig.started_nothing();
}

#[test]
fn a_terminal_with_administrator_rights_starts_no_core() {
    let rig = Rig::new();
    let ran = rig.run(&["--test-elevated", "yes", "core", "start"]);
    ran.refused(6, "cannot_drop_rights");
    rig.started_nothing();
}
