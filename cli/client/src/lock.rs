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

/// the process that holds the lock of this user's core, for a message that names it,
/// or `None` where that is not known for certain. on unix a connection to the channel
/// tells it, so this says nothing there.
#[must_use]
pub fn core_process(places: &Places) -> Option<u32> {
    platform::core_process(places)
}

/// makes the folder of `places`, for this user alone, where it is not there.
///
/// # Errors
///
/// it cannot be made, or it is there and is not this user's alone.
pub fn prepare(places: &Places) -> io::Result<()> {
    platform::prepare(places)
}

/// why the folder of `places`, which is there, is not one that this user can use.
/// it makes nothing.
pub(crate) fn folder_fault(places: &Places) -> Option<io::Error> {
    platform::folder_fault(places)
}

/// what a core on Windows writes of its own process. the pipe of its lock cannot be
/// asked who holds it, since a question would take its one instance for good. a
/// process id alone can be another program's by the time it is read, so the time the
/// process started is written with it.
#[cfg(any(windows, all(test, debug_assertions)))]
mod record {
    pub fn written(pid: u32, started: u64) -> String {
        format!("{pid} {started}\n")
    }

    /// the process of `record`, when `running_since` says that the process with that
    /// id runs and started at that time.
    pub fn named(record: &str, running_since: impl FnOnce(u32) -> Option<u64>) -> Option<u32> {
        // a record that ends early was read while it was written
        let (pid, started) = record.strip_suffix('\n')?.split_once(' ')?;
        let pid = pid.parse().ok()?;
        let started: u64 = started.parse().ok()?;
        (running_since(pid) == Some(started)).then_some(pid)
    }
}

