//! the core service's executable. the library's `service` module is all of it.

use std::process::ExitCode;

fn main() -> ExitCode {
    crewshed_core::service::main(
        std::env::args_os(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}
