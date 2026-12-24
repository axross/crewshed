//! replacing and removing an item that another build of this program stored. the
//! Keychain refuses this build's delete of such an item, so `/usr/bin/security` deletes
//! it; `docs/core/token-store.md` describes when, and `docs/security/local-agent.md`
//! what that trusts.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use security_framework::base::Error;

use crate::runtime::secret::Secret;
use crate::token_store::{REREAD_PAUSE, REREADS, StoreError, StoreErrorKind, TokenKey};

use super::{KeychainTokenStore, account, delete_arguments, delete_command, kind_of, label};

/// `errSecInvalidOwnerEdit`, which a delete returns for an item that another build
/// stored.
const ANOTHER_BUILDS_ITEM: i32 = -25244;

const SECURITY: &str = "/usr/bin/security";
/// the status `security` ends with when no item matches.
const SECURITY_ITEM_NOT_FOUND: i32 = 44;
const SECURITY_LIMIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);

const PROBE_LABEL: &str = "Crewshed: keychain check";
const PROBE_VALUE: &[u8] = b"no token";

/// what replacing an item asks of the system; the tests answer in its place, since a
/// real keychain cannot be made to give most of the answers.
pub(super) trait System {
    /// the service every item carries.
    fn service(&self) -> &str;
    fn read(&self, account: &str) -> Result<Option<Vec<u8>>, Error>;
    fn add(&self, account: &str, label: &str, value: &[u8]) -> Result<(), Error>;
    /// whether there was an item to delete.
    fn delete(&self, account: &str) -> Result<bool, Error>;
    fn delete_with_security(&self, account: &str) -> Ended;
    fn pause(&self, pause: Duration);
}

/// how a program that was run for at most a set time ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ended {
    /// the exit status, or `None` when a signal ended the program.
    Exited(Option<i32>),
    TimedOut,
    /// the program could not be started or waited for.
    NotRun,
}

impl System for KeychainTokenStore {
    fn service(&self) -> &str {
        &self.service
    }

    fn read(&self, account: &str) -> Result<Option<Vec<u8>>, Error> {
        self.read_item(account)
    }

    fn add(&self, account: &str, label: &str, value: &[u8]) -> Result<(), Error> {
        self.add_item(account, label, value)
    }

    fn delete(&self, account: &str) -> Result<bool, Error> {
        self.delete_item(account)
    }

    fn delete_with_security(&self, account: &str) -> Ended {
        run_within(
            SECURITY,
            &delete_arguments(&self.service, account),
            SECURITY_LIMIT,
        )
    }

    fn pause(&self, pause: Duration) {
        std::thread::sleep(pause);
    }
}

/// replaces `key`'s item, whichever build stored it, so that it trusts this one.
pub(super) fn set(system: &impl System, key: &TokenKey, token: &Secret) -> Result<(), StoreError> {
    remove(system, key).map_err(|error| {
        StoreError::with(
            error.kind(),
            error.code(),
            format!("the token is not stored: {error}"),
        )
    })?;

    let account = account(key);
    let value = token.expose().as_bytes();
    system.add(&account, &label(key), value).map_err(|error| {
        let why = match kind_of(error.code()) {
            StoreErrorKind::NeedsUser => {
                "the new one cannot be added while the login keychain is locked, so unlock it in Keychain Access"
            }
            _ => "the new one cannot be added to the Keychain",
        };
        none_stored(Some(error.code()), why)
    })?;

    // a token store has been seen to answer a read right after a write with no entry,
    // or with the earlier value
    for read in 0..=REREADS {
        if read > 0 {
            system.pause(REREAD_PAUSE);
        }
        match system.read(&account) {
            Ok(Some(stored)) if stored == value => return Ok(()),
            Ok(_) => {}
            Err(error) => {
                let why = match kind_of(error.code()) {
                    StoreErrorKind::NeedsUser => {
                        "the new one cannot be read back while the Keychain needs you, so unlock the login keychain in Keychain Access"
                    }
                    _ => "the new one cannot be read back",
                };
                return Err(none_stored(Some(error.code()), why));
            }
        }
    }
    Err(none_stored(None, "the new one was not read back"))
}

