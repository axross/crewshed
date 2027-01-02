use std::cell::RefCell;

use crewshed_client::VERSION;
use crewshed_client::connection::CallError;
use crewshed_client::error::{Category, ErrorData, ReasonCode, RpcError};
use crewshed_client::find::{Finder, Reached};
use crewshed_client::loss::Accept;
use crewshed_client::operation::{Operation, OperationState};
use crewshed_client::params::{CancelParams, NoParams, OperationParams, StartParams, StopParams};
use crewshed_client::result::{
    ConfigApplied, OneOperation, Operations, OrPreview, StopWithoutAnswer, diagnostic_label,
};
use crewshed_client::stop;
use tokio::time::Instant;

use super::{
    Failure, core_program, ensure_started, no_core, prompt, read_by, require, runners, terminals,
    unanswered,
};
use crate::args::{Invocation, Stop};
use crate::output::{Output, REPORT_A_DEFECT, preview_words};

fn prepare_collection(operation: &mut Operation) -> Result<(), Failure> {
    if let Some(pools) = operation
        .result
        .as_mut()
        .and_then(|report| report.pools.as_mut())
    {
        for pool in pools {
            pool.pool = diagnostic_label(&pool.pool)?;
            for outcome in &mut pool.outcomes {
                outcome.name = diagnostic_label(&outcome.name)?;
                outcome.export = diagnostic_label(&outcome.export)?;
            }
        }
    }
    Ok(())
}

/// what a person reads of an operation.
fn described(operation: &Operation) -> String {
    let state = match operation.state {
        OperationState::Running => "runs",
        OperationState::Succeeded => "succeeded",
        OperationState::Failed => "failed",
        OperationState::Cancelled => "was cancelled",
    };
    let mut words = format!("Operation {}, {}, {state}.", operation.id, operation.method);
    if let Some(progress) = &operation.progress {
        words.push_str(&format!(" {}", progress.message));
    }
    if let Some(report) = &operation.result {
        if let Some(revision) = &report.revision {
            words.push_str(&format!(" Revision {revision}."));
        }
        if let Some(applied) = report.applied {
            words.push_str(if applied {
                " Configuration applied."
            } else {
                " Configuration not applied."
            });
        }
        for job in report.failed_jobs.iter().flatten() {
            words.push_str(&format!("\nFailed job: {} slot {}", job.pool, job.slot));
        }
        for item in report.leftovers.iter().flatten() {
            words.push_str(&format!("\nLeft behind: {} {}", item.kind, item.name));
        }
        for item in report.removed.iter().flatten() {
            words.push_str(&format!("\nRemoved: {} {}", item.kind, item.name));
        }
        if report.stop_failed == Some(true) {
            words.push_str("\nThe batch stop failed.");
        }
        if let Some(pools) = &report.pools {
            if pools.is_empty() {
                words.push_str("\nNo evidence to collect.");
            }
            for pool in pools {
                words.push_str(&format!(
                    "\nPool {:?}  Bundles written {}  Targets removed {}",
                    pool.pool, pool.written, pool.removed
                ));
                for item in &pool.outcomes {
                    words.push_str(&format!(
                        "\n  {:?}  Export {:?}  Removed {}",
                        item.name,
                        item.export,
                        if item.removed { "yes" } else { "no" }
                    ));
                }
            }
        }
    }
    if let Some(error) = &operation.error {
        let reason = serde_json::to_string(&error.reason).unwrap_or_default();
        words.push_str(&format!(" Reason: {reason}."));
    }
    words
}

/// the success of a stop whose answer did not arrive: the core said that it ends, and
/// it released its lock.
async fn ended_without_an_answer(
    finder: &Finder,
    reached: &mut Reached,
    output: &mut Output<'_>,
) -> Result<u8, Box<RpcError>> {
    let ended = stop::gone(
        &finder.places,
        &finder.client,
        &reached.connection.hello().run_id,
        &mut reached.notifications,
        stop::GONE_WITHIN,
    )
    .await?;
    if !ended.notified {
        return Err(Box::new(RpcError::of(
            ReasonCode::AnswerLost,
            "the connection ended before the core answered the stop",
            "Run `crewshed core status` before another request.",
        )));
    }
    output.note("the core ended, and its answer was lost, so the details are missing");
    output.result(
        &StopWithoutAnswer {
            core_running: ended.replacement,
        },
        if ended.replacement {
            "The core has stopped. Another core is running."
        } else {
            "The core has stopped."
        },
    );
    Ok(output.done())
}

pub(super) async fn list(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
    require(&reached, "operations.list", output)?;
    let mut list: Operations = reached
        .connection
        .call("operations.list", &NoParams {})
        .await
        .map_err(unanswered)?;
    for operation in &mut list.operations {
        prepare_collection(operation)?;
    }
    let words = if list.operations.is_empty() {
        "No operations.".to_string()
    } else {
        list.operations
            .iter()
            .map(described)
            .collect::<Vec<_>>()
            .join("\n")
    };
    output.result(&list, &words);
    Ok(output.done())
}

