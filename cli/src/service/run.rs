//! the core's process: it takes the machine's lock, checks that the token store can
//! be used, opens the channel, reads the configuration, and serves until it is told
//! to stop.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::{mpsc, watch};

use crate::agent::log::AgentLog;
use crate::instance::channel::ChannelError;
use crate::instance::lock::{InstanceLock, LockError};
use crate::instance::roots::Roots;
use crate::profile::Profile;
use crate::runtime::log::Log;
use crate::start::{hide_panic_messages, single_threaded_runtime};
use crate::token_store::{REREAD_PAUSE, StoreError, TokenStore};

use super::channel::Channel;
use super::config;
use super::connection::{Limits, Shared};
use super::hub::{Hub, STOPPED};
use super::store;
use super::view::Run;

/// the core was stopped as it was asked to.
pub(super) const EXIT_OK: u8 = 0;
/// the core could not run, or ran into a fault.
pub(super) const EXIT_FAILED: u8 = 1;
/// the machine's lock or the channel's name is another program's.
pub(super) const EXIT_REFUSED: u8 = 6;
/// the token store cannot be used.
pub(super) const EXIT_STORE: u8 = 12;

/// the stack of the thread that runs the core, so that the small one of a Windows
/// main thread does not bound what it does.
const STACK_BYTES: usize = 8 * 1024 * 1024;

/// how long the core gives what it said last to reach its clients.
const LAST_WORDS_WITHIN: Duration = Duration::from_secs(2);

/// why the core does not run, and the exit code that says which kind it is.
#[derive(Debug)]
pub(super) struct Failure {
    pub code: u8,
    pub message: String,
}

impl Failure {
    fn new(code: u8, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// what a test gives the core in place of the host's own; a release build is given
/// nothing.
#[derive(Default)]
pub(super) struct Options {
    /// moves the lock, the channel, the log and the configuration under a folder.
    pub test_root: Option<std::path::PathBuf>,
    /// stands in for the platform's token store.
    pub store: Option<Arc<dyn TokenStore>>,
}

/// runs `work` on a thread of the core's own stack size.
pub(super) fn on_core_stack<T: Send>(
    work: impl FnOnce() -> T + Send,
) -> std::io::Result<std::thread::Result<T>> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("core".to_string())
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, work)
            .map(std::thread::ScopedJoinHandle::join)
    })
}

/// runs the core until it is told to stop.
pub(super) fn run(options: Options) -> Result<(), Failure> {
    match on_core_stack(|| resident(options)) {
        Ok(Ok(ended)) => ended,
        Ok(Err(_)) => Err(Failure::new(EXIT_FAILED, "the core ran into a fault")),
        Err(error) => Err(Failure::new(
            EXIT_FAILED,
            format!("the core's thread cannot start: {error}"),
        )),
    }
}

fn resident(options: Options) -> Result<(), Failure> {
    let failed = |error: &dyn std::fmt::Display| Failure::new(EXIT_FAILED, error.to_string());
    let roots = Roots::resolve(options.test_root.as_deref()).map_err(|error| failed(&error))?;
    let lock = InstanceLock::acquire(&roots).map_err(|error| match error {
        LockError::Held => Failure::new(
            EXIT_REFUSED,
            "the computer's lock is taken by another process, so the core does not start",
        ),
        other => failed(&other),
    })?;
    let log = AgentLog::open(roots.log_directory(), AgentLog::default_max_bytes())
        .map_err(|error| failed(&error))?;
    hide_panic_messages();
    serve(&roots, &lock, options.store, &log).inspect_err(|failure| {
        log.warn(&format!(
            "The core does not run: {}.",
            failure.message.trim_end_matches('.')
        ));
    })
}

/// why the token store cannot be used, and what to do about it.
fn unusable(error: &StoreError) -> Failure {
    let fix = if cfg!(target_os = "macos") {
        "Unlock the login keychain in Keychain Access, then start the core again."
    } else if cfg!(windows) {
        "Make sure that the Credential Manager of this user works, then start the core again."
    } else {
        "Run the core on Windows or macOS."
    };
    Failure::new(
        EXIT_STORE,
        format!(
            "the token store cannot be used: {}. {fix}",
            error.describe()
        ),
    )
}

/// the checks of a start and then the service, holding the lock.
fn serve(
    roots: &Roots,
    lock: &InstanceLock,
    given: Option<Arc<dyn TokenStore>>,
    log: &AgentLog,
) -> Result<(), Failure> {
    let store = match given {
        Some(store) => store,
        None => store::platform_store().map_err(|error| unusable(&error))?,
    };
    store::check(store.as_ref(), REREAD_PAUSE).map_err(|error| unusable(&error))?;
    let runtime = single_threaded_runtime().map_err(|error| {
        Failure::new(
            EXIT_FAILED,
            format!("the async runtime cannot start: {error}"),
        )
    })?;
    // a host that is neither runs the core only in the tests
    let profile = Profile::of_this_machine().unwrap_or(Profile::Axpc);
    let ended = runtime.block_on(service(
        roots,
        lock,
        roots.config_directory(),
        profile,
        store.as_ref(),
        log,
    ));
    // the runtime is not waited for, so that a blocking task, which cannot be
    // cancelled, holds up neither the exit nor the release of the lock
    runtime.shutdown_background();
    ended
}

async fn service(
    roots: &Roots,
    lock: &InstanceLock,
    folder: &Path,
    profile: Profile,
    tokens: &dyn TokenStore,
    log: &AgentLog,
) -> Result<(), Failure> {
    // the open checks the channel's folder, which on macOS is the configuration's, so
    // it comes before the read, which can write there
    let channel = Channel::open(lock, roots).map_err(|error| {
        let code = match error {
            ChannelError::NameTaken(_) => EXIT_REFUSED,
            _ => EXIT_FAILED,
        };
        Failure::new(code, format!("the channel cannot be opened: {error}"))
    })?;
    let configured = config::read(folder, profile, tokens, REREAD_PAUSE, log);
    let run = Run {
        run_id: run_id(),
        core_version: crate::agent::PACKAGE_VERSION.to_string(),
        since: SystemTime::now(),
    };
    let (calls, requests) = mpsc::unbounded_channel();
    let (ending, ends) = watch::channel(None);
    let (run_id, core_version) = (run.run_id.clone(), run.core_version.clone());
    let hub = Hub::new(run, configured);
    let shared = Arc::new(Shared {
        calls,
        state: hub.state(),
        ending: ends,
        limits: Limits::default(),
        run_id,
        core_version,
    });
    let channel = channel.serve(shared);
    log.info(&format!(
        "The core is running. Its channel is {}.",
        channel.address()
    ));
    hub.run(requests).await;
    ending.send_replace(Some(STOPPED));
    channel.close(LAST_WORDS_WITHIN).await;
    log.info("The core has stopped.");
    Ok(())
}

/// sixteen hexadecimal digits that no earlier run of the core had.
fn run_id() -> String {
    // std seeds each `RandomState` from the system's randomness
    let random = RandomState::new().hash_one((SystemTime::now(), std::process::id()));
    format!("{random:016x}")
}

#[cfg(test)]
mod tests;
