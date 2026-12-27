//! what a test gives the core in place of the system's own, and the answers of the
//! system that a test cannot cause. only a debug build has any of it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, value_parser};
use crewshed_client::sandbox::{self, Sandbox};
use crewshed_client::{start, test_option};

use crate::agent::log::AgentLog;
use crate::runtime::log::Log;
use crate::runtime::secret::Secret;
use crate::token_store::{MemoryTokenStore, StoreError, TokenKey, TokenStore};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
struct Unreadable {
    memory: MemoryTokenStore,
    repaired: AtomicBool,
}

impl TokenStore for Unreadable {
    fn get(&self, key: &TokenKey) -> Result<Option<Secret>, StoreError> {
        if key.as_str() == "o/r" && !self.repaired.load(Ordering::SeqCst) {
            return Err(StoreError::new("another build stored the token"));
        }
        self.memory.get(key)
    }
    fn set(&self, key: &TokenKey, token: &Secret) -> Result<(), StoreError> {
        self.memory.set(key, token)?;
        if key.as_str() == "o/r" {
            self.repaired.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
    fn remove(&self, key: &TokenKey) -> Result<(), StoreError> {
        self.memory.remove(key)?;
        if key.as_str() == "o/r" {
            self.repaired.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// how a core ends whose test asked it to end while it starts.
const EXIT_CRASHED: i32 = 70;
/// how a core ends whose test gave it no longer to live.
const EXIT_OUTLIVED: i32 = 75;

/// the options that the first step of a start on Windows reads.
pub(super) const FIRST_STEP_FAILS: &str = "test-first-step-fails";
pub(super) const FIRST_STEP_HANGS: &str = "test-first-step-hangs";

/// what the test arguments gave.
#[derive(Default)]
pub(super) struct Test {
    pub root: Option<PathBuf>,
    pub store: Option<Arc<dyn TokenStore>>,
    #[cfg(target_os = "macos")]
    pub keychain: Option<String>,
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
pub(super) fn args() -> Vec<Arg> {
    let flag = |name: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .action(ArgAction::SetTrue)
            .requires(test_option::ROOT)
            .help(help)
    };
    let value = |name: &'static str, what: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name(what)
            .requires(test_option::ROOT)
            .help(help)
    };
    vec![
        #[cfg(target_os = "macos")]
        value(
            "test-keychain",
            "NONCE",
            "Uses an isolated Keychain service for a test with a fresh 32-digit hexadecimal nonce",
        )
        .conflicts_with("test-store")
        .value_parser(|nonce: &str| {
            (nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| format!("app.axross.crewshed.test.{nonce}"))
                .ok_or("invalid test nonce")
        }),
        Arg::new(test_option::ROOT)
            .long(test_option::ROOT)
            .value_name("FOLDER")
            .value_parser(value_parser!(PathBuf))
            .help("Moves the lock, channel, log and configuration under FOLDER"),
        value(
            "test-store",
            "STORE",
            "Stands in for the token store; `memory` with --test-root alone",
        )
        .value_parser(["memory", "unusable", "unreadable"]),
        value(test_option::SANDBOX, "ANSWER", "Answers the sandbox check")
            .value_parser(sandbox::TEST_WORDS),
        value(
            test_option::ELEVATED,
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
            FIRST_STEP_FAILS,
            "On Windows, fails the first step of a start",
        ),
        flag(
            FIRST_STEP_HANGS,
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
    let Some(root) = matches.get_one::<PathBuf>(test_option::ROOT).cloned() else {
        return Test::default();
    };
    let store: Arc<dyn TokenStore> =
        match matches.get_one::<String>("test-store").map(String::as_str) {
            Some("unusable") => {
                let memory = MemoryTokenStore::default();
                memory.fail_with(Some("the stand-in store is unusable"));
                Arc::new(memory)
            }
            Some("unreadable") => Arc::new(Unreadable::default()),
            _ => Arc::new(MemoryTokenStore::default()),
        };
    if let Some(seconds) = matches.get_one::<u64>("test-lifetime").copied() {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            std::process::exit(EXIT_OUTLIVED);
        });
    }
    Test {
        root: Some(root),
        store: Some(store),
        #[cfg(target_os = "macos")]
        keychain: matches.get_one::<String>("test-keychain").cloned(),
        sandbox: matches
            .get_one::<String>(test_option::SANDBOX)
            .map(|word| sandbox::of_test_word(word)),
        version: matches.get_one::<String>("test-version").cloned(),
        elevated: matches
            .get_one::<String>(test_option::ELEVATED)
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

/// how often a core that waits at a test's file looks for it again.
const GATE_AGAIN: Duration = Duration::from_millis(20);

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
        std::thread::sleep(GATE_AGAIN);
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
