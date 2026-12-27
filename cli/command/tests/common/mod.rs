//! what the tests of the two real processes share: a test root of their own, the
//! command line run against it, and what removes it all again. every core runs with
//! `--test-root`, a stand-in token store and a lifetime, so none is left behind.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    // each file of tests uses its own part of this module
    dead_code
)]

#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(unix)]
use std::fs::DirBuilder;
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
#[cfg(unix)]
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crewshed_client::places::Places;
#[cfg(windows)]
use interprocess::os::windows::named_pipe::{PipeListener, PipeListenerOptions, pipe_mode};
use serde_json::Value;

/// the longest that a test core lives, should a test leave it.
const LIFETIME_SECONDS: u32 = 120;

/// a test root, which is removed when dropped with the core that runs there.
pub struct Rig {
    pub root: PathBuf,
    pub places: Places,
    /// whether a start on Windows leaves the job that it is in, as outside the
    /// tests. cargo runs the tests in a job that lets nothing leave, so only the
    /// tests of jobs set it.
    pub leaves_jobs: bool,
    /// whether the command line here asks the system whether it has administrator
    /// rights, as it does outside the tests.
    pub reads_rights: bool,
}

/// what one run of the command line gave.
#[derive(Debug)]
pub struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
    pub took: Duration,
}

impl Ran {
    pub fn of(output: &Output, took: Duration) -> Self {
        Self {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
            took,
        }
    }

    /// the one document on standard output.
    #[track_caller]
    pub fn document(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|_| panic!("no document: {self:?}"))
    }

    /// the error on standard error, which is its last line.
    #[track_caller]
    pub fn error(&self) -> Value {
        self.err
            .lines()
            .last()
            .and_then(|line| serde_json::from_str(line).ok())
            .unwrap_or_else(|| panic!("no error document: {self:?}"))
    }

    /// asserts the exit code and the reason of the error.
    #[track_caller]
    pub fn refused(&self, code: i32, reason: &str) -> Value {
        assert_eq!(self.code, code, "{self:?}");
        let error = self.error();
        assert_eq!(error["reason"], reason, "{self:?}");
        assert!(self.out.is_empty(), "{self:?}");
        error
    }

    /// [`Self::refused`], with the next step in full.
    #[track_caller]
    pub fn refused_with(&self, code: i32, reason: &str, next_step: &str) -> Value {
        let error = self.refused(code, reason);
        assert_eq!(error["next_step"], next_step, "{self:?}");
        error
    }
}

