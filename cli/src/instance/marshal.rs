//! whether Marshal, the product this one was renamed from, runs on this computer. its
//! instance lock is looked at and never created or held, and a lock that cannot be
//! looked at counts as held. both products name job containers after the pool, so
//! nothing here starts runners or cleans up a pool while Marshal runs;
//! `docs/marshal-cli/foreground-instance.md` describes the check and its limits.

#[cfg(any(windows, test))]
use std::ffi::OsString;
#[cfg(any(windows, test))]
use std::io;
#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::time::Duration;

/// how often a pool that waits for Marshal to end looks again; it has to start within
/// a minute of that end.
pub const RETRY_EVERY: Duration = Duration::from_secs(15);

/// what a look at Marshal's lock found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarshalState {
    /// no process holds the lock, or there is none.
    Free,
    Held,
    /// the lock could not be looked at, with why.
    Unknown(String),
}

impl MarshalState {
    /// why nothing may start or be cleaned up, unless the lock was free: the text shown
    /// to the operator, which says what `remedy` calls for. the cause of a look that
    /// could not tell comes last, so a reply that cuts a long text keeps what to do.
    #[must_use]
    pub fn refusal(&self, remedy: Remedy) -> Option<String> {
        let (found, cause) = match self {
            Self::Free => return None,
            Self::Held => ("Marshal is running on this computer", None),
            Self::Unknown(cause) => (
                "whether Marshal is running on this computer cannot be told",
                Some(cause),
            ),
        };
        let remedy = match remedy {
            Remedy::Start => "then start the runners again",
            Remedy::Build => "then start the build again",
            Remedy::Change => "then make the change again",
            Remedy::Wait => "and the pool starts by itself",
        };
        let cause = cause.map_or_else(String::new, |cause| {
            format!(" (Marshal's lock could not be examined: {cause})")
        });
        Some(format!(
            "{found}, and both products name job containers after the pool; quit Marshal, \
             {remedy}{cause}"
        ))
    }
}

/// what the operator does once Marshal has been quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    Start,
    Build,
    Change,
    /// a pool that waits for Marshal to end tries again by itself.
    Wait,
}

/// Marshal's instance lock; only [`super::roots::Roots`] says where it is, so a
/// release build always looks at the real one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarshalLock {
    #[cfg(unix)]
    file: PathBuf,
    /// the pipe's name in the pipe namespace, without its `\\.\pipe\` prefix.
    #[cfg(windows)]
    pipe: String,
}

impl MarshalLock {
    #[cfg(unix)]
    pub(super) fn new(file: PathBuf) -> Self {
        Self { file }
    }

    #[cfg(windows)]
    pub(super) fn new(pipe: String) -> Self {
        Self { pipe }
    }

    /// the lock's file, which is only ever opened for reading.
    #[cfg(unix)]
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// the pipe's whole name, which is only ever looked for.
    #[cfg(windows)]
    #[must_use]
    pub fn pipe_name(&self) -> String {
        format!(r"\\.\pipe\{}", self.pipe)
    }

    /// why nothing may start or be cleaned up now, unless the lock is free; see
    /// [`MarshalState::refusal`].
    #[must_use]
    pub fn refusal(&self, remedy: Remedy) -> Option<String> {
        self.state().refusal(remedy)
    }

    /// a lock nothing holds, for the unit tests of this crate.
    #[cfg(test)]
    pub(crate) fn absent() -> Self {
        #[cfg(unix)]
        let lock = Self::new(std::env::temp_dir().join("crewshed-test-no-such-lock"));
        #[cfg(windows)]
        let lock = Self::new("crewshed-test-no-such-pipe".to_string());
        lock
    }

    #[must_use]
    pub fn is_free(&self) -> bool {
        self.state() == MarshalState::Free
    }

