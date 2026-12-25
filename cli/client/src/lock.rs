//! the two locks of one user, and a look at the machine's lock. the operating system
//! releases each lock when its holder ends, however it ends.
//!
//! - a core holds [`Lock::Core`] from before it takes the machine's lock until it has
//!   ended, so it says "a core of this user is there", also while the core does not
//!   answer yet or no longer.
//! - a client holds [`Lock::Start`] while it starts a core, so only one does.

use std::io;

use crate::places::Places;

/// which of a user's locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    Core,
    Start,
}

/// a lock that this process holds; dropping it releases it.
#[derive(Debug)]
pub struct Held {
    _holder: platform::Holder,
}

/// takes `lock`; `None` when it is held. on unix the folder of `places` must be there
/// and private, which [`prepare`] sees to.
///
/// # Errors
///
/// the lock cannot be opened.
pub fn try_take(places: &Places, lock: Lock) -> io::Result<Option<Held>> {
    Ok(platform::try_take(places, lock)?.map(|holder| Held { _holder: holder }))
}

/// whether some process holds `lock`, without taking it for longer than the look.
///
/// # Errors
///
/// the lock cannot be looked at.
pub fn is_held(places: &Places, lock: Lock) -> io::Result<bool> {
    platform::is_held(places, lock)
}

/// whether some process holds the machine's lock, which is only ever looked at.
///
/// # Errors
///
/// the lock cannot be looked at.
pub fn machine_is_held(places: &Places) -> io::Result<bool> {
    platform::machine_is_held(places)
}

/// makes the folder of `places`, for this user alone, where it is not there.
///
/// # Errors
///
/// it cannot be made, or it is there and is not this user's alone.
pub fn prepare(places: &Places) -> io::Result<()> {
    platform::prepare(places)
}

#[cfg(unix)]
use unix as platform;
#[cfg(unix)]
pub(crate) use unix::private_directory;
#[cfg(windows)]
use windows as platform;

#[cfg(unix)]
mod unix {
    use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    use super::Lock;
    use crate::connection::unix::current_uid;
    use crate::places::Places;

    /// a lock file is never opened through a link, and no open waits for a writer.
    const NO_FOLLOW_NO_WAIT: i32 = libc::O_NOFOLLOW | libc::O_NONBLOCK;

    /// the open file; the lock lasts as long as it does.
    #[derive(Debug)]
    pub struct Holder {
        file: File,
    }

    impl Drop for Holder {
        /// unlocked rather than only closed: a child forked meanwhile holds the open
        /// file until it execs, and with it the lock.
        fn drop(&mut self) {
            // closing the file releases the lock all the same
            let _ = self.file.unlock();
        }
    }

    fn path(places: &Places, lock: Lock) -> PathBuf {
        match lock {
            Lock::Core => places.core_lock_file(),
            Lock::Start => places.start_lock_file(),
        }
    }

