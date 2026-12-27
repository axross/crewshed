//! the command line of the real executable: a wrong argument is not repeated, and a
//! release build takes none of the arguments that move the core's places or stand in
//! for its token store, so a release binary cannot be pointed at a lock, a channel or
//! a folder that another prepared.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::process::{Command, Output, Stdio};

#[test]
fn the_profile_is_the_one_ci_asked_for() {
    let debug_profile = cfg!(debug_assertions);
    match std::env::var("CREWSHED_EXPECT_RELEASE").as_deref() {
        Ok("1") => assert!(!debug_profile, "this test was built in the debug profile"),
        Ok("0") => assert!(debug_profile, "this test was built in the release profile"),
        _ => {}
    }
}

fn ran(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crewshed-core"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// no build takes any of these command lines, so none starts a core here.
#[test]
fn a_wrong_argument_is_refused_and_not_repeated() {
    const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";
    let flag = format!("--{PLANTED}");
    for args in [
        &[PLANTED][..],
        &[flag.as_str()],
        &["--test-root", PLANTED, "--test-never-taken"],
        &["--test-root", PLANTED, "--test-store", PLANTED],
        &[
            "--test-root",
            PLANTED,
            "--test-keychain",
            "app.axross.crewshed",
        ],
        &["export", PLANTED],
        &["shim", PLANTED],
        &["vm-shim", PLANTED],
    ] {
        let output = ran(args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let out = String::from_utf8(output.stdout).unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        assert!(out.is_empty(), "{out}");
        assert!(!err.is_empty() && !err.contains(PLANTED), "{err}");
    }
}

/// the help lists what the parser takes, and asking for it starts no core. a run
/// with a test argument alone could start a real one in a build that wrongly takes
/// it.
#[test]
fn the_test_arguments_are_taken_by_a_debug_build_only() {
    let output = ran(&["--help"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let help = String::from_utf8(output.stdout).unwrap();
    // every argument of the tests begins alike
    assert_eq!(help.contains("--test-"), cfg!(debug_assertions), "{help}");
}
