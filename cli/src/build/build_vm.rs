//! the life of a build VM that becomes a golden VM, whatever its OS: deleting the
//! build VMs an earlier build left, booting the build VM under the launcher,
//! running guest calls under the stop signal, shutting it down, committing it by
//! renaming it, deleting it when the build does not commit, and how a failure or a
//! stop ends the retirement of the old golden VMs after a commit.

use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use crate::golden::steps::GuestCall;
use crate::instance::marshal::{MarshalLock, Remedy};
use crate::macos::prerequisites::{
    Cause, Check, Refusal, VERSION_BUDGET, check_softnet, check_softnet_with, check_tart,
};
use crate::macos::softnet::OwnerMode;
use crate::runtime::clock::SystemClock;
use crate::runtime::log::Log;
use crate::runtime::scrub::scrub_error_text;
use crate::runtime::tart::boot::{BUILD_VM, BootEnd, boot_failure_text, wait_for_agent};
use crate::runtime::tart::list::{VmEntry, VmSource};
use crate::runtime::tart::teardown::{Stop, tear_down};
use crate::runtime::tart::{Captured, HeldVm, TartClient, TartError, VmLauncher};

use super::account::{Failure, FailureCause, ImageEnd, ImageOutcome, Tracker, cut_tool_text};
use super::golden::GoldenTimings;

/// how much of the client's error a failed rename's verdict carries, which leaves
/// the verdicts of two golden VMs within what the agent keeps of a build's error.
const RENAME_ERROR_CHARS: usize = 100;

/// why a step ended the build.
pub(super) enum Abort {
    /// a prerequisite is not met; nothing was changed.
    Refused(Failure),
    Stopped,
    Failed(Failure),
    /// a stop was asked for by the time the rename failed, and it had not taken
    /// effect.
    Interrupted(String),
    /// the rename failed with no stop asked, and yet the golden name exists.
    Replaced {
        failure: Failure,
        golden: String,
    },
    /// the rename did not succeed and a listing could not say whether it took effect.
    CommitUnknown {
        failure: Failure,
        stopped: bool,
    },
}

impl From<String> for Abort {
    fn from(reason: String) -> Self {
        Self::Failed(reason.into())
    }
}

impl Abort {
    /// how the image ended, with the build's refusal or failure naming the VM it
    /// builds as `vm`, such as "the golden VM".
    pub(super) fn end(self, vm: &str) -> ImageEnd {
        let failed = |reason: &str| format!("{vm} build failed ({reason}), so {vm} is unchanged");
        match self {
            Self::Refused(failure) => ImageEnd::Failed(failure),
            Self::Stopped => ImageEnd::Cancelled(format!(
                "the build was stopped before {vm} was complete, so {vm} is unchanged"
            )),
            Self::Failed(failure) => ImageEnd::Failed(Failure {
                message: failed(&failure.message),
                ..failure
            }),
            Self::Interrupted(reason) => ImageEnd::Cancelled(failed(&reason)),
            // the verdict comes first, so a cut of the joined text keeps it
            Self::Replaced { failure, golden } => ImageEnd::Failed(Failure {
                message: format!(
                    "{vm} was replaced: {golden} exists, though the build failed ({})",
                    failure.message
                ),
                ..failure
            }),
            Self::CommitUnknown {
                failure,
                stopped: true,
            } => ImageEnd::Cancelled(failure.message),
            Self::CommitUnknown { failure, .. } => ImageEnd::Failed(failure),
        }
    }
}

/// the build VM, from its name being chosen until it is committed or deleted.
#[derive(Default)]
pub(super) struct Session {
    pub(super) vm: Option<String>,
    pub(super) held: Option<HeldVm>,
}

pub(super) fn text_of(error: &impl std::fmt::Display) -> String {
    scrub_error_text(&error.to_string(), "")
}

/// the failure of a `tart` call that this Mac answers by itself, worded as
/// `message`: a client that cannot start is a host without Tart, one that runs out
/// of its time is Tart not answering, and any other failure has the cause
/// `otherwise`.
pub(super) fn tart_failure(error: &TartError, otherwise: FailureCause, message: String) -> Failure {
    let cause = match error {
        TartError::Unavailable(_) => FailureCause::HostUnsupported,
        TartError::TimedOut(_) => FailureCause::TartUnreachable,
        _ => otherwise,
    };
    Failure { cause, message }
}

/// the failure of a call that the network or the guest can hold up, a pull or a
/// guest call: running out of its time says nothing of Tart.
fn held_up_failure(error: &TartError, message: String) -> Failure {
    let cause = match error {
        TartError::Unavailable(_) => FailureCause::HostUnsupported,
        _ => FailureCause::Other,
    };
    Failure { cause, message }
}

