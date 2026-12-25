//! where the core's lock, channel and files are. the names of the lock and the channel
//! are those that the app of today reads them at, which this library holds its own
//! copy of, since a client must not carry the code that runs pools. a test of the core
//! fails when the two differ.

use std::path::{Path, PathBuf};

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

impl Places {
    /// the places of this host; `None` on a system that is not a supported host, on a
    /// Mac whose user has no home directory, and on Windows without `LOCALAPPDATA`.
    #[must_use]
    pub fn of_this_host() -> Option<Self> {
        Self::host()
    }

    #[cfg(target_os = "macos")]
    fn host() -> Option<Self> {
        let home: PathBuf = std::env::home_dir()?;
        Some(Self {
            lock_file: PathBuf::from("/Users/Shared/.crewshed-instance.lock"),
            channel_directory: home.join("Library/Application Support/crewshed"),
            log_directory: home.join("Library/Logs/crewshed"),
            job_prefix: format!("{JOB_NAME}.run."),
        })
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn host() -> Option<Self> {
        None
    }

    #[cfg(windows)]
    fn host() -> Option<Self> {
        let local = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty())?;
        let folder = PathBuf::from(local).join("crewshed");
        Some(Self {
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
