//! a release build of the command line takes none of the arguments that move its
//! places or stand in for the system's answers, so a release binary cannot be pointed
//! at a lock, a channel or a folder that another prepared.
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
    Command::new(env!("CARGO_BIN_EXE_crewshed"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// no command here reaches a core: each one is a command that does not exist, so a
/// build that wrongly takes a test argument starts none either.
#[test]
fn the_test_arguments_are_taken_by_a_debug_build_only() {
    for argument in [
        &["--test-root", "folder"][..],
        &["--test-root", "folder", "--test-sandbox", "outside"],
        &["--test-root", "folder", "--test-signed-in", "yes"],
        &["--test-root", "folder", "--test-elevated", "no"],
        &["--test-root", "folder", "--test-core-arg=--test-crash"],
        &["--test-root", "folder", "--test-gate"],
        &["--test-root", "folder", "--test-stay-in-job"],
        &["--test-root", "folder", "--test-account-unread"],
        &["--test-root", "folder", "--test-place-unread"],
    ] {
        // `describe` is a command of a later version: taken arguments end with 15,
        // and refused ones with 2
        let ends = |arguments: &[&str], expected| {
            let mut args = arguments.to_vec();
            args.push("describe");
            let output = ran(&args);
            assert_eq!(output.status.code(), Some(expected), "{args:?}: {output:?}");
        };
        ends(argument, if cfg!(debug_assertions) { 15 } else { 2 });
        // without the test root too, so that a release build's refusal of the root
        // does not stand in for the argument's own. a debug build wants the root
        if let Some(alone) = argument.get(2..).filter(|alone| !alone.is_empty()) {
            ends(alone, 2);
        }
    }
}