/// the failure of a `tart pull` that says no more than the client did.
pub(super) fn failed_pull(error: TartError) -> Failure {
    held_up_failure(&error, text_of(&error))
}

/// the failure of a `tart` call that says no more than the client did.
pub(super) fn failed_tart(error: TartError) -> Failure {
    tart_failure(&error, FailureCause::Other, text_of(&error))
}

/// what a golden build shares with its build VM's steps.
pub(super) struct BuildVm<'a> {
    pub(super) marshal: &'a MarshalLock,
    pub(super) client: &'a TartClient,
    pub(super) launcher: &'a VmLauncher,
    pub(super) log: &'a dyn Log,
    pub(super) timings: GoldenTimings,
    pub(super) stop: &'a watch::Receiver<Option<Instant>>,
    /// the owner and mode Softnet's file is judged to have, as a test gives it; the
    /// environment's override applies when it is unset.
    pub(super) softnet_owner_mode: Option<OwnerMode>,
}

impl BuildVm<'_> {
    /// checks Tart and Softnet as `start` does, warning on each warning, and returns
    /// the versions they report.
    pub(super) async fn tart_and_softnet(&self) -> Result<(String, String), Failure> {
        let tart = self
            .accepted(check_tart(self.client).await)
            .map_err(|refusal| Failure {
                cause: match refusal.cause {
                    Cause::NotAnswering => FailureCause::TartUnreachable,
                    _ => FailureCause::HostUnsupported,
                },
                message: refusal.message,
            })?;
        let path = self.client.config().path.as_deref();
        let softnet = self
            .accepted(match self.softnet_owner_mode {
                Some(owner_mode) => {
                    check_softnet_with(path, Some(owner_mode), VERSION_BUDGET).await
                }
                None => check_softnet(path).await,
            })
            .map_err(|refusal| Failure {
                cause: FailureCause::HostUnsupported,
                message: refusal.message,
            })?;
        Ok((tart, softnet))
    }

    /// the version of a check that lets the build run, warning when it carries one.
    fn accepted(&self, check: Check) -> Result<String, Refusal> {
        match check {
            Check::Pass { version } => Ok(version),
            Check::Warn { version, message } => {
                self.log.warn(&message);
                Ok(version)
            }
            Check::Refuse(refusal) => Err(refusal),
        }
    }

    /// completes when a stop is asked for, with its time; never, when the sender is
    /// gone without one.
    pub(super) async fn stopped(&self) -> Instant {
        super::stop_requested(self.stop).await
    }

    /// runs `work` until it ends or a stop is asked for, which drops it, killing the
    /// client it runs.
    pub(super) async fn guard<T, E: Into<Failure>>(
        &self,
        work: impl Future<Output = Result<T, E>>,
    ) -> Result<T, Abort> {
        tokio::select! {
            biased;
            _ = self.stopped() => Err(Abort::Stopped),
            done = work => done.map_err(|error| Abort::Failed(error.into())),
        }
    }

    /// runs a check under the stop signal; nothing has changed yet, so its failure is
    /// a refusal. It selects itself rather than wrapping `guard`, whose future it
    /// would otherwise hold beside its own copy of `work`.
    pub(super) async fn check(
        &self,
        work: impl Future<Output = Result<(), Failure>>,
    ) -> Result<(), Abort> {
        tokio::select! {
            biased;
            _ = self.stopped() => Err(Abort::Stopped),
            done = work => done.map_err(Abort::Refused),
        }
    }

    /// refuses the build while Marshal's lock is not free.
    pub(super) fn check_marshal(&self) -> Result<(), Abort> {
        self.marshal
            .refusal(Remedy::Build)
            .map_or(Ok(()), |refusal| Err(refused_for_marshal(refusal)))
    }

    /// whether Marshal's lock is free for one deletion of a clean-up; when it is not,
    /// logs that `what` is left, with the rest of it, for the next build.
    pub(super) fn may_delete(&self, what: &str) -> bool {
        let free = self.marshal.is_free();
        if !free {
            self.log.info(&format!(
                "{what} is left, with the rest of the clean-up, since Marshal's lock is not free."
            ));
        }
        free
    }

    /// deletes the build VMs an earlier build left, which a killed CLI leaves to its
    /// shim and a killed shim leaves to this; `leftovers` picks them from the listing
    /// and `what` names one, such as "the build VM". A VM that cannot be deleted is a
    /// warning. Marshal's lock is looked at directly before each deletion.
    pub(super) async fn delete_leftovers(
        &self,
        leftovers: impl Fn(&[VmEntry]) -> Vec<&VmEntry>,
        what: &str,
    ) -> Result<(), Failure> {
        let entries = self
            .client
            .list()
            .await
            .map_err(|error| listing_failed(&error))?;
        for leftover in leftovers(&entries) {
            let name = &leftover.name;
            if !self.may_delete(&format!("{what} {name}")) {
                break;
            }
            self.log.info(&format!(
                "Deleting {what} {name}, left by an earlier build."
            ));
            if let Err(error) =
                tear_down(self.client, name, Stop::Forced, self.timings.leftover).await
            {
                self.log
                    .warn(&format!("{error}; the next build tries again."));
            }
        }
        Ok(())
    }

    /// after the commit: runs the best-effort clean-up `delete_old` starts, whose
    /// failure does not fail the build; a stop skips what is left of it. Taking the
    /// clean-up unstarted builds its future here rather than copying it in, which
    /// keeps a debug build's stack within a test thread's.
    pub(super) async fn retire_old<F: Future<Output = Result<(), String>>>(
        &self,
        delete_old: impl FnOnce() -> F,
        skipped: &str,
    ) {
        match self.guard(delete_old()).await {
            Ok(()) => {}
            Err(Abort::Failed(failure)) => self
                .log
                .warn(&format!("{}; the next build tries again.", failure.message)),
            Err(_) => self.log.info(skipped),
        }
    }

    /// starts the build VM under the launcher and waits for its guest agent.
    pub(super) async fn boot(&self, session: &mut Session, vm: &str) -> Result<(), Abort> {
        self.log.info(&format!("Booting the build VM {vm}."));
        let held = HeldVm::start(self.client, self.launcher, vm).map_err(|error| {
            let message = boot_failure_text(BUILD_VM, vm, &BootEnd::NotStarted(text_of(&error)));
            match self.launcher {
                VmLauncher::Direct => {
                    Abort::Failed(tart_failure(&error, FailureCause::Other, message))
                }
                // the shim is this program, so its failing to start says nothing of Tart
                #[cfg(unix)]
                VmLauncher::Shim(_) => Abort::from(message),
            }
        })?;
        let held = session.held.insert(held);
        let waited = wait_for_agent(self.client, &SystemClock, self.timings.agent, vm, held);
        self.guard(async {
            waited
                .await
                .map_err(|end| boot_failure_text(BUILD_VM, vm, &end))
        })
        .await
    }

    /// runs `command` in the VM and returns what it printed; the error begins with
    /// `failure`, whether the client failed or the command did.
    pub(super) async fn exec_checked(
        &self,
        vm: &str,
        command: &[String],
        input: Option<&[u8]>,
        budget: Duration,
        failure: &str,
    ) -> Result<Captured, Failure> {
        let answer = self
            .client
            .exec(vm, command, input, budget)
            .await
            .map_err(|error| {
                let message = format!("{failure}: {}", text_of(&error));
                held_up_failure(&error, message)
            })?;
        answer
            .checked(failure)
            .map_err(|error| error.to_string().into())
    }

    /// runs one guest call and returns what it printed, a failure naming `what`.
    pub(super) async fn guest(
        &self,
        vm: &str,
        call: &GuestCall,
        what: &str,
    ) -> Result<Captured, Failure> {
        self.exec_checked(
            vm,
            &call.command,
            call.input.as_deref(),
            call.budget,
            &format!("{what} failed"),
        )
        .await
    }

    /// writes the files the build VM has not yet written to its disk, stops it, and
    /// waits for its `tart run` to end.
    pub(super) async fn shut_down(
        &self,
        session: &Session,
        vm: &str,
        flush: &GuestCall,
    ) -> Result<(), Abort> {
        self.log
            .info(&format!("Writing the build VM {vm}'s files to its disk."));
        self.guard(self.guest(vm, flush, "writing the build VM's files to its disk"))
            .await?;
        self.log.info(&format!("Shutting the build VM {vm} down."));
        let timings = self.timings;
        self.guard(async {
            self.client
                .stop(vm, timings.shutdown_grace, timings.shutdown_budget)
                .await
                .map_err(|error| {
                    let message = format!("shutting the build VM down failed: {}", text_of(&error));
                    tart_failure(&error, FailureCause::Other, message)
                })
        })
        .await?;
        let Some(held) = &session.held else {
            return Ok(());
        };
        self.guard(async {
            tokio::time::timeout(timings.run_end, held.ended())
                .await
                .map(drop)
                .map_err(|_| {
                    format!(
                        "tart run did not end within {} s of the build VM stopping",
                        timings.run_end.as_secs()
                    )
                })
        })
        .await
    }

    /// renames the build VM to the golden name, which commits the build, unless
    /// Marshal's lock is not free by then. A rename cut short by a stop gets a few
    /// seconds to finish. A rename that does not succeed is judged by a listing,
    /// unless its client never started: one that took effect succeeds when a stop had
    /// been asked by then, and fails the build otherwise.
    pub(super) async fn commit(
        &self,
        session: &mut Session,
        vm: &str,
        golden: &str,
        account: &Tracker<'_>,
    ) -> Result<(), Abort> {
        if let Some(refusal) = self.marshal.refusal(Remedy::Build) {
            return Err(refused_for_marshal(format!(
                "the build VM was not renamed to {golden}, since {refusal}"
            )));
        }
        self.log
            .info(&format!("Renaming the build VM {vm} to {golden}."));
        let timings = self.timings;
        account.outcome(ImageOutcome::Unknown);
        let finished = {
            let mut rename = pin!(self.client.rename(vm, golden));
            tokio::select! {
                biased;
                done = &mut rename => Some(done),
                at = self.stopped() => {
                    tokio::time::timeout_at(at + timings.commit_grace_after_stop, &mut rename)
                        .await
                        .ok()
                }
            }
        };
        let failure = match finished {
            Some(Ok(())) => {
                session.vm = None;
                account.outcome(ImageOutcome::Replaced);
                return Ok(());
            }
            Some(Err(error)) => {
                let failure = tart_failure(
                    &error,
                    FailureCause::Other,
                    format!(
                        "renaming the build VM failed: {}",
                        cut_tool_text(text_of(&error), RENAME_ERROR_CHARS)
                    ),
                );
                if matches!(error, TartError::Unavailable(_)) {
                    // the client never started, so there is no commit to look for
                    account.outcome(ImageOutcome::Unchanged);
                    return Err(if self.stop.borrow().is_some() {
                        Abort::Interrupted(failure.message)
                    } else {
                        Abort::Failed(failure)
                    });
                }
                Some(failure)
            }
            None => None,
        };
        let stopped = self.stop.borrow().is_some();
        // the `tart rename` client has ended by now, so the listing is not racing it
        let listed = match tokio::time::timeout(timings.commit_listing, self.client.list()).await {
            Ok(listed) => listed.map_err(|error| listing_failed(&error).cause),
            Err(_) => Err(FailureCause::TartUnreachable),
        };
        let entries = match listed {
            Ok(entries) => entries,
            // the build VM stays recorded: deleting it by its own name is safe whether or
            // not the rename took effect, and never reaches the golden name
            Err(cause) => {
                let cut = failure.map_or_else(
                    || "the rename was stopped".to_string(),
                    |failure| failure.message,
                );
                // the verdict and its guidance come first, so a cut of the joined
                // text keeps them
                let message = format!(
                    "commit unknown: `tart list` shows whether {golden} exists; the VMs could \
                     not be listed after this: {cut}; the build VM {vm} is also deleted by its \
                     own name, with a warning if that fails"
                );
                return Err(Abort::CommitUnknown {
                    failure: Failure { cause, message },
                    stopped,
                });
            }
        };
        if has_local(&entries, golden) {
            session.vm = None;
            account.outcome(ImageOutcome::Replaced);
            return match failure {
                Some(failure) if !stopped => Err(Abort::Replaced {
                    failure,
                    golden: golden.to_string(),
                }),
                _ => Ok(()),
            };
        }
        account.outcome(ImageOutcome::Unchanged);
        Err(match failure {
            Some(failure) if stopped => Abort::Interrupted(failure.message),
            Some(failure) => Abort::Failed(failure),
            None => Abort::Stopped,
        })
    }

    /// deletes the build VM, if the build has not committed it, within the cleanup
    /// budget; the VM's shim deletes it too when this process ends.
    pub(super) async fn remove_build_vm(&self, session: &Session) {
        let Some(vm) = &session.vm else {
            return;
        };
        let stop = match &session.held {
            Some(held) if !held.has_ended() => Stop::Graceful,
            _ => Stop::NotStarted,
        };
        if let Err(error) = tear_down(self.client, vm, stop, self.timings.cleanup).await {
            self.log.warn(&format!(
                "{error}; the next build deletes it if it is still there."
            ));
        }
        if let Some(held) = &session.held {
            held.close_liveness();
        }
    }
}

fn refused_for_marshal(message: String) -> Abort {
    Abort::Refused(Failure {
        cause: FailureCause::Marshal,
        message,
    })
}

/// the failure of a listing, which Tart not answering also is.
pub(super) fn listing_failed(error: &TartError) -> Failure {
    let message = format!("the VMs could not be listed ({})", text_of(error));
    tart_failure(error, FailureCause::TartUnreachable, message)
}

pub(super) fn has_local(entries: &[VmEntry], name: &str) -> bool {
    entries
        .iter()
        .any(|entry| entry.source == VmSource::Local && entry.name == name)
}
