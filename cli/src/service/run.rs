//! the core's process: it looks for a sandbox and for administrator rights, takes
//! the lock of its user's core and then the machine's lock, checks that the token
//! store can be used, opens the channel, reads the configuration, and serves until a
//! client tells it to stop, or on a Mac the system does. where it refuses to start, it
//! leaves the reason for the client that started it.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crewshed_client::attempt;
use crewshed_client::error::{ErrorData, ReasonCode, RpcError, StoreFault, code};
use crewshed_client::find;
use crewshed_client::lock::{self, Held, Lock};
use crewshed_client::places::Places;
use crewshed_client::rights;
use crewshed_client::sandbox::{self, Sandbox};
use tokio::sync::{mpsc, watch};
#[cfg(windows)]
use winsafe::{self as w, co};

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
/// the core runs inside a sandbox, or cannot tell that it does not.
pub(super) const EXIT_SANDBOXED: u8 = 4;
/// the core has administrator rights, a core of this user is there, or the machine's
/// lock or the channel's name is another program's.
pub(super) const EXIT_REFUSED: u8 = 6;
/// the token store cannot be used.
pub(super) const EXIT_STORE: u8 = 12;

/// how long a lock is tried again, since a client that looks at one holds it for a
/// moment, and how often.
const LOCK_WITHIN: Duration = Duration::from_secs(1);
const LOCK_AGAIN: Duration = Duration::from_millis(10);

/// the stack of the thread that runs the core, so that the small one of a Windows
/// main thread does not bound what it does.
const STACK_BYTES: usize = 8 * 1024 * 1024;

/// how long the core gives what it said last to reach its clients.
const LAST_WORDS_WITHIN: Duration = Duration::from_secs(2);

/// why the core does not run, the exit code that says which kind it is, and what a
/// client that started it is told.
#[derive(Debug)]
pub(super) struct Failure {
    pub code: u8,
    pub message: String,
    reason: ReasonCode,
    pub next_step: String,
    store: Option<StoreFault>,
}

impl Failure {
    fn new(code: u8, reason: ReasonCode, message: impl Into<String>, next_step: &str) -> Self {
        Self {
            code,
            message: message.into(),
            reason,
            next_step: next_step.to_string(),
            store: None,
        }
    }

    /// a process with administrator rights, or one that cannot read its rights.
    fn rights(refusal: rights::Refusal) -> Self {
        let code = if refusal.reason == ReasonCode::CannotDropRights {
            EXIT_REFUSED
        } else {
            EXIT_FAILED
        };
        Self::new(code, refusal.reason, refusal.message, refusal.next_step)
    }

    /// a fault that no other reason names, of a core whose log is open.
    fn ended(message: impl Into<String>) -> Self {
        Self::new(
            EXIT_FAILED,
            ReasonCode::CoreEnded,
            message,
            "Read the core's log, then run `crewshed core start` again.",
        )
    }

    /// such a fault from before the log is open, or of opening it, so that the log has
    /// nothing of it.
    fn unlogged(message: impl Into<String>) -> Self {
        Self::new(
            EXIT_FAILED,
            ReasonCode::CoreEnded,
            message,
            "Correct what the message names, then run `crewshed core start` again.",
        )
    }

    fn reason(&self) -> RpcError {
        RpcError {
            code: code::SERVER_ERROR,
            message: self.message.clone(),
            data: ErrorData {
                next_step: Some(self.next_step.clone()),
                store: self.store.clone(),
                ..ErrorData::new(self.reason)
            },
        }
    }
}

/// what the arguments give the core.
#[derive(Default)]
pub(super) struct Options {
    /// the identifier of the attempt that started it, under which it leaves the reason
    /// when it refuses.
    pub attempt: Option<String>,
    /// what a test gives it in place of the host's own; a release build is given
    /// nothing.
    #[cfg(debug_assertions)]
    pub test: super::testing_options::Test,
}

impl Options {
    fn test_root(&self) -> Option<&Path> {
        #[cfg(debug_assertions)]
        {
            self.test.root.as_deref()
        }
        #[cfg(not(debug_assertions))]
        {
            None
        }
    }

