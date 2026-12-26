//! whether this process runs inside a sandbox, which a core started from here would
//! stay in. a client looks before it starts one or says that none runs, and a core
//! looks before it takes a lock. a check that fails counts as a sandbox.

/// what the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sandbox {
    Outside,
    Inside,
    /// the check failed, with why.
    Unknown(String),
}

/// the words by which a test of the command line or of the core answers the check; a
/// debug build only.
#[cfg(debug_assertions)]
pub const TEST_WORDS: [&str; 3] = ["outside", "inside", "failed"];

/// the answer that one of [`TEST_WORDS`] stands for.
#[cfg(debug_assertions)]
#[must_use]
pub fn of_test_word(word: &str) -> Sandbox {
    match word {
        "inside" => Sandbox::Inside,
        "failed" => Sandbox::Unknown("the test says that it fails".to_string()),
        _ => Sandbox::Outside,
    }
}

/// checks this process. it can take a moment, since on macOS it runs a program.
#[must_use]
pub fn check() -> Sandbox {
    platform::check()
}

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

/// Linux is no supported host: it runs the core only in the tests.
#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    pub(super) fn check() -> super::Sandbox {
        super::Sandbox::Outside
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::time::Duration;

    use super::Sandbox;
    use crate::tool;

    /// a sandbox that denies anything lets no other be applied inside it, so applying
    /// one that allows everything fails there. one that denies nothing is not seen.
    const ARGS: [&str; 3] = ["-p", "(version 1)(allow default)", "/usr/bin/true"];

    /// what `sandbox-exec` ends with where it cannot apply a sandbox.
    const CANNOT_APPLY: i32 = 71;

    const WITHIN: Duration = Duration::from_secs(5);

    pub(super) fn check() -> Sandbox {
        match tool::run("/usr/bin/sandbox-exec", &ARGS, WITHIN) {
            Ok(ran) if ran.code == Some(0) => Sandbox::Outside,
            Ok(ran) if ran.code == Some(CANNOT_APPLY) => Sandbox::Inside,
            Ok(ran) => Sandbox::Unknown(format!("sandbox-exec ended with {}", ran.failure())),
            Err(error) => Sandbox::Unknown(format!("sandbox-exec cannot be run: {error}")),
        }
    }
}

#[cfg(windows)]
mod windows {
    use winsafe::{self as w, co};

    use super::Sandbox;

    /// a restricted token or an app container.
    pub(super) fn check() -> Sandbox {
        match restricted_or_contained() {
            Ok(true) => Sandbox::Inside,
            Ok(false) => Sandbox::Outside,
            Err(error) => Sandbox::Unknown(format!("the process token cannot be read: {error}")),
        }
    }

    fn restricted_or_contained() -> w::SysResult<bool> {
        let token = w::HPROCESS::GetCurrentProcess().OpenProcessToken(co::TOKEN::QUERY)?;
        // the call answers "no" and a failure alike, and tells them apart by the
        // thread's last error, which an earlier call could have left
        w::SetLastError(co::ERROR::SUCCESS);
        if token.IsTokenRestricted()? {
            return Ok(true);
        }
        match token.GetTokenInformation(co::TOKEN_INFORMATION_CLASS::IsAppContainer)? {
            w::TokenInfo::IsAppContainer(contained) => Ok(*contained != 0),
            _ => Err(co::ERROR::INVALID_DATA),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tests_run_outside_a_sandbox() {
        assert_eq!(check(), Sandbox::Outside);
    }
}
