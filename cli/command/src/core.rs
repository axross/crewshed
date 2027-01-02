//! commands that connect to the user's core through the client library.

mod config;
mod diagnostics;
mod host;
mod logs;
mod offline;
mod operations;
mod runners;
mod settings;
mod tokens;

use std::cell::RefCell;
use std::io::{self, BufRead, IsTerminal};
use std::path::PathBuf;
use std::time::Duration;

use crewshed_client::VERSION;
use crewshed_client::connection::CallError;
use crewshed_client::error::{ErrorData, ReasonCode, RpcError};
use crewshed_client::find::{self, Finder, Reached};
use crewshed_client::loss::Loss;
use crewshed_client::params::{ClientInfo, NoParams};
use crewshed_client::places::{NoPlaces, Places};
use crewshed_client::result::{CoreStarted, CoreStatus, CoreVersions, OneOperation, OrPreview};
use crewshed_client::version::{Relation, relation};
use tokio::time::{Instant, timeout_at};

use crate::args::{Invocation, Verb};
use crate::output::{Output, REPORT_A_DEFECT};

type Failure = Box<RpcError>;

// reserve time for starting the command and printing the answer within two seconds
const READ_WITHIN: Duration = Duration::from_millis(1300);

// longer than the 15 s within which a core answers a query that asks the host
const QUERY_WITHIN: Duration = Duration::from_secs(25);
const _: () = assert!(QUERY_WITHIN.as_secs() > 15);

/// the answer of `method` from the core that runs. `worded` says what a failed call
/// is to the command.
async fn ask<T: serde::de::DeserializeOwned>(
    finder: &Finder,
    method: &str,
    params: &impl serde::Serialize,
    worded: impl FnOnce(CallError) -> Failure,
    output: &mut Output<'_>,
) -> Result<T, Failure> {
    read_by(Instant::now() + QUERY_WITHIN, async {
        let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
        require(&reached, method, output)?;
        reached
            .connection
            .call(method, params)
            .await
            .map_err(worded)
    })
    .await
}

async fn read_by<T>(
    deadline: Instant,
    read: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    timeout_at(deadline, read).await.map_err(|_| {
        Box::new(RpcError::of(
            ReasonCode::CoreSilent,
            "the core did not answer the query in time",
            "Wait a moment and try the query again.",
        ))
    })?
}

async fn online<T: serde::de::DeserializeOwned>(
    finder: &Finder,
    method: &str,
    params: &impl serde::Serialize,
    output: &mut Output<'_>,
) -> Result<Option<T>, Failure> {
    let query = async {
        let Ok(Some(reached)) = finder.find().await else {
            return Ok(None);
        };
        if reached.connection.hello().version != VERSION {
            return Ok(None);
        }
        require(&reached, method, output)?;
        match reached.connection.call(method, params).await {
            Ok(answer) => Ok(Some(answer)),
            Err(CallError::Silent | CallError::Closed | CallError::TooLong) => Ok(None),
            Err(error) => Err(unanswered(error)),
        }
    };
    let answer = read_by(Instant::now() + READ_WITHIN, query).await;
    match answer {
        Err(error) if error.data.reason != ReasonCode::CoreSilent.into() => Err(error),
        Ok(Some(result)) => Ok(Some(result)),
        _ => {
            output.note(if method.starts_with("logs.") {
                "the core could not be used. Reading the logs offline."
            } else {
                "the core could not be used. Reading the configuration offline."
            });
            Ok(None)
        }
    }
}

fn require(reached: &Reached, method: &str, output: &mut Output<'_>) -> Result<(), Failure> {
    compare(reached, output);
    let hello = reached.connection.hello();
    if hello.version != VERSION {
        if matches!(
            method,
            "runners.stop"
                | "core.stop"
                | "operations.get"
                | "operations.wait"
                | "operations.cancel"
        ) {
            return Ok(());
        }
        return Err(Box::new(RpcError::of(
            ReasonCode::NoCommonVersion,
            "the core and command line have no common protocol version",
            "Use a command line matching the core.",
        )));
    }
    if !hello.methods.iter().any(|word| word == method) {
        return Err(Box::new(RpcError::of(
            ReasonCode::CoreTooOld,
            "the core lacks this command",
            "Run `crewshed core stop` and then `crewshed core start` to run the newer core.",
        )));
    }
    Ok(())
}

