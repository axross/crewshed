//! `host check` and `images list`, which a running core answers by asking the host.

use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::params::NoParams;
use crewshed_client::result::{HostCheck, ImageList};
use crewshed_client::state::{Image, ImageWarning};

use super::{Failure, ask, unanswered};
use crate::output::Output;

pub(super) async fn check(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let answer: HostCheck = ask(finder, "host.check", &NoParams {}, unanswered, output).await?;
    let mut lines = Vec::new();
    for check in &answer.checks {
        let named = check.name.as_deref().map(|name| format!(" {name}"));
        lines.push(format!(
            "{}{}: {}. {}",
            check.check,
            named.unwrap_or_default(),
            check.outcome,
            check.message
        ));
        if let Some(next) = &check.next_step {
            lines.push(format!("  Next: {next}"));
        }
    }
    output.result(&answer, &lines.join("\n"));
    if !answer.passed {
        return Err(Box::new(RpcError::of(
            ReasonCode::CheckFailed,
            "a host check failed",
            "Follow the next step of each failed check.",
        )));
    }
    Ok(output.done())
}

pub(super) async fn images(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let answer: ImageList = ask(finder, "images.list", &NoParams {}, unanswered, output).await?;
    output.result(&answer, &described(&answer.images));
    Ok(output.done())
}

fn described(images: &[Image]) -> String {
    let mut lines = Vec::new();
    for image in images {
        lines.push(format!(
            "{}  {}  {}",
            image.name, image.kind, image.presence
        ));
        for line in &image.lines {
            lines.push(format!("  {}: {}", line.name, line.value));
        }
        for warning in &image.warnings {
            lines.push(format!("  Warning: {}.", warned(warning)));
        }
    }
    lines.join("\n")
}

/// a warning's code in words; one that this command does not know stays a code.
fn warned(warning: &ImageWarning) -> String {
    let days = warning.days.unwrap_or_default();
    let version = warning.version.as_deref().unwrap_or_default();
    match warning.code.as_str() {
        "not_built_by_crewshed" => {
            "Crewshed did not build it, so its build age is unknown".to_string()
        }
        "packages_old" => format!("its operating-system packages are {days} days old"),
        "image_old" => format!("it is {days} days old"),
        "runner_old" => {
            format!("its runner {version} was released {days} days ago and never updates itself")
        }
        "runner_may_be_newer" => format!(
            "its runner {version} was released {days} days ago, and a newer runner may exist"
        ),
        "runner_age_unknown" => {
            "its runner has no known release date, so its age is unknown".to_string()
        }
        "base_old" => format!("its macOS base is {days} days old"),
        other => other.to_string(),
    }
}
