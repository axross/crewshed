//! finds the core of this user, and starts one where none runs. `docs/core/core-service.md`
//! describes the steps; the order in which they are taken is what keeps two clients
//! from starting two cores, and a client from saying "no core" while one is there.
//!
//! - no core is started where access is blocked, where a core does not answer, or
//!   where the current GUI's agent is.
//! - a sandbox is looked for before "no core" or "another user's core" is said.
//! - only the holder of the start lock starts a core.
//! - a start waits out a core that stops, and one that another start's core lost the
//!   lock of this user's core to.
//! - when a start gives no core, the locks tell what is there.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep};

use crate::attempt;
use crate::connection::{self, ConnectError, Connection, HELLO_WITHIN};
use crate::envelope::Notification;
use crate::error::{Reason, ReasonCode, RpcError};
use crate::lock::{self, Lock};
use crate::params::ClientInfo;
use crate::places::Places;
use crate::sandbox::{self, Sandbox};
use crate::start::{self, Start};

/// the most that a start waits, from the first look to the core's answer. a second is
/// left of 20, so that a start that fails is reported within them.
pub const START_WITHIN: Duration = Duration::from_secs(19);

/// how long a client waits before it looks again.
const LOOK_AGAIN: Duration = Duration::from_millis(100);

/// how long the agent of a GUI that holds the machine's lock and serves no channel yet
/// is given to open it.
const GUI_AGAIN: Duration = Duration::from_millis(500);

/// the answers that stand in for the system's in the tests, since a test cannot cause
/// them; a release build has none to give.
#[derive(Debug, Clone, Default)]
pub struct Answers {
    /// of this process's own sandbox check.
    #[cfg(debug_assertions)]
    pub sandbox: Option<Sandbox>,
    /// whether a user is signed in at the Mac's screen.
    #[cfg(debug_assertions)]
    pub signed_in: Option<bool>,
    /// whether this process has administrator rights on Windows.
    #[cfg(debug_assertions)]
    pub elevated: Option<bool>,
    /// keeps a start on Windows in the caller's job, for a test that runs in a job
    /// that lets nothing leave.
    #[cfg(debug_assertions)]
    pub stay_in_job: bool,
    /// further arguments for a core that this process starts.
    #[cfg(debug_assertions)]
    pub core_args: Vec<OsString>,
}

impl Answers {
    fn sandbox(&self) -> Option<Sandbox> {
        #[cfg(debug_assertions)]
        {
            self.sandbox.clone()
        }
        #[cfg(not(debug_assertions))]
        {
            None
        }
    }

    #[cfg_attr(not(target_os = "macos"), expect(dead_code, reason = "a Mac's alone"))]
    pub(crate) fn signed_in(&self) -> Option<bool> {
        #[cfg(debug_assertions)]
        {
            self.signed_in
        }
        #[cfg(not(debug_assertions))]
        {
            None
        }
    }

    #[cfg_attr(not(windows), expect(dead_code, reason = "Windows's alone"))]
    pub(crate) fn elevated(&self) -> Option<bool> {
        #[cfg(debug_assertions)]
        {
            self.elevated
        }
        #[cfg(not(debug_assertions))]
        {
            None
        }
    }

    pub(crate) fn stays_in_job(&self) -> bool {
        #[cfg(debug_assertions)]
        {
            self.stay_in_job
        }
        #[cfg(not(debug_assertions))]
        {
            false
        }
    }

    #[cfg_attr(
        all(unix, not(target_os = "macos"), not(debug_assertions)),
        expect(dead_code, reason = "no supported host starts a core there")
    )]
    pub(crate) fn core_args(&self) -> &[OsString] {
        #[cfg(debug_assertions)]
        {
            &self.core_args
        }
        #[cfg(not(debug_assertions))]
        {
            &[]
        }
    }
}

/// who looks, and where.
#[derive(Debug, Clone)]
pub struct Finder {
    pub places: Places,
    pub client: ClientInfo,
    /// the core's executable, which a start runs.
    pub core: PathBuf,
    pub answers: Answers,
}

/// a core that answers.
#[derive(Debug)]
pub struct Reached {
    pub connection: Connection,
    pub notifications: mpsc::UnboundedReceiver<Notification>,
    /// whether this client started it.
    pub started: bool,
}

