use crate::github_status::{GithubStatus, RepositoryStatus};
use crate::service::time::rfc3339;
use crewshed_client::github::{
    Budget, Job, Organization, OrganizationRunner, Repository, Runner, ScaleSet, Status,
};
use std::time::{Duration, UNIX_EPOCH};

fn utc(millis: u64) -> String {
    rfc3339(UNIX_EPOCH + Duration::from_millis(millis))
}

pub(super) fn project(value: GithubStatus) -> Status {
    Status {
        budget: value.budget.map(|b| Budget {
            limit: b.limit,
            remaining: b.remaining,
            resets_at: utc(b.resets_at),
            seen_at: utc(b.seen_at),
            level: b.level,
        }),
        repositories: value.repositories.into_iter().map(repository).collect(),
        organizations: value
            .organizations
            .into_iter()
            .map(|group| Organization {
                organization: group.organization,
                runner_group: group.runner_group,
                checked_at: group.checked_at.map(utc),
                status: group.status,
                runners: group
                    .runners
                    .into_iter()
                    .map(|runner| OrganizationRunner {
                        name: runner.name,
                        github: runner.github,
                    })
                    .collect(),
            })
            .collect(),
        scale_sets: value
            .scale_sets
            .into_iter()
            .map(|set| ScaleSet {
                pool: set.pool,
                repository: set.repository,
                name: set.name,
                assigned: set.assigned,
                running: set.running,
                registered_idle: set.registered_idle,
            })
            .collect(),
    }
}

fn repository(repo: RepositoryStatus) -> Repository {
    let runners = repo
        .runners
        .into_iter()
        .map(|runner| Runner {
            name: runner.name,
            github: runner.github,
            job: runner.job.map(|job| Job {
                workflow: job.workflow,
                name: job.name,
                run_id: job.run_id,
                job_id: job.job_id,
                url: Job::page(&repo.repository, job.run_id, job.job_id),
            }),
        })
        .collect();
    Repository {
        repository: repo.repository,
        checked_at: repo.checked_at.map(utc),
        status: repo.status,
        retry_at: repo.retry_at.map(utc),
        job_names: repo.job_names,
        job_names_cause: repo.job_names_cause,
        job_names_retry_at: repo.job_names_retry_at.map(utc),
        runners,
    }
}