    /// the answer that stands in for the system's on administrator rights.
    fn elevated(&self) -> Option<bool> {
        #[cfg(debug_assertions)]
        {
            self.test.elevated
        }
        #[cfg(not(debug_assertions))]
        {
            None
        }
    }

    /// the stand-in for the platform's token store.
    fn store(&self) -> Option<Arc<dyn TokenStore>> {
        #[cfg(debug_assertions)]
        {
            self.test.store.clone()
        }
        #[cfg(not(debug_assertions))]
        {
            None
        }
    }

    fn sandbox(&self) -> Sandbox {
        #[cfg(debug_assertions)]
        if let Some(answer) = &self.test.sandbox {
            return answer.clone();
        }
        sandbox::check()
    }

    fn version(&self) -> String {
        #[cfg(debug_assertions)]
        if let Some(version) = &self.test.version {
            return version.clone();
        }
        crate::agent::PACKAGE_VERSION.to_string()
    }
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
    match on_core_stack(|| resident(&options)) {
        Ok(Ok(ended)) => ended,
        Ok(Err(_)) => Err(Failure::ended("the core ran into a fault")),
        Err(error) => Err(Failure::unlogged(format!(
            "the core's thread cannot start: {error}"
        ))),
    }
}

/// the places that clients look for this core at, and the roots of the same folders.
fn folders(test_root: Option<&Path>) -> Result<(Places, Roots), Failure> {
    #[cfg(debug_assertions)]
    if let Some(root) = test_root {
        return Ok((Places::for_tests(root), Roots::for_tests(root)));
    }
    #[cfg(not(debug_assertions))]
    let _ = test_root;
    let places = Places::of_this_host().map_err(|error| Failure::unlogged(error.to_string()))?;
    #[cfg(any(target_os = "macos", windows))]
    let roots = Roots::in_folders(places.folder(), places.log_directory());
    // there are no places to begin with on another system
    #[cfg(not(any(target_os = "macos", windows)))]
    let roots = Roots::of_this_host().map_err(|error| Failure::unlogged(error.to_string()))?;
    Ok((places, roots))
}

/// runs the core, and leaves the reason where a client waits for one.
fn resident(options: &Options) -> Result<(), Failure> {
    let (places, roots) = folders(options.test_root())?;
    let ended = locked(&roots, &places, options);
    if let (Err(failure), Some(attempt)) = (&ended, &options.attempt) {
        // without the reason, the client says that the core ended and where its log is
        let _ = attempt::leave(&places, attempt, &failure.reason());
    }
    ended
}

/// takes `take` until it gives something or [`LOCK_WITHIN`] is over.
fn tried_again<T, E>(mut take: impl FnMut() -> Result<Option<T>, E>) -> Result<Option<T>, E> {
    let until = Instant::now() + LOCK_WITHIN;
    loop {
        let taken = take()?;
        if taken.is_some() || Instant::now() >= until {
            return Ok(taken);
        }
        std::thread::sleep(LOCK_AGAIN);
    }
}

/// the lock that says "a core of this user".
fn user_lock(places: &Places) -> Result<Held, Failure> {
    // on Unix the lock is in the folder of the channel, which must be this user's alone
    lock::prepare(places)
        .map_err(|error| Failure::unlogged(format!("the channel cannot be opened: {error}")))?;
    tried_again(|| lock::try_take(places, Lock::Core))
        .map_err(|error| Failure::unlogged(format!("the core's lock cannot be taken: {error}")))?
        .ok_or_else(|| {
            Failure::new(
                EXIT_REFUSED,
                ReasonCode::CoreSilent,
                "the lock of this user's core is taken, so this one does not start",
                find::TRY_AGAIN_OR_END_THE_CORE,
            )
        })
}

fn machine_lock(roots: &Roots) -> Result<InstanceLock, Failure> {
    tried_again(|| match InstanceLock::acquire(roots) {
        Ok(held) => Ok(Some(held)),
        Err(LockError::Held) => Ok(None),
        Err(other) => Err(other),
    })
    .map_err(|error| Failure::unlogged(error.to_string()))?
    .ok_or_else(|| {
        Failure::new(
            EXIT_REFUSED,
            ReasonCode::OtherUser,
            "the computer's lock is taken by another process, so the core does not start",
            find::END_THE_LOCKS_HOLDER,
        )
    })
}

