use std::io::{self, Read};
use std::path::Path;

use crewshed_client::VERSION;
use crewshed_client::connection::CallError;
use crewshed_client::error::{Problem, ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::params::{ConfigCheckParams, NoParams};
use crewshed_client::result::{ConfigCheck, ConfigRead};
use crewshed_config::MAX_CONFIG_BYTES;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::time::Instant;

use super::{Failure, READ_WITHIN, offline, read_by, require, unanswered};
use crate::args::Invocation;
use crate::output::Output;

async fn online<T: DeserializeOwned>(
    finder: &Finder,
    method: &str,
    params: &impl Serialize,
    output: &mut Output<'_>,
) -> Result<Option<T>, Failure> {
    let query = async {
        let Ok(Some(reached)) = finder.find().await else {
            return Ok(None);
        };
        if reached.connection.hello().version != VERSION {
            return Ok(None);
        }
        require(&reached, method, output)?;
        match reached.connection.call(method, params).await {
            Ok(answer) => Ok(Some(answer)),
            Err(CallError::Silent | CallError::Closed | CallError::TooLong) => Ok(None),
            Err(error) => Err(unanswered(error)),
        }
    };
    let answer = read_by(Instant::now() + READ_WITHIN, query).await;
    match answer {
        Err(error) if error.data.reason != ReasonCode::CoreSilent.into() => Err(error),
        Ok(Some(result)) => Ok(Some(result)),
        _ => {
            output.note("the core could not be used. Reading the configuration offline.");
            Ok(None)
        }
    }
}

fn problems(lines: &mut Vec<String>, problems: &[Problem], omitted: u32) {
    for problem in problems {
        let line = problem
            .line
            .map_or_else(String::new, |line| format!("line {line}  "));
        let path = problem.path.as_deref().unwrap_or_default();
        lines.push(format!("{line}{path}  {}", problem.message));
    }
    if omitted != 0 {
        lines.push(format!("{omitted} more problems omitted."));
    }
}

pub(super) async fn show(
    finder: &Finder,
    invocation: &Invocation,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let result: ConfigRead = match online(finder, "config.read", &NoParams {}, output).await? {
        Some(result) => result,
        None => offline::show(offline::examine(invocation, &finder.places, None).await?),
    };
    let mut lines = vec![format!("config.toml  {}", result.status)];
    if let Some(revision) = &result.revision {
        lines.push(format!("Revision  {revision}"));
    }
    for (key, value) in &result.settings {
        lines.push(format!("{key} = {value}"));
    }
    for (index, pool) in result.pools.iter().enumerate() {
        lines.push(format!("pool[{index}]  {pool}"));
    }
    problems(&mut lines, &result.problems, result.problems_omitted);
    output.result(&result, &lines.join("\n"));
    Ok(output.done())
}

fn read_file(path: &Path) -> Result<String, &'static str> {
    let mut text = String::new();
    let mut read =
        |reader: &mut dyn Read| reader.take(MAX_CONFIG_BYTES + 1).read_to_string(&mut text);
    if path == Path::new("-") {
        read(&mut io::stdin().lock())
    } else {
        std::fs::File::open(path).and_then(|mut file| read(&mut file))
    }
    .map_err(|_| "Cannot read the proposed configuration as UTF-8.")?;
    if text.len() as u64 > MAX_CONFIG_BYTES {
        return Err("The proposed configuration exceeds 1 MiB.");
    }
    Ok(text)
}

pub(super) async fn check(
    finder: &Finder,
    invocation: &Invocation,
    path: Option<&Path>,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let params = if let Some(path) = path {
        let path = path.to_owned();
        match tokio::task::spawn_blocking(move || read_file(&path)).await {
            Ok(Ok(file)) => ConfigCheckParams::File { file },
            Ok(Err(message)) => {
                return report(
                    ConfigCheck {
                        valid: false,
                        problems: vec![Problem {
                            path: None,
                            line: None,
                            message: message.into(),
                        }],
                        problems_omitted: 0,
                        effects: None,
                        repositories_released: None,
                    },
                    output,
                );
            }
            Err(_) => return Ok(output.fault("the file reader stopped unexpectedly")),
        }
    } else {
        ConfigCheckParams::Disk {}
    };
    let result = match online(finder, "config.check", &params, output).await? {
        Some(result) => result,
        None => {
            let file = match params {
                ConfigCheckParams::File { file } => Some(file),
                _ => None,
            };
            offline::check(offline::examine(invocation, &finder.places, file).await?)
        }
    };
    report(result, output)
}

fn report(result: ConfigCheck, output: &mut Output<'_>) -> Result<u8, Failure> {
    let mut lines = vec![
        if result.valid {
            "Valid configuration."
        } else {
            "Invalid configuration."
        }
        .to_string(),
    ];
    problems(&mut lines, &result.problems, result.problems_omitted);
    if let Some(effects) = &result.effects {
        if effects.is_empty() {
            lines.push("No pool changes.".into());
        }
        for effect in effects {
            let stop = if effect.stops_runners {
                " (stops running runners)"
            } else {
                ""
            };
            lines.push(format!(
                "{:?}  {}  {} to {} runners{stop}",
                effect.pool, effect.change, effect.runners_before, effect.runners_after
            ));
        }
    } else {
        lines.push("Effects on running pools are unavailable.".into());
    }
    for repository in result.repositories_released.iter().flatten() {
        lines.push(format!("Released repository {repository:?}"));
    }
    output.result(&result, &lines.join("\n"));
    if !result.valid {
        let mut error = RpcError::of(
            ReasonCode::ConfigInvalid,
            "the configuration is invalid",
            "Correct the reported problems and check again.",
        );
        if output.json() {
            error.data.problems = Some(result.problems);
            error.data.problems_omitted = Some(result.problems_omitted);
        }
        return Err(Box::new(error));
    }
    Ok(output.done())
}
