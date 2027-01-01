use crewshed_client::connection::CallError;
use crewshed_client::error::ReasonCode;
use crewshed_client::find::Finder;
use crewshed_client::logs::{self, LogList, LogPath, LogRead};
use crewshed_client::params::{LogParams, NoParams};

use super::{Failure, online, unanswered};
use crate::output::Output;

mod follow;
pub(super) use follow::follow;

pub(super) fn path(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let path =
        logs::display_path(&finder.places.log_directory().to_string_lossy())?.replace('\n', "�");
    let answer = LogPath { path };
    output.result(&answer, &answer.path);
    Ok(output.done())
}

async fn offline<T: Send + 'static>(
    finder: &Finder,
    read: impl FnOnce(&std::path::Path) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let folder = finder.places.log_directory().to_owned();
    tokio::task::spawn_blocking(move || read(&folder))
        .await
        .map_err(|_| {
            Box::new(crewshed_client::error::RpcError::of(
                ReasonCode::CoreFault,
                "the log reader stopped unexpectedly",
                crate::output::REPORT_A_DEFECT,
            ))
        })?
}

pub(super) async fn list(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let result: LogList = match online(finder, "logs.list", &NoParams {}, output).await? {
        Some(result) => result,
        None => offline(finder, |folder| logs::list(folder, None)).await?,
    };
    if !result.logs.iter().all(|name| logs::is_log_name(name)) {
        return Err(unanswered(CallError::BadAnswer));
    }
    if result.logs.is_empty() {
        output.verbatim(&result, "");
    } else {
        output.result(&result, &result.logs.join("\n"));
    }
    Ok(output.done())
}

pub(super) async fn show(
    finder: &Finder,
    params: &LogParams,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let result: LogRead = match online::<LogRead>(finder, "logs.read", params, output).await {
        Ok(Some(mut result)) => {
            if result
                .log
                .as_deref()
                .is_some_and(|name| !logs::is_log_name(name))
                || (params.log.is_some() && result.log != params.log)
                || (result.log.is_none() && !result.lines.is_empty())
            {
                return Err(unanswered(CallError::BadAnswer));
            }
            result.lines = logs::display(&result.lines)?;
            result
        }
        Ok(None) => {
            let params = params.clone();
            offline(finder, move |folder| {
                logs::read(folder, &params, None, None)
            })
            .await?
        }
        Err(mut error) => {
            if error.data.reason == ReasonCode::AnswerTooLarge.into() {
                error.data.next_step = Some(logs::READ_DIRECTLY.into());
            }
            return Err(error);
        }
    };
    output.verbatim(&result, &result.lines);
    Ok(output.done())
}