    pub fn try_take(places: &Places, lock: Lock) -> io::Result<Option<Holder>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(NO_FOLLOW_NO_WAIT)
            .open(path(places, lock))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Holder { file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// a shared lock is taken for the length of the look, which an exclusive one
    /// excludes; a missing file is held by nobody.
    fn file_is_held(path: &Path) -> io::Result<bool> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(NO_FOLLOW_NO_WAIT)
            .open(path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
        match file.try_lock_shared() {
            // unlocked at once, for the same reason as a holder's
            Ok(()) => file.unlock().map(|()| false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    pub fn is_held(places: &Places, lock: Lock) -> io::Result<bool> {
        file_is_held(&path(places, lock))
    }

    pub fn machine_is_held(places: &Places) -> io::Result<bool> {
        file_is_held(places.lock_file())
    }

    pub fn prepare(places: &Places) -> io::Result<()> {
        private_directory(places.folder())
    }

    /// makes `path` with mode `0700` where it is not there, and refuses one that is not
    /// this user's alone.
    pub fn private_directory(path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        match DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let found = fs::symlink_metadata(path)?;
        if found.is_dir() && found.uid() == current_uid()? && found.mode() & 0o7777 == 0o700 {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "{} is not a private directory of the current user",
                path.display()
            )))
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsStr;
    use std::fs;
    use std::io;
    use std::num::NonZeroU8;

    use interprocess::os::windows::ToWtf16;
    use interprocess::os::windows::named_pipe::{
        PipeListener, PipeListenerOptions, PipeMode, pipe_mode,
    };
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;
    use winsafe::{self as w, co};

    use super::Lock;
    use crate::connection::windows::current_user_sid;
    use crate::places::Places;

    /// `ERROR_ACCESS_DENIED`, which creating a second first instance of a pipe gives.
    const ERROR_ACCESS_DENIED: i32 = 5;

    /// `ERROR_PIPE_BUSY`, which creating an instance beyond the limit gives.
    const ERROR_PIPE_BUSY: i32 = 231;

    #[derive(Debug)]
    pub struct Holder {
        _pipe: PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>,
    }

    fn name(places: &Places, lock: Lock) -> io::Result<(String, String)> {
        let sid = current_user_sid()?;
        let name = match lock {
            Lock::Core => places.core_lock_pipe_name(&sid),
            Lock::Start => places.start_lock_pipe_name(&sid),
        };
        Ok((name, sid))
    }

    /// a pipe with one instance, which only its user may connect to.
    pub fn try_take(places: &Places, lock: Lock) -> io::Result<Option<Holder>> {
        let (name, sid) = name(places, lock)?;
        let text = format!("D:P(A;;GA;;;{sid})");
        let wide = OsStr::new(&text).to_wtf_16().map_err(io::Error::other)?;
        let descriptor = SecurityDescriptor::deserialize(&wide)?;
        let created = PipeListenerOptions::new()
            .path(OsStr::new(&name))
            .mode(PipeMode::Bytes)
            .instance_limit(NonZeroU8::new(1))
            .security_descriptor(Some(descriptor))
            .create_duplex::<pipe_mode::Bytes>();
        match created {
            Ok(pipe) => Ok(Some(Holder { _pipe: pipe })),
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// looks the pipe up by its name, which connects to nothing.
    fn pipe_is_there(name: &str) -> io::Result<bool> {
        let mut data = w::WIN32_FIND_DATA::default();
        // a pipe that is not there gives "no more files" rather than "file not found"
        let not_there = |reason: co::ERROR| match reason {
            co::ERROR::FILE_NOT_FOUND | co::ERROR::NO_MORE_FILES => Ok(false),
            error => Err(io::Error::other(format!(
                "the named pipe cannot be looked for: {error}"
            ))),
        };
        match w::HFINDFILE::FindFirstFile(name, &mut data) {
            Ok((_search, true)) => Ok(true),
            // winsafe answers "nothing found" for every failure, so the reason is read
            // here
            Ok((_search, false)) => not_there(w::GetLastError()),
            Err(error) => not_there(error),
        }
    }

    pub fn is_held(places: &Places, lock: Lock) -> io::Result<bool> {
        pipe_is_there(&name(places, lock)?.0)
    }

    pub fn machine_is_held(places: &Places) -> io::Result<bool> {
        pipe_is_there(&places.lock_pipe_name())
    }

    /// the folder under `%LOCALAPPDATA%` inherits the user's access.
    pub fn prepare(places: &Places) -> io::Result<()> {
        fs::create_dir_all(places.folder())
    }
}

#[cfg(test)]
#[cfg(debug_assertions)]
mod tests {
    use super::*;

    fn places(name: &str) -> (Places, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("cs-lock-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        (Places::for_tests(&root), root)
    }

    #[test]
    fn a_lock_is_one_holders_and_a_look_takes_nothing() {
        let (places, root) = places("one");
        prepare(&places).unwrap();
        for lock in [Lock::Core, Lock::Start] {
            assert!(!is_held(&places, lock).unwrap());
            let held = try_take(&places, lock).unwrap().unwrap();
            assert!(is_held(&places, lock).unwrap());
            assert!(try_take(&places, lock).unwrap().is_none());
            drop(held);
            assert!(!is_held(&places, lock).unwrap());
            assert!(try_take(&places, lock).unwrap().is_some());
        }
        assert!(!machine_is_held(&places).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_locks_are_told_apart() {
        let (places, root) = places("apart");
        prepare(&places).unwrap();
        let _core = try_take(&places, Lock::Core).unwrap().unwrap();
        assert!(!is_held(&places, Lock::Start).unwrap());
        assert!(!machine_is_held(&places).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_others_reach_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let (places, root) = places("shared");
        prepare(&places).unwrap();
        std::fs::set_permissions(places.folder(), std::fs::Permissions::from_mode(0o750)).unwrap();
        let refused = prepare(&places);
        std::fs::remove_dir_all(root).unwrap();
        refused.unwrap_err();
    }
}
