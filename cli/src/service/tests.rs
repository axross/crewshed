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

fn ran(args: &[&str]) -> (ExitCode, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = std::iter::once("crewshed-core")
        .chain(args.iter().copied())
        .map(OsString::from);
    let code = main(args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn a_wrong_argument_is_a_usage_error_that_does_not_repeat_it() {
    const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";
    let flag = format!("--{PLANTED}");
    let value = format!("--help={PLANTED}");
    for args in [
        &[PLANTED][..],
        &[flag.as_str()],
        &[value.as_str()],
        &["--test-root", "folder", "--test-store", PLANTED],
        // the hidden modes parse for themselves; the shims are Unix's
        &["export", PLANTED],
        &["export", "--deadline-ms", PLANTED],
        &["shim", PLANTED],
        &["shim", flag.as_str()],
        &["vm-shim", PLANTED],
    ] {
        let (code, out, err) = ran(args);
        assert_eq!(code, ExitCode::from(2), "{args:?}");
        assert!(out.is_empty(), "{out}");
        assert!(err.contains("--help") && !err.contains(PLANTED), "{err}");
    }
}

#[test]
fn the_help_goes_to_standard_output() {
    for (args, listed) in [
        (&["--help"][..], "--help"),
        (&["export", "--help"], "--deadline-ms"),
    ] {
        let (code, out, err) = ran(args);
        assert_eq!(code, ExitCode::from(0), "{args:?}");
        assert!(out.contains(listed) && err.is_empty(), "{out}{err}");
    }
}

#[cfg(debug_assertions)]
#[test]
fn a_test_root_brings_a_stand_in_for_the_token_store() {
    let none = options(&parsed(&[]).unwrap());
    assert!(none.test.root.is_none() && none.test.store.is_none() && none.attempt.is_none());
    let rooted = options(&parsed(&["--test-root", "folder"]).unwrap());
    assert_eq!(rooted.test.root.as_deref(), Some("folder".as_ref()));
    assert!(rooted.test.store.is_some());
    assert!(parsed(&["--test-store", "memory"]).is_err());
    assert!(parsed(&["--test-root", "folder", "--test-store", "other"]).is_err());
    // every other stand-in and answer needs the test root too
    for alone in [
        &["--test-sandbox", "inside"][..],
        &["--test-version", "1.0.0"],
        &["--test-crash"],
        &["--test-silent"],
        &["--test-first-step-fails"],
        &["--test-first-step-hangs"],
        &["--test-gate-locks", "file"],
        &["--test-gate-channel", "file"],
        &["--test-linger", "1"],
        &["--test-lifetime", "1"],
        &["--test-report"],
    ] {
        assert!(parsed(alone).is_err(), "{alone:?}");
    }
}

#[cfg(all(debug_assertions, target_os = "macos"))]
#[test]
fn a_keychain_test_can_only_select_a_service_for_tests() {
    let nonce = "0123456789abcdef0123456789abcdef";
    assert!(parsed(&["--test-keychain", nonce]).is_err());
    let selected = options(&parsed(&["--test-root", "folder", "--test-keychain", nonce]).unwrap());
    assert_eq!(
        selected.test.keychain,
        Some(format!("app.axross.crewshed.test.{nonce}"))
    );
    assert!(
        parsed(&[
            "--test-root",
            "folder",
            "--test-keychain",
            nonce,
            "--test-store",
            "memory"
        ])
        .is_err()
    );
}

#[test]
fn an_attempt_is_taken_only_as_an_identifier() {
    let given = options(&parsed(&["--attempt", "1f-a0"]).unwrap());
    assert_eq!(given.attempt.as_deref(), Some("1f-a0"));
    assert!(parsed(&["--attempt", "../elsewhere"]).is_err());
}
