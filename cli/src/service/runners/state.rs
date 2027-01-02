use super::*;
use crate::agent::snapshot::{DiagnosticsInfo, OnDemandInfo, PoolInfo};
use crate::agent::state::{Applying, Inner, Phase};
use crate::agent::view::View;
use crate::runtime::job_marks::Activity;
use crewshed_client::loss::{Evidence, Loss};
use crewshed_client::state::{
    DiagnosticContainer, DiagnosticFinding, Diagnostics, OnDemand, PendingRegistration, Pool,
    Runner,
};
use std::time::UNIX_EPOCH;

impl<B: Backend, R, M> Host<'_, B, R, M> {
    pub(super) fn inspect(
        &self,
        fleet: &mut Fleet,
        configured: &mut Configured,
        runtime: &Runtime<'_, B, R, M>,
    ) {
        if let Some(found) = self.board.take_start_check() {
            fleet.start_check = Some(found);
        }
        let interrupted = fleet.interrupted.clone();
        let entries = match (interrupted.as_deref(), &configured.loaded.in_use) {
            (Some(plan), _) => plan.entries.as_slice(),
            (_, Some(current)) if fleet.since.is_some() => current.plan.entries.as_slice(),
            (_, Some(_)) => return,
            (_, None) => &[],
        };
        let mut inner = Inner::new(Phase::Running);
        inner.skips.clone_from(&runtime.skips);
        if !runtime.effects.is_empty() {
            inner.applying = Some(Applying {
                effects: runtime.effects.clone(),
            });
        }
        inner.since = fleet.since.unwrap_or(SystemTime::now());
        let listeners = self.listeners.borrow();
        let view = View {
            inner: &inner,
            version: "",
            config_path: "",
            board: &self.board,
            retained: self.backend.retained(),
            tokens: &self.tokens,
            listeners: &listeners,
            left: &[],
            now: SystemTime::now(),
        };
        let mut loss = Loss::default();
        let mut rows = view.pools(entries, &runtime.leaving);
        if !runtime.effects.is_empty() && !runtime.leaving.is_empty() {
            for row in view.pools(&runtime.leaving, &[]) {
                if row.1.runners_up > 0 && !rows.iter().any(|(_, pool)| pool.name == row.1.name) {
                    rows.push(row);
                }
            }
        }
        for key in entries
            .iter()
            .map(|entry| TokenKey::for_pool(&entry.target))
            .chain(
                listeners
                    .values()
                    .map(|listener| TokenKey::for_pool(&listener.target())),
            )
        {
            if let Some(fact) = self.tokens.observed(&key) {
                configured.tokens.insert(key, fact);
            } else if configured.tokens.get(&key) == Some(&TokenFact::Stored) {
                self.tokens.initially_stored(&key);
            }
        }
        fleet.pools = rows
            .into_iter()
            .map(|(key, pool)| {
                let fact = configured
                    .tokens
                    .get(&key)
                    .copied()
                    .unwrap_or(TokenFact::Missing);
                let mut pool = project(pool);
                pool.has_token = fact != TokenFact::Missing;
                if pool.state == "running" || pool.runners_up > 0 {
                    for runner in &mut pool.runners {
                        if runner.reason.as_deref() == Some(crate::agent::core::LEAVING) {
                            continue;
                        }
                        // version 2 describes a drained slot as stopped for an update.
                        if runner.state == "stopped" {
                            runner.reason =
                                fleet.draining.then(|| "waiting for jobs to finish".into());
                        }
                        let slot = RunnerRef {
                            pool: pool.name.clone(),
                            slot: runner.slot,
                        };
                        loss.runners.push(slot.clone());
                        if let Some(name) = &runner.registered_name {
                            match self.backend.job_activity(name) {
                                Activity::Busy => loss.running_jobs.push(slot),
                                Activity::Unknown => loss.unknown_jobs.push(slot),
                                Activity::Idle => {}
                            }
                        }
                    }
                }
                pool
            })
            .collect();
        loss.evidence = self
            .backend
            .retained()
            .views()
            .into_iter()
            .filter(|row| !row.running)
            .map(|row| Evidence {
                pool: row.pool,
                name: row.name,
            })
            .collect();
        fleet.held = u32::try_from(loss.evidence.len()).unwrap_or(u32::MAX);
        fleet.loss = loss;
        fleet.left = self
            .board
            .container_leftovers
            .borrow()
            .iter()
            .map(|name| Leftover {
                kind: "container".into(),
                name: name.clone(),
            })
            .chain(runtime.unreleased_vms.borrow().iter().map(|name| Leftover {
                kind: "vm".into(),
                name: name.clone(),
            }))
            .chain(self.board.vm_leftovers().into_iter().map(|name| Leftover {
                kind: "vm_unconfigured_pool".into(),
                name,
            }))
            .collect();
    }
}

fn project(pool: PoolInfo) -> Pool {
    Pool {
        name: pool.name,
        repository: pool.organization.is_none().then_some(pool.repository),
        organization: pool.organization,
        runner_group: pool.runner_group,
        state: pool.state,
        reason: pool.reason,
        has_token: pool.has_token,
        runners_up: pool.runners_up,
        slots: pool.slots,
        runners: pool
            .runners
            .into_iter()
            .map(|runner| Runner {
                slot: runner.slot,
                state: runner.state,
                workload: runner.workload,
                workload_kind: runner.workload_kind,
                registered_name: runner.registered_name,
                reason: runner.reason,
                since: rfc3339(UNIX_EPOCH + Duration::from_millis(runner.since)),
            })
            .collect(),
        labels: pool.labels,
        diagnostics: pool.diagnostics.map(diagnostics),
        on_demand: pool.on_demand.map(on_demand),
    }
}

fn diagnostics(info: DiagnosticsInfo) -> Diagnostics {
    Diagnostics {
        limit: info.limit,
        written: info.written,
        in_sink: info.in_sink,
        containers: info
            .containers
            .into_iter()
            .map(|c| DiagnosticContainer {
                name: c.name,
                state: c.state,
                bundle: c.bundle,
            })
            .collect(),
        findings: info
            .findings
            .into_iter()
            .map(|finding| DiagnosticFinding {
                container: finding.container,
                export: finding.export,
                removed: finding.removed,
                kept: finding.kept,
            })
            .collect(),
        manual_recovery: info.manual_recovery,
    }
}

fn on_demand(info: OnDemandInfo) -> OnDemand {
    OnDemand {
        name: info.name,
        state: info.state,
        status: info.status,
        refused_host: info.refused_host,
        reason: info.reason,
        store_error_kind: info.store_error_kind,
        store_error_code: info.store_error_code,
        cleanup_incomplete: info.cleanup_incomplete,
        registrations: info
            .registrations
            .into_iter()
            .map(|r| PendingRegistration {
                slot: r.slot,
                runner_id: r.runner_id,
                name: r.name,
            })
            .collect(),
    }
}
