//! Marshal stood in for under a test root: its instance lock held, or one that cannot
//! be looked at. its names are built from parts, so that a bulk rename cannot change
//! the code and the tests together.

use std::cell::RefCell;
use std::path::Path;

use crewshed_core::instance::marshal::MarshalLock;
use crewshed_core::instance::roots::Roots;
use crewshed_core::runtime::fake::MemoryLog;
use crewshed_core::runtime::log::{Log, Masks};

pub const PRODUCT: &str = concat!("Mar", "shal");

/// the lock file's name in a test root.
#[cfg(unix)]
pub const LOCK_FILE: &str = concat!(".mar", "shal-instance.lock");

/// the lock under `root`, as the code under test looks at it.
pub fn lock(root: &Path) -> MarshalLock {
    Roots::for_tests(root).marshal_lock()
}

/// a Marshal that runs: it holds its lock under a test root until dropped.
pub struct Running {
    #[cfg(unix)]
    file: std::fs::File,
    #[cfg(windows)]
    _pipe: interprocess::os::windows::named_pipe::PipeListener<
        interprocess::os::windows::named_pipe::pipe_mode::Bytes,
        interprocess::os::windows::named_pipe::pipe_mode::Bytes,
    >,
}

#[cfg(unix)]
pub fn run(root: &Path) -> Running {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(LOCK_FILE))
        .unwrap();
    file.lock().unwrap();
    Running { file }
}

#[cfg(unix)]
impl Drop for Running {
    fn drop(&mut self) {
        // unlocked, as a child forked meanwhile would keep a closed file's lock
        let _ = self.file.unlock();
    }
}

/// the pipe Marshal holds under a test root, which carries the root's suffix.
#[cfg(windows)]
pub fn run(root: &Path) -> Running {
    use interprocess::os::windows::named_pipe::{PipeListenerOptions, PipeMode, pipe_mode};

    let name = Roots::for_tests(root)
        .lock_pipe_name()
        .replace("crewshed-instance", concat!("mar", "shal-instance"));
    let pipe = PipeListenerOptions::new()
        .path(std::ffi::OsStr::new(&name))
        .mode(PipeMode::Bytes)
        .create_duplex::<pipe_mode::Bytes>()
        .unwrap();
    Running { _pipe: pipe }
}

/// a log beside which Marshal starts at the first line that holds `at`, so that a test
/// can have it start in the middle of a run; it runs until the log is dropped.
pub struct StartsAt<'a> {
    log: &'a MemoryLog,
    root: &'a Path,
    at: Option<&'a str>,
    running: RefCell<Option<Running>>,
}

impl<'a> StartsAt<'a> {
    pub fn new(log: &'a MemoryLog, root: &'a Path, at: Option<&'a str>) -> Self {
        Self {
            log,
            root,
            at,
            running: RefCell::new(None),
        }
    }

    fn line(&self, line: &str) {
        if self.at.is_some_and(|at| line.contains(at)) && self.running.borrow().is_none() {
            *self.running.borrow_mut() = Some(run(self.root));
        }
    }
}

impl Log for StartsAt<'_> {
    fn info(&self, line: &str) {
        self.line(line);
        self.log.info(line);
    }

    fn warn(&self, line: &str) {
        self.line(line);
        self.log.warn(line);
    }

    fn masks(&self) -> &Masks {
        self.log.masks()
    }
}

/// the whole refusal while Marshal holds its lock, ending in `action`.
pub fn held(action: &str) -> String {
    format!(
        "{PRODUCT} is running on this computer, and both products name job containers after \
         the pool; quit {PRODUCT}, {action}"
    )
}

pub const START_AGAIN: &str = "then start the runners again";
pub const BUILD_AGAIN: &str = "then start the build again";
pub const CHANGE_AGAIN: &str = "then make the change again";
pub const BY_ITSELF: &str = "and the pool starts by itself";

/// the whole refusal for a lock under `root` that is not a file that can be looked at,
/// made by putting a directory where the file would be.
#[cfg(unix)]
pub fn unreadable(root: &Path, action: &str) -> String {
    format!(
        "whether {PRODUCT} is running on this computer cannot be told, and both products name \
         job containers after the pool; quit {PRODUCT}, {action} ({PRODUCT}'s lock could not \
         be examined: {}: not a regular file)",
        root.join(LOCK_FILE).display()
    )
}
