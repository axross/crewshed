use super::{Destination, Hub, Reply, State, TokenStore, errors};
use crate::agent::on_demand::View as Listener;
use crate::agent::snapshot::{OnDemandInfo, PoolInfo, RunnerInfo, Snapshot};
use crate::github_status::answer::{Answer, Cause};
use crate::github_status::collector::{Collector, wanted};
use crate::github_status::http::{Fetch, Get, GitHubReader};
use crate::runtime::log::Log;
use crate::token_store::TokenKey;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

mod result;
#[cfg(test)]
#[cfg(debug_assertions)]
mod tests;

const COLLECT_WITHIN: Duration = Duration::from_secs(24);

pub(super) struct Requests {
    reads: watch::Sender<Vec<(Instant, Reply)>>,
    changes: mpsc::UnboundedSender<TokenKey>,
}

impl Requests {
    pub(super) fn get(&self, reply: Reply) {
        const MAX_READS: usize = 32;
        self.reads.send_modify(|queue| {
            queue.retain(|(_, reply)| !reply.to.is_closed());
            if queue.len() >= MAX_READS {
                reply.send(Err::<(), _>(Box::new(super::RpcError::of(
                    crewshed_client::error::ReasonCode::Busy,
                    "the queue of GitHub status requests is full",
                    "Wait for a status request to finish and try again.",
                ))));
            } else {
                queue.push((Instant::now() + COLLECT_WITHIN, reply));
            }
        });
    }

    pub(super) fn disconnected(&self) {
        self.reads
            .send_modify(|queue| queue.retain(|(_, reply)| !reply.to.is_closed()));
    }

    pub(super) fn invalidate(&self, key: TokenKey) {
        let _ = self.changes.send(key);
    }
}

struct Reader(Option<GitHubReader>);

impl Fetch for Reader {
    async fn get(&self, request: &Get<'_>) -> Result<Answer, Cause> {
        self.0
            .as_ref()
            .ok_or(Cause::Unreachable)?
            .get(request)
            .await
    }

    fn base_url(&self) -> &str {
        self.0.as_ref().map_or("", Fetch::base_url)
    }
}

impl Hub {
    pub(in crate::service) fn github<'a>(
        &mut self,
        store: Arc<dyn TokenStore>,
        log: &'a dyn Log,
        listeners: watch::Receiver<BTreeMap<String, Listener>>,
    ) -> impl Future<Output = ()> + 'a + use<'a> {
        let (reads, mut requests) = watch::channel(Vec::new());
        let queue = reads.clone();
        let (changes, mut changed) = mpsc::unbounded_channel();
        self.github = Some(Requests { reads, changes });
        let mut state = self.state();
        let destination: Destination = self.destination.clone();
        async move {
            let reader = Reader(destination.reader());
            let mut collector = Collector::on_demand(
                &reader,
                store,
                log,
                Box::new(|| crate::agent::view::millis(SystemTime::now())),
            );
            loop {
                let deadline = tokio::select! {
                    biased;
                    Some(key) = changed.recv() => { collector.forget(&key); continue; }
                    read = requests.wait_for(|batch| !batch.is_empty()) =>
                        read.ok().and_then(|batch| batch.first().map(|(deadline,_)| *deadline)),
                    change = state.changed() => {
                        if change.is_err() { return; }
                        collector.reconcile(&wanted(&snapshot(&state.borrow_and_update())));
                        continue;
                    }
                };
                let Some(deadline) = deadline else {
                    return;
                };
                let input = snapshot(&state.borrow_and_update());
                let scopes = wanted(&input);
                let mut invalidated = None;
                let outdated = async {
                    tokio::select! {
                        key = changed.recv() => invalidated = key,
                        _ = requests.wait_for(Vec::is_empty) => {},
                        () = async {
                            while state.changed().await.is_ok() {
                                if wanted(&snapshot(&state.borrow_and_update())) != scopes { break; }
                            }
                        } => {}
                    }
                };
                collector.refresh(&input, deadline, outdated).await;
                if let Some(key) = invalidated {
                    collector.forget(&key);
                }
                while let Ok(key) = changed.try_recv() {
                    collector.forget(&key);
                }
                let mut batch = Vec::new();
                queue.send_modify(|q| batch = std::mem::take(q));
                if batch.is_empty() {
                    continue;
                }
                let latest = snapshot(&state.borrow());
                let status = collector.current(&latest, &listeners.borrow());
                let _ = tokio::task::spawn_blocking(move || {
                    let answer = result::project(status)
                        .for_display()
                        .and_then(|value| serde_json::to_value(value).map_err(|_| errors::fault()));
                    for (_, reply) in batch {
                        if !reply.to.is_closed() {
                            reply.send_value(answer.clone());
                        }
                    }
                })
                .await;
            }
        }
    }
}

fn snapshot(state: &State) -> Snapshot {
    Snapshot {
        pools: state
            .pools
            .iter()
            .map(|pool| PoolInfo {
                name: pool.name.clone(),
                repository: pool.repository.clone().unwrap_or_default(),
                organization: pool.organization.clone(),
                runner_group: pool.runner_group.clone(),
                has_token: pool.has_token,
                on_demand: pool.on_demand.as_ref().map(|set| OnDemandInfo {
                    name: set.name.clone(),
                    ..Default::default()
                }),
                runners: pool
                    .runners
                    .iter()
                    .map(|runner| RunnerInfo {
                        state: runner.state.clone(),
                        registered_name: runner.registered_name.clone(),
                        workload: runner.workload.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