impl Rig {
    pub fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let number = MADE.fetch_add(1, Ordering::SeqCst);
        // short, since a socket's path has a limit of about 100 bytes
        let root = std::env::temp_dir().join(format!("cs-{}-{number}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // a socket's path must be the real one, which on macOS has a link in it
        let root = if cfg!(windows) {
            root
        } else {
            root.canonicalize().unwrap()
        };
        let places = Places::for_tests(&root);
        Self {
            root,
            places,
            leaves_jobs: false,
            reads_rights: false,
        }
    }

    /// the command line at this root, with `--json` and then `args`.
    pub fn command(&self, args: &[&str]) -> Command {
        // the command line would start it: say here that it is missing
        core_program();
        let mut command = Command::new(env!("CARGO_BIN_EXE_crewshed"));
        command.arg("--test-root").arg(&self.root);
        // the runners of CI on Windows are elevated, for the command line and for the
        // core
        if !self.reads_rights && !args.contains(&"--test-elevated") {
            command.args(["--test-elevated", "no"]);
        }
        if !args
            .iter()
            .any(|arg| arg.starts_with("--test-core-arg=--test-elevated"))
        {
            command.arg("--test-core-arg=--test-elevated=no");
        }
        if !self.leaves_jobs {
            command.arg("--test-stay-in-job");
        }
        command
            .arg(format!(
                "--test-core-arg=--test-lifetime={LIFETIME_SECONDS}"
            ))
            .arg("--json")
            .args(args)
            .stdin(Stdio::null());
        command
    }

    pub fn run(&self, args: &[&str]) -> Ran {
        ran(&mut self.command(args))
    }

    /// starts a core and gives the document.
    #[track_caller]
    pub fn started(&self) -> Value {
        let ran = self.run(&["core", "start"]);
        assert_eq!(ran.code, 0, "{ran:?}");
        ran.document()
    }

    /// that no command here went on to start a core: only that makes the folder of
    /// the attempts. a core that ends before it opens its log leaves no other trace.
    #[track_caller]
    pub fn launched_nothing(&self) {
        let attempts = self.places.attempts_directory();
        assert!(!attempts.exists(), "a core was started");
    }

    /// that each `core` command which needs the channel says that it cannot tell
    /// whether a core runs, with what to allow, and that none starts a core.
    #[track_caller]
    pub fn access_is_blocked(&self, next_step: &str) {
        for command in [
            &["core", "status"][..],
            &["core", "start"],
            &["core", "stop"],
        ] {
            let error = self
                .run(command)
                .refused_with(4, "access_denied", next_step);
            let message = error["message"].as_str().unwrap();
            assert!(message.contains("cannot tell whether"), "{message}");
        }
        self.launched_nothing();
        self.started_nothing();
    }

    /// that no core wrote a log here, and on macOS that launchd has no job of these
    /// places.
    #[track_caller]
    pub fn started_nothing(&self) {
        let logs = std::fs::read_dir(self.places.log_directory())
            .map(Iterator::count)
            .unwrap_or_default();
        assert_eq!(logs, 0, "a core opened a log");
        #[cfg(target_os = "macos")]
        assert_eq!(jobs(&self.places), Vec::new());
    }

    /// what every core that ran here wrote.
    pub fn logs(&self) -> String {
        std::fs::read_dir(self.places.log_directory())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default())
            .collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // a core that does not answer is left to launchd or to its lifetime
        #[cfg(not(target_os = "macos"))]
        if crewshed_client::lock::is_held(&self.places, crewshed_client::lock::Lock::Core)
            .unwrap_or(false)
        {
            let _ = self.command(&["core", "stop", "--yes"]).output();
        }
        #[cfg(target_os = "macos")]
        crewshed_client::start::remove_test_jobs(&self.places);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// a socket where the channel of `rig` is, for a test that plays what serves it.
#[cfg(unix)]
pub fn channel(rig: &Rig) -> UnixListener {
    DirBuilder::new()
        .mode(0o700)
        .create(rig.places.channel_directory())
        .unwrap();
    UnixListener::bind(rig.places.socket_path()).unwrap()
}

/// a named pipe that a test holds, as another program would.
#[cfg(windows)]
pub type Pipe = PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>;

#[cfg(windows)]
pub fn pipe(name: &str) -> Pipe {
    PipeListenerOptions::new()
        .path(OsStr::new(name))
        .create_duplex::<pipe_mode::Bytes>()
        .unwrap()
}

/// the SID of this user, which the names of a user's pipes hold.
#[cfg(windows)]
pub fn user_sid() -> String {
    let output = Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .unwrap();
    // one line, "name","SID"
    let said = String::from_utf8_lossy(&output.stdout);
    let sid = said.trim().rsplit(',').next().unwrap().trim_matches('"');
    assert!(sid.starts_with("S-1-"), "{said}");
    sid.to_string()
}

/// sets its flag when it is dropped, so that a thread which serves until then ends
/// also where an assertion fails, and the test does not wait for it for ever.
pub struct Over<'a>(pub &'a AtomicBool);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

pub fn ran(command: &mut Command) -> Ran {
    let began = Instant::now();
    let output = command.output().unwrap();
    Ran::of(&output, began.elapsed())
}

/// the core's executable, which the command line starts from beside its own. it is
/// another package's, so cargo builds it for a test of the whole workspace and not
/// for one of this package alone, which would run whichever was built last.
#[track_caller]
pub fn core_program() -> PathBuf {
    let core = Path::new(env!("CARGO_BIN_EXE_crewshed"))
        .with_file_name(format!("crewshed-core{}", std::env::consts::EXE_SUFFIX));
    assert!(
        core.is_file(),
        "{} is not built, so there is no core to start. build it with `cargo build \
         --package crewshed-service`, or run the tests of the whole workspace",
        core.display()
    );
    core
}

/// waits for `done`, for no longer than `within`.
#[track_caller]
pub fn until(within: Duration, what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + within;
    while !done() {
        assert!(Instant::now() < until, "{what} did not happen");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// the jobs of launchd of these places: each with the process that launchd reports,
/// 0 for none, and its label.
#[cfg(target_os = "macos")]
pub fn jobs(places: &Places) -> Vec<(u32, String)> {
    let printed = launchctl(&["print", &domain()]);
    printed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?.parse().ok()?;
            let _status = words.next()?;
            let label = words.next()?;
            (words.next().is_none() && label.starts_with(places.job_prefix()))
                .then(|| (pid, label.to_string()))
        })
        .collect()
}

/// the domain of launchd in which a test's core runs.
#[cfg(target_os = "macos")]
pub fn domain() -> String {
    let output = Command::new("/usr/bin/id").arg("-u").output().unwrap();
    format!("gui/{}", String::from_utf8_lossy(&output.stdout).trim())
}

#[cfg(target_os = "macos")]
pub fn launchctl(args: &[&str]) -> String {
    let output = Command::new("/bin/launchctl").args(args).output().unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// whether the tests that need a start can run here. a Mac without a login session,
/// which CI's can be, has to say so, so that the tests do not pass unrun by accident.
pub fn can_start() -> bool {
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("/bin/launchctl")
            .args(["print", &domain()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        if !status.success() {
            assert!(
                std::env::var("CREWSHED_TEST_NO_LOGIN_SESSION").as_deref() == Ok("skip"),
                "launchd has no {} domain here, so no test can start a core; set \
                 CREWSHED_TEST_NO_LOGIN_SESSION=skip to skip them",
                domain()
            );
            eprintln!("skipped: launchd has no login session here");
            return false;
        }
    }
    true
}
