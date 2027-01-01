//! the service and the offline reader see the same files. the writer has
//! already masked its secrets before putting the lines on disk.

use std::fs;
use std::io::{self, Read};
use std::path::Path;

use crate::connection::MAX_MESSAGE_BYTES;

pub(super) struct Directory<'a> {
    pub path: &'a Path,
    #[cfg(unix)]
    pub uid: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum LogError {
    InvalidParameter,
    UnknownLog,
    TooLarge,
    Unreadable,
}

impl From<io::Error> for LogError {
    fn from(_: io::Error) -> Self {
        Self::Unreadable
    }
}

pub(super) struct Log {
    pub name: String,
    pub text: String,
    pub encoded_content: usize,
    pub position: Position,
    pub replace: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Position {
    file: (u64, u64),
    offset: u64,
    // only a fixed token prefix can cross a read boundary.
    prefix: &'static str,
    pub incomplete: bool,
}

// Keep the opened file alive so its identity cannot be recycled during
// a handoff. A fresh lookup still checks the name and permissions.
pub struct NamedLog {
    handle: OpenLog,
}

impl NamedLog {
    pub fn open(folder: &Path, name: &str) -> Result<Self, super::Failure> {
        if !is_log_name(name) {
            return Err(LogError::InvalidParameter.into());
        }
        let mut selected = None;
        super::directory(folder)?.visit(Some(name), |_, handle| {
            selected = Some(Self { handle });
            Ok(())
        })?;
        selected.ok_or_else(|| LogError::UnknownLog.into())
    }

    pub(super) fn start(&self) -> Result<Position, LogError> {
        Ok(Position {
            file: file_id(&self.handle)?,
            offset: 0,
            prefix: "",
            incomplete: false,
        })
    }

    pub fn check(&self, current: &Self) -> Result<(), super::Failure> {
        if self.start()?.file != current.start()?.file {
            return Err(LogError::UnknownLog.into());
        }
        Ok(())
    }
}

pub(super) fn is_log_name(name: &str) -> bool {
    if !(32..=41).contains(&name.len()) {
        return false;
    }
    let Some((stamp, pid)) = name
        .strip_prefix("crewshed-")
        .and_then(|part| part.strip_suffix(".log"))
        .and_then(|part| part.split_once('-'))
    else {
        return false;
    };
    stamp.len() == 17
        && (1..=10).contains(&pid.len())
        && stamp.bytes().all(|b| b.is_ascii_digit())
        && pid.bytes().all(|b| b.is_ascii_digit())
}

impl Directory<'_> {
    pub fn list(&self) -> Result<Vec<String>, LogError> {
        self.names(|_| true)
    }

    // Only the cursor can skip opening a file it won't select. A public
    // listing and every actual read still check the opened file.
    pub(super) fn names(&self, check: impl Fn(&str) -> bool) -> Result<Vec<String>, LogError> {
        let mut names = Vec::new();
        let mut bytes = 0;
        self.entries(None, |name, path| {
            if check(&name) && self.open(path)?.is_none() {
                return Ok(());
            }
            bytes += name.len();
            if bytes > MAX_MESSAGE_BYTES {
                return Err(LogError::TooLarge);
            }
            names.push(name);
            Ok(())
        })?;
        names.sort_unstable_by(|a, b| b.cmp(a));
        Ok(names)
    }

    pub fn read(
        &self,
        requested: Option<&str>,
        active: Option<&str>,
    ) -> Result<Option<Log>, LogError> {
        self.read_from(requested, active, None)
    }

