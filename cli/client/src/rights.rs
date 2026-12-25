//! whether this process has administrator rights on Windows, which a core does not
//! run with. a client looks before it starts one, and a core looks before it takes a
//! lock. a way to drop the rights belongs to the client's start, after which the core
//! has the user's ordinary rights and passes.

use crate::error::{ReasonCode, RpcError};

/// why a process gets no core, in the words that a client and a core both say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: ReasonCode,
    pub message: String,
    pub next_step: &'static str,
}

impl From<Refusal> for Box<RpcError> {
    fn from(refusal: Refusal) -> Self {
        Box::new(RpcError::of(
            refusal.reason,
            refusal.message,
            refusal.next_step,
        ))
    }
}

/// refuses a process that has administrator rights. `answer` stands in for the
/// system's in the tests; a release build has none to give.
///
/// # Errors
///
/// the process has administrator rights, or they cannot be read.
pub fn refuse_administrator(answer: Option<bool>) -> Result<(), Refusal> {
    let administrator = match answer {
        Some(answer) => answer,
        None => platform::administrator().map_err(|error| Refusal {
            reason: ReasonCode::OperationFailed,
            message: format!("the core cannot be started: the rights cannot be read: {error}"),
            next_step: "Try `crewshed core start` again.",
        })?,
    };
    if !administrator {
        return Ok(());
    }
    Err(Refusal {
        reason: ReasonCode::CannotDropRights,
        message: "this terminal has administrator rights, which cannot be dropped, and a core \
                  runs with the user's ordinary rights only"
            .to_string(),
        next_step: "Run `crewshed core start` in an ordinary terminal.",
    })
}

#[cfg(windows)]
use windows as platform;

/// no other system has the rights that Windows gives an administrator's terminal.
#[cfg(not(windows))]
mod platform {
    pub(super) fn administrator() -> Result<bool, std::convert::Infallible> {
        Ok(false)
    }
}

#[cfg(windows)]
mod windows {
    use winsafe::{self as w, co};

    /// whether the token of this process is elevated.
    pub(super) fn administrator() -> w::SysResult<bool> {
        let token = w::HPROCESS::GetCurrentProcess().OpenProcessToken(co::TOKEN::QUERY)?;
        match token.GetTokenInformation(co::TOKEN_INFORMATION_CLASS::Elevation)? {
            w::TokenInfo::Elevation(elevation) => Ok(elevation.TokenIsElevated()),
            _ => Err(co::ERROR::INVALID_DATA),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_administrator_is_refused_and_another_is_not() {
        let refusal = refuse_administrator(Some(true)).unwrap_err();
        assert_eq!(refusal.reason, ReasonCode::CannotDropRights);
        assert_eq!(refuse_administrator(Some(false)), Ok(()));
    }
}
