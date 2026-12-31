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
        let mut names = Vec::new();
        let mut bytes = 0;
        self.visit(None, |name, _| {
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
        if requested.is_some_and(|name| !is_log_name(name)) {
            return Err(LogError::InvalidParameter);
        }
        let mut selected: Option<(String, OpenLog)> = None;
        self.visit(requested, |name, file| {
            let priority = |name: &str| Some(name) == active;
            if selected
                .as_ref()
                .is_none_or(|(latest, _)| (priority(&name), &name) > (priority(latest), latest))
            {
                selected = Some((name, file));
            }
            Ok(())
        })?;
        let Some((name, file)) = selected else {
            return if requested.is_some() {
                Err(LogError::UnknownLog)
            } else {
                Ok(None)
            };
        };
        if requested.is_none() && active.is_some_and(|active| active != name) {
            return Err(LogError::Unreadable);
        }
        let mut bytes = Vec::new();
        file.take(MAX_MESSAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_MESSAGE_BYTES {
            return Err(LogError::TooLarge);
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| LogError::Unreadable)?;
        let (text, encoded_content) = display_text(text)?;
        Ok(Some(Log {
            name,
            text,
            encoded_content,
        }))
    }

    fn visit(
        &self,
        target: Option<&str>,
        mut accept: impl FnMut(String, OpenLog) -> Result<(), LogError>,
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
            if let Some(file) = self.open(&entry.path())? {
                accept(name, file)?;
            }
        }
        Ok(())
    }
}

pub(super) fn display_text(text: &str) -> Result<(String, usize), LogError> {
    const TOKEN_PREFIXES: [&str; 6] = ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_"];
    const MIN_TOKEN_BODY: usize = 16;
    let separator = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    let mut out = String::with_capacity(text.len());
    // after sanitizing, only quotes, backslashes and newlines need JSON escapes.
    let mut escapes = 0;
    for part in text.split_inclusive(separator) {
        let word = part.trim_end_matches(separator);
        if word.len() >= MIN_TOKEN_BODY
            && TOKEN_PREFIXES.iter().any(|prefix| {
                word.split_once(prefix)
                    .is_some_and(|(_, body)| body.len() >= MIN_TOKEN_BODY)
            })
        {
            out.push_str("<masked>");
        } else {
            out.push_str(word);
        }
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
    Ok((out, encoded_content))
}

#[cfg(unix)]
type OpenLog = fs::File;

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