/// the checks of a start that the locks are part of, and then the service.
fn locked(roots: &Roots, places: &Places, options: &Options) -> Result<(), Failure> {
    let found = options.sandbox();
    if found != Sandbox::Outside {
        let why = match found {
            Sandbox::Unknown(why) => format!("the check for a sandbox failed: {why}"),
            _ => "it runs inside a sandbox, whose limits it would keep".to_string(),
        };
        return Err(Failure::new(
            EXIT_SANDBOXED,
            ReasonCode::Sandboxed,
            format!("the core does not start: {why}"),
            find::START_OUTSIDE_THE_SANDBOX,
        ));
    }
    // the client's start refuses these rights too; this is for a core that something
    // else started
    rights::refuse_administrator(options.elevated()).map_err(Failure::rights)?;
    #[cfg(debug_assertions)]
    options.test.gate_locks();
    // declared first, so that it is released last: while it is held, a client knows
    // that a core of this user is there
    let _core = user_lock(places)?;
    let lock = machine_lock(roots)?;
    #[cfg(debug_assertions)]
    options.test.crash();
    let log = AgentLog::open(roots.log_directory(), AgentLog::default_max_bytes())
        .map(Rc::new)
        .map_err(|error| Failure::unlogged(error.to_string()))?;
    hide_panic_messages();
    #[cfg(windows)]
    normal_priority(&log);
    serve(roots, &lock, options, &log).inspect_err(|failure| {
        log.warn(&format!(
            "The core does not run: {}.",
            failure.message.trim_end_matches('.')
        ));
    })
}

/// a process that a program of low priority started would keep that priority, and its
/// runners with it, so the core takes the normal one, whatever started it.
#[cfg(windows)]
fn normal_priority(log: &AgentLog) {
    let own = w::HPROCESS::GetCurrentProcess();
    if let Err(error) = own.SetPriorityClass(co::PRIORITY_CLASS::NORMAL) {
        log.warn(&format!(
            "The core keeps the priority that it was started with: {error}."
        ));
    }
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
    Failure {
        store: Some(StoreFault {
            kind: error.kind().word().to_string(),
            code: error.code(),
        }),
        ..Failure::new(
            EXIT_STORE,
            ReasonCode::StoreFailed,
            format!("the token store cannot be used: {}", error.describe()),
            fix,
        )
    }
}

/// the checks of a start and then the service, holding the locks.
fn serve(
    roots: &Roots,
    lock: &InstanceLock,
    options: &Options,
    log: &Rc<AgentLog>,
) -> Result<(), Failure> {
    let store = match options.store() {
        Some(store) => {
            #[cfg(all(debug_assertions, target_os = "macos"))]
            if let Some(service) = &options.test.keychain {
                Arc::new(store::keychain(service).map_err(|error| unusable(&error))?)
                    as Arc<dyn TokenStore>
            } else {
                store
            }
            #[cfg(not(all(debug_assertions, target_os = "macos")))]
            store
        }
        None => store::platform_store().map_err(|error| unusable(&error))?,
    };
    store::check(store.as_ref(), REREAD_PAUSE).map_err(|error| unusable(&error))?;
    #[cfg(debug_assertions)]
    options.test.report(log);
    #[cfg(debug_assertions)]
    options.test.gate_channel();
    let runtime = single_threaded_runtime()
        .map_err(|error| Failure::ended(format!("the async runtime cannot start: {error}")))?;
    // a host that is neither runs the core only in the tests
    let profile = Profile::of_this_machine().unwrap_or(Profile::Axpc);
    let ended = runtime.block_on(service(
        roots,
        lock,
        roots.config_directory(),
        profile,
        store,
        options,
        log,
    ));
    // the runtime is not waited for, so that a blocking task, which cannot be
    // cancelled, holds up neither the exit nor the release of the lock
    runtime.shutdown_background();
    #[cfg(debug_assertions)]
    options.test.linger();
    ended
}