fn terminals() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

fn confirmed(input: impl BufRead) -> bool {
    let mut answer = String::new();
    if input.take(64).read_line(&mut answer).is_err() || !answer.ends_with('\n') {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

async fn prompt(output: &mut Output<'_>, message: &str) -> bool {
    if !output.ask(message) {
        return false;
    }
    matches!(
        tokio::task::spawn_blocking(|| confirmed(io::stdin().lock())).await,
        Ok(true)
    )
}

/// this command line's version.
const OWN: &str = env!("CARGO_PKG_VERSION");

/// the core's executable, which lies beside this one.
fn core_program(invocation: &Invocation) -> std::io::Result<PathBuf> {
    #[cfg(debug_assertions)]
    if invocation.test.place_unread {
        return Err(std::io::Error::other(
            "the test says that it cannot be read",
        ));
    }
    #[cfg(not(debug_assertions))]
    let _ = invocation;
    let own = std::env::current_exe()?;
    // a link to this executable names it from another folder
    #[cfg(unix)]
    let own = own.canonicalize()?;
    Ok(own.with_file_name(format!("crewshed-core{}", std::env::consts::EXE_SUFFIX)))
}

fn client() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "crewshed".to_string(),
        version: OWN.to_string(),
    }
}

/// what to allow where the account cannot be read, which is what says where a user's
/// core is.
const UNREAD_NEXT_STEP: &str = if cfg!(target_os = "macos") {
    "Run this command outside the sandbox, or allow it to run `/usr/bin/id -P`, which \
     reads the user's account."
} else {
    "Run this command outside the sandbox, or allow it to read the user's account."
};

fn finder(invocation: &Invocation) -> Result<Finder, Box<RpcError>> {
    let unsupported = |why: &str| {
        Box::new(RpcError::of(
            ReasonCode::HostUnsupported,
            why,
            "Run crewshed on Windows or macOS.",
        ))
    };
    let placed = |places: Result<Places, NoPlaces>| {
        places.map_err(|error| match error {
            NoPlaces::Unsupported => unsupported(&error.to_string()),
            NoPlaces::Unread(why) => Box::new(RpcError::of(
                ReasonCode::AccessDenied,
                format!(
                    "this command cannot tell where the core is, so it cannot tell whether \
                     a core runs: {why}"
                ),
                UNREAD_NEXT_STEP,
            )),
        })
    };
    #[cfg(debug_assertions)]
    if invocation.test.account_unread {
        let why = std::io::Error::other("the test says that it cannot be read");
        placed(Err(NoPlaces::Unread(why)))?;
    }
    #[cfg(debug_assertions)]
    let places = match invocation.test.root.as_deref() {
        Some(root) => Places::for_tests(root),
        None => placed(Places::of_this_host())?,
    };
    #[cfg(not(debug_assertions))]
    let places = {
        let _ = invocation;
        placed(Places::of_this_host())?
    };
    Ok(Finder {
        places,
        client: client(),
        // a start reads it: no other command needs it, or fails for want of it
        core: PathBuf::new(),
        #[cfg(debug_assertions)]
        answers: invocation.test.answers(),
        #[cfg(not(debug_assertions))]
        answers: Default::default(),
    })
}