/// removes `key`'s item, whichever build stored it.
pub(super) fn remove(system: &impl System, key: &TokenKey) -> Result<(), StoreError> {
    let account = account(key);
    let refused = match delete_every(system, &account) {
        Ok(()) => return Ok(()),
        Err(error) => error.code(),
    };
    let not_removed = |code: i32, why: &str| {
        StoreError::with(
            kind_of(code),
            Some(i64::from(code)),
            format!(
                "the stored token cannot be removed: {why}. Remove it with {}, or in Keychain Access",
                delete_command(system.service(), &account)
            ),
        )
    };
    if refused != ANOTHER_BUILDS_ITEM {
        let why = match kind_of(refused) {
            StoreErrorKind::NeedsUser => {
                "the Keychain needs you, so unlock the login keychain in Keychain Access"
            }
            _ => "the Keychain refused to delete it",
        };
        return Err(not_removed(refused, why));
    }

    // `security` runs as its own process, whose prompts this one cannot turn off, so
    // it must not meet a locked keychain
    if let Err(error) = check_unlocked(system) {
        let why = match kind_of(error.code()) {
            StoreErrorKind::NeedsUser => {
                "another build stored it and the login keychain is locked, so unlock it in Keychain Access"
            }
            _ => "another build stored it and the login keychain cannot be shown to be unlocked",
        };
        return Err(not_removed(error.code(), why));
    }

    let failed = match system.delete_with_security(&account) {
        Ended::Exited(Some(0 | SECURITY_ITEM_NOT_FOUND)) => match delete_every(system, &account) {
            Ok(()) => return Ok(()),
            Err(error) if error.code() == ANOTHER_BUILDS_ITEM => {
                "did not remove every item under these names".to_string()
            }
            Err(error) => {
                let kind = kind_of(error.code());
                let unlock = if kind == StoreErrorKind::NeedsUser {
                    " Unlock the login keychain in Keychain Access."
                } else {
                    ""
                };
                return Err(StoreError::with(
                    kind,
                    Some(i64::from(error.code())),
                    format!(
                        "the stored token may already be gone, but the Keychain refused the check that none is left.{unlock} Run tokens set or tokens remove again"
                    ),
                ));
            }
        },
        Ended::Exited(Some(status)) => format!("ended with status {status}"),
        Ended::Exited(None) => "was ended by a signal".to_string(),
        Ended::TimedOut => format!("did not end within {} seconds", SECURITY_LIMIT.as_secs()),
        Ended::NotRun => "could not be run".to_string(),
    };
    Err(not_removed(
        refused,
        &format!("another build stored it and {SECURITY} {failed}"),
    ))
}

/// the failure of a replacement whose old item is already gone.
fn none_stored(code: Option<i32>, why: &str) -> StoreError {
    StoreError::with(
        code.map_or(StoreErrorKind::Other, kind_of),
        code.map(i64::from),
        format!("no usable token is stored now: {why}. Run tokens set again"),
    )
}

/// a locked keychain is expected to refuse an add, so an item that holds no token is added and
/// removed under an account no other call uses.
fn check_unlocked(system: &impl System) -> Result<(), Error> {
    static CHECKS: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let account = format!(
        "keychain-check/{}-{}-{}",
        std::process::id(),
        now.as_nanos(),
        CHECKS.fetch_add(1, Ordering::Relaxed)
    );
    system.add(&account, PROBE_LABEL, PROBE_VALUE)?;
    system.delete(&account).map(drop)
}

/// deletes until no item is left or one is refused. one delete takes one item, and
/// another keychain in the search list may hold a second one, which an add would update
/// into one that no build can read.
fn delete_every(system: &impl System, account: &str) -> Result<(), Error> {
    while system.delete(account)? {}
    Ok(())
}

/// runs `program` with no input and with its output discarded, and kills and reaps it
/// once `limit` has passed.
fn run_within(program: &str, arguments: &[&str], limit: Duration) -> Ended {
    let spawned = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return Ended::NotRun;
    };
    let started = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ended::Exited(status.code()),
            Ok(None) if started.elapsed() < limit => std::thread::sleep(POLL),
            Ok(None) => break Ended::TimedOut,
            Err(_) => break Ended::NotRun,
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    ended
}

#[cfg(test)]
mod tests;