pub(super) async fn inspect(
    finder: &Finder,
    params: &OperationParams,
    follow: bool,
    deadline: Instant,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    let (reached, result) = read_by(deadline, async {
        let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
        require(&reached, "operations.get", output)?;
        let result: OneOperation = reached
            .connection
            .call("operations.get", params)
            .await
            .map_err(unanswered)?;
        Ok((reached, result))
    })
    .await?;
    finish(
        finder,
        reached,
        Completion::One(result),
        !follow,
        output,
        waited,
    )
    .await
}

pub(super) async fn start(
    finder: Finder,
    invocation: &Invocation,
    request_key: Option<String>,
    no_wait: bool,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    let reached = ensure_started(finder.clone(), core_program(invocation), output).await?;
    require(&reached, "runners.start", output)?;
    let params = StartParams {
        request_key,
        ..StartParams::default()
    };
    let result = reached
        .connection
        .call("runners.start", &params)
        .await
        .map_err(changed)?;
    finish(
        &finder,
        reached,
        Completion::One(result),
        no_wait,
        output,
        waited,
    )
    .await
}

pub(super) fn changed(error: CallError) -> Failure {
    match error {
        CallError::Closed | CallError::Silent | CallError::BadAnswer => Box::new(RpcError::of(
            ReasonCode::AnswerLost,
            "the core's answer was lost and the request may have taken effect",
            "Run `crewshed operations list` before trying again.",
        )),
        other => unanswered(other),
    }
}

pub(super) async fn confirmation(
    error: &CallError,
    accepted: &Accept,
    method: &str,
    output: &mut Output<'_>,
) -> Result<Option<Accept>, Failure> {
    if let CallError::Core(error) = error
        && error.data.category == Category::ConfirmationRequired
        && accepted == &Accept::Nothing
        && let Some(loss) = &error.data.preview
    {
        if terminals()
            && prompt(
                output,
                &format!("{}\nProceed with {method}? [y/N]", preview_words(loss)),
            )
            .await
        {
            return Ok(Some(Accept::Loss(*loss.clone())));
        }
        let mut refusal = RpcError::of(
            ReasonCode::NotConfirmed,
            "the request was not confirmed",
            "Use --preview to check the loss, then confirm on a terminal or use --yes.",
        );
        refusal.data.preview = Some(loss.clone());
        return Err(Box::new(refusal));
    }
    Ok(None)
}

pub(super) async fn cancel(
    finder: &Finder,
    mut params: CancelParams,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    let method = "operations.cancel";
    let mut reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
    require(&reached, method, output)?;
    let mut answered: Result<OrPreview<OneOperation>, _> = if params.preview {
        reached.connection.call(method, &params).await
    } else {
        with_progress(
            &mut reached,
            method,
            &params,
            &params.operation,
            output,
            waited,
        )
        .await
    };
    if !params.preview
        && let Err(error) = &answered
        && let Some(accept) = confirmation(error, &params.accept, method, output).await?
    {
        params.accept = accept;
        answered = with_progress(
            &mut reached,
            method,
            &params,
            &params.operation,
            output,
            waited,
        )
        .await;
    }
    let answer = answered.map_err(if params.preview { unanswered } else { changed })?;
    match &answer {
        OrPreview::Preview { preview } if params.preview => {
            output.result(&answer, &preview_words(preview))
        }
        OrPreview::Done(done)
            if !params.preview
                && done.operation.id == params.operation
                && done.operation.state != OperationState::Running =>
        {
            output.result(done, &described(&done.operation))
        }
        _ => return Err(unanswered(CallError::BadAnswer)),
    }
    Ok(output.done())
}

pub(super) async fn stop(
    finder: &Finder,
    invocation: &Invocation,
    method: &str,
    asked: &Stop,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    let mut reached = if method == "runners.restart" && !asked.preview {
        ensure_started(finder.clone(), core_program(invocation), output).await?
    } else if let Some(reached) = finder.find().await? {
        reached
    } else if method == "runners.restart" {
        return Err(Box::new(no_core()));
    } else {
        output.note("no core runs, so there is nothing to stop");
        output.result(
            &StopWithoutAnswer {
                core_running: false,
            },
            "No core runs.",
        );
        return Ok(output.done());
    };
    require(&reached, method, output)?;
    let mut params = StopParams {
        mode: asked.mode,
        wait_limit_seconds: asked.wait_limit_seconds,
        preview: asked.preview,
        accept: asked.accept.clone(),
        request_key: asked.request_key.clone(),
    };
    if asked.preview {
        let answer: OrPreview<OneOperation> = reached
            .connection
            .call(method, &params)
            .await
            .map_err(unanswered)?;
        let OrPreview::Preview { preview } = &answer else {
            return Err(unanswered(CallError::BadAnswer));
        };
        output.result(&answer, &preview_words(preview));
        return Ok(output.done());
    }
    // a refusal with accept=none already contains the preview. a second refusal
    // means the loss changed and must reach the caller.
    let mut answered = reached.connection.call(method, &params).await;
    if let Err(error) = &answered
        && let Some(accept) = confirmation(error, &params.accept, method, output).await?
    {
        params.accept = accept;
        answered = reached.connection.call(method, &params).await;
    }
    let result = match answered {
        Ok(result) => result,
        Err(CallError::Closed | CallError::Silent) if method == "core.stop" => {
            return ended_without_an_answer(finder, &mut reached, output).await;
        }
        Err(error) => return Err(changed(error)),
    };
    finish(
        finder,
        reached,
        Completion::One(result),
        asked.no_wait,
        output,
        waited,
    )
    .await
}