/// what one look found.
enum Seen {
    Running(Reached),
    Gui,
    Refused(Box<RpcError>),
    /// a core that takes no more requests, since it is stopping.
    Stopping(Box<RpcError>),
    /// the pipe of the channel is another user's process.
    Foreign,
    /// a channel that takes the connection and gives no answer, with the process that
    /// serves it where the system tells it.
    Silent(Option<u32>),
    Blocked(String),
    /// a core of this user holds its lock and takes no connection now: it starts, or
    /// it ends.
    Busy,
    /// only the machine's lock is taken.
    Held,
    Nothing,
}

fn fault(reason: ReasonCode, message: impl Into<String>, next_step: &str) -> Box<RpcError> {
    Box::new(RpcError::of(reason, message, next_step))
}

fn current_gui() -> Box<RpcError> {
    fault(
        ReasonCode::CurrentGui,
        "the Crewshed app runs, and its agent takes the core's place",
        "Quit the Crewshed app.",
    )
}

fn other_user() -> Box<RpcError> {
    fault(
        ReasonCode::OtherUser,
        "the computer's lock is taken, and not by a core of this user",
        "End the program that holds it first: another user's core, or another Crewshed program.",
    )
}

/// names the process that serves the channel, as the system told it, or else the one
/// that is known to hold the core's lock.
fn core_silent(places: &Places, pid: Option<u32>) -> Box<RpcError> {
    const TRY_AGAIN: &str = "Try again, and if it goes on, end the core's process.";
    let pid = pid.or_else(|| lock::core_process(places));
    let (message, next_step) = match pid {
        Some(pid) => (
            format!("a core of this user is there (process {pid}) and does not answer"),
            TRY_AGAIN,
        ),
        // any account can take a pipe's name on Windows, and no core says that it
        // holds this one
        None if cfg!(windows) => (
            "the lock of this user's core is taken and no core answers: a core of this \
             user holds it and does not answer, or another program took its name"
                .to_string(),
            "Try again, and if it goes on, end the core's process, or restart the \
             computer to end a program that took the name.",
        ),
        None => (
            "a core of this user is there and does not answer".to_string(),
            TRY_AGAIN,
        ),
    };
    fault(ReasonCode::CoreSilent, message, next_step)
}

/// no start got its turn: the lock that one command at a time holds to start a core
/// stayed taken, and no core is there yet.
fn start_lock_kept() -> Box<RpcError> {
    let message = if cfg!(windows) {
        "the lock that one command at a time holds to start a core stays taken: another \
         command is still starting it, or another program took the lock's name"
    } else {
        "another command is still starting the core"
    };
    fault(ReasonCode::Busy, message, "Try again in a moment.")
}

/// what a command wanted to do where a sandbox stops it.
#[derive(Debug, Clone, Copy)]
enum Wanted {
    Start,
    /// to look for the core, as a status or a stop does.
    Look,
}

impl Finder {
    fn access_denied(&self, why: &str) -> Box<RpcError> {
        fault(
            ReasonCode::AccessDenied,
            format!(
                "this command cannot reach the core's channel, so it cannot tell whether \
                 a core runs: {why}"
            ),
            &format!(
                "Allow this command to use {}.",
                self.places.channel_address()
            ),
        )
    }

    fn sandboxed(&self, found: &Sandbox, wanted: Wanted) -> Box<RpcError> {
        let mut message = match found {
            Sandbox::Unknown(why) => format!(
                "the check for a sandbox failed, so this command counts as inside one and \
                 cannot tell whether a core runs: {why}"
            ),
            _ => "this command runs inside a sandbox, which can hide a core that runs, so \
                  it cannot tell whether one does"
                .to_string(),
        };
        let next_step = match wanted {
            Wanted::Start => {
                message.push_str(
                    "; it starts none, since a core started from here would stay in the \
                     sandbox",
                );
                "Start the core outside the sandbox with `crewshed core start`.".to_string()
            }
            Wanted::Look => format!(
                "Run this command outside the sandbox, or allow it to connect to the \
                 core's channel, {}.",
                self.places.channel_address()
            ),
        };
        fault(ReasonCode::Sandboxed, message, &next_step)
    }

    /// refuses to go on inside a sandbox, or where the check for one fails.
    async fn outside_a_sandbox(&self, wanted: Wanted) -> Result<(), Box<RpcError>> {
        let found = match self.answers.sandbox() {
            Some(answer) => answer,
            None => tokio::task::spawn_blocking(sandbox::check)
                .await
                .unwrap_or_else(|error| Sandbox::Unknown(error.to_string())),
        };
        match found {
            Sandbox::Outside => Ok(()),
            found => Err(self.sandboxed(&found, wanted)),
        }
    }

