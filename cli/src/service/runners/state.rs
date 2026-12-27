use super::*;
use crate::agent::snapshot::{DiagnosticsInfo, OnDemandInfo, PoolInfo};
use crate::agent::state::{Inner, Phase};
use crate::agent::view::View;
use crate::runtime::job_marks::Activity;
use crate::token_store::TokenKey;
use crewshed_client::loss::{Evidence, Loss, RunnerRef};
use crewshed_client::state::{
    DiagnosticContainer, DiagnosticFinding, Diagnostics, OnDemand, PendingRegistration, Pool,
    Runner,
};
use std::time::UNIX_EPOCH;

impl<B: Backend, R, M> Host<'_, B, R, M> {
    pub(super) fn inspect(&self, fleet: &mut Fleet, configured: &mut Configured) {
        let entries = match &configured.loaded.in_use {
            Some(current) if fleet.since.is_some() => current.plan.entries.as_slice(),
            Some(_) => return,
            None => &[],
        };
        let mut inner = Inner::new(Phase::Running);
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
        let rows = view.pools(entries, &[]);
        for key in entries
            .iter()
            .map(|entry| TokenKey::for_pool(&entry.target))
            .chain(
                listeners
                    .values()
                    .map(|listener| TokenKey::for_pool(&listener.target())),
            )
        {
            let fact = if let Some(error) = self.tokens.error(&key) {
                TokenFact::Unreadable {
                    kind: error.kind(),
                    code: error.code(),
                }
            } else {
                match self.tokens.admitted_token(&key) {
                    Some(true) => TokenFact::Stored,
                    Some(false) => TokenFact::Missing,
                    None => configured
                        .tokens
                        .get(&key)
                        .copied()
                        .unwrap_or(TokenFact::Missing),
                }
            };
            configured.tokens.insert(key, fact);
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
                if pool.state == "running" {
                    for runner in &pool.runners {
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
            .chain(
                (!fleet.active || fleet.stopping)
                    .then(|| self.backend.remaining_vms())
                    .into_iter()
                    .flatten()
                    .map(|name| Leftover {
                        kind: "vm".into(),
                        name,
                    }),
            )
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
