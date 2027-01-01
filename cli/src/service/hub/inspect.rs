use std::path::Path;

use crewshed_client::error::{Problem, ReasonCode, RpcError};
use crewshed_client::params::ConfigCheckParams;
use crewshed_client::result::{ConfigCheck, ConfigRead, PoolEffect};
use crewshed_config::inspect::{self, Inspection};

use super::{Hub, Reply, errors, view};
use crate::agent::config::{Change, effects, released};
use crate::profile::Profile;
use crate::service::config::edits;
use crate::validate::Plan;

pub(super) const MAX_INSPECTIONS: usize = 4;

impl Hub {
    pub(super) fn poll_log(&mut self, poll: super::super::connection::LogPoll) {
        if self.inspections.len() >= MAX_INSPECTIONS {
            poll.defer();
            return;
        }
        let active = self.log.as_ref().map(|log| log.borrow().clone());
        self.inspections
            .spawn_blocking(move || poll.run(active.as_deref()));
    }

    pub(super) fn inspect_logs(
        &mut self,
        params: Option<crewshed_client::params::LogParams>,
        reply: Reply,
    ) {
        use crewshed_client::logs;

        let Some(log) = &self.log else {
            return reply.send(Err::<(), _>(errors::fault()));
        };
        if self.inspections.len() >= MAX_INSPECTIONS {
            return reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::Busy,
                "the core is already reading several files",
                "Wait for a read to finish and try again.",
            ))));
        }
        let current = log.borrow().clone();
        self.inspections.spawn_blocking(move || {
            if reply.to.is_closed() {
                return;
            }
            let Some(folder) = current.parent() else {
                return reply.send(Err::<(), _>(errors::fault()));
            };
            let id = Some(&reply.id);
            if let Some(params) = params {
                let active = current.file_name().and_then(|name| name.to_str());
                let result = logs::read(folder, &params, active, id);
                reply.send(result);
            } else {
                let result = logs::list(folder, id);
                reply.send(result);
            }
        });
    }

    pub(super) fn inspect_config(&mut self, params: Option<ConfigCheckParams>, reply: Reply) {
        const MAX_QUEUED: usize = 32;
        if self.inspection_calls.len() >= MAX_QUEUED {
            return reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::Busy,
                "the core is already checking several configurations",
                "Wait for a check to finish and try again.",
            ))));
        }
        self.inspection_calls.push_back((params, reply));
    }

    pub(super) fn start_inspections(&mut self, profile: Profile) {
        // a stalled filesystem must leave the hub free to serve status and stop.
        while self.inspections.len() < MAX_INSPECTIONS {
            let Some((params, reply)) = self.inspection_calls.pop_front() else {
                break;
            };
            if reply.to.is_closed() {
                continue;
            }
            let path = self.configured.path.clone();
            let loaded = std::sync::Arc::clone(&self.configured.loaded);
            let runners = self.fleet.loss.runners.clone();
            let interrupted = self.fleet.interrupted.clone();
            self.inspections.spawn(async move {
                let result = tokio::task::spawn_blocking(move || {
                    let Some(params) = params else {
                        let disk = inspect::read(&path, profile);
                        let (settings, pools) = disk.editable();
                        return serde_json::to_value(ConfigRead {
                            revision: disk.revision,
                            status: disk.status,
                            settings,
                            pools,
                            problems: disk.problems.iter().map(view::problem).collect(),
                            problems_omitted: disk.problems_omitted,
                        })
                        .map_err(|_| errors::fault());
                    };
                    let proposed = proposal(params, &path, profile)?;
                    let before = loaded.in_use.as_ref().map(|current| &current.plan);
                    let check = check(proposed, before, interrupted.as_deref(), &runners);
                    serde_json::to_value(check).map_err(|_| errors::fault())
                })
                .await
                .unwrap_or_else(|_| Err(errors::fault()));
                reply.send_value(result);
            });
        }
    }
}

fn proposal(
    params: ConfigCheckParams,
    path: &Path,
    profile: Profile,
) -> Result<Inspection, Box<RpcError>> {
    match params {
        ConfigCheckParams::Disk {} => Ok(inspect::read(path, profile)),
        ConfigCheckParams::File { file } => Ok(inspect::check(file.as_bytes(), path, profile)),
        ConfigCheckParams::Edits { revision, edits } => {
            let disk = inspect::read(path, profile);
            if disk.revision.as_ref() != Some(&revision) {
                return Err(Box::new(RpcError::of(
                    ReasonCode::ConfigChanged,
                    "the file no longer has the requested revision",
                    "Read config.toml again and check the edits against its new revision.",
                )));
            }
            let Some(bytes) = disk
                .bytes
                .as_deref()
                .filter(|_| disk.status != "unreadable")
            else {
                return Ok(disk);
            };
            let output = edits::render(bytes, edits, profile)?;
            Ok(inspect::check(&output, path, profile))
        }
    }
}

pub(super) fn project(
    changes: Vec<crate::agent::config::Effect>,
    runners: &[crewshed_client::loss::RunnerRef],
) -> Vec<PoolEffect> {
    changes
        .into_iter()
        .map(|effect| {
            let stops_runners = effect.stops_runners()
                && runners.iter().any(|runner| {
                    runner.pool == effect.pool
                        && (effect.change != Change::RunnersRemoved
                            || runner.slot > effect.runners_after)
                });
            PoolEffect {
                pool: effect.pool,
                change: match effect.change {
                    Change::Unchanged => "unchanged",
                    Change::Added => "added",
                    Change::Removed => "removed",
                    Change::Restarted => "restarted",
                    Change::RunnersAdded => "runners_added",
                    Change::RunnersRemoved => "runners_removed",
                }
                .into(),
                runners_before: effect.runners_before,
                runners_after: effect.runners_after,
                stops_runners,
            }
        })
        .collect()
}

fn check(
    proposed: Inspection,
    before: Option<&Plan>,
    interrupted: Option<&Plan>,
    runners: &[crewshed_client::loss::RunnerRef],
) -> ConfigCheck {
    let (effects, repositories_released) = proposed
        .plan
        .as_ref()
        .map(|next| {
            let pools = project(effects(interrupted.or(before), next), runners);
            (pools, released(before, next))
        })
        .unwrap_or_default();
    ConfigCheck {
        valid: proposed.plan.is_some(),
        problems: if proposed.status == "missing" {
            vec![Problem {
                path: None,
                line: None,
                message: "config.toml is missing".into(),
            }]
        } else {
            proposed.problems.iter().map(view::problem).collect()
        },
        problems_omitted: proposed.problems_omitted,
        effects: Some(effects),
        repositories_released: Some(repositories_released),
    }
}
