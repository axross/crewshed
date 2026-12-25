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
mod time;
mod view;

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

use clap::Command;

use crate::command::EXIT_USAGE;
use crate::diagnostics::EXPORT_COMMAND;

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
    let command = Command::new("crewshed-core").about("The core service of Crewshed");
    // the folders and stand-ins of the tests, which a release build does not take
    #[cfg(debug_assertions)]
    let command = command
        .arg(
            clap::Arg::new("test-root")
                .long("test-root")
                .value_name("FOLDER")
                .value_parser(clap::value_parser!(std::path::PathBuf))
                .help("Moves the lock, channel, log and configuration under FOLDER"),
        )
        .arg(
            clap::Arg::new("test-store")
                .long("test-store")
                .value_name("STORE")
                .value_parser(["memory", "unusable"])
                .requires("test-root")
                .help("Stands in for the token store; `memory` with --test-root alone"),
        );
    command
}

/// the options the arguments give; none in a release build.
fn options(matches: &clap::ArgMatches) -> run::Options {
    #[cfg(debug_assertions)]
    {
        use std::sync::Arc;

        use crate::token_store::{MemoryTokenStore, TokenStore};

        let test_root = matches.get_one::<std::path::PathBuf>("test-root").cloned();
        // a test never reaches the host's store
        let store = test_root.is_some().then(|| {
            let store = MemoryTokenStore::default();
            let unusable = matches
                .get_one::<String>("test-store")
                .is_some_and(|word| word == "unusable");
            if unusable {
                store.fail_with(Some("the stand-in store is unusable"));
            }
            Arc::new(store) as Arc<dyn TokenStore>
        });
        run::Options { test_root, store }
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = matches;
        run::Options::default()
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
            let _ = writeln!(err, "error: {}", failure.message);
            ExitCode::from(failure.code)
        }
    }
}

#[cfg(test)]
mod tests;
