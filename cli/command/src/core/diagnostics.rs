use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::result::{DiagnosticList, DiagnosticPath, DiagnosticPaths, diagnostic_label};

use super::{Failure, QUERY_WITHIN, ask, offline};
use crate::args::Invocation;
use crate::output::Output;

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
    let answer: DiagnosticList = ask(finder, "diagnostics.list", output).await?;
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
