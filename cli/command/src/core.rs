//! the `core` commands: they find the core, start it, stop it and show it, through the
//! client library.

mod tokens;
use std::cell::RefCell;
use std::path::PathBuf;

use crewshed_client::VERSION;
use crewshed_client::connection::CallError;
use crewshed_client::error::{ErrorData, ReasonCode, RpcError};
use crewshed_client::find::{self, Finder, Reached};
use crewshed_client::loss::Loss;
use crewshed_client::operation::{Operation, OperationState};
use crewshed_client::params::{ClientInfo, NoParams, OperationParams, StopParams};
use crewshed_client::places::{NoPlaces, Places};
use crewshed_client::result::{
    CoreStarted, CoreStatus, CoreVersions, OneOperation, OrPreview, StopWithoutAnswer,
};
use crewshed_client::stop;
use crewshed_client::version::{Relation, relation};

use crate::args::{Invocation, Stop, Verb};
use crate::output::{Output, REPORT_A_DEFECT};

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
    let read_by = tokio::time::Instant::now() + tokens::READ_WITHIN;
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
        Verb::Start { preview: true } => preview_start(&finder, output).await,
        Verb::Start { preview: false } => start(finder, core_program(invocation), output).await,
        Verb::Stop(asked) => stop_core(&finder, asked, output, waited).await,
        Verb::Status | Verb::Version => status(&finder, output).await,
        Verb::ListTokens => tokens::read_by(read_by, tokens::list(&finder, output)).await,
        Verb::RemoveToken(params) if params.preview => {
            tokens::read_by(
                read_by,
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
        Relation::Older => output.note(&format!(
            "the core, version {core}, is older than this command, version {OWN}; run \
             `crewshed core stop` and then `crewshed core start` to run the newer one"
        )),
        Relation::Newer => output.note(&format!(
            "the core, version {core}, is newer than this command, version {OWN}"
        )),
        Relation::Other => output.note(&format!(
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

/// what a person reads of an operation.
fn described(operation: &Operation) -> String {
    let state = match operation.state {
        OperationState::Running => "runs",
        OperationState::Succeeded => "succeeded",
        OperationState::Failed => "failed",
        OperationState::Cancelled => "was cancelled",
    };
    format!("Operation {}, {}, {state}.", operation.id, operation.method)
}

/// the success of a stop whose answer did not arrive: the core said that it ends, and
/// it released its lock.
async fn ended_without_an_answer(
    finder: &Finder,
    reached: &mut Reached,
    output: &mut Output<'_>,
) -> Result<u8, Box<RpcError>> {
    let ended = stop::gone(
        &finder.places,
        &finder.client,
        &reached.connection.hello().run_id,
        &mut reached.notifications,
        stop::GONE_WITHIN,
    )
    .await?;
    if !ended.notified {
        return Err(Box::new(RpcError::of(
            ReasonCode::AnswerLost,
            "the connection ended before the core answered the stop",
            "Run `crewshed core status` before another request.",
        )));
    }
    output.note("the core ended, and its answer was lost, so the details are missing");
    output.result(
        &StopWithoutAnswer {
            core_running: ended.replacement,
        },
        if ended.replacement {
            "The core has stopped. Another core is running."
        } else {
            "The core has stopped."
        },
    );
    Ok(output.done())
}

async fn stop_core(
    finder: &Finder,
    asked: &Stop,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Box<RpcError>> {
    let Some(mut reached) = finder.find().await? else {
        output.note("no core runs, so there is nothing to stop");
        output.result(
            &StopWithoutAnswer {
                core_running: false,
            },
            "No core runs.",
        );
        return Ok(output.done());
    };
    compare(&reached, output);
    let params = StopParams {
        mode: asked.mode,
        wait_limit_seconds: asked.wait_limit_seconds,
        preview: asked.preview,
        accept: asked.accept.clone(),
        request_key: asked.request_key.clone(),
    };
    let answered: Result<OrPreview<OneOperation>, CallError> =
        reached.connection.call("core.stop", &params).await;
    let mut operation = match answered {
        Ok(OrPreview::Done(done)) => done.operation,
        Ok(preview @ OrPreview::Preview { .. }) => {
            let words = match &preview {
                OrPreview::Preview { preview } if *preview == Loss::default() => {
                    "Nothing would be lost.".to_string()
                }
                preview => serde_json::to_string(preview).unwrap_or_default(),
            };
            output.result(&preview, &words);
            return Ok(output.done());
        }
        // only a stop that was asked for can be what ended the core
        Err(CallError::Closed | CallError::Silent) if !asked.preview => {
            return ended_without_an_answer(finder, &mut reached, output).await;
        }
        Err(error) => return Err(unanswered(error)),
    };
    if asked.no_wait {
        let words = described(&operation);
        output.result(&OneOperation { operation }, &words);
        return Ok(output.done());
    }
    *waited.borrow_mut() = Some(operation.id.clone());
    if operation.state == OperationState::Running {
        output.note(&format!("waiting for operation {}", operation.id));
        let wait = OperationParams {
            operation: operation.id.clone(),
        };
        let finished: Result<OneOperation, CallError> =
            reached.connection.call("operations.wait", &wait).await;
        operation = match finished {
            Ok(done) => done.operation,
            Err(CallError::Closed | CallError::Silent) => {
                return ended_without_an_answer(finder, &mut reached, output).await;
            }
            Err(error) => return Err(unanswered(error)),
        };
    }
    finished(finder, reached, operation, output).await
}

/// prints the finished stop, and waits for a core that stopped to be gone.
async fn finished(
    finder: &Finder,
    mut reached: Reached,
    operation: Operation,
    output: &mut Output<'_>,
) -> Result<u8, Box<RpcError>> {
    if operation.state == OperationState::Succeeded {
        stop::gone(
            &finder.places,
            &finder.client,
            &reached.connection.hello().run_id,
            &mut reached.notifications,
            stop::GONE_WITHIN,
        )
        .await?;
    }
    let words = described(&operation);
    let (state, failure) = (operation.state, operation.error.clone());
    output.result(&OneOperation { operation }, &words);
    match state {
        OperationState::Succeeded => Ok(output.done()),
        OperationState::Cancelled => Err(Box::new(RpcError::of(
            ReasonCode::Cancelled,
            "the stop was cancelled",
            "Run `crewshed core status` to see what runs.",
        ))),
        OperationState::Failed => Err(Box::new(RpcError {
            code: crewshed_client::error::code::SERVER_ERROR,
            message: "the stop failed".to_string(),
            data: failure.map_or_else(|| ErrorData::new(ReasonCode::OperationFailed), |data| *data),
        })),
        OperationState::Running => Err(Box::new(RpcError::of(
            ReasonCode::CoreFault,
            "the core ended its wait for an operation that still runs",
            REPORT_A_DEFECT,
        ))),
    }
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
