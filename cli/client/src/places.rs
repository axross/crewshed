//! where the core's lock, channel and files are. the names of the lock and the channel
//! are those that the app of today reads them at, which this library holds its own
//! copy of, since a client must not carry the code that runs pools. a test of the core
//! fails when the two differ.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::lock::Lock;

/// the lock, the channel and the files of one host, or of one test root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    #[cfg(unix)]
    lock_file: PathBuf,
    #[cfg(unix)]
    channel_directory: PathBuf,
    #[cfg(windows)]
    pipe_suffix: String,
    #[cfg(windows)]
    folder: PathBuf,
    log_directory: PathBuf,
    #[cfg(target_os = "macos")]
    job_prefix: String,
}

/// why a host has no places.
#[derive(Debug)]
pub enum NoPlaces {
    /// linux is not a supported host; a debug build can still be given a test root.
    Unsupported,
    /// the system did not tell the account's folders.
    Unread(io::Error),
}

impl fmt::Display for NoPlaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str(
                "this operating system is not a supported host: only Windows and macOS are",
            ),
            Self::Unread(why) => why.fmt(f),
        }
    }
}

impl std::error::Error for NoPlaces {}

impl Places {
    /// the places of this host, in the folders of the user's account, whatever the
    /// environment says of them.
    ///
    /// # Errors
    ///
    /// the system is not a supported host, or does not tell the folders.
    pub fn of_this_host() -> Result<Self, NoPlaces> {
        Self::host()
    }

