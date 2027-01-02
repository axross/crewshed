use super::*;
use crewshed_client::operation::{CollectionPool, export};
use crewshed_client::params::CollectParams;

const METHOD: &str = "diagnostics.collect";
const MAX_PENDING: usize = 32;

pub(super) struct Pending {
    params: CollectParams,
    requests: Vec<(ClientInfo, Reply)>,
}

impl Fleet {
    pub(in crate::service) fn counting(&self) -> bool {
        self.count.is_some()
    }
}

impl Hub {
    pub(in crate::service::hub) fn collect(
        &mut self,
        origin: ClientInfo,
        params: CollectParams,
        reply: Reply,
    ) {
        if let Some(key) = &params.request_key {
            if self.publishing_with_key(key) {
                return reply.send(Err::<(), _>(busy()));
            }
            match self.operations.repeated(key, METHOD, "") {
                Ok(Some(operation)) if !params.preview => {
                    return reply.send(Ok(OneOperation { operation }));
                }
                Err(code) => return reply.send(Err::<(), _>(errors::operation(code))),
                _ => {}
            }
        }
        if self.fleet.busy() || self.fleet.ending || self.setting.is_some() {
            return reply.send(Err::<(), _>(busy()));
        }
        if let Some(pending) = &mut self.fleet.count {
            if params.request_key.is_some()
                && params == pending.params
                && pending.requests.len() < MAX_PENDING
            {
                pending.requests.push((origin, reply));
            } else {
                reply.send(Err::<(), _>(busy()));
            }
            return;
        }
        self.fleet.count = Some(Pending {
            params,
            requests: vec![(origin, reply)],
        });
    }

    pub(in crate::service::hub) fn drop_abandoned_counts(&mut self) {
        if let Some(pending) = &mut self.fleet.count {
            pending.requests.retain(|(_, reply)| !reply.to.is_closed());
            if pending.requests.is_empty() {
                self.fleet.count = None;
            }
        }
    }

    pub(in crate::service::hub) fn abandon_count(&mut self) {
        if let Some(pending) = self.fleet.count.take() {
            for (_, reply) in pending.requests {
                reply.send(Err::<(), _>(busy()));
            }
        }
    }

    pub(super) fn counted(&mut self, result: Result<Box<Loss>, Box<RpcError>>) {
        let Some(pending) = self.fleet.count.take() else {
            return;
        };
        let params = pending.params;
        for (origin, reply) in pending.requests {
            if let Some(key) = &params.request_key {
                match self.operations.repeated(key, METHOD, "") {
                    Ok(Some(operation)) if !params.preview => {
                        reply.send(Ok(OneOperation { operation }));
                        continue;
                    }
                    Err(code) => {
                        reply.send(Err::<(), _>(errors::operation(code)));
                        continue;
                    }
                    _ => {}
                }
            }
            if self.fleet.busy() || self.fleet.ending || self.setting.is_some() {
                reply.send(Err::<(), _>(busy()));
                continue;
            }
            let loss = match &result {
                Ok(loss) => loss,
                Err(error) => {
                    reply.send(Err::<(), _>(error.clone()));
                    continue;
                }
            };
            let Some(reply) =
                requests::confirmation(reply, params.preview, &params.accept, Loss::clone(loss))
            else {
                continue;
            };
            let now = SystemTime::now();
            let id = self.operations.start(METHOD, origin, None, now);
            if let Some(key) = &params.request_key {
                self.operations
                    .remember(key.clone(), METHOD, String::new(), id.clone());
            }
            self.operations.progress(
                &id,
                &format!("Collecting {} retained targets.", loss.evidence.len()),
            );
            self.fleet.since = Some(now);
            self.fleet.collecting = Some(id.clone());
            reply.send(self.found(&id));
        }
    }

    pub(super) fn collected(&mut self, pools: Vec<CollectionPool>, stop_failed: bool) {
        let Some(id) = self.fleet.collecting.take() else {
            return;
        };
        let failed = stop_failed
            || pools.iter().flat_map(|pool| &pool.outcomes).any(|item| {
                !item.removed
                    || !matches!(
                        item.export.as_str(),
                        export::COMPLETE | export::ALREADY_EXPORTED
                    )
            });
        if !self.fleet.stopping && !self.fleet.draining {
            self.fleet.since = Some(SystemTime::now());
        }
        let error = failed.then(|| {
            Box::new(ErrorData {
                next_step: Some(
                    "Review each outcome and recover or retry the remaining evidence.".into(),
                ),
                ..ErrorData::new(ReasonCode::OperationFailed)
            })
        });
        let outcome = Outcome {
            state: if failed {
                OperationState::Failed
            } else {
                OperationState::Succeeded
            },
            result: Some(Report {
                pools: Some(pools),
                stop_failed: Some(stop_failed),
                ..Report::default()
            }),
            error,
            cancelled_by: None,
            state_revision: self.revision() + 1,
        };
        let finished = self.operations.finish(&id, outcome, SystemTime::now());
        self.settle(finished.as_ref());
    }
}
