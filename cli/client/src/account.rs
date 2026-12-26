//! what the system holds of this user's account: the folders, and on macOS the user
//! ID. they are not taken from the environment, which a caller can have changed: a
//! client would then look for a core where none puts its channel, and would start one
//! that it never finds.

#[cfg(any(target_os = "macos", all(test, unix)))]
use std::path::PathBuf;

/// the most that the tool which reads the account is given.
#[cfg(target_os = "macos")]
const WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// a Mac user's entry of the account database.
#[cfg(any(target_os = "macos", all(test, unix)))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Account {
    pub uid: u32,
    pub home: PathBuf,
}

/// the entry that `id -P` prints: name, password, user, group, class, change,
/// expiry, full name, home directory and shell, between colons. a full name can hold a
/// colon of its own, so the user is counted from the start and the home directory
/// from the end.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn parsed(entry: &str) -> Option<Account> {
    let fields: Vec<&str> = entry.trim_end_matches('\n').split(':').collect();
    let &[_, _, uid, _, _, _, _, _, .., home, _] = fields.as_slice() else {
        return None;
    };
    let home = PathBuf::from(home);
    home.is_absolute().then_some(Account {
        uid: uid.parse().ok()?,
        home,
    })
}

/// this user's entry, read once. `std` has no call for it that does not believe
/// `HOME`, and `unsafe` is forbidden, so a tool of the system reads it.
///
/// # Errors
///
/// the tool cannot be run, or does not give the entry, as inside a sandbox that keeps
/// it from the account database.
#[cfg(target_os = "macos")]
pub(crate) fn of_this_user() -> std::io::Result<&'static Account> {
    use std::io;
    use std::sync::OnceLock;

    static ACCOUNT: OnceLock<Account> = OnceLock::new();
    if let Some(account) = ACCOUNT.get() {
        return Ok(account);
    }
    let failed = |why: String| io::Error::other(format!("the account cannot be read: {why}"));
    let ran = crate::tool::run("/usr/bin/id", &["-P"], WITHIN)
        .map_err(|error| failed(format!("id cannot be run: {error}")))?;
    let read = (ran.code == Some(0))
        .then(|| parsed(&ran.stdout))
        .flatten()
        .ok_or_else(|| failed(format!("id -P ended with {}", ran.failure())))?;
    Ok(ACCOUNT.get_or_init(|| read))
}

/// this user's folder for the data of programs on this computer, as `%LOCALAPPDATA%`
/// is in a new terminal.
///
/// # Errors
///
/// Windows does not tell it.
#[cfg(windows)]
pub(crate) fn local_app_data() -> std::io::Result<std::path::PathBuf> {
    use winsafe::{self as w, co};

    let failed = |call: &str, error: &dyn std::fmt::Display| {
        std::io::Error::other(format!("{call} failed: {error}"))
    };
    // with the token, the folder is put together from the account, and not from the
    // variables of this process
    let token = w::HPROCESS::GetCurrentProcess()
        .OpenProcessToken(co::TOKEN::QUERY | co::TOKEN::IMPERSONATE | co::TOKEN::DUPLICATE)
        .map_err(|error| failed("OpenProcessToken", &error))?;
    w::SHGetKnownFolderPath(
        &co::KNOWNFOLDERID::LocalAppData,
        co::KF::DONT_VERIFY,
        Some(&token),
    )
    .map(std::path::PathBuf::from)
    .map_err(|error| failed("SHGetKnownFolderPath", &error))
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    #[test]
    fn the_home_and_the_user_are_read_from_the_accounts_entry() {
        assert_eq!(
            parsed("a:********:501:20::0:0:A B:/Users/a:/bin/zsh\n"),
            Some(Account {
                uid: 501,
                home: PathBuf::from("/Users/a"),
            })
        );
        // a full name with a colon of its own
        assert_eq!(
            parsed("a:********:501:20::0:0:A: B:/Users/a:/bin/zsh\n"),
            Some(Account {
                uid: 501,
                home: PathBuf::from("/Users/a"),
            })
        );
        for other in [
            "",
            "a:*:501:20::0:0:A:/Users/a",
            "a:*:x:20::0:0:A:/Users/a:/bin/zsh",
            "a:*:501:20::0:0:A::/bin/zsh",
            "a:*:501:20::0:0:A:Users/a:/bin/zsh",
        ] {
            assert_eq!(parsed(other), None, "{other}");
        }
    }
}