    #[cfg(target_os = "macos")]
    fn host() -> Result<Self, NoPlaces> {
        let home = &crate::account::of_this_user()
            .map_err(NoPlaces::Unread)?
            .home;
        Ok(Self {
            lock_file: PathBuf::from("/Users/Shared/.crewshed-instance.lock"),
            channel_directory: home.join("Library/Application Support/crewshed"),
            log_directory: home.join("Library/Logs/crewshed"),
            job_prefix: format!("{JOB_NAME}.run."),
        })
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn host() -> Result<Self, NoPlaces> {
        Err(NoPlaces::Unsupported)
    }

    #[cfg(windows)]
    fn host() -> Result<Self, NoPlaces> {
        let folder = crate::account::local_app_data()
            .map_err(NoPlaces::Unread)?
            .join("crewshed");
        Ok(Self {
            pipe_suffix: String::new(),
            log_directory: folder.join("logs"),
            folder,
        })
    }

    /// the places of a core that was given `root` as its test folder; a debug build
    /// only.
    #[cfg(all(unix, debug_assertions))]
    #[must_use]
    pub fn for_tests(root: &Path) -> Self {
        Self {
            lock_file: root.join(".crewshed-instance.lock"),
            channel_directory: root.join("channel"),
            log_directory: root.join("logs"),
            #[cfg(target_os = "macos")]
            job_prefix: format!("{JOB_NAME}.test-{:016x}.", hash(root)),
        }
    }

    /// the places of a core that was given `root` as its test folder; a debug build
    /// only.
    #[cfg(all(windows, debug_assertions))]
    #[must_use]
    pub fn for_tests(root: &Path) -> Self {
        Self {
            pipe_suffix: format!("-test-{:016x}", hash(root)),
            log_directory: root.join("logs"),
            folder: root.to_path_buf(),
        }
    }

    /// where the channel is, as a person is told of it.
    #[must_use]
    pub fn channel_address(&self) -> String {
        #[cfg(unix)]
        {
            self.socket_path().display().to_string()
        }
        #[cfg(windows)]
        {
            self.control_pipe_name("<your SID>")
        }
    }

    /// where `lock` is, as a person is told of it.
    #[must_use]
    pub(crate) fn lock_address(&self, lock: Lock) -> String {
        #[cfg(unix)]
        {
            match lock {
                Lock::Core => self.core_lock_file(),
                Lock::Start => self.start_lock_file(),
            }
            .display()
            .to_string()
        }
        #[cfg(windows)]
        {
            match lock {
                Lock::Core => self.core_lock_pipe_name("<your SID>"),
                Lock::Start => self.start_lock_pipe_name("<your SID>"),
            }
        }
    }

    /// where the machine's lock is, as a person is told of it.
    #[must_use]
    pub(crate) fn machine_lock_address(&self) -> String {
        #[cfg(unix)]
        {
            self.lock_file().display().to_string()
        }
        #[cfg(windows)]
        {
            self.lock_pipe_name()
        }
    }

    /// the user's Crewshed folder, which the core works in.
    #[must_use]
    pub fn folder(&self) -> &Path {
        #[cfg(unix)]
        {
            &self.channel_directory
        }
        #[cfg(windows)]
        {
            &self.folder
        }
    }

    /// the folder of the core's log files.
    #[must_use]
    pub fn log_directory(&self) -> &Path {
        &self.log_directory
    }

    /// where a core that refuses a start leaves its reason.
    #[must_use]
    pub fn attempts_directory(&self) -> PathBuf {
        self.folder().join("attempts")
    }

    /// the file whose lock a running core holds.
    #[cfg(unix)]
    #[must_use]
    pub fn lock_file(&self) -> &Path {
        &self.lock_file
    }

    /// the directory that holds the socket; it must be private.
    #[cfg(unix)]
    #[must_use]
    pub fn channel_directory(&self) -> &Path {
        &self.channel_directory
    }

    /// the socket of the channel.
    #[cfg(unix)]
    #[must_use]
    pub fn socket_path(&self) -> PathBuf {
        self.channel_directory.join("control.sock")
    }

    /// the file whose lock says that a core of this user is there.
    #[cfg(unix)]
    #[must_use]
    pub fn core_lock_file(&self) -> PathBuf {
        self.channel_directory.join("core.lock")
    }

    /// the file whose lock the one client that starts a core holds.
    #[cfg(unix)]
    #[must_use]
    pub fn start_lock_file(&self) -> PathBuf {
        self.channel_directory.join("start.lock")
    }

    /// the pipe that a running core holds as its lock, which never carries a message.
    #[cfg(windows)]
    #[must_use]
    pub fn lock_pipe_name(&self) -> String {
        format!(r"\\.\pipe\crewshed-instance{}", self.pipe_suffix)
    }

    /// the pipe of the channel of the user whose SID is `user_sid`.
    #[cfg(windows)]
    #[must_use]
    pub fn control_pipe_name(&self, user_sid: &str) -> String {
        format!(r"\\.\pipe\crewshed-control-{user_sid}{}", self.pipe_suffix)
    }

    /// where the holder of the core's lock says which process it is.
    #[cfg(windows)]
    #[must_use]
    pub fn core_process_file(&self) -> PathBuf {
        self.folder.join("core.process")
    }

    /// the pipe that says that a core of the user whose SID is `user_sid` is there.
    #[cfg(windows)]
    #[must_use]
    pub fn core_lock_pipe_name(&self, user_sid: &str) -> String {
        format!(r"\\.\pipe\crewshed-core-{user_sid}{}", self.pipe_suffix)
    }

    /// the pipe that the one client that starts a core holds.
    #[cfg(windows)]
    #[must_use]
    pub fn start_lock_pipe_name(&self, user_sid: &str) -> String {
        format!(r"\\.\pipe\crewshed-start-{user_sid}{}", self.pipe_suffix)
    }

    /// what the label of each of these places' jobs of launchd begins with.
    #[cfg(target_os = "macos")]
    #[must_use]
    pub fn job_prefix(&self) -> &str {
        &self.job_prefix
    }
}

/// what every label of a job of the core begins with.
#[cfg(target_os = "macos")]
const JOB_NAME: &str = "app.axross.crewshed-core";

/// a number of `root` that is the same in every process of one build.
#[cfg(all(debug_assertions, any(windows, target_os = "macos")))]
fn hash(root: &Path) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    root.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
#[cfg(any(target_os = "macos", windows))]
mod tests {
    use std::process::Command;

    use super::*;

    /// what makes a run of this test print its places rather than compare them.
    const PRINT: &str = "CREWSHED_TEST_PRINT_PLACES";

    /// a caller that changed where its environment says its folders are looks where a
    /// core puts its channel all the same.
    #[test]
    fn a_changed_environment_moves_no_place() {
        let said = format!("places: {:?}", Places::of_this_host().unwrap());
        #[cfg(target_os = "macos")]
        let said = format!(
            "{said}, user {}",
            crate::connection::unix::current_uid().unwrap()
        );
        if std::env::var_os(PRINT).is_some() {
            println!("{said}");
            return;
        }
        let elsewhere = std::env::temp_dir().join("crewshed-no-such-folder");
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "places::tests::a_changed_environment_moves_no_place",
                "--nocapture",
            ])
            .env(PRINT, "1");
        for name in [
            "HOME",
            "TMPDIR",
            "LOCALAPPDATA",
            "APPDATA",
            "USERPROFILE",
            "HOMEPATH",
        ] {
            child.env(name, &elsewhere);
        }
        let ran = child.output().unwrap();
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(out.contains(&said), "{said}\n{ran:?}");
    }
}