    /// what the locks say: whether a core of this user is there, and whether the
    /// machine's lock is taken.
    fn locks(&self) -> std::io::Result<(bool, bool)> {
        Ok((
            lock::is_held(&self.places, Lock::Core)?,
            lock::machine_is_held(&self.places)?,
        ))
    }

    /// connects once, for no longer than `within`, and looks at the locks where no
    /// core answers.
    async fn look(&self, within: Duration) -> Seen {
        let connected = connection::connect_within(&self.places, self.client.clone(), within).await;
        let pid = match connected {
            Ok((connection, notifications)) => {
                return Seen::Running(Reached {
                    connection,
                    notifications,
                    started: false,
                });
            }
            Err(ConnectError::CurrentGui) => return Seen::Gui,
            Err(ConnectError::Refused(error))
                if error.data.reason == Reason::Known(ReasonCode::CoreStopping) =>
            {
                return Seen::Stopping(error);
            }
            Err(ConnectError::Refused(error)) => return Seen::Refused(error),
            Err(ConnectError::ServerNotThisUser) => return Seen::Foreign,
            Err(ConnectError::Failed(why)) => return Seen::Blocked(why),
            Err(ConnectError::NotAnswering { pid }) => Some(pid),
            // a core that ends can close a connection without a word, and a full
            // queue of connections reads as no core, so the locks decide
            Err(ConnectError::NoCore | ConnectError::NotProtocol) => None,
        };
        match (self.locks(), pid) {
            (Err(error), _) => Seen::Blocked(error.to_string()),
            (Ok((true, _)), Some(pid)) => Seen::Silent(pid),
            (Ok((true, _)), None) => Seen::Busy,
            (Ok((false, true)), _) => Seen::Held,
            (Ok((false, false)), Some(pid)) => Seen::Silent(pid),
            (Ok((false, false)), None) => Seen::Nothing,
        }
    }

