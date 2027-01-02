//! `crewshed`, the command line of Crewshed: a client of its core service over
//! protocol version 3. `docs/core/command-line.md` describes its commands, its output
//! and its exit codes. results go to standard output, messages and errors to standard
//! error.

mod args;
mod core;
mod output;

use std::cell::RefCell;
use std::io::Write;
use std::process::ExitCode;

use crewshed_client::error::Category;

use crate::args::{Parsed, parse};
use crate::output::{EXIT_INTERRUPTED, Output, exit_code};

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let code = run(args, &mut out, &mut err);
    let flushed = out.flush();
    ExitCode::from(match flushed {
        // the result did not reach its reader
        Err(_) if code == 0 => exit_code(Category::Internal),
        _ => code,
    })
}

/// runs the command that `args` give, the first being the program's name.
fn run(args: Vec<std::ffi::OsString>, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let json = args
        .iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == "--json");
    let mut output = Output::new(json, out, err);
    let parsed = match parse(args) {
        Parsed::Command(parsed) => parsed,
        Parsed::Describe => return output.describe(),
        Parsed::Help(text) => return output.help(&text),
        Parsed::Refused(error) => return output.error(&error),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return output.fault(&format!("the async runtime cannot start: {error}")),
    };
    // the operation that the command waits for, which an interruption names
    let waited = RefCell::new(None);
    let code = runtime.block_on(async {
        let interrupted = async {
            if tokio::signal::ctrl_c().await.is_err() {
                // the interruption then ends the process as the system has it
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            biased;
            () = interrupted => None,
            code = core::execute(&parsed, &mut output, &waited) => Some(code),
        }
    });
    // a check or a start that still runs is not waited for
    runtime.shutdown_background();
    code.unwrap_or_else(|| {
        let still = waited.borrow().as_ref().map_or_else(
            || "interrupted".to_string(),
            |operation| format!("interrupted; operation {operation} goes on"),
        );
        output.flush_version_notice();
        output.notice(&still);
        EXIT_INTERRUPTED
    })
}