    pub fn read_from(
        &self,
        requested: Option<&str>,
        active: Option<&str>,
        position: Option<Position>,
    ) -> Result<Option<Log>, LogError> {
        if requested.is_some_and(|name| !is_log_name(name)) {
            return Err(LogError::InvalidParameter);
        }
        let mut selected: Option<(String, OpenLog)> = None;
        self.visit(requested.or(active), |name, file| {
            if selected.as_ref().is_none_or(|(latest, _)| &name > latest) {
                selected = Some((name, file));
            }
            Ok(())
        })?;
        let Some((name, mut file)) = selected else {
            if requested.is_some() {
                return Err(LogError::UnknownLog);
            }
            if active.is_some() {
                // an empty answer is valid only when no eligible log remains.
                self.visit(None, |_, _| Err(LogError::Unreadable))?;
            }
            return Ok(None);
        };
        let identity = file_id(&file)?;
        if position.is_some_and(|at| at.file != identity) {
            return Err(if requested.is_some() {
                LogError::UnknownLog
            } else {
                LogError::Unreadable
            });
        }
        let start = match position {
            Some(at) if seek(&mut file, at.offset)? => Some(at),
            _ => None,
        };
        let mut bytes = Vec::new();
        file.take(MAX_MESSAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_MESSAGE_BYTES {
            return Err(LogError::TooLarge);
        }
        let mut incomplete = false;
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) => text,
            Err(error) if start.is_some() && error.error_len().is_none() => {
                incomplete = true;
                bytes.truncate(error.valid_up_to());
                std::str::from_utf8(&bytes).map_err(|_| LogError::Unreadable)?
            }
            Err(_) => return Err(LogError::Unreadable),
        };
        let (text, encoded_content, prefix) = fragment(text, start.map_or("", |at| at.prefix))?;
        Ok(Some(Log {
            name,
            text,
            encoded_content,
            position: Position {
                file: identity,
                offset: start.map_or(0, |at| at.offset) + bytes.len() as u64,
                prefix,
                incomplete,
            },
            replace: start.is_none(),
        }))
    }

    fn visit(
        &self,
        target: Option<&str>,
        mut accept: impl FnMut(String, OpenLog) -> Result<(), LogError>,
    ) -> Result<(), LogError> {
        self.entries(target, |name, path| {
            if let Some(file) = self.open(path)? {
                accept(name, file)?;
            }
            Ok(())
        })
    }

    fn entries(
        &self,
        target: Option<&str>,
        mut accept: impl FnMut(String, &Path) -> Result<(), LogError>,
    ) -> Result<(), LogError> {
        #[cfg(unix)]
        {
            let folder = match fs::symlink_metadata(self.path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                result => result?,
            };
            if !folder.is_dir()
                || !private(&folder, self.uid, 0o700)
                || self
                    .path
                    .ancestors()
                    .filter(|p| !p.as_os_str().is_empty())
                    .any(|p| fs::symlink_metadata(p).map_or(true, |meta| is_link(&meta)))
            {
                return Err(LogError::Unreadable);
            }
        }
        #[cfg(windows)]
        let Some(_handles) = pin_directories(self.path)? else {
            return Ok(());
        };
        for entry in fs::read_dir(self.path)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !is_log_name(&name) || target.is_some_and(|wanted| name != wanted) {
                continue;
            }
            let meta = match entry.metadata() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                result => result?,
            };
            if !meta.is_file() || is_link(&meta) {
                continue;
            }
            accept(name, &entry.path())?;
            if target.is_some() {
                break;
            }
        }
        Ok(())
    }
}

pub(super) fn display_text(text: &str) -> Result<(String, usize), LogError> {
    let (text, encoded, _) = fragment(text, "")?;
    Ok((text, encoded))
}

pub(super) fn fragment(
    text: &str,
    prefix: &'static str,
) -> Result<(String, usize, &'static str), LogError> {
    sanitize(text, prefix, 0)
}

pub(super) fn display_path(path: &str) -> Result<String, LogError> {
    Ok(sanitize(path, "", 16)?.0)
}

fn sanitize(
    text: &str,
    mut prefix: &'static str,
    minimum: usize,
) -> Result<(String, usize, &'static str), LogError> {
    const TOKEN_PREFIXES: [&str; 6] = ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_"];
    let separator = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    let mut out = String::with_capacity(text.len());
    // after sanitizing, only quotes, backslashes and newlines need JSON escapes.
    let mut escapes = 0;
    for part in text.split_inclusive(separator) {
        let word = part.trim_end_matches(separator);
        let continued;
        let joined = if prefix.is_empty() {
            word
        } else {
            continued = format!("{prefix}{word}");
            continued.as_str()
        };
        let open = part.len() == word.len();
        let masked = if joined.len() >= minimum.max(4) {
            TOKEN_PREFIXES.into_iter().find(|token| {
                joined
                    .split_once(token)
                    .is_some_and(|(_, body)| body.len() >= minimum)
            })
        } else {
            None
        };
        let hidden = !prefix.is_empty() && TOKEN_PREFIXES.contains(&prefix);
        if hidden || masked.is_some() {
            if !hidden {
                out.push_str("<masked>");
            }
        } else {
            out.push_str(word);
        }
        prefix = if !open {
            ""
        } else if hidden {
            prefix
        } else if let Some(token) = masked {
            token
        } else {
            TOKEN_PREFIXES
                .into_iter()
                .flat_map(|token| (1..token.len()).filter_map(|end| token.get(..end)))
                .filter(|start| joined.ends_with(start))
                .max_by_key(|start| start.len())
                .unwrap_or("")
        };
        if let Some(c) = part.chars().next_back().filter(|&c| separator(c)) {
            if matches!(c, '"' | '\\' | '\n') {
                escapes += 1;
            }
            let bidi = matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            out.push(if bidi || (c.is_control() && c != '\n') {
                '�'
            } else {
                c
            });
        }
        if out.len() + escapes + 2 > MAX_MESSAGE_BYTES {
            return Err(LogError::TooLarge);
        }
    }
    let encoded_content = out.len() + escapes;
    Ok((out, encoded_content, prefix))
}

#[cfg(unix)]
type OpenLog = fs::File;

