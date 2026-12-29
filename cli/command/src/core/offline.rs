//! use the core's account directory even when checking a proposed file elsewhere.

use crewshed_client::error::{Problem, ReasonCode, RpcError};
use crewshed_client::places::Places;
use crewshed_client::result::{ConfigCheck, ConfigRead};
use crewshed_config::inspect::{self, Inspection};
use crewshed_config::profile::Profile;
use crewshed_config::validate::findings::Finding;

use super::Failure;
use crate::args::Invocation;
use crate::output::REPORT_A_DEFECT;

pub(super) async fn examine<T: Send + 'static>(
    invocation: &Invocation,
    places: &Places,
    toml: Option<String>,
    render: fn(Inspection) -> T,
) -> Result<T, Failure> {
    let folder = places.folder();
    // on unix the test core's channel has its own subdirectory.
    #[cfg(debug_assertions)]
    let folder = invocation.test.root.as_deref().unwrap_or(folder);
    #[cfg(not(debug_assertions))]
    let _ = invocation;
    let path = folder.join("config.toml");
    let profile = Profile::of_this_machine().unwrap_or(Profile::Axpc);
    tokio::task::spawn_blocking(move || {
        render(match toml {
            Some(text) => inspect::check(text.as_bytes(), &path, profile),
            None => inspect::read(&path, profile),
        })
    })
    .await
    .map_err(|_| {
        Box::new(RpcError::of(
            ReasonCode::CoreFault,
            "the configuration reader stopped unexpectedly",
            REPORT_A_DEFECT,
        ))
    })
}

fn problem(finding: Finding) -> Problem {
    Problem {
        path: finding.path,
        line: finding.line,
        message: finding.message,
    }
}

pub(super) fn show(file: Inspection) -> ConfigRead {
    let (settings, pools) = file.editable();
    ConfigRead {
        revision: file.revision,
        status: file.status,
        settings,
        pools,
        problems: file.problems.into_iter().map(problem).collect(),
        problems_omitted: file.problems_omitted,
    }
}

pub(super) fn check(file: Inspection) -> ConfigCheck {
    let mut problems: Vec<_> = file.problems.into_iter().map(problem).collect();
    if file.status == "missing" {
        problems.push(Problem {
            path: None,
            line: None,
            message: "config.toml is missing".into(),
        });
    }
    ConfigCheck {
        valid: file.plan.is_some(),
        problems,
        problems_omitted: file.problems_omitted,
        effects: None,
        repositories_released: None,
    }
}
