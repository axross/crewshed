//! a release build takes none of the arguments that move the core's places or stand
//! in for its token store, so a release binary cannot be pointed at a lock, a channel
//! or a folder that another prepared.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::process::{Command, Stdio};

#[test]
fn the_profile_is_the_one_ci_asked_for() {
    let debug_profile = cfg!(debug_assertions);
    match std::env::var("CREWSHED_EXPECT_RELEASE").as_deref() {
        Ok("1") => assert!(!debug_profile, "this test was built in the debug profile"),
        Ok("0") => assert!(debug_profile, "this test was built in the release profile"),
        _ => {}
    }
}

#[test]
fn the_test_arguments_are_taken_by_a_debug_build_only() {
    let folder = std::env::temp_dir().join("crewshed-core-release-arguments-test");
    let output = Command::new(env!("CARGO_BIN_EXE_crewshed-core"))
        .arg("--test-root")
        .arg(&folder)
        // no build takes this one, so none starts a core here whatever it does with
        // the argument before
        .arg("--test-never-taken")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let said = String::from_utf8(output.stderr).unwrap();
    let refused = if cfg!(debug_assertions) {
        "--test-never-taken"
    } else {
        "--test-root"
    };
    assert!(
        said.contains(&format!("unexpected argument '{refused}'")),
        "{said}"
    );
}