    /// the core that runs, or `None` where none does. it starts none.
    ///
    /// # Errors
    ///
    /// why it cannot be said whether a core runs, or why the one there cannot be used.
    pub async fn find(&self) -> Result<Option<Reached>, Box<RpcError>> {
        let until = Instant::now() + HELLO_WITHIN;
        let mut held_before = false;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.look(left).await {
                Seen::Running(reached) => return Ok(Some(reached)),
                Seen::Gui => return Err(current_gui()),
                Seen::Refused(error) | Seen::Stopping(error) => return Err(error),
                Seen::Silent(pid) => return Err(core_silent(&self.places, pid)),
                Seen::Blocked(why) => {
                    self.outside_a_sandbox(Wanted::Look).await?;
                    return Err(self.access_denied(&why));
                }
                Seen::Foreign => {
                    self.outside_a_sandbox(Wanted::Look).await?;
                    return Err(other_user());
                }
                Seen::Held => {
                    self.outside_a_sandbox(Wanted::Look).await?;
                    if held_before {
                        return Err(other_user());
                    }
                    // a GUI that starts takes the lock before it opens its channel
                    held_before = true;
                    sleep(GUI_AGAIN).await;
                }
                Seen::Nothing => {
                    self.outside_a_sandbox(Wanted::Look).await?;
                    return Ok(None);
                }
                Seen::Busy => {
                    if Instant::now() >= until {
                        return Err(core_silent(&self.places, None));
                    }
                    sleep(LOOK_AGAIN).await;
                }
            }
        }
    }

    /// the core that runs, or else one that this starts, within [`START_WITHIN`].
    ///
    /// # Errors
    ///
    /// why none is started, or why the one that was started does not answer.
    pub async fn start(&self) -> Result<Reached, Box<RpcError>> {
        let until = Instant::now() + START_WITHIN;
        let left = |until: Instant| until.saturating_duration_since(Instant::now());

        match self.look(left(until).min(HELLO_WITHIN)).await {
            Seen::Running(reached) => return Ok(reached),
            Seen::Gui => return Err(current_gui()),
            Seen::Refused(error) => return Err(error),
            Seen::Blocked(why) => {
                self.outside_a_sandbox(Wanted::Start).await?;
                return Err(self.access_denied(&why));
            }
            Seen::Foreign => {
                self.outside_a_sandbox(Wanted::Start).await?;
                return Err(other_user());
            }
            Seen::Stopping(_) | Seen::Silent(_) | Seen::Busy | Seen::Held | Seen::Nothing => {
                self.outside_a_sandbox(Wanted::Start).await?;
            }
        }

        lock::prepare(&self.places).map_err(|error| self.access_denied(&error.to_string()))?;
        // held until this returns, so that one client alone starts a core
        let _starting = loop {
            match lock::try_take(&self.places, Lock::Start) {
                Ok(Some(held)) => break held,
                Ok(None) if Instant::now() < until => sleep(LOOK_AGAIN).await,
                Ok(None) => {
                    return match self.locks() {
                        Ok((false, false)) => Err(start_lock_kept()),
                        _ => self.without_a_core(None).await,
                    };
                }
                Err(error) => return Err(self.access_denied(&error.to_string())),
            }
        };

        // the attempt whose core is waited for; none while this has started no core,
        // and another client can have started one while this waited for the lock
        let mut attempt: Option<String> = None;
        let mut silent = None;
        let mut stopping = None;
        let mut held_before = false;
        loop {
            let seen = self.look(left(until)).await;
            // the core that stops has ended once its lock is free. until then it closes
            // its channel, and can be too late for a look with little time left
            if matches!(seen, Seen::Nothing | Seen::Held) {
                stopping = None;
            }
            match seen {
                Seen::Running(mut reached) => {
                    reached.started = attempt.is_some();
                    return Ok(reached);
                }
                Seen::Gui => return Err(current_gui()),
                Seen::Refused(error) => return Err(error),
                Seen::Stopping(error) => stopping = Some(error),
                Seen::Silent(pid) => silent = pid.or(silent),
                Seen::Blocked(why) if attempt.is_none() => return Err(self.access_denied(&why)),
                Seen::Foreign if attempt.is_none() => return Err(other_user()),
                Seen::Held if attempt.is_none() => {
                    if held_before {
                        return Err(other_user());
                    }
                    held_before = true;
                    sleep(GUI_AGAIN).await;
                    continue;
                }
                Seen::Nothing if attempt.is_none() && Instant::now() < until => {
                    attempt = Some(self.launch(until).await?);
                    continue;
                }
                _ => {}
            }
            let left_by_it = attempt
                .as_deref()
                .and_then(|id| attempt::take(&self.places, id));
            if let Some(reason) = left_by_it {
                if reason.data.reason != Reason::Known(ReasonCode::CoreSilent) {
                    return self.refused(reason).await;
                }
                // it lost the lock of this user's core to one that still starts or
                // ends, which is waited for, and replaced if it goes away
                attempt = None;
            }
            if Instant::now() >= until {
                if let Some(stopping) = stopping {
                    return Err(stopping);
                }
                if attempt.is_none() && matches!(self.locks(), Ok((false, false))) {
                    return Err(start::failed("no time was left to start one"));
                }
                return self.without_a_core(silent).await;
            }
            sleep(LOOK_AGAIN).await;
        }
    }

    /// starts a core by the system's route, and gives the identifier of the attempt.
    async fn launch(&self, until: Instant) -> Result<String, Box<RpcError>> {
        let attempt = attempt::new_id();
        attempt::prepare(&self.places).map_err(start::failed)?;
        let request = Start {
            places: self.places.clone(),
            program: self.core.clone(),
            attempt: attempt.clone(),
            answers: self.answers.clone(),
            until: until.into_std(),
        };
        let routed = tokio::task::spawn_blocking(move || start::start(&request))
            .await
            .map_err(start::failed)?;
        match routed {
            Ok(()) => Ok(attempt),
            Err(failure) => Err(self.route_failed(&attempt, failure)),
        }
    }

    /// what a route that failed is reported as: a step of it that could not go on
    /// leaves why under the attempt, which says more than how that step ended.
    fn route_failed(&self, attempt: &str, failure: Box<RpcError>) -> Box<RpcError> {
        attempt::take(&self.places, attempt).map_or(failure, Box::new)
    }

    /// what the reason that this attempt's core left means to the caller.
    async fn refused(&self, reason: RpcError) -> Result<Reached, Box<RpcError>> {
        if reason.data.reason != Reason::Known(ReasonCode::OtherUser) {
            return Err(Box::new(reason));
        }
        // the holder of the machine's lock can be a GUI that was still starting
        sleep(GUI_AGAIN).await;
        match self.look(GUI_AGAIN).await {
            Seen::Running(reached) => Ok(reached),
            Seen::Gui => Err(current_gui()),
            _ => Err(Box::new(reason)),
        }
    }

    /// no core answered in time, and the locks tell what is there.
    async fn without_a_core(&self, silent: Option<u32>) -> Result<Reached, Box<RpcError>> {
        match self.locks() {
            Err(error) => Err(self.access_denied(&error.to_string())),
            Ok((true, _)) => Err(core_silent(&self.places, silent)),
            Ok((false, true)) => match self.look(GUI_AGAIN).await {
                Seen::Running(reached) => Ok(reached),
                Seen::Gui => Err(current_gui()),
                _ => Err(other_user()),
            },
            Ok((false, false)) => Err(fault(
                ReasonCode::CoreEnded,
                format!(
                    "the core ended while it started; its log is in {}",
                    self.places.log_directory().display()
                ),
                "Read the core's log, then run `crewshed core start` again.",
            )),
        }
    }
}

