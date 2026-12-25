//! starts the core as a job of launchd in the login session of the user, which is
//! outside the caller's process group, terminal and sandbox. launchd keeps the job of
//! a core that has ended until it is removed, or the user signs out.

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

use super::{PATH_OF_A_CORE, Start, failed, job};
use crate::connection::unix::current_uid;
use crate::error::{ReasonCode, RpcError};
use crate::places::Places;
use crate::tool::{self, Ran};

const LAUNCHCTL: &str = "/bin/launchctl";

const WITHIN: Duration = Duration::from_secs(5);

/// what `launchctl print` ends with for a domain that is not there: the `gui` domain
/// of a user is there while that user is signed in at the screen.
const NO_SUCH_DOMAIN: i32 = 112;

fn launchctl(args: &[&str]) -> Result<Ran, Box<RpcError>> {
    tool::run(LAUNCHCTL, args, WITHIN)
        .map_err(|error| failed(format_args!("launchctl cannot be run: {error}")))
}

fn domain() -> Result<String, Box<RpcError>> {
    let uid = current_uid().map_err(|error| failed(format_args!("no user ID: {error}")))?;
    Ok(format!("gui/{uid}"))
}

fn not_signed_in() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::NotSignedIn,
        "nobody is signed in at this Mac's screen, so launchd has no session to run the core in",
        "Sign in at the screen, then run `crewshed core start`.",
    ))
}

pub(super) fn start(start: &Start) -> Result<(), Box<RpcError>> {
    let domain = domain()?;
    let printed = launchctl(&["print", &domain])?;
    match start.answers.signed_in() {
        Some(true) => {}
        Some(false) => return Err(not_signed_in()),
        None => match printed.code {
            Some(0) => {}
            Some(NO_SUCH_DOMAIN) => return Err(not_signed_in()),
            _ => {
                return Err(failed(format_args!(
                    "launchctl print {domain} ended with {}",
                    printed.failure()
                )));
            }
        },
    }
    remove_idle_jobs(&start.places, &domain, &printed.stdout);
    bootstrap(start, &domain)
}

/// removes the jobs of these places for which launchd reports no process, and no
/// others.
fn remove_idle_jobs(places: &Places, domain: &str, printed: &str) {
    for label in job::idle_jobs(printed, places.job_prefix()) {
        // a job that stays does not keep a new one, of another label, from starting
        let _ = launchctl(&["bootout", &format!("{domain}/{label}")]);
    }
}

fn bootstrap(start: &Start, domain: &str) -> Result<(), Box<RpcError>> {
    let label = format!("{}{}", start.places.job_prefix(), start.attempt);
    let args = start.core_args();
    let text = |value: &std::ffi::OsStr| {
        value
            .to_str()
            .map(str::to_string)
            .ok_or_else(|| failed("a path is not text that a property list can hold"))
    };
    let args = args
        .iter()
        .map(|arg| text(arg))
        .collect::<Result<Vec<_>, _>>()?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let list = job::property_list(
        &label,
        &text(start.program.as_os_str())?,
        &args,
        PATH_OF_A_CORE,
        &text(start.places.folder().as_os_str())?,
    )
    .ok_or_else(|| failed("a path holds a control character"))?;
    // the list lies in the folder of the attempts, never in `LaunchAgents`, and only
    // until launchd has read it
    let file = start
        .places
        .attempts_directory()
        .join(format!("{}.plist", start.attempt));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut opened| opened.write_all(list.as_bytes()))
        .map_err(|error| failed(format_args!("the job's property list: {error}")))?;
    let path = text(file.as_os_str())?;
    let bootstrapped = launchctl(&["bootstrap", domain, &path]);
    let _ = fs::remove_file(&file);
    let bootstrapped = bootstrapped?;
    if bootstrapped.code == Some(0) {
        Ok(())
    } else {
        // error 5 is what both a sandbox and a loaded label give, and the sandbox
        // was looked for before, and each label is new
        Err(failed(format_args!(
            "launchctl bootstrap ended with {}",
            bootstrapped.failure()
        )))
    }
}

#[cfg(debug_assertions)]
pub(super) fn remove_test_jobs(places: &Places) {
    let prefix = places.job_prefix();
    if !prefix.contains(".test-") {
        return;
    }
    let Ok(domain) = domain() else {
        return;
    };
    let Ok(printed) = launchctl(&["print", &domain]) else {
        return;
    };
    let labels: Vec<String> = job::jobs(&printed.stdout, prefix)
        .map(|(_, label)| label.to_string())
        .collect();
    for label in labels {
        let _ = launchctl(&["bootout", &format!("{domain}/{label}")]);
    }
}
