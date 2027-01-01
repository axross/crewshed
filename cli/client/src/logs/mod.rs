//! the core and an offline command read the same private files.

mod files;
mod follow;
pub use files::NamedLog;
pub use follow::{Cursor, LogUpdate, StreamMask};
#[cfg(test)]
mod tests;

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::connection::MAX_MESSAGE_BYTES;
use crate::envelope::{Id, JsonRpc, Outcome, Response};
use crate::error::{ReasonCode, RpcError};
use crate::params::LogParams;
use files::{Directory, LogError};

pub fn is_log_name(name: &str) -> bool {
    files::is_log_name(name)
}

#[derive(Serialize, JsonSchema)]
pub struct LogPath {
    pub path: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct LogList {
    pub logs: Vec<String>,
}

#[derive(Default, Serialize, Deserialize, JsonSchema)]
pub struct LogRead {
    pub log: Option<String>,
    pub lines: String,
}

type Failure = Box<RpcError>;

pub const READ_DIRECTLY: &str = "Run `crewshed logs path` to read the files directly.";

pub fn display(text: &str) -> Result<String, Failure> {
    Ok(files::display_text(text)?.0)
}

pub fn display_path(path: &str) -> Result<String, Failure> {
    Ok(files::display_path(path)?)
}

impl From<LogError> for Failure {
    fn from(error: LogError) -> Self {
        Box::new(match error {
            LogError::InvalidParameter => RpcError::of(
                ReasonCode::InvalidParameter,
                "invalid core log name",
                "Choose a name from `crewshed logs list`.",
            ),
            LogError::UnknownLog => RpcError::of(
                ReasonCode::UnknownLog,
                "no such core log",
                "Choose a name from `crewshed logs list`.",
            ),
            LogError::TooLarge => RpcError::of(
                ReasonCode::AnswerTooLarge,
                "the log answer exceeds 16 MiB",
                READ_DIRECTLY,
            ),
            LogError::Unreadable => RpcError::of(
                ReasonCode::OperationFailed,
                "cannot read the private core logs",
                "Check UTF-8 encoding and permissions in the folder shown by `crewshed logs path`.",
            ),
        })
    }
}

fn directory(path: &Path) -> Result<Directory<'_>, Failure> {
    Ok(Directory {
        path,
        #[cfg(unix)]
        uid: crate::connection::unix::current_uid().map_err(LogError::from)?,
    })
}

// an offline read has the same budget as the first call after the handshake.
// count the empty result and its newline separately from the escaped contents.
fn check_size(id: Option<&Id>, empty: serde_json::Value, content: usize) -> Result<(), Failure> {
    let response = Response {
        jsonrpc: JsonRpc::V2,
        id: Some(id.cloned().unwrap_or_else(|| Id::Number(2.into()))),
        outcome: Outcome::Result(empty),
    };
    let bytes = serde_json::to_vec(&response).map_err(|_| LogError::Unreadable)?;
    if bytes.len() + content + 1 > MAX_MESSAGE_BYTES {
        return Err(LogError::TooLarge.into());
    }
    Ok(())
}

pub fn list(path: &Path, id: Option<&Id>) -> Result<LogList, Failure> {
    let logs = directory(path)?.list()?;
    // the names are ASCII with no escapes. each has two quotes and all but one a comma.
    let bytes = logs
        .iter()
        .map(|name| name.len() + 3)
        .sum::<usize>()
        .saturating_sub(1);
    check_size(id, json!({"logs":[]}), bytes)?;
    Ok(LogList { logs })
}

pub fn read(
    path: &Path,
    params: &LogParams,
    active: Option<&str>,
    id: Option<&Id>,
) -> Result<LogRead, Failure> {
    let Some(log) = directory(path)?.read(params.log.as_deref(), active)? else {
        return Ok(LogRead::default());
    };
    check_size(id, json!({"log":log.name,"lines":""}), log.encoded_content)?;
    Ok(LogRead {
        log: Some(log.name),
        lines: log.text,
    })
}
