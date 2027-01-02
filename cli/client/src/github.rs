//! the complete GitHub display value returned by protocol version 3.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Status {
    pub budget: Option<Budget>,
    pub repositories: Vec<Repository>,
    pub organizations: Vec<Organization>,
    pub scale_sets: Vec<ScaleSet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Budget {
    pub limit: u64,
    pub remaining: u64,
    pub resets_at: String,
    pub seen_at: String,
    pub level: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Repository {
    pub repository: String,
    pub checked_at: Option<String>,
    pub status: String,
    pub retry_at: Option<String>,
    pub job_names: String,
    pub job_names_cause: Option<String>,
    pub job_names_retry_at: Option<String>,
    pub runners: Vec<Runner>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Runner {
    pub name: String,
    pub github: String,
    pub job: Option<Job>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Job {
    pub workflow: String,
    pub name: String,
    pub run_id: u64,
    pub job_id: u64,
    pub url: String,
}

impl Job {
    #[must_use]
    pub fn page(repository: &str, run: u64, job: u64) -> String {
        format!("https://github.com/{repository}/actions/runs/{run}/job/{job}")
    }
}

impl Status {
    pub fn for_display(mut self) -> Result<Self, Box<crate::error::RpcError>> {
        for repo in &mut self.repositories {
            for job in repo
                .runners
                .iter_mut()
                .filter_map(|runner| runner.job.as_mut())
            {
                if !crate::limits::REPOSITORY.takes(&repo.repository)
                    || job.url != Job::page(&repo.repository, job.run_id, job.job_id)
                {
                    return Err(Box::new(crate::error::RpcError::of(
                        crate::error::ReasonCode::OperationFailed,
                        "the core returned an invalid job link",
                        "Check the core version and retry.",
                    )));
                }
                job.workflow = crate::logs::display_path(&job.workflow)?;
                job.name = crate::logs::display_path(&job.name)?;
            }
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Organization {
    pub organization: String,
    pub runner_group: String,
    pub checked_at: Option<String>,
    pub status: String,
    pub runners: Vec<OrganizationRunner>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OrganizationRunner {
    pub name: String,
    pub github: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScaleSet {
    pub pool: String,
    pub repository: String,
    pub name: String,
    pub assigned: Option<u64>,
    pub running: Option<u64>,
    pub registered_idle: Option<u64>,
}