async fn wait(
    reached: &mut Reached,
    params: &OperationParams,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<OneOperation, CallError> {
    with_progress(
        reached,
        "operations.wait",
        params,
        &params.operation,
        output,
        waited,
    )
    .await
}

async fn with_progress<R: serde::de::DeserializeOwned>(
    reached: &mut Reached,
    method: &str,
    params: &impl serde::Serialize,
    operation: &str,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<R, CallError> {
    let hello = reached.connection.hello();
    let request = reached.connection.call(method, params);
    let progress = async {
        if hello.version == VERSION && hello.topics.iter().any(|topic| topic == "state") {
            runners::progress(
                &reached.connection,
                &mut reached.notifications,
                operation,
                output,
                waited,
            )
            .await;
        } else if method == "operations.cancel"
            && hello.methods.iter().any(|name| name == "operations.get")
        {
            // without state updates, only the core can verify the ID for an
            // interruption. the cancellation never waits for this read.
            let wanted = OperationParams {
                operation: operation.to_string(),
            };
            if let Ok(found) = reached
                .connection
                .call::<_, OneOperation>("operations.get", &wanted)
                .await
                && found.operation.id == operation
                && found.operation.state == OperationState::Running
            {
                *waited.borrow_mut() = Some(found.operation.id);
            }
        }
    };
    tokio::pin!(request);
    tokio::select! {
        // read a lost answer before progress consumes the core's ending notice
        biased;
        answer = &mut request => answer,
        () = progress => request.await,
    }
}

pub(super) enum Completion {
    One(OneOperation),
    Config(ConfigApplied),
}

pub(super) async fn finish(
    finder: &Finder,
    mut reached: Reached,
    mut result: Completion,
    no_wait: bool,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    let operation = match &mut result {
        Completion::One(done) => &mut done.operation,
        Completion::Config(done) => &mut done.operation,
    };
    let is_core_stop = operation.method == "core.stop";
    if !no_wait {
        *waited.borrow_mut() = Some(operation.id.clone());
    }
    if !no_wait && operation.state == OperationState::Running {
        output.note(&format!("waiting for operation {}", operation.id));
        let params = OperationParams {
            operation: operation.id.clone(),
        };
        let done = match wait(&mut reached, &params, output, waited).await {
            Ok(done) => done,
            Err(CallError::Closed | CallError::Silent) if is_core_stop => {
                return ended_without_an_answer(finder, &mut reached, output).await;
            }
            Err(error @ (CallError::Closed | CallError::Silent)) => {
                // only repeat the read, and only on the run that took the request
                let mut same = finder
                    .find()
                    .await?
                    .filter(|next| {
                        next.connection.hello().run_id == reached.connection.hello().run_id
                    })
                    .ok_or_else(|| changed(error))?;
                wait(&mut same, &params, output, waited)
                    .await
                    .map_err(changed)?
            }
            Err(error) => return Err(changed(error)),
        };
        if done.operation.id != params.operation || done.operation.method != operation.method {
            return Err(changed(CallError::BadAnswer));
        }
        *operation = done.operation;
    }
    if !no_wait && is_core_stop && operation.state == OperationState::Succeeded {
        stop::gone(
            &finder.places,
            &finder.client,
            &reached.connection.hello().run_id,
            &mut reached.notifications,
            stop::GONE_WITHIN,
        )
        .await?;
    }
    prepare_collection(operation)?;
    let operation = match result {
        Completion::One(done) => {
            output.result(&done, &described(&done.operation));
            done.operation
        }
        Completion::Config(done) => {
            let mut lines = vec![described(&done.operation)];
            if done
                .operation
                .result
                .as_ref()
                .is_none_or(|report| report.revision.is_none())
            {
                lines.push(format!("Revision  {}", done.revision));
            }
            super::config::effects(&mut lines, &done.effects, &done.repositories_released);
            output.result(&done, &lines.join("\n"));
            done.operation
        }
    };
    if no_wait {
        return Ok(output.done());
    }
    match operation.state {
        OperationState::Succeeded => Ok(output.done()),
        OperationState::Cancelled => Err(Box::new(RpcError::of(
            ReasonCode::Cancelled,
            "the operation was cancelled",
            "Run `crewshed runners status` to see what runs.",
        ))),
        OperationState::Failed => Err(Box::new(RpcError {
            code: crewshed_client::error::code::SERVER_ERROR,
            message: "the operation failed".to_string(),
            data: operation
                .error
                .map_or_else(|| ErrorData::new(ReasonCode::OperationFailed), |data| *data),
        })),
        OperationState::Running => Err(Box::new(RpcError::of(
            ReasonCode::CoreFault,
            "the core ended its wait for an operation that still runs",
            REPORT_A_DEFECT,
        ))),
    }
}
