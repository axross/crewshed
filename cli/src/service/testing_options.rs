//! what a test gives the core in place of the system's own, and the answers of the
//! system that a test cannot cause. only a debug build has any of it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, value_parser};
use crewshed_client::sandbox::Sandbox;
use crewshed_client::start;

use crate::agent::log::AgentLog;
use crate::runtime::log::Log;
use crate::token_store::{MemoryTokenStore, TokenStore};

/// how a core ends whose test asked it to end while it starts.
const EXIT_CRASHED: i32 = 70;
/// how a core ends whose test gave it no longer to live.
const EXIT_OUTLIVED: i32 = 75;

/// what the test arguments gave.
#[derive(Default)]
pub(super) struct Test {
    pub root: Option<PathBuf>,
    pub store: Option<Arc<dyn TokenStore>>,
    pub sandbox: Option<Sandbox>,
    pub version: Option<String>,
    /// the answer on administrator rights.
    pub elevated: Option<bool>,
    crash: bool,
    silent: bool,
    linger: Option<Duration>,
    report: bool,
    gate_locks: Option<PathBuf>,
    gate_channel: Option<PathBuf>,
}

/// the arguments that a test gives.
pub(super) fn args() -> [Arg; 15] {
    let flag = |name: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .action(ArgAction::SetTrue)
            .requires("test-root")
            .help(help)
    };
    let value = |name: &'static str, what: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name(what)
            .requires("test-root")
            .help(help)
    };
    [
        Arg::new("test-root")
            .long("test-root")
            .value_name("FOLDER")
            .value_parser(value_parser!(PathBuf))
            .help("Moves the lock, channel, log and configuration under FOLDER"),
        value(
            "test-store",
            "STORE",
            "Stands in for the token store; `memory` with --test-root alone",
        )
        .value_parser(["memory", "unusable"]),
        value("test-sandbox", "ANSWER", "Answers the sandbox check")
            .value_parser(["outside", "inside", "failed"]),
        value(
            "test-elevated",
            "ANSWER",
            "Answers whether the core has administrator rights",
        )
        .value_parser(["yes", "no"]),
        flag(
            start::STAY_IN_JOB_OPTION,
            "On Windows, has the first step of a start keep the core in its job",
        ),
        value(
            "test-version",
            "VERSION",
            "The version the core says it has",
        ),
        flag(
            "test-crash",
            "Ends the core while it starts, without a reason",
        ),
        flag("test-silent", "Opens the channel and answers no connection"),
        value(
            "test-linger",
            "MILLISECONDS",
            "Keeps the locks this long after a stop",
        )
        .value_parser(value_parser!(u64)),
        value("test-lifetime", "SECONDS", "Ends the core after this long")
            .value_parser(value_parser!(u64)),
        flag(
            "test-report",
            "Logs what Docker and Tart say their versions are, and the names of the \
             CREWSHED_ variables",
        ),
        flag(
            "test-first-step-fails",
            "On Windows, fails the first step of a start",
        ),
        flag(
            "test-first-step-hangs",
            "On Windows, keeps the first step of a start past its client's time, with no core",
        ),
        value(
            "test-gate-locks",
            "FILE",
            "Writes FILE.waiting and waits for FILE before it takes the locks",
        )
        .value_parser(value_parser!(PathBuf)),
        value(
            "test-gate-channel",
            "FILE",
            "Writes FILE.waiting and waits for FILE before it opens the channel",
        )
        .value_parser(value_parser!(PathBuf)),
    ]
}

/// what the arguments gave; without a test root, nothing.
pub(super) fn read(matches: &ArgMatches) -> Test {
    let Some(root) = matches.get_one::<PathBuf>("test-root").cloned() else {
        return Test::default();
    };
    // a test never reaches the host's store
    let store = MemoryTokenStore::default();
    if matches
        .get_one::<String>("test-store")
        .is_some_and(|word| word == "unusable")
    {
        store.fail_with(Some("the stand-in store is unusable"));
    }
    if let Some(seconds) = matches.get_one::<u64>("test-lifetime").copied() {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            std::process::exit(EXIT_OUTLIVED);
        });
    }
    Test {
        root: Some(root),
        store: Some(Arc::new(store)),
        sandbox: matches
            .get_one::<String>("test-sandbox")
            .map(|word| match word.as_str() {
                "inside" => Sandbox::Inside,
                "failed" => Sandbox::Unknown("the test says that it fails".to_string()),
                _ => Sandbox::Outside,
            }),
        version: matches.get_one::<String>("test-version").cloned(),
        elevated: matches
            .get_one::<String>("test-elevated")
            .map(|word| word == "yes"),
        crash: matches.get_flag("test-crash"),
        silent: matches.get_flag("test-silent"),
        linger: matches
            .get_one::<u64>("test-linger")
            .copied()
            .map(Duration::from_millis),
        report: matches.get_flag("test-report"),
        gate_locks: matches.get_one::<PathBuf>("test-gate-locks").cloned(),
        gate_channel: matches.get_one::<PathBuf>("test-gate-channel").cloned(),
    }
}

impl Test {
    pub(super) fn crash(&self) {
        if self.crash {
            std::process::exit(EXIT_CRASHED);
        }
    }

    pub(super) fn silent(&self) -> bool {
        self.silent
    }

    pub(super) fn gate_locks(&self) {
        gate(self.gate_locks.as_deref());
    }

    pub(super) fn gate_channel(&self) {
        gate(self.gate_channel.as_deref());
    }

    pub(super) fn linger(&self) {
        if let Some(linger) = self.linger {
            std::thread::sleep(linger);
        }
    }

    /// shows what a core that was started this way reaches and was given.
    pub(super) fn report(&self, log: &AgentLog) {
        if !self.report {
            return;
        }
        for (program, args) in [
            (
                "docker",
                &["version", "--format", "{{.Server.Version}}"][..],
            ),
            ("tart", &["--version"][..]),
        ] {
            log.info(&format!(
                "Test report: {program} says {}.",
                version(program, args)
            ));
        }
        let mut names: Vec<String> = std::env::vars_os()
            .filter_map(|(name, _)| name.into_string().ok())
            .filter(|name| name.to_uppercase().starts_with("CREWSHED_"))
            .collect();
        names.sort();
        log.info(&format!("Test report: variables {names:?}."));
    }
}

/// says that the core waits at `file`, and waits for it, so that a test decides what
/// happens in between.
fn gate(file: Option<&Path>) {
    let Some(file) = file else {
        return;
    };
    let mut waiting = file.as_os_str().to_owned();
    waiting.push(".waiting");
    // a test that cannot see it fails by itself
    let _ = std::fs::write(waiting, "");
    while !file.exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// what `program` says on standard output, or why it says nothing.
fn version(program: &str, args: &[&str]) -> String {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    // a console program of a core without a console would open a window
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut command,
        crate::runtime::docker::CREATE_NO_WINDOW,
    );
    match command.output() {
        Ok(output) if output.status.success() => {
            format!("{:?}", String::from_utf8_lossy(&output.stdout).trim())
        }
        Ok(output) => format!("nothing, and ends with {}", output.status),
        Err(error) => format!("nothing, since it cannot be run: {error}"),
    }
}
