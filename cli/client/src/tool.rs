//! runs a tool of the system and gives its output, for no longer than it is given.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// how often a running tool is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// what a tool did.
pub(crate) struct Ran {
    /// `None` when a signal ended it.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    /// its exit code and what it said, for a message.
    pub fn failure(&self) -> String {
        let code = self
            .code
            .map_or_else(|| "a signal".to_string(), |code| format!("code {code}"));
        format!("{code}: {}", self.stderr.trim())
    }
}

/// runs `program` with `args` and no input, and ends it when `within` is over.
pub(crate) fn run<S: AsRef<OsStr>>(program: &str, args: &[S], within: Duration) -> io::Result<Ran> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // the pipes are read while the tool runs, so that a long answer does not stop it
    let stdout = reader(child.stdout.take());
    let stderr = reader(child.stderr.take());
    let until = Instant::now() + within;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= until {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("{program} did not end in {:.1} s", within.as_secs_f32()),
            ));
        }
        thread::sleep(LOOK_EVERY);
    };
    Ok(Ran {
        code: status.code(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// [`run`] for what is left until `until` and for no longer than `most`; with no time
/// left, the program is not run.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn run_until<S: AsRef<OsStr>>(
    program: &str,
    args: &[S],
    most: Duration,
    until: Instant,
) -> io::Result<Ran> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("no time was left to run {program}"),
        ));
    }
    run(program, args, most.min(left))
}

fn reader(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            // what was read before a failure is what there is to say
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_that_does_not_end_is_ended() {
        let started = Instant::now();
        let ran = run("/bin/sleep", &["30"], Duration::from_millis(200));
        assert_eq!(
            ran.err().map(|error| error.kind()),
            Some(io::ErrorKind::TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_tool_is_given_no_more_than_the_time_that_is_left() {
        let started = Instant::now();
        let most = Duration::from_secs(30);
        let ran = run_until(
            "/bin/sleep",
            &["30"],
            most,
            started + Duration::from_millis(200),
        );
        assert_eq!(
            ran.err().map(|error| error.kind()),
            Some(io::ErrorKind::TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        let late = run_until("/bin/echo", &["a"], most, started);
        assert_eq!(
            late.err().map(|error| error.kind()),
            Some(io::ErrorKind::TimedOut)
        );
    }

    #[test]
    fn a_tool_that_says_much_ends() {
        let ran = run(
            "/bin/sh",
            &["-c", "head -c 1000000 /dev/zero | tr '\\0' x"],
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!((ran.code, ran.stdout.len()), (Some(0), 1_000_000));
    }
}
