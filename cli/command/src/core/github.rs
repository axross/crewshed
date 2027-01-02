use super::{Failure, Finder, NoParams, Output, no_core, read_by, require, unanswered};
use crewshed_client::github::Status;
use std::fmt::Write;
use std::time::Duration;
use tokio::time::Instant;

pub(super) async fn status(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    output.quiet_json();
    let method = "github.get";
    let answer: Status = read_by(Instant::now() + Duration::from_secs(30), async {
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
    if output.json() {
        output.result(&answer, "");
    } else {
        output.verbatim(&answer, &words(&answer));
    }
    Ok(output.done())
}

fn count(value: Option<u64>) -> String {
    value.map_or_else(|| "unknown".into(), |v| v.to_string())
}

fn words(answer: &Status) -> String {
    let mut lines = String::new();
    if let Some(b) = &answer.budget {
        let _ = writeln!(
            lines,
            "Budget  {} of {} left  {:?}  seen {:?}  resets {:?}",
            b.remaining, b.limit, b.level, b.seen_at, b.resets_at
        );
    } else {
        lines.push_str("Budget  unknown\n");
    }
    for repo in &answer.repositories {
        let _ = writeln!(
            lines,
            "Repository {:?}  {:?}  checked {:?}  job names {:?}",
            repo.repository,
            repo.status,
            repo.checked_at.as_deref().unwrap_or("never"),
            repo.job_names
        );
        if let Some(at) = &repo.retry_at {
            let _ = writeln!(lines, "  retry {at:?}");
        }
        if let Some(cause) = &repo.job_names_cause {
            let _ = writeln!(lines, "  job lookup {cause:?}");
        }
        if let Some(at) = &repo.job_names_retry_at {
            let _ = writeln!(lines, "  retry job lookup {at:?}");
        }
        for runner in &repo.runners {
            let _ = writeln!(lines, "  {:?}  {:?}", runner.name, runner.github);
            if let Some(job) = &runner.job {
                let _ = writeln!(
                    lines,
                    "    {:?} / {:?}  {:?}",
                    job.workflow, job.name, job.url
                );
            }
        }
    }
    for group in &answer.organizations {
        let _ = writeln!(
            lines,
            "Organization {:?}  group {:?}  {:?}  checked {:?}",
            group.organization,
            group.runner_group,
            group.status,
            group.checked_at.as_deref().unwrap_or("never")
        );
        for runner in &group.runners {
            let _ = writeln!(lines, "  {:?}  {:?}", runner.name, runner.github);
        }
    }
    for set in &answer.scale_sets {
        let _ = writeln!(
            lines,
            "Scale set {:?}  {:?}  pool {:?}  assigned {}  running {}  registered idle {}",
            set.name,
            set.repository,
            set.pool,
            count(set.assigned),
            count(set.running),
            count(set.registered_idle)
        );
    }
    lines
}
