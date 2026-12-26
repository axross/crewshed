//! one attempt to start a core: its identifier, and the reason that a core leaves
//! under it when it refuses or ends while it starts. a client reads the reason of its
//! own attempt and no other, and only the user can read the folder that holds it.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::RpcError;
use crate::places::Places;

/// the most characters of an identifier.
const MAX_ID_CHARS: usize = 64;

/// the most bytes of a reason that are read.
const MAX_REASON_BYTES: u64 = 64 * 1024;

/// an identifier that no other attempt has: the time and a random number.
#[must_use]
pub fn new_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    // std seeds each `RandomState` from the system's randomness
    let random = RandomState::new().hash_one((now, std::process::id()));
    format!("{:x}-{random:016x}", now.as_secs())
}

/// whether `id` is one that [`new_id`] could have made, so that it names a file in
/// the folder of the attempts and nothing else.
#[must_use]
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}

/// makes the folder of the attempts and removes what earlier ones left. the holder of
/// the start lock calls it before it starts a core. on Unix the Crewshed folder must
/// be there.
///
/// # Errors
///
/// the folder cannot be made, or is not this user's alone.
pub fn prepare(places: &Places) -> io::Result<()> {
    let directory = places.attempts_directory();
    #[cfg(unix)]
    crate::lock::private_directory(&directory)?;
    #[cfg(windows)]
    fs::create_dir_all(&directory)?;
    for entry in fs::read_dir(&directory)? {
        // a file that cannot be removed is never read: its name is of another attempt
        let _ = fs::remove_file(entry?.path());
    }
    Ok(())
}

fn file(places: &Places, id: &str) -> PathBuf {
    places.attempts_directory().join(format!("{id}.json"))
}

/// leaves `reason` under the attempt `id`, whole or not at all. it makes no folder:
/// without one, no client waits for the reason.
///
/// # Errors
///
/// `id` is no identifier, or the file cannot be written.
pub fn leave(places: &Places, id: &str, reason: &RpcError) -> io::Result<()> {
    if !is_id(id) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let text = serde_json::to_vec(reason).map_err(io::Error::other)?;
    let unfinished = places.attempts_directory().join(format!("{id}.tmp"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    io::Write::write_all(&mut options.open(&unfinished)?, &text)?;
    fs::rename(&unfinished, file(places, id))
}

/// the reason left under the attempt `id`, which is removed once it is read; `None`
/// while there is none.
#[must_use]
pub fn take(places: &Places, id: &str) -> Option<RpcError> {
    let path = file(places, id);
    let mut text = Vec::new();
    let opened = fs::File::open(&path).ok()?;
    io::Read::read_to_end(&mut io::Read::take(opened, MAX_REASON_BYTES), &mut text).ok()?;
    let _ = fs::remove_file(&path);
    serde_json::from_slice(&text).ok()
}

#[cfg(test)]
#[cfg(debug_assertions)]
mod tests {
    use super::*;
    use crate::error::{ErrorData, ReasonCode, code};

    fn places(name: &str) -> (Places, PathBuf) {
        let root = std::env::temp_dir().join(format!("cs-try-{}-{name}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let places = Places::for_tests(&root);
        crate::lock::prepare(&places).unwrap();
        prepare(&places).unwrap();
        (places, root)
    }

    fn reason(message: &str) -> RpcError {
        RpcError {
            code: code::SERVER_ERROR,
            message: message.to_string(),
            data: ErrorData::new(ReasonCode::StoreFailed),
        }
    }

    #[test]
    fn a_reason_is_read_once_and_only_by_its_own_attempt() {
        let (places, root) = places("own");
        let (mine, earlier) = (new_id(), new_id());
        assert_ne!(mine, earlier);
        leave(&places, &earlier, &reason("earlier")).unwrap();
        assert_eq!(take(&places, &mine), None);
        leave(&places, &mine, &reason("mine")).unwrap();
        assert_eq!(take(&places, &mine), Some(reason("mine")));
        assert_eq!(take(&places, &mine), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_earlier_attempts_left_is_removed_before_the_next_one() {
        let (places, root) = places("sweep");
        let earlier = new_id();
        leave(&places, &earlier, &reason("earlier")).unwrap();
        prepare(&places).unwrap();
        let left = fs::read_dir(places.attempts_directory()).unwrap().count();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(left, 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_reason_is_readable_by_its_user_only() {
        use std::os::unix::fs::MetadataExt;
        let (places, root) = places("mode");
        let id = new_id();
        leave(&places, &id, &reason("why")).unwrap();
        let file = fs::metadata(file(&places, &id)).unwrap().mode() & 0o777;
        let folder = fs::metadata(places.attempts_directory()).unwrap().mode() & 0o777;
        fs::remove_dir_all(root).unwrap();
        assert_eq!((file, folder), (0o600, 0o700));
    }

    #[test]
    fn a_name_that_leaves_the_folder_is_no_identifier() {
        for bad in ["", "../x", "a/b", "A", "x", &"0".repeat(65)] {
            assert!(!is_id(bad), "{bad}");
        }
        assert!(is_id(&new_id()));
    }
}
