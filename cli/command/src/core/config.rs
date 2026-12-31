use std::cell::RefCell;
use std::io::{self, Read};
use std::path::Path;

use crewshed_client::VERSION;
use crewshed_client::connection::CallError;
use crewshed_client::error::{Problem, ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::params::{
    ConfigApplyParams, ConfigCheckParams, ConfigEditParams, ConfigReloadParams, NoParams,
};
use crewshed_client::result::{ConfigApplied, ConfigCheck, ConfigRead, OrPreview, PoolEffect};
use crewshed_config::MAX_CONFIG_BYTES;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::time::Instant;

use super::{
    Failure, READ_WITHIN, core_program, ensure_started, no_core, offline, operations, read_by,
    require, unanswered,
};
use crate::args::{ConfigSource, ConfigWrite, Invocation};
use crate::output::{Output, preview_words};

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
        None => offline::examine(invocation, &finder.places, None, offline::show).await?,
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
            offline::examine(invocation, &finder.places, file, offline::check).await?
        }
    };
    report(result, output)
}

#[derive(Serialize)]
#[serde(untagged)]
enum Change {
    Apply(ConfigApplyParams),
    Edit(ConfigEditParams),
    Reload(ConfigReloadParams),
}

pub(super) async fn write(
    finder: &Finder,
    invocation: &Invocation,
    asked: &ConfigWrite,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    let file = if let ConfigSource::File(path) = &asked.source {
        let path = path.clone();
        match tokio::task::spawn_blocking(move || read_file(&path)).await {
            Ok(Ok(text)) => Some(text),
            Ok(Err(message)) => {
                return Err(Box::new(RpcError::of(
                    ReasonCode::ConfigInvalid,
                    message,
                    "Provide a UTF-8 TOML file of at most 1 MiB.",
                )));
            }
            Err(_) => return Ok(output.fault("the file reader stopped unexpectedly")),
        }
    } else {
        None
    };
    let deadline = Instant::now() + READ_WITHIN;
    let reached = if asked.preview {
        read_by(deadline, async {
            finder.find().await?.ok_or_else(|| Box::new(no_core()))
        })
        .await?
    } else {
        ensure_started(finder.clone(), core_program(invocation), output).await?
    };
    let method = match &asked.source {
        ConfigSource::File(_) => "config.apply",
        ConfigSource::Edits(_) => "config.edit",
        ConfigSource::Reload => "config.reload",
    };
    require(&reached, method, output)?;
    let mut change = if let Some(file) = file {
        Change::Apply(ConfigApplyParams {
            file,
            revision: asked.revision.clone(),
            create: asked.revision.is_none(),
            preview: asked.preview,
            accept: asked.accept.clone(),
            request_key: asked.request_key.clone(),
        })
    } else {
        let revision = if let Some(revision) = &asked.revision {
            revision.clone()
        } else {
            let current: ConfigRead = read_by(
                if asked.preview {
                    deadline
                } else {
                    Instant::now() + READ_WITHIN
                },
                async {
                    reached
                        .connection
                        .call("config.read", &NoParams {})
                        .await
                        .map_err(unanswered)
                },
            )
            .await?;
            let Some(revision) = current.revision else {
                let reason = match current.status.as_str() {
                    "missing" => ReasonCode::NoConfiguration,
                    "invalid" => ReasonCode::ConfigInvalid,
                    _ => ReasonCode::ConfigUnusable,
                };
                let mut error = RpcError::of(
                    reason,
                    "cannot read a revision of config.toml",
                    "Run `crewshed config show` and check the file.",
                );
                error.data.problems = Some(current.problems);
                error.data.problems_omitted = Some(current.problems_omitted);
                return Err(Box::new(error));
            };
            revision
        };
        if let ConfigSource::Edits(edits) = &asked.source {
            Change::Edit(ConfigEditParams {
                revision,
                edits: edits.clone(),
                preview: asked.preview,
                accept: asked.accept.clone(),
                request_key: asked.request_key.clone(),
            })
        } else {
            Change::Reload(ConfigReloadParams {
                revision,
                preview: asked.preview,
                accept: asked.accept.clone(),
                request_key: asked.request_key.clone(),
            })
        }
    };
    let too_long = || {
        Box::new(RpcError::of(
            ReasonCode::MessageTooLong,
            "the encoded request exceeds 4 MiB",
            "Reduce the configuration size and try again.",
        ))
    };
    if asked.preview {
        let answer: OrPreview<ConfigApplied> = read_by(deadline, async {
            reached
                .connection
                .call(method, &change)
                .await
                .map_err(|error| match error {
                    CallError::TooLong => too_long(),
                    other => unanswered(other),
                })
        })
        .await?;
        let OrPreview::Preview { preview } = &answer else {
            return Err(unanswered(CallError::BadAnswer));
        };
        output.result(&answer, &preview_words(preview));
        return Ok(output.done());
    }
    let mut answer = reached
        .connection
        .call::<_, ConfigApplied>(method, &change)
        .await;
    if let Err(error) = &answer
        && let Some(accept) = operations::confirmation(error, &asked.accept, method, output).await?
    {
        match &mut change {
            Change::Apply(params) => params.accept = accept,
            Change::Edit(params) => params.accept = accept,
            Change::Reload(params) => params.accept = accept,
        }
        answer = reached.connection.call(method, &change).await;
    }
    let result = answer.map_err(|error| match error {
        CallError::TooLong => too_long(),
        other => operations::changed(other),
    })?;
    if result.operation.method != method {
        return Err(operations::changed(CallError::BadAnswer));
    }
    operations::finish(
        finder,
        reached,
        operations::Completion::Config(result),
        asked.no_wait,
        output,
        waited,
    )
    .await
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
    if let Some(changes) = &result.effects {
        effects(
            &mut lines,
            changes,
            result.repositories_released.as_deref().unwrap_or_default(),
        );
    } else {
        lines.push("Effects on running pools are unavailable.".into());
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

pub(super) fn effects(lines: &mut Vec<String>, changes: &[PoolEffect], released: &[String]) {
    if changes.is_empty() {
        lines.push("No pool changes.".into());
    }
    for effect in changes {
        let stop = if effect.stops_runners {
            " (stops active runners)"
        } else {
            ""
        };
        lines.push(format!(
            "{:?}  {}  {} to {} runners{stop}",
            effect.pool, effect.change, effect.runners_before, effect.runners_after
        ));
    }
    for repository in released {
        lines.push(format!("Released repository {repository:?}"));
    }
}