async fn service(
    roots: &Roots,
    lock: &InstanceLock,
    folder: &Path,
    profile: Profile,
    tokens: Arc<dyn TokenStore>,
    options: &Options,
    log: &Rc<AgentLog>,
) -> Result<(), Failure> {
    // taken before the channel is there, so that a signal of the system that comes
    // once a client can reach the core stops it cleanly
    let system = system_ends().map_err(|error| {
        Failure::ended(format!("the system's signals cannot be taken: {error}"))
    })?;
    // the open checks the channel's folder, which on macOS is the configuration's, so
    // it comes before the read, which can write there
    let channel = Channel::open(lock, roots).map_err(|error| {
        let message = format!("the channel cannot be opened: {error}");
        match error {
            // another process holds the channel's name, which on Windows any account
            // can take
            ChannelError::NameTaken(_) => Failure::new(
                EXIT_REFUSED,
                ReasonCode::OtherUser,
                message,
                "End the program that holds the channel's name, which can be another \
                 user's, or restart the computer.",
            ),
            _ => Failure::ended(message),
        }
    })?;
    // a core that hangs: its channel is there, and nothing takes a connection
    #[cfg(debug_assertions)]
    if options.test.silent() {
        let _channel = channel;
        system.asked().await;
        return Ok(());
    }
    let configured = config::read(folder, profile, tokens.as_ref(), REREAD_PAUSE, &**log);
    let run = Run {
        run_id: run_id(),
        core_version: options.version(),
        since: SystemTime::now(),
    };
    let (calls, requests) = mpsc::unbounded_channel();
    let (ending, ends) = watch::channel(None);
    let (run_id, core_version) = (run.run_id.clone(), run.core_version.clone());
    let mut hub = Hub::new(run, configured);
    hub.log = Some(log.active_path());
    if options.test_root().is_none() {
        hub.enable_github();
    }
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
    let service = super::runners::Service {
        hub,
        calls: requests,
        store: tokens,
        profile,
        roots,
        log: log.clone(),
        test_root: options.test_root(),
    };
    service
        .run(async {
            system.asked().await;
            log.info("The system asks the core to end.");
        })
        .await
        .map_err(Failure::ended)?;
    ending.send_replace(Some(STOPPED));
    channel.close(LAST_WORDS_WITHIN).await;
    log.info("The core has stopped.");
    Ok(())
}

/// the system's ways to end a core: the signal of `launchctl bootout`, of a sign-out
/// and of a shutdown on a Mac, and those of a terminal for a core run by hand.
#[cfg(unix)]
struct SystemEnds {
    terminate: tokio::signal::unix::Signal,
    interrupt: tokio::signal::unix::Signal,
    hangup: tokio::signal::unix::Signal,
}

#[cfg(unix)]
fn system_ends() -> std::io::Result<SystemEnds> {
    use tokio::signal::unix::{SignalKind, signal};
    Ok(SystemEnds {
        terminate: signal(SignalKind::terminate())?,
        interrupt: signal(SignalKind::interrupt())?,
        hangup: signal(SignalKind::hangup())?,
    })
}

#[cfg(unix)]
impl SystemEnds {
    async fn asked(mut self) {
        tokio::select! {
            _ = self.terminate.recv() => {}
            _ = self.interrupt.recv() => {}
            _ = self.hangup.recv() => {}
        }
    }
}

/// Windows tells only a program with a window that the session ends, and the core has
/// none, so there it ends as in a crash.
#[cfg(windows)]
struct SystemEnds;

#[cfg(windows)]
fn system_ends() -> std::io::Result<SystemEnds> {
    Ok(SystemEnds)
}

#[cfg(windows)]
impl SystemEnds {
    async fn asked(self) {
        std::future::pending::<()>().await;
    }
}

/// sixteen hexadecimal digits that no earlier run of the core had.
fn run_id() -> String {
    // std seeds each `RandomState` from the system's randomness
    let random = RandomState::new().hash_one((SystemTime::now(), std::process::id()));
    format!("{random:016x}")
}

#[cfg(test)]
mod tests;
