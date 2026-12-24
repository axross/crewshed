use std::ffi::OsString;
use std::process::ExitCode;

use super::*;

fn parsed(args: &[&str]) -> Result<clap::ArgMatches, clap::Error> {
    command().try_get_matches_from(std::iter::once("crewshed-core").chain(args.iter().copied()))
}

#[test]
fn the_hidden_modes_are_those_in_which_the_runtime_starts_itself() {
    assert!(is_hidden_mode(OsStr::new(
        crate::diagnostics::EXPORT_COMMAND
    )));
    #[cfg(unix)]
    for word in [crate::shim::SHIM_COMMAND, crate::vm_shim::VM_SHIM_COMMAND] {
        assert!(is_hidden_mode(OsStr::new(word)), "{word}");
    }
    for word in ["start", "--help", "quit", ""] {
        assert!(!is_hidden_mode(OsStr::new(word)), "{word}");
    }
}

#[test]
fn an_argument_it_does_not_know_is_a_usage_error() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = ["crewshed-core", "start"].map(OsString::from);
    assert_eq!(main(args, &mut out, &mut err), ExitCode::from(2));
    assert!(out.is_empty());
    assert!(String::from_utf8(err).unwrap().contains("start"));
}

#[cfg(debug_assertions)]
#[test]
fn a_test_root_brings_a_stand_in_for_the_token_store() {
    let none = options(&parsed(&[]).unwrap());
    assert!(none.test_root.is_none() && none.store.is_none());
    let rooted = options(&parsed(&["--test-root", "folder"]).unwrap());
    assert_eq!(rooted.test_root.as_deref(), Some("folder".as_ref()));
    assert!(rooted.store.is_some());
    assert!(parsed(&["--test-store", "memory"]).is_err());
    assert!(parsed(&["--test-root", "folder", "--test-store", "other"]).is_err());
}
