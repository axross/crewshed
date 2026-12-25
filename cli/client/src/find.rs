//! finds the core of this user, and starts one where none runs. `docs/core/core-service.md`
//! describes the steps; the order in which they are taken is what keeps two clients
//! from starting two cores, and a client from saying "no core" while one is there.
//!
//! - no core is started where access is blocked, where a core does not answer, or
//!   where the current GUI's agent is.
//! - a sandbox is looked for before "no core" or "another user's core" is said.
//! - only the holder of the start lock starts a core.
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
    let pid = pid.or_else(|| lock::core_process(places));
    let named = pid.map_or_else(String::new, |pid| format!(" (process {pid})"));
    fault(
        ReasonCode::CoreSilent,
        format!("a core of this user is there{named} and does not answer"),
        "Try again, and if it goes on, end the core's process.",
    )
}

fn sandboxed(found: &Sandbox) -> Box<RpcError> {
    let message = match found {
        Sandbox::Unknown(why) => format!(
            "the check for a sandbox failed, so this command counts as inside one and \
             starts no core: {why}"
        ),
        _ => "this command runs inside a sandbox, which a core started from here would \
              stay in, and which can hide a core that runs"
            .to_string(),
    };
    fault(
        ReasonCode::Sandboxed,
        message,
        "Start the core outside the sandbox with `crewshed core start`.",
    )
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

    /// refuses to go on inside a sandbox, or where the check for one fails.
    async fn outside_a_sandbox(&self) -> Result<(), Box<RpcError>> {
        let found = match self.answers.sandbox() {
            Some(answer) => answer,
            None => tokio::task::spawn_blocking(sandbox::check)
                .await
                .unwrap_or_else(|error| Sandbox::Unknown(error.to_string())),
        };
        match found {
            Sandbox::Outside => Ok(()),
            found => Err(sandboxed(&found)),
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
                Seen::Refused(error) => return Err(error),
                Seen::Silent(pid) => return Err(core_silent(&self.places, pid)),
                Seen::Blocked(why) => {
                    self.outside_a_sandbox().await?;
                    return Err(self.access_denied(&why));
                }
                Seen::Foreign => {
                    self.outside_a_sandbox().await?;
                    return Err(other_user());
                }
                Seen::Held => {
                    self.outside_a_sandbox().await?;
                    if held_before {
                        return Err(other_user());
                    }
                    // a GUI that starts takes the lock before it opens its channel
                    held_before = true;
                    sleep(GUI_AGAIN).await;
                }
                Seen::Nothing => {
                    self.outside_a_sandbox().await?;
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
                self.outside_a_sandbox().await?;
                return Err(self.access_denied(&why));
            }
            Seen::Foreign => {
                self.outside_a_sandbox().await?;
                return Err(other_user());
            }
            Seen::Silent(_) | Seen::Busy | Seen::Held | Seen::Nothing => {
                self.outside_a_sandbox().await?;
            }
        }

        lock::prepare(&self.places).map_err(|error| self.access_denied(&error.to_string()))?;
        // held until this returns, so that one client alone starts a core
        let _starting = loop {
            match lock::try_take(&self.places, Lock::Start) {
                Ok(Some(held)) => break held,
                Ok(None) if Instant::now() < until => sleep(LOOK_AGAIN).await,
                Ok(None) => return self.without_a_core(None).await,
                Err(error) => return Err(self.access_denied(&error.to_string())),
            }
        };

        // another client can have started one while this waited for the lock
        let mut silent = None;
        let mut held_before = false;
        loop {
            match self.look(left(until)).await {
                Seen::Running(reached) => return Ok(reached),
                Seen::Gui => return Err(current_gui()),
                Seen::Refused(error) => return Err(error),
                Seen::Blocked(why) => return Err(self.access_denied(&why)),
                Seen::Foreign => return Err(other_user()),
                Seen::Nothing => break,
                Seen::Held => {
                    if held_before {
                        return Err(other_user());
                    }
                    held_before = true;
                    sleep(GUI_AGAIN).await;
                    continue;
                }
                Seen::Silent(pid) => silent = pid.or(silent),
                Seen::Busy => {}
            }
            if Instant::now() >= until {
                return self.without_a_core(silent).await;
            }
            sleep(LOOK_AGAIN).await;
        }
        if Instant::now() >= until {
            return self.without_a_core(silent).await;
        }

        let attempt = attempt::new_id();
        attempt::prepare(&self.places).map_err(start::failed)?;
        let request = Start {
            places: self.places.clone(),
            program: self.core.clone(),
            attempt: attempt.clone(),
            answers: self.answers.clone(),
            until: until.into_std(),
        };
        tokio::task::spawn_blocking(move || start::start(&request))
            .await
            .map_err(start::failed)??;

        loop {
            match self.look(left(until)).await {
                Seen::Running(mut reached) => {
                    reached.started = true;
                    return Ok(reached);
                }
                Seen::Gui => return Err(current_gui()),
                Seen::Refused(error) => return Err(error),
                Seen::Silent(pid) => silent = pid.or(silent),
                _ => {}
            }
            if let Some(reason) = attempt::take(&self.places, &attempt) {
                return self.refused(reason).await;
            }
            if Instant::now() >= until {
                return self.without_a_core(silent).await;
            }
            sleep(LOOK_AGAIN).await;
        }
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