#[cfg(unix)]
use unix as platform;
#[cfg(unix)]
pub(crate) use unix::{private_directory, require_private};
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

    /// no link is followed, and the system's words for that speak of something else.
    fn of_a_link(path: &Path, error: io::Error) -> io::Error {
        if fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink()) {
            io::Error::other("it is a symbolic link")
        } else {
            error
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
            .open(path(places, lock))
            .map_err(|error| of_a_link(&path(places, lock), error))?;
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
            Err(error) => return Err(of_a_link(path, error)),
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

    pub fn core_process(_places: &Places) -> Option<u32> {
        None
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
        require_private(path, current_uid()?)
    }

    /// refuses what is not a folder of the user `uid` alone, and gives the system's
    /// error where there is nothing to look at.
    pub fn require_private(path: &Path, uid: u32) -> io::Result<()> {
        let found = fs::symlink_metadata(path)?;
        if found.is_dir() && found.uid() == uid && found.mode() & 0o7777 == 0o700 {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "{} is not a private directory of the current user",
                path.display()
            )))
        }
    }

    pub fn folder_fault(places: &Places) -> Option<io::Error> {
        // where the user cannot be told, nothing can be said of the folder
        let uid = current_uid().ok()?;
        require_private(places.folder(), uid)
            .err()
            .filter(|error| error.kind() != io::ErrorKind::NotFound)
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsStr;
    use std::fs;
    use std::io;
    use std::num::NonZeroU8;
    use std::path::PathBuf;

    use interprocess::os::windows::ToWtf16;
    use interprocess::os::windows::named_pipe::{
        PipeListener, PipeListenerOptions, PipeMode, pipe_mode,
    };
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;
    use winsafe::{self as w, co};

    use super::{Lock, record};
    use crate::connection::windows::current_user_sid;
    use crate::places::Places;

    /// `ERROR_ACCESS_DENIED`, which creating a second first instance of a pipe gives.
    const ERROR_ACCESS_DENIED: i32 = 5;

    /// `ERROR_PIPE_BUSY`, which creating an instance beyond the limit gives.
    const ERROR_PIPE_BUSY: i32 = 231;

    /// `STILL_ACTIVE`, the exit code of a process that has not ended.
    const STILL_ACTIVE: u32 = 259;

    #[derive(Debug)]
    pub struct Holder {
        /// the record of the core's process, for the core's lock only
        record: Option<PathBuf>,
        _pipe: PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>,
    }

    impl Drop for Holder {
        /// runs before the pipe is closed, so a core that released its lock has left
        /// no record behind.
        fn drop(&mut self) {
            if let Some(record) = &self.record {
                // one that stays is not believed once its process has ended
                let _ = fs::remove_file(record);
            }
        }
    }

    /// writes the record of this process, which has just taken the core's lock. one
    /// that cannot be written leaves the process unnamed, and stops no core.
    fn record_this_process(places: &Places) -> PathBuf {
        let path = places.core_process_file();
        if let Ok((started, ..)) = w::HPROCESS::GetCurrentProcess().GetProcessTimes() {
            let _ = fs::write(
                &path,
                record::written(std::process::id(), u64::from(started)),
            );
        }
        path
    }

    /// when the process `pid` started, while it runs.
    fn running_since(pid: u32) -> Option<u64> {
        let process =
            w::HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        // an ended process can still be opened while another holds a handle to it
        if process.GetExitCodeProcess().ok()? != STILL_ACTIVE {
            return None;
        }
        let (started, ..) = process.GetProcessTimes().ok()?;
        Some(u64::from(started))
    }

    pub fn core_process(places: &Places) -> Option<u32> {
        let written = fs::read_to_string(places.core_process_file()).ok()?;
        record::named(&written, running_since)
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
            Ok(pipe) => Ok(Some(Holder {
                record: (lock == Lock::Core).then(|| record_this_process(places)),
                _pipe: pipe,
            })),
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

    /// the folder is not looked at here; a channel that cannot be reached is
    /// reported as that.
    pub fn folder_fault(_places: &Places) -> Option<io::Error> {
        None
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
    fn a_record_names_its_process_only_with_the_time_it_started() {
        let written = record::written(41, 7);
        let runs = |pid: u32| (pid == 41).then_some(7);
        assert_eq!(record::named(&written, runs), Some(41));
        // the id is another process's now, or nobody's
        assert_eq!(record::named(&written, |_| Some(8)), None);
        assert_eq!(record::named(&written, |_| None), None);
        for part in ["", "41", "41 ", "41 7", "4 1 7\n", "41 x\n"] {
            assert_eq!(record::named(part, |_| Some(7)), None, "{part:?}");
        }
    }

    /// the pipe of the core's lock cannot be asked who holds it, so the holder's
    /// record says it, and only while the process that wrote it runs.
    #[cfg(windows)]
    #[test]
    fn the_holder_of_the_cores_lock_is_named_only_while_it_runs() {
        use std::process::{Command, Stdio};

        use winsafe::{self as w, co};

        let (places, root) = places("named");
        prepare(&places).unwrap();
        assert_eq!(core_process(&places), None);
        let start = try_take(&places, Lock::Start).unwrap().unwrap();
        assert_eq!(core_process(&places), None);
        drop(start);
        let held = try_take(&places, Lock::Core).unwrap().unwrap();
        assert_eq!(core_process(&places), Some(std::process::id()));
        drop(held);
        assert_eq!(core_process(&places), None);
        assert!(!places.core_process_file().exists());

        // the command reads its input, so it runs until it is ended here, and
        // `child` keeps a handle to it, so that it can still be opened after that
        let mut child = Command::new("cmd")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let id = child.id();
        let process =
            w::HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, id).unwrap();
        let (started, ..) = process.GetProcessTimes().unwrap();
        let started = u64::from(started);
        // what is named when a core has left this record behind
        let left = |started| {
            let written = record::written(id, started);
            std::fs::write(places.core_process_file(), written).unwrap();
            core_process(&places)
        };
        let (runs, reused) = (left(started), left(started + 1));
        child.kill().unwrap();
        child.wait().unwrap();
        let ended = left(started);
        assert_eq!(runs, Some(id));
        assert_eq!(reused, None);
        assert_eq!(ended, None);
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