#[cfg(unix)]
fn file_id(file: &OpenLog) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata()?;
    Ok((meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn file_id(file: &OpenLog) -> io::Result<(u64, u64)> {
    let meta = file
        .0
        .GetFileInformationByHandle()
        .map_err(io::Error::other)?;
    Ok((u64::from(meta.dwVolumeSerialNumber), meta.nFileIndex()))
}

#[cfg(unix)]
fn seek(file: &mut OpenLog, offset: u64) -> io::Result<bool> {
    use std::io::{Seek, SeekFrom};
    if file.metadata()?.len() < offset {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(offset))?;
    Ok(true)
}

#[cfg(windows)]
fn seek(file: &mut OpenLog, offset: u64) -> io::Result<bool> {
    if file.0.GetFileSizeEx().map_err(io::Error::other)? < offset {
        return Ok(false);
    }
    file.0
        .SetFilePointerEx(
            i64::try_from(offset).map_err(io::Error::other)?,
            winsafe::co::FILE_STARTING_POINT::BEGIN,
        )
        .map_err(io::Error::other)?;
    Ok(true)
}

#[cfg(unix)]
fn private(meta: &fs::Metadata, uid: u32, mode: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.uid() == uid && meta.mode() & 0o7777 == mode
}

#[cfg(unix)]
fn is_link(meta: &fs::Metadata) -> bool {
    meta.is_symlink()
}

#[cfg(unix)]
impl Directory<'_> {
    fn open(&self, path: &Path) -> io::Result<Option<OpenLog>> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

        #[cfg(target_os = "macos")]
        let flags = libc::O_NOFOLLOW_ANY | libc::O_NONBLOCK;
        #[cfg(not(target_os = "macos"))]
        let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
        let file = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(flags)
            .open(path)
        {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound
                ) || e.raw_os_error() == Some(libc::ELOOP) =>
            {
                return Ok(None);
            }
            result => result?,
        };
        let meta = file.metadata()?;
        Ok(
            (meta.is_file() && meta.nlink() == 1 && private(&meta, self.uid, 0o600))
                .then_some(file),
        )
    }
}

#[cfg(windows)]
// OPEN_REPARSE_POINT protects only the last component. keep each parent
// open without write or delete sharing until the last file has been opened.
fn pin_directories(path: &Path) -> io::Result<Option<Vec<fs::File>>> {
    use std::os::windows::fs::OpenOptionsExt;
    use winsafe::co;

    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut handles = Vec::new();
    for directory in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let handle = match fs::OpenOptions::new()
            .read(true)
            .share_mode(co::FILE_SHARE::READ.raw())
            .custom_flags(
                (co::FILE_FLAG::BACKUP_SEMANTICS | co::FILE_FLAG::OPEN_REPARSE_POINT).raw(),
            )
            .open(directory)
        {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        let meta = handle.metadata()?;
        if !meta.is_dir() || is_link(&meta) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        handles.push(handle);
    }
    Ok(Some(handles))
}

#[cfg(windows)]
fn is_link(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & winsafe::co::FILE_ATTRIBUTE::REPARSE_POINT.raw() != 0
}

#[cfg(all(test, windows))]
impl Directory<'_> {
    pub(super) fn try_replacing_ancestor(&self, parent: &Path, moved: &Path) -> io::Result<()> {
        let mut attempted = false;
        self.visit(None, |_, _| {
            attempted = true;
            assert!(fs::rename(parent, moved).is_err());
            Ok(())
        })
        .map_err(|_| io::Error::other("could not visit the test log"))?;
        assert!(attempted);
        Ok(())
    }
}

#[cfg(windows)]
struct OpenLog(winsafe::guard::CloseHandleGuard<winsafe::HFILE>);

#[cfg(windows)]
impl Read for OpenLog {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0
            .ReadFile(buf)
            .map(|n| n as usize)
            .map_err(io::Error::other)
    }
}

#[cfg(windows)]
impl Directory<'_> {
    fn open(&self, path: &Path) -> io::Result<Option<OpenLog>> {
        use winsafe::{HFILE, co};
        let name = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
        let (file, _) = match HFILE::CreateFile(
            name,
            co::GENERIC::READ,
            Some(co::FILE_SHARE::READ | co::FILE_SHARE::WRITE | co::FILE_SHARE::DELETE),
            None,
            co::DISPOSITION::OPEN_EXISTING,
            co::FILE_ATTRIBUTE::NORMAL,
            Some(co::FILE_FLAG::OPEN_REPARSE_POINT),
            None,
            None,
        ) {
            Err(co::ERROR::FILE_NOT_FOUND | co::ERROR::ACCESS_DENIED) => return Ok(None),
            result => result.map_err(io::Error::other)?,
        };
        let meta = file
            .GetFileInformationByHandle()
            .map_err(io::Error::other)?;
        let excluded = co::FILE_ATTRIBUTE::DIRECTORY | co::FILE_ATTRIBUTE::REPARSE_POINT;
        Ok(
            (file.GetFileType().map_err(io::Error::other)? == co::FILE_TYPE::DISK
                && meta.nNumberOfLinks == 1
                && !meta.dwFileAttributes.has(excluded))
            .then_some(OpenLog(file)),
        )
    }
}
