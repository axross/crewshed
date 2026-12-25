//! where the core's lock and channel are: the names that the app of today reads them
//! at, which this library holds its own copy of, since a client must not carry the
//! code that runs pools. a test of the core fails when the two differ.

#[cfg(unix)]
use std::path::PathBuf;

/// the lock and the channel of one host, or of one test root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    #[cfg(unix)]
    lock_file: PathBuf,
    #[cfg(unix)]
    channel_directory: PathBuf,
    #[cfg(windows)]
    pipe_suffix: String,
}

impl Places {
    /// the places of this host; `None` on a system that is not a supported host, and
    /// on a Mac whose user has no home directory.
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
        })
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn host() -> Option<Self> {
        None
    }

    #[cfg(windows)]
    fn host() -> Option<Self> {
        Some(Self {
            pipe_suffix: String::new(),
        })
    }

    /// the places of a core that was given `root` as its test folder; a debug build
    /// only.
    #[cfg(all(unix, debug_assertions))]
    #[must_use]
    pub fn for_tests(root: &std::path::Path) -> Self {
        Self {
            lock_file: root.join(".crewshed-instance.lock"),
            channel_directory: root.join("channel"),
        }
    }

    /// the places of a core that was given `root` as its test folder; a debug build
    /// only.
    #[cfg(all(windows, debug_assertions))]
    #[must_use]
    pub fn for_tests(root: &std::path::Path) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        root.hash(&mut hasher);
        Self {
            pipe_suffix: format!("-test-{:016x}", hasher.finish()),
        }
    }

    /// the file whose lock a running core holds.
    #[cfg(unix)]
    #[must_use]
    pub fn lock_file(&self) -> &std::path::Path {
        &self.lock_file
    }

    /// the directory that holds the socket; it must be private.
    #[cfg(unix)]
    #[must_use]
    pub fn channel_directory(&self) -> &std::path::Path {
        &self.channel_directory
    }

    /// the socket of the channel.
    #[cfg(unix)]
    #[must_use]
    pub fn socket_path(&self) -> PathBuf {
        self.channel_directory.join("control.sock")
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
}