/// runs the command, and gives its exit code. `waited` is set to the operation that it
/// waits for.
pub async fn execute(
    invocation: &Invocation,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> u8 {
    #[cfg(debug_assertions)]
    invocation.test.gate();
    let deadline = tokio::time::Instant::now() + READ_WITHIN;
    let finder = finder(invocation);
    // the command line's own version is said whatever keeps it from looking
    if matches!(invocation.verb, Verb::Version) {
        return version(finder, output).await;
    }
    let finder = match finder {
        Ok(finder) => finder,
        Err(error) => return output.error(&error),
    };
    let ended = match &invocation.verb {
        Verb::DiagnosticPath => diagnostics::path(&finder, invocation, output).await,
        Verb::ListDiagnostics => diagnostics::list(&finder, output).await,
        Verb::CollectDiagnostics { params, no_wait } => {
            diagnostics::collect(
                &finder,
                invocation,
                params.clone(),
                *no_wait,
                output,
                waited,
            )
            .await
        }
        Verb::ListImages => host::images(&finder, output).await,
        Verb::CheckHost => host::check(&finder, output).await,
        Verb::LogPath => logs::path(&finder, output),
        Verb::ListLogs => logs::list(&finder, output).await,
        Verb::ShowLog {
            params,
            follow: true,
        } => logs::follow(&finder, params, output).await,
        Verb::ShowLog {
            params,
            follow: false,
        } => logs::show(&finder, params, output).await,
        Verb::ShowConfig => config::show(&finder, invocation, output).await,
        Verb::WriteConfig(asked) => config::write(&finder, invocation, asked, output, waited).await,
        Verb::CheckConfig(file) => {
            config::check(&finder, invocation, file.as_deref(), output).await
        }
        Verb::Cancel(params) => {
            let cancel = operations::cancel(&finder, params.clone(), output, waited);
            if params.preview {
                read_by(deadline, cancel).await
            } else {
                cancel.await
            }
        }
        Verb::Start { preview: true } => preview_start(&finder, output).await,
        Verb::Start { preview: false } => start(finder, core_program(invocation), output).await,
        Verb::Stop(asked) | Verb::StopRunners(asked) | Verb::Restart(asked) => {
            let method = if matches!(invocation.verb, Verb::Stop(_)) {
                "core.stop"
            } else if matches!(invocation.verb, Verb::Restart(_)) {
                "runners.restart"
            } else {
                "runners.stop"
            };
            let stop = operations::stop(&finder, invocation, method, asked, output, waited);
            if asked.preview {
                read_by(deadline, stop).await
            } else {
                stop.await
            }
        }
        Verb::StartRunners {
            request_key,
            no_wait,
        } => {
            operations::start(
                finder,
                invocation,
                request_key.clone(),
                *no_wait,
                output,
                waited,
            )
            .await
        }
        Verb::RunnerStatus { follow } => runners::status(&finder, *follow, deadline, output).await,
        Verb::ListOperations => read_by(deadline, operations::list(&finder, output)).await,
        Verb::Operation { params, follow } => {
            operations::inspect(&finder, params, *follow, deadline, output, waited).await
        }
        Verb::Status | Verb::Version => status(&finder, output).await,
        Verb::ListSettings => read_by(deadline, settings::list(&finder, output)).await,
        Verb::ChangeSetting(params) => {
            let change = settings::change(finder, invocation, params.clone(), output);
            if params.preview {
                read_by(deadline, change).await
            } else {
                change.await
            }
        }
        Verb::ListTokens => read_by(deadline, tokens::list(&finder, output)).await,
        Verb::VerifyTokens(params) => tokens::verify(&finder, params, output).await,
        Verb::RemoveToken(params) if params.preview => {
            read_by(
                deadline,
                tokens::remove(finder, invocation, params.clone(), output),
            )
            .await
        }
        Verb::SetToken(owner) => tokens::set(finder, invocation, owner, output).await,
        Verb::RemoveToken(params) => {
            tokens::remove(finder, invocation, params.clone(), output).await
        }
    };
    match ended {
        Ok(code) => code,
        Err(error) => output.error(&error),
    }
}

/// says that the core is older or newer than this command line, and what to do.
fn compare(reached: &Reached, output: &mut Output<'_>) -> Relation {
    let core = &reached.connection.hello().core_version;
    let found = relation(core, OWN);
    match found {
        Relation::Same => {}
        Relation::Older => output.version_notice(format!(
            "the core, version {core}, is older than this command, version {OWN}; run \
             `crewshed core stop` and then `crewshed core start` to run the newer one"
        )),
        Relation::Newer => output.version_notice(format!(
            "the core, version {core}, is newer than this command, version {OWN}"
        )),
        Relation::Other => output.version_notice(format!(
            "the core has another version, {core}, than this command, {OWN}"
        )),
    }
    found
}

async fn ensure_started(
    mut finder: Finder,
    core: std::io::Result<PathBuf>,
    output: &mut Output<'_>,
) -> Result<Reached, Box<RpcError>> {
    finder.core = core.map_err(|error| {
        crewshed_client::start::failed(format_args!(
            "this command's own place cannot be read: {error}"
        ))
    })?;
    let reached = finder.start().await?;
    if reached.started {
        output.note("started a core");
    }
    Ok(reached)
}

async fn start(
    finder: Finder,
    core: std::io::Result<PathBuf>,
    output: &mut Output<'_>,
) -> Result<u8, Box<RpcError>> {
    let reached = ensure_started(finder, core, output).await?;
    let found = compare(&reached, output);
    let hello = reached.connection.hello();
    let document = CoreStarted {
        started: reached.started,
        core_version: hello.core_version.clone(),
        run_id: hello.run_id.clone(),
        relation: found,
    };
    let words = if reached.started {
        format!("Core {} runs, started now.", document.core_version)
    } else {
        format!("Core {} runs already.", document.core_version)
    };
    output.result(&document, &words);
    Ok(output.done())
}

async fn preview_start(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Box<RpcError>> {
    match finder.find().await? {
        Some(reached) => {
            compare(&reached, output);
        }
        None => output.note("no core runs, and a preview starts none"),
    }
    let nothing: OrPreview<OneOperation> = OrPreview::Preview {
        preview: Loss::default(),
    };
    output.result(&nothing, "Nothing would be lost.");
    Ok(output.done())
}

/// what an answer that did not come, or that cannot be read, means.
fn unanswered(error: CallError) -> Box<RpcError> {
    match error {
        CallError::Core(error) => error,
        CallError::Closed | CallError::Silent => Box::new(RpcError::of(
            ReasonCode::CoreSilent,
            "the core of this user stopped answering",
            find::TRY_AGAIN_OR_END_THE_CORE,
        )),
        other => Box::new(RpcError::of(
            ReasonCode::CoreFault,
            other.to_string(),
            REPORT_A_DEFECT,
        )),
    }
}

async fn status(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Box<RpcError>> {
    let Some(reached) = finder.find().await? else {
        return Err(Box::new(no_core()));
    };
    compare(&reached, output);
    let status: CoreStatus = reached
        .connection
        .call("core.status", &NoParams {})
        .await
        .map_err(unanswered)?;
    let words = format!(
        "Core {} runs. Activity: {}. Runners up: {} of {}.",
        status.core_version, status.activity.word, status.runners.up, status.runners.slots
    );
    output.result(&status, &words);
    Ok(output.done())
}

fn no_core() -> RpcError {
    RpcError::of(
        ReasonCode::NoCore,
        "no core runs",
        "Run `crewshed core start`.",
    )
}

async fn version(finder: Result<Finder, Box<RpcError>>, output: &mut Output<'_>) -> u8 {
    let mut document = CoreVersions {
        command_line: OWN.to_string(),
        core: None,
        relation: None,
        unknown: None,
    };
    let found = match finder {
        Ok(finder) => finder
            .find()
            .await
            .and_then(|found| found.ok_or_else(|| Box::new(no_core()))),
        Err(error) => Err(error),
    };
    let core = match found {
        Ok(reached) => {
            let core = reached.connection.hello().core_version.clone();
            document.relation = Some(compare(&reached, output));
            document.core = Some(core.clone());
            core
        }
        Err(error) => {
            let why: ErrorData = error.data;
            document.unknown = Some(Box::new(why));
            format!("not known: {}", error.message)
        }
    };
    let words = format!("crewshed {OWN}, protocol {VERSION}\ncore {core}");
    output.result(&document, &words);
    output.done()
}

#[cfg(test)]
mod tests {
    use crewshed_client::params::{HelloParams, Params};

    use super::*;

    /// a core refuses a handshake with a text past its limit, and the version that is
    /// said here is the package's, which a release writes.
    #[test]
    fn what_this_command_line_says_of_itself_is_within_the_limits() {
        let hello = HelloParams {
            versions: vec![VERSION],
            client: client(),
        };
        assert!(hello.check().is_ok(), "{:?}", client());
    }
}

#[cfg(debug_assertions)]
pub use testing::{Test, args as test_args};

/// what a test gives the command line in place of the system's answers; only a debug
/// build has any of it.
#[cfg(debug_assertions)]
mod testing {
    use std::ffi::OsString;
    use std::io::Read;
    use std::path::PathBuf;

    use clap::{Arg, ArgAction, ArgMatches, value_parser};
    use crewshed_client::find::Answers;
    use crewshed_client::sandbox::{self, Sandbox};
    use crewshed_client::start::STAY_IN_JOB_OPTION;
    use crewshed_client::test_option;

    #[derive(Debug, Default)]
    pub struct Test {
        pub root: Option<PathBuf>,
        sandbox: Option<Sandbox>,
        signed_in: Option<bool>,
        elevated: Option<bool>,
        stay_in_job: bool,
        core_args: Vec<OsString>,
        gate: bool,
        pub account_unread: bool,
        pub place_unread: bool,
    }

    pub fn args() -> [Arg; 9] {
        let value = |name: &'static str| {
            Arg::new(name)
                .long(name)
                .global(true)
                .hide(true)
                .requires(test_option::ROOT)
        };
        [
            Arg::new(test_option::ROOT)
                .long(test_option::ROOT)
                .global(true)
                .hide(true)
                .value_parser(value_parser!(PathBuf)),
            value(test_option::SANDBOX).value_parser(sandbox::TEST_WORDS),
            value("test-signed-in").value_parser(["yes", "no"]),
            value(test_option::ELEVATED).value_parser(["yes", "no"]),
            value(STAY_IN_JOB_OPTION).action(ArgAction::SetTrue),
            value("test-core-arg")
                .action(ArgAction::Append)
                .allow_hyphen_values(true)
                .value_parser(value_parser!(OsString)),
            value("test-gate").action(ArgAction::SetTrue),
            value("test-account-unread").action(ArgAction::SetTrue),
            value("test-place-unread").action(ArgAction::SetTrue),
        ]
    }

    impl Test {
        pub fn read(matches: &ArgMatches) -> Self {
            // a global option is found in the matches of the last subcommand too
            let mut deepest = matches;
            while let Some((_, sub)) = deepest.subcommand() {
                deepest = sub;
            }
            let Some(root) = deepest.get_one::<PathBuf>(test_option::ROOT).cloned() else {
                return Self::default();
            };
            let yes = |name: &str| deepest.get_one::<String>(name).map(|word| word == "yes");
            let root_option = OsString::from(format!("--{}", test_option::ROOT));
            let mut core_args = vec![root_option, root.clone().into()];
            if let Some(more) = deepest.get_many::<OsString>("test-core-arg") {
                core_args.extend(more.cloned());
            }
            Self {
                root: Some(root),
                sandbox: deepest
                    .get_one::<String>(test_option::SANDBOX)
                    .map(|word| sandbox::of_test_word(word)),
                signed_in: yes("test-signed-in"),
                elevated: yes(test_option::ELEVATED),
                stay_in_job: deepest.get_flag(STAY_IN_JOB_OPTION),
                core_args,
                gate: deepest.get_flag("test-gate"),
                account_unread: deepest.get_flag("test-account-unread"),
                place_unread: deepest.get_flag("test-place-unread"),
            }
        }

        pub fn answers(&self) -> Answers {
            Answers {
                sandbox: self.sandbox.clone(),
                signed_in: self.signed_in,
                elevated: self.elevated,
                stay_in_job: self.stay_in_job,
                core_args: self.core_args.clone(),
            }
        }

        /// waits for a byte on standard input, so that a test can put this process in
        /// a job before it does anything.
        pub fn gate(&self) {
            if self.gate {
                let _ = std::io::stdin().read(&mut [0]);
            }
        }
    }
}