#[cfg(test)]
#[cfg(all(unix, debug_assertions))]
mod tests {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    use super::*;

    /// a finder at a test root of its own, told that it is outside a sandbox.
    fn finder(name: &str) -> (Finder, PathBuf) {
        let root = std::env::temp_dir().join(format!("cs-find-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let places = Places::for_tests(&root);
        lock::prepare(&places).unwrap();
        let finder = Finder {
            places,
            client: ClientInfo {
                kind: "command_line".to_string(),
                name: "test".to_string(),
                version: "0".to_string(),
            },
            core: root.join("no-core"),
            answers: Answers {
                sandbox: Some(Sandbox::Outside),
                ..Answers::default()
            },
        };
        (finder, root)
    }

    /// starts where no core can come to answer, and gives the reason. the clock is
    /// tokio's paused one, so the time is that of the waits alone, however slow the
    /// computer is.
    async fn reported(finder: &Finder) -> Reason {
        let began = Instant::now();
        let error = finder.start().await.unwrap_err();
        let took = began.elapsed();
        assert!(took <= Duration::from_secs(20), "{took:?}");
        error.data.reason
    }

    #[tokio::test(start_paused = true)]
    async fn a_start_that_fails_is_reported_within_20_seconds() {
        // a core that hangs, with its channel and without, and another command that
        // does not end its start
        let (silent, root) = finder("silent");
        let core = lock::try_take(&silent.places, Lock::Core).unwrap().unwrap();
        let listener = std::os::unix::net::UnixListener::bind(silent.places.socket_path()).unwrap();
        assert_eq!(reported(&silent).await, ReasonCode::CoreSilent.into());
        drop(listener);
        std::fs::remove_file(silent.places.socket_path()).unwrap();
        assert_eq!(reported(&silent).await, ReasonCode::CoreSilent.into());
        drop(core);
        let starting = lock::try_take(&silent.places, Lock::Start)
            .unwrap()
            .unwrap();
        assert_eq!(reported(&silent).await, ReasonCode::Busy.into());
        drop(starting);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_core_that_is_still_stopping_at_the_end_is_said_to_be_stopping() {
        let (finder, root) = finder("stopping");
        let _core = lock::try_take(&finder.places, Lock::Core).unwrap().unwrap();
        let listener = UnixListener::bind(finder.places.socket_path()).unwrap();
        let serving = tokio::spawn(async move {
            let refusal = RpcError::of(ReasonCode::CoreStopping, "the core is stopping", "Wait.");
            let answer = serde_json::json!({"jsonrpc": "2.0", "id": null, "error": refusal});
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let mut stream = BufReader::new(stream);
                let mut hello = String::new();
                let _ = stream.read_line(&mut hello).await;
                let _ = stream
                    .get_mut()
                    .write_all(format!("{answer}\n").as_bytes())
                    .await;
            }
        });
        assert_eq!(reported(&finder).await, ReasonCode::CoreStopping.into());
        serving.abort();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_reason_that_a_step_of_the_route_left_is_the_one_reported() {
        let (finder, root) = finder("route");
        attempt::prepare(&finder.places).unwrap();
        let ran = start::failed("the first step ended with code 1");
        let id = attempt::new_id();
        assert_eq!(finder.route_failed(&id, ran.clone()), ran);
        let left = RpcError::of(ReasonCode::OperationFailed, "why", "Try again.");
        attempt::leave(&finder.places, &id, &left).unwrap();
        assert_eq!(*finder.route_failed(&id, ran), left);
        std::fs::remove_dir_all(root).unwrap();
    }
}
