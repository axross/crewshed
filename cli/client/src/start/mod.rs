//! the system's route to start a core, so that it lives outside the terminal, SSH
//! session or tool of the caller: a job of launchd on macOS, and on Windows a process
//! that leaves the caller's job and then starts the core, outside any job that holds
//! that process, with the saved environment.
//! [`crate::find`] decides when to start; nothing here looks for a core.

#[cfg(any(target_os = "macos", test))]
mod job;
#[cfg(target_os = "macos")]
mod launchd;
#[cfg(any(windows, test))]
mod saved;
#[cfg(windows)]
mod windows;

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use crate::error::{ReasonCode, RpcError};
use crate::find::Answers;
use crate::places::Places;

/// the word with which the core's executable runs as the first step of a start on
/// Windows.
#[cfg(windows)]
pub const DETACH_MODE: &str = "detach";

/// the exit code of the first step of a start on Windows where the job that holds it
/// lets nothing leave.
#[cfg(windows)]
pub const JOB_FORBIDS_EXIT: u8 = 66;

/// the core's option of a test that keeps both steps of a start on Windows in the
/// caller's job.
pub const STAY_IN_JOB_OPTION: &str = "test-stay-in-job";

/// the variable `PATH` of a core that launchd starts: the system's folders and
/// Homebrew's, as the app sets it for its agent.
#[cfg(target_os = "macos")]
pub(crate) const PATH_OF_A_CORE: &str = "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin";

/// the core's option that gives it the identifier of the attempt that started it.
pub const ATTEMPT_OPTION: &str = "attempt";

/// the argument of the first step of a start on Windows that only ends, to see whether
/// it can be started.
#[cfg(windows)]
pub const PROBE_ARG: &str = "--probe";

/// what a route did with a start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Routed {
    /// it has taken the start.
    #[cfg_attr(
        all(unix, not(target_os = "macos"), not(debug_assertions)),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    Taken,
    /// it had not finished in the time that it was given, and may still start a core.
    #[cfg_attr(
        all(unix, not(target_os = "macos")),
        allow(dead_code, reason = "no supported host starts a core there")
    )]
    UnderWay,
}

/// one start.
pub(crate) struct Start {
    #[cfg_attr(
        windows,
        expect(dead_code, reason = "the first step is given no folder")
    )]
    #[cfg_attr(
        all(unix, not(target_os = "macos"), not(debug_assertions)),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    pub places: Places,
    /// the core's executable.
    pub program: PathBuf,
    /// the identifier under which a core that refuses leaves its reason.
    #[cfg_attr(
        all(unix, not(target_os = "macos"), not(debug_assertions)),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    pub attempt: String,
    #[cfg_attr(
        all(unix, not(target_os = "macos"), not(debug_assertions)),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    pub answers: Answers,
    /// when the whole start has to be over.
    #[cfg_attr(
        all(unix, not(target_os = "macos")),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    pub until: Instant,
}

impl Start {
    /// what the core's executable is given.
    #[cfg_attr(
        all(unix, not(target_os = "macos"), not(debug_assertions)),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    pub(crate) fn core_args(&self) -> Vec<OsString> {
        let option = |name: &str| OsString::from(format!("--{name}"));
        let mut args = vec![option(ATTEMPT_OPTION), OsString::from(&self.attempt)];
        if self.answers.stays_in_job() {
            args.push(option(STAY_IN_JOB_OPTION));
        }
        args.extend(self.answers.core_args().iter().cloned());
        args
    }
}

/// the next step after a start that could not be made.
pub(crate) const TRY_START_AGAIN: &str = "Try `crewshed core start` again.";

/// a failure of the route itself, after which no core was started.
#[must_use]
pub fn failed(why: impl std::fmt::Display) -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::OperationFailed,
        format!("the core cannot be started: {why}"),
        TRY_START_AGAIN,
    ))
}

/// the failure of a start whose route has not finished in time.
pub(crate) fn under_way() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::Busy,
        "the start of the core has not finished in time, and a core may still come up",
        "Run `crewshed core status` in a moment.",
    ))
}

/// starts a core by the system's route. it returns when the route has taken the start,
/// or has not finished in its time, and not when the core answers.
///
/// # Errors
///
/// a route that is closed, or that fails.
pub(crate) fn start(start: &Start) -> Result<Routed, Box<RpcError>> {
    if !start.program.is_file() {
        return Err(failed(format_args!(
            "{} is not there",
            start.program.display()
        )));
    }
    platform::start(start)
}

#[cfg(target_os = "macos")]
use launchd as platform;
#[cfg(windows)]
use windows as platform;

/// Linux is no supported host. a debug build starts the core as a process of its own,
/// so that the tests of finding and starting run there too.
#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::{Routed, RpcError, Start, failed};

    #[cfg(debug_assertions)]
    pub(super) fn start(start: &Start) -> Result<Routed, Box<RpcError>> {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        Command::new(&start.program)
            .args(start.core_args())
            .current_dir(start.places.folder())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map(|_| Routed::Taken)
            .map_err(failed)
    }

    #[cfg(not(debug_assertions))]
    pub(super) fn start(_start: &Start) -> Result<Routed, Box<RpcError>> {
        Err(failed("this system is not a supported host"))
    }
}

/// removes every job of launchd of a test's places, whatever it does; a debug build
/// only, and never the host's.
#[cfg(all(target_os = "macos", debug_assertions))]
pub fn remove_test_jobs(places: &Places) {
    launchd::remove_test_jobs(places);
}

/// what the first step of a start on Windows did.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detached {
    Started,
    /// the job that holds the step lets nothing leave, so it started no core.
    JobForbidsBreakaway,
}

/// the first step of a start on Windows: it starts `program` with `args`, the saved
/// environment and `folder` as its working folder, or else the user's Crewshed
/// folder. the core leaves the job that holds this step, if one does, unless a test
/// says to stay.
///
/// # Errors
///
/// the saved environment or the account's folder cannot be read, or the process cannot
/// be started.
#[cfg(windows)]
pub fn detach(
    program: &std::path::Path,
    args: &[OsString],
    folder: Option<&std::path::Path>,
    stay_in_job: bool,
) -> std::io::Result<Detached> {
    windows::detach(program, args, folder, stay_in_job)
}
