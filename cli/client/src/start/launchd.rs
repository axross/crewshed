//! starts the core as a job of launchd in the login session of the user, which is
//! outside the caller's process group, terminal and sandbox. launchd keeps the job of
//! a core that has ended until it is removed, or the user signs out.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use super::{PATH_OF_A_CORE, Routed, Start, failed, job};
use crate::connection::unix::current_uid;
use crate::error::{ReasonCode, RpcError};
use crate::places::Places;
use crate::tool::{self, Ran};

const LAUNCHCTL: &str = "/bin/launchctl";

/// the most that one call is given; a start gives it no more than it has left.
const WITHIN: Duration = Duration::from_secs(5);

/// what `launchctl print` ends with for a domain that is not there: the `gui` domain
/// of a user is there while that user is signed in at the screen.
const NO_SUCH_DOMAIN: i32 = 112;

fn launchctl(args: &[&str], until: Instant) -> Result<Ran, Box<RpcError>> {
    tool::run_until(LAUNCHCTL, args, WITHIN, until)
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

pub(super) fn start(start: &Start) -> Result<Routed, Box<RpcError>> {
    let domain = domain()?;
    let printed = launchctl(&["print", &domain], start.until)?;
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
    remove_idle_jobs(&start.places, &domain, &printed.stdout, start.until);
    bootstrap(start, &domain)
}

/// removes the jobs of these places for which launchd reports no process, and no
/// others.
fn remove_idle_jobs(places: &Places, domain: &str, printed: &str, until: Instant) {
    for label in job::idle_jobs(printed, places.job_prefix()) {
        // a job that stays does not keep a new one, of another label, from starting
        let _ = launchctl(&["bootout", &format!("{domain}/{label}")], until);
    }
}

fn bootstrap(start: &Start, domain: &str) -> Result<Routed, Box<RpcError>> {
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
    // with no time left nothing is asked, and no job can come of it
    let asked = Instant::now() < start.until;
    let bootstrapped = tool::run_until(
        LAUNCHCTL,
        &["bootstrap", domain, &path],
        WITHIN,
        start.until,
    );
    let _ = fs::remove_file(&file);
    taken(asked, bootstrapped)
}

/// what `launchctl bootstrap` came to; `asked` is whether there was time to ask at all.
fn taken(asked: bool, bootstrapped: io::Result<Ran>) -> Result<Routed, Box<RpcError>> {
    match bootstrapped {
        Ok(ran) if ran.code == Some(0) => Ok(Routed::Taken),
        // error 5 is what both a sandbox and a loaded label give, and the sandbox
        // was looked for before, and each label is new
        Ok(ran) => Err(failed(format_args!(
            "launchctl bootstrap ended with {}",
            ran.failure()
        ))),
        // launchd was asked and did not say in time, so it may still run the job
        Err(error) if asked && error.kind() == io::ErrorKind::TimedOut => Ok(Routed::UnderWay),
        Err(error) => Err(failed(format_args!("launchctl cannot be run: {error}"))),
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
    let Ok(printed) = launchctl(&["print", &domain], Instant::now() + WITHIN) else {
        return;
    };
    let labels: Vec<String> = job::jobs(&printed.stdout, prefix)
        .map(|(_, label)| label.to_string())
        .collect();
    for label in labels {
        let _ = launchctl(
            &["bootout", &format!("{domain}/{label}")],
            Instant::now() + WITHIN,
        );
    }
}

#[cfg(test)]
#[cfg(debug_assertions)]
mod tests {
    use super::*;
    use crate::find::Answers;

    /// launchd can still run a job that it was asked for and did not answer for in
    /// time.
    #[test]
    fn a_bootstrap_that_is_not_answered_in_time_is_under_way() {
        let late = || tool::run("/bin/sleep", &["30"], Duration::from_millis(100));
        assert_eq!(taken(true, late()), Ok(Routed::UnderWay));
        assert!(taken(false, late()).is_err());
        let ran = |program| tool::run(program, &[""; 0], WITHIN);
        assert_eq!(taken(true, ran("/usr/bin/true")), Ok(Routed::Taken));
        assert!(taken(true, ran("/usr/bin/false")).is_err());
    }

    /// the route runs nothing once the start's time is over, so no job comes of it.
    #[test]
    fn a_start_whose_time_is_over_runs_no_job() {
        let root = std::env::temp_dir().join(format!("cs-late-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let places = Places::for_tests(&root);
        crate::lock::prepare(&places).unwrap();
        crate::attempt::prepare(&places).unwrap();
        let late = Start {
            places: places.clone(),
            program: "/usr/bin/true".into(),
            attempt: crate::attempt::new_id(),
            answers: Answers {
                signed_in: Some(true),
                ..Answers::default()
            },
            until: Instant::now(),
        };
        let ran = start(&late);
        remove_test_jobs(&places);
        std::fs::remove_dir_all(root).unwrap();
        let error = ran.unwrap_err();
        assert!(
            error.message.contains("no time was left"),
            "{}",
            error.message
        );
    }
}
