//! the core service: the resident process that protocol version 3 reaches, which is
//! the whole of the `crewshed-core` executable. it takes the machine's lock and the
//! channel, checks the token store, answers the protocol and stops. it runs no
//! runners yet. `docs/core/core-service.md` says what it owns and
//! `docs/core/protocol-v3.md` what it answers; `docs/core/entry-points.md` describes
//! the module.
//!
//! it is behind the `service` feature, which the app does not turn on.

mod changes;
mod channel;
mod config;
mod connection;
mod errors;
mod hub;
mod operations;
mod run;
mod store;
#[cfg(test)]
mod testing;
#[cfg(debug_assertions)]
mod testing_options;
mod time;
mod tokens;
mod view;

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

use clap::Command;
use crewshed_client::attempt;
#[cfg(windows)]
use crewshed_client::places::Places;
use crewshed_client::start;

use crate::command::EXIT_USAGE;
use crate::diagnostics::EXPORT_COMMAND;

/// how long the first step of a test's start goes on, which is longer than a client
/// waits for a start.
#[cfg(all(windows, debug_assertions))]
const PAST_THE_CLIENTS_TIME: std::time::Duration = std::time::Duration::from_secs(25);

/// what a command line that cannot be used gets. it is fixed, since clap's own words
/// repeat the argument that it refuses, which could be a token.
const USAGE_ERROR: &str =
    "error: the arguments cannot be used; `crewshed-core --help` lists the ones it takes";

/// whether `word` is one of the hidden modes in which the runtime starts its own
/// executable again.
fn is_hidden_mode(word: &OsStr) -> bool {
    #[cfg(unix)]
    if word == crate::shim::SHIM_COMMAND || word == crate::vm_shim::VM_SHIM_COMMAND {
        return true;
    }
    word == EXPORT_COMMAND
}

fn command() -> Command {
    let command = Command::new("crewshed-core")
        .about("The core service of Crewshed")
        .arg(
            clap::Arg::new(start::ATTEMPT_OPTION)
                .long(start::ATTEMPT_OPTION)
                .value_name("ID")
                // a client's own, which `crewshed core start` gives
                .hide(true)
                .value_parser(|id: &str| {
                    attempt::is_id(id)
                        .then(|| id.to_string())
                        .ok_or("not an identifier of an attempt")
                }),
        );
    // the folders and stand-ins of the tests, which a release build does not take
    #[cfg(debug_assertions)]
    let command = command.args(testing_options::args());
    command
}

/// the options the arguments give.
fn options(matches: &clap::ArgMatches) -> run::Options {
    run::Options {
        attempt: matches.get_one::<String>(start::ATTEMPT_OPTION).cloned(),
        #[cfg(debug_assertions)]
        test: testing_options::read(matches),
    }
}

/// the first step of a start on Windows: this executable, in a process that left the
/// job of the client, starts itself again with the saved environment and the same
/// arguments.
#[cfg(windows)]
fn detach(args: &[OsString], err: &mut dyn Write) -> ExitCode {
    let Some((name, rest)) = args.split_first() else {
        return refused(err);
    };
    let rest = rest.get(1..).unwrap_or_default();
    // only ends, so that a client sees whether it can be started
    if rest.first().is_some_and(|word| word == start::PROBE_ARG) {
        return ExitCode::from(run::EXIT_OK);
    }
    let Ok(matches) = command().try_get_matches_from(std::iter::once(name).chain(rest)) else {
        return refused(err);
    };
    #[cfg(debug_assertions)]
    let folder = matches
        .get_one::<std::path::PathBuf>(crewshed_client::test_option::ROOT)
        .cloned();
    #[cfg(not(debug_assertions))]
    let folder: Option<std::path::PathBuf> = None;
    #[cfg(debug_assertions)]
    let stays = matches.get_flag(start::STAY_IN_JOB_OPTION);
    #[cfg(not(debug_assertions))]
    let stays = false;
    #[cfg(debug_assertions)]
    let fails = matches.get_flag(testing_options::FIRST_STEP_FAILS);
    #[cfg(not(debug_assertions))]
    let fails = false;
    #[cfg(debug_assertions)]
    if matches.get_flag(testing_options::FIRST_STEP_HANGS) {
        std::thread::sleep(PAST_THE_CLIENTS_TIME);
        return ExitCode::from(run::EXIT_OK);
    }
    let started = if fails {
        Err(std::io::Error::other(
            "the test says that the first step fails",
        ))
    } else {
        std::env::current_exe()
            .and_then(|program| start::detach(&program, rest, folder.as_deref(), stays))
    };
    match started {
        Ok(start::Detached::Started) => ExitCode::from(run::EXIT_OK),
        // the client, which waits for this process, says what the code means
        Ok(start::Detached::JobForbidsBreakaway) => ExitCode::from(start::JOB_FORBIDS_EXIT),
        Err(error) => {
            // this process has no console, so the reason reaches the client by file
            let reason = start::failed(&error);
            // where the client looks for it: in the test's folder, for a test's start
            #[cfg(debug_assertions)]
            let places = match &folder {
                Some(root) => Ok(Places::for_tests(root)),
                None => Places::of_this_host(),
            };
            #[cfg(not(debug_assertions))]
            let places = Places::of_this_host();
            let attempt = matches.get_one::<String>(start::ATTEMPT_OPTION);
            if let (Some(attempt), Ok(places)) = (attempt, places) {
                let _ = attempt::leave(&places, attempt, &reason);
            }
            let _ = writeln!(err, "error: {}", reason.message);
            ExitCode::from(run::EXIT_FAILED)
        }
    }
}

/// answers a command line that cannot be used.
fn refused(err: &mut dyn Write) -> ExitCode {
    // there is nowhere left to report a failure to write this
    let _ = writeln!(err, "{USAGE_ERROR}");
    ExitCode::from(EXIT_USAGE)
}

/// runs the executable with `args`, the first being the program name: a hidden mode,
/// or else the core until it is told to stop.
pub fn main(
    args: impl IntoIterator<Item = OsString>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    #[cfg(windows)]
    if args.get(1).is_some_and(|word| word == start::DETACH_MODE) {
        return detach(&args, err);
    }
    if args.get(1).is_some_and(|word| is_hidden_mode(word)) {
        if crate::command::refuses(&args) {
            return refused(err);
        }
        return crate::command::run(args, out, err);
    }
    let matches = match command().try_get_matches_from(args) {
        Ok(matches) => matches,
        // only the help goes to standard output
        Err(help) if !help.use_stderr() => {
            let written = write!(out, "{}", help.render());
            return ExitCode::from(if written.is_ok() {
                run::EXIT_OK
            } else {
                run::EXIT_FAILED
            });
        }
        Err(_) => return refused(err),
    };
    match run::run(options(&matches)) {
        Ok(()) => ExitCode::from(run::EXIT_OK),
        Err(failure) => {
            let _ = writeln!(err, "error: {}\n{}", failure.message, failure.next_step);
            ExitCode::from(failure.code)
        }
    }
}

#[cfg(test)]
mod tests;