    /// looks at the lock: a file opened read-only, without following a link or
    /// waiting, and locked shared for no longer than the look.
    #[cfg(unix)]
    #[must_use]
    pub fn state(&self) -> MarshalState {
        use std::fs::{OpenOptions, TryLockError};
        use std::io::ErrorKind;
        use std::os::unix::fs::OpenOptionsExt;

        let unknown = |why: &dyn std::fmt::Display| {
            MarshalState::Unknown(format!("{}: {why}", self.file.display()))
        };
        let opened = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.file);
        let file = match opened {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return MarshalState::Free,
            Err(error) => return unknown(&error),
        };
        match file.metadata() {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return unknown(&"not a regular file"),
            Err(error) => return unknown(&error),
        }
        match file.try_lock_shared() {
            Ok(()) => {
                // unlocked rather than only closed: a child forked meanwhile holds the
                // open file until it execs, and with it the lock
                match file.unlock() {
                    Ok(()) => MarshalState::Free,
                    Err(error) => unknown(&error),
                }
            }
            Err(TryLockError::WouldBlock) => MarshalState::Held,
            Err(TryLockError::Error(error)) => unknown(&error),
        }
    }

    /// looks for the pipe among the pipes' names, which connects to none of them.
    #[cfg(windows)]
    #[must_use]
    pub fn state(&self) -> MarshalState {
        match std::fs::read_dir(r"\\.\pipe\") {
            Ok(pipes) => among(
                pipes.map(|pipe| pipe.map(|pipe| pipe.file_name())),
                &self.pipe,
            ),
            Err(error) => unlisted(&error),
        }
    }
}

/// whether the pipe `sought` is among `names`; pipe names ignore case, and a listing
/// that fails before naming it cannot tell.
#[cfg(any(windows, test))]
fn among(names: impl IntoIterator<Item = io::Result<OsString>>, sought: &str) -> MarshalState {
    for name in names {
        match name {
            Ok(name) if name.eq_ignore_ascii_case(sought) => return MarshalState::Held,
            Ok(_) => {}
            Err(error) => return unlisted(&error),
        }
    }
    MarshalState::Free
}

#[cfg(any(windows, test))]
fn unlisted(error: &io::Error) -> MarshalState {
    MarshalState::Unknown(format!("the named pipes cannot be listed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marshal's name, built from parts so that a rename cannot change the code and
    /// this test together.
    const PRODUCT: &str = concat!("Mar", "shal");

    fn listed(names: &[&str]) -> Vec<io::Result<OsString>> {
        names.iter().map(|name| Ok(OsString::from(name))).collect()
    }

    #[test]
    fn a_pipe_is_found_by_its_whole_name_in_any_case() {
        let sought = "example-instance";
        assert_eq!(
            among(listed(&["other", "Example-Instance"]), sought),
            MarshalState::Held
        );
        assert_eq!(
            among(
                listed(&["example-instance-test-1", "my-example-instance"]),
                sought
            ),
            MarshalState::Free
        );
        assert_eq!(among(listed(&[]), sought), MarshalState::Free);
    }

    #[test]
    fn a_listing_that_fails_cannot_tell() {
        let names = vec![
            Ok(OsString::from("other")),
            Err(io::Error::other("the listing broke")),
        ];
        assert_eq!(
            among(names, "example-instance"),
            MarshalState::Unknown(
                "the named pipes cannot be listed: the listing broke".to_string()
            )
        );
    }

    #[test]
    fn a_refusal_names_the_product_the_shared_names_and_what_to_do() {
        assert_eq!(MarshalState::Free.refusal(Remedy::Start), None);
        for (remedy, action) in [
            (Remedy::Start, "then start the runners again"),
            (Remedy::Build, "then start the build again"),
            (Remedy::Change, "then make the change again"),
            (Remedy::Wait, "and the pool starts by itself"),
        ] {
            assert_eq!(
                MarshalState::Held.refusal(remedy).unwrap(),
                format!(
                    "{PRODUCT} is running on this computer, and both products name job \
                     containers after the pool; quit {PRODUCT}, {action}"
                )
            );
            assert_eq!(
                MarshalState::Unknown("denied".to_string())
                    .refusal(remedy)
                    .unwrap(),
                format!(
                    "whether {PRODUCT} is running on this computer cannot be told, and both \
                     products name job containers after the pool; quit {PRODUCT}, {action} \
                     ({PRODUCT}'s lock could not be examined: denied)"
                )
            );
        }
    }
}
