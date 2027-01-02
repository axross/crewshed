use std::cell::RefCell;
use std::time::Duration;

use crewshed_client::connection::CallError;
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::loss::{Accept, Loss};
use crewshed_client::params::{CollectParams, NoParams, Params};
use crewshed_client::result::{
    DiagnosticList, DiagnosticPath, DiagnosticPaths, OneOperation, OrPreview, diagnostic_label,
};
use tokio::time::Instant;

use super::{
    Failure, core_program, ensure_started, no_core, offline, operations, prompt, read_by, require,
    terminals, unanswered,
};
use crate::args::Invocation;
use crate::output::{Output, preview_words};

const QUERY_WITHIN: Duration = Duration::from_secs(25);
const COLLECT: &str = "diagnostics.collect";

fn check_preview(preview: &Loss) -> Result<(), Failure> {
    for item in &preview.evidence {
        if !item.within_limits()
            || diagnostic_label(&item.name)? != item.name
            || diagnostic_label(&item.pool)? != item.pool
        {
            return Err(unanswered(CallError::BadAnswer));
        }
    }
    for row in &preview.export_room {
        if diagnostic_label(&row.pool)? != row.pool {
            return Err(unanswered(CallError::BadAnswer));
        }
    }
    Ok(())
}

fn checked_error(error: CallError) -> CallError {
    if let CallError::Core(ref refusal) = error
        && let Some(loss) = &refusal.data.preview
        && check_preview(loss).is_err()
    {
        return CallError::BadAnswer;
    }
    error
}

async fn before_start(output: &mut Output<'_>) -> Result<Accept, Failure> {
    let question = "No core runs. The core attempts removal even if export fails.\n\
        Start a core and run diagnostics collect on all eligible evidence? [y/N]";
    if terminals() && prompt(output, question).await {
        return Ok(Accept::Any);
    }
    Err(Box::new(RpcError::of(
        ReasonCode::NotConfirmed,
        "diagnostics collect was not confirmed",
        "Start the core to preview the loss, confirm on a terminal or use --yes.",
    )))
}

pub(super) async fn collect(
    finder: &Finder,
    invocation: &Invocation,
    mut params: CollectParams,
    no_wait: bool,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) -> Result<u8, Failure> {
    output.quiet_json();
    if params.preview {
        let answer: OrPreview<OneOperation> = read_by(Instant::now() + QUERY_WITHIN, async {
            let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
            require(&reached, COLLECT, output)?;
            reached
                .connection
                .call(COLLECT, &params)
                .await
                .map_err(checked_error)
                .map_err(unanswered)
        })
        .await?;
        let OrPreview::Preview { preview } = &answer else {
            return Err(unanswered(CallError::BadAnswer));
        };
        check_preview(preview)?;
        output.result(&answer, &preview_words(preview));
        return Ok(output.done());
    }

    let reached = if let Some(reached) = finder.find().await? {
        reached
    } else {
        if params.accept == Accept::Nothing {
            params.accept = before_start(output).await?;
        }
        ensure_started(finder.clone(), core_program(invocation), output).await?
    };
    require(&reached, COLLECT, output)?;
    let request = async |params: &CollectParams| {
        reached
            .connection
            .call::<_, OneOperation>(COLLECT, params)
            .await
            .map_err(checked_error)
    };
    let mut answer = request(&params).await;
    if let Err(error) = &answer
        && let Some(accept) =
            operations::confirmation(error, &params.accept, COLLECT, output).await?
    {
        params.accept = accept;
        params
            .check()
            .map_err(|_| unanswered(CallError::BadAnswer))?;
        answer = request(&params).await;
    }
    let done = answer.map_err(operations::changed)?;
    if done.operation.method != COLLECT {
        return Err(operations::changed(CallError::BadAnswer));
    }
    operations::finish(
        finder,
        reached,
        operations::Completion::One(done),
        no_wait,
        output,
        waited,
    )
    .await
}

pub(super) async fn path(
    finder: &Finder,
    invocation: &Invocation,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let read = offline::examine(invocation, &finder.places, None, std::convert::identity);
    let file = tokio::time::timeout(QUERY_WITHIN, read)
        .await
        .map_err(|_| {
            Box::new(RpcError::of(
                ReasonCode::OperationFailed,
                "the local configuration read timed out",
                "Check access to config.toml and the diagnostic folders.",
            ))
        })??;
    let mut pools = Vec::new();
    if let Some(plan) = file.plan {
        for entry in plan.entries {
            if let Some(directory) = entry.diagnostic_directory {
                pools.push(DiagnosticPath {
                    pool: diagnostic_label(&entry.name)?,
                    directory: diagnostic_label(&directory)?,
                });
            }
        }
    } else if file.status != "missing" {
        return Err(Box::new(RpcError::of(
            ReasonCode::ConfigInvalid,
            "the local configuration cannot supply diagnostic paths",
            "Run `crewshed config check` and correct config.toml.",
        )));
    }
    let paths = DiagnosticPaths { pools };
    let words = paths
        .pools
        .iter()
        .map(|row| format!("{}  {}\n", row.pool, row.directory))
        .collect::<String>();
    output.verbatim(&paths, &words);
    Ok(output.done())
}

fn count(number: Option<u32>) -> String {
    number.map_or_else(|| "unknown".into(), |n| n.to_string())
}

pub(super) async fn list(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let method = "diagnostics.list";
    let answer: DiagnosticList = read_by(Instant::now() + QUERY_WITHIN, async {
        let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
        require(&reached, method, output)?;
        reached
            .connection
            .call(method, &NoParams {})
            .await
            .map_err(unanswered)
    })
    .await?;
    let answer = answer.for_display()?;
    let mut words = String::new();
    for row in &answer.pools {
        let directory = row.directory.as_deref().unwrap_or("manual recovery");
        words.push_str(&format!(
            "{}  {directory}  bundles {}  remaining {}\n",
            row.pool,
            count(row.bundles),
            count(row.remaining)
        ));
        for name in &row.retained {
            words.push_str(&format!("  retained  {name}\n"));
        }
    }
    output.verbatim(&answer, &words);
    Ok(output.done())
}
