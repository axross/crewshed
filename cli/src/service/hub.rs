//! the one owner of what the core holds: it answers the requests that reach it from
//! every connection, keeps the operations, publishes the state with its revision,
//! and says when the core ends.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use crewshed_client::envelope::{Id, JsonRpc, Outcome as Answer, Response};
use crewshed_client::error::RpcError;
use crewshed_client::loss::{Accept, Loss};
use crewshed_client::operation::{CancelledBy, Operation, OperationState, Report};
use crewshed_client::params::ConfigCheckParams;
use crewshed_client::params::{CancelParams, ClientInfo, StopMode, StopParams};
use crewshed_client::result::{CoreStatus, OneOperation, OrPreview};
use crewshed_client::state::State;
use serde::Serialize;
use tokio::sync::{mpsc, watch};

mod github;
mod inspect;
pub(super) mod runners;
mod settings;
mod write;

use super::config::Configured;
use super::connection::{Delivery, SharedResult};
use super::errors;
use super::operations::{Operations, Outcome};
use super::tokens;
use super::tokens::verification::Destination;
use super::view::{self, Run};
use crate::profile::Profile;
use crate::token_store::TokenStore;

/// a request that the hub answers, its parameters already read.
pub(super) enum Ask {
    Start(crewshed_client::params::StartParams),
    StopRunners(StopParams),
    Restart(StopParams),
    Tokens(tokens::Request),
    Inspect(Option<ConfigCheckParams>),
    Logs(Option<crewshed_client::params::LogParams>),
    Diagnostics,
    Github,
    Collect(crewshed_client::params::CollectParams),
    Edit(crewshed_client::params::ConfigEditParams),
    Apply(crewshed_client::params::ConfigApplyParams),
    Reload(crewshed_client::params::ConfigReloadParams),
    Setting(crewshed_client::params::SettingsParams),
    Status,
    Stop(StopParams),
    List,
    Get(String),
    /// for an operation, holding one of the connection's places while it waits.
    Wait(String, Arc<Waits>),
    Cancel(CancelParams),
}

/// the requests of one connection that wait, of which there are at most so many.
/// the connection holds the places of `state.wait`, and the hub those of
/// `operations.wait`.
pub(super) struct Waits {
    held: AtomicUsize,
    most: usize,
}

/// one of a connection's places, which is free again when it is dropped.
pub(super) struct WaitPlace(Arc<Waits>);

impl Waits {
    pub(super) fn new(most: usize) -> Arc<Self> {
        Arc::new(Self {
            held: AtomicUsize::new(0),
            most,
        })
    }

    /// a place for a request that is about to wait, when one is free.
    pub(super) fn place(self: &Arc<Self>) -> Option<WaitPlace> {
        let taken = self.held.fetch_add(1, Ordering::SeqCst);
        let place = WaitPlace(Arc::clone(self));
        // dropping the place gives back what was counted over the most
        (taken < self.most).then_some(place)
    }
}

impl Drop for WaitPlace {
    fn drop(&mut self) {
        self.0.held.fetch_sub(1, Ordering::SeqCst);
    }
}

/// where a request's answer goes.
pub(super) struct Reply {
    pub id: Id,
    pub to: mpsc::UnboundedSender<Delivery>,
}

impl Reply {
    pub(super) fn send<T: Serialize>(self, result: Result<T, Box<RpcError>>) {
        // a connection that has ended takes no answer
        let _ = self.to.send(Delivery::One(response(Some(self.id), result)));
    }

    fn send_value(self, result: Result<serde_json::Value, Box<RpcError>>) {
        let _ = self
            .to
            .send(Delivery::One(value_response(Some(self.id), result)));
    }

    pub(super) fn share<T: Serialize>(
        replies: impl Iterator<Item = Self>,
        result: Result<T, Box<RpcError>>,
    ) {
        let encoded = result.and_then(|value| SharedResult::encode(&value));
        for reply in replies.filter(|reply| !reply.to.is_closed()) {
            match &encoded {
                Ok(value) => {
                    let _ = reply.to.send(Delivery::Shared(reply.id, value.clone()));
                }
                Err(error) => reply.send(Err::<(), _>(error.clone())),
            }
        }
    }
}

/// the answer with `id`.
pub(super) fn response<T: Serialize>(id: Option<Id>, result: Result<T, Box<RpcError>>) -> Response {
    value_response(
        id,
        result.and_then(|answer| serde_json::to_value(answer).map_err(|_| errors::fault())),
    )
}

fn value_response(id: Option<Id>, result: Result<serde_json::Value, Box<RpcError>>) -> Response {
    let outcome = match result {
        Ok(value) => Answer::Result(value),
        Err(error) => Answer::Error(error),
    };
    Response {
        jsonrpc: JsonRpc::V2,
        id,
        outcome,
    }
}

/// a request and who sent it.
pub(super) struct Call {
    /// what the client said of itself at the handshake.
    pub origin: ClientInfo,
    pub ask: Ask,
    pub reply: Reply,
}

/// what reaches the hub.
pub(super) enum ToHub {
    Call(Box<Call>),
    Follow(super::connection::LogPoll),
    /// a connection has ended, so what it left here to wait has nobody to answer.
    Left,
}

/// whether the core goes on after a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Continue,
    End,
}

/// why the core ends, as the ending notice says it.
pub(super) const STOPPED: &str = "stopped";

pub(super) struct Hub {
    pub(super) log: Option<watch::Receiver<PathBuf>>,
    pub(super) fleet: runners::Fleet,
    run: Run,
    configured: Configured,
    pub(super) operations: Operations,
    published: watch::Sender<Arc<State>>,
    writes: write::Writes,
    setting: Option<settings::Pending>,
    destination: Destination,
    github: Option<github::Requests>,
    token_calls: VecDeque<(tokens::Request, Reply)>,
    inspections: tokio::task::JoinSet<()>,
    inspection_calls: VecDeque<(Option<ConfigCheckParams>, Reply)>,
    /// the `operations.wait` requests that wait, each for its operation.
    waiting: Vec<(String, Reply, WaitPlace)>,
}

impl Hub {
    pub(super) fn new(run: Run, configured: Configured) -> Self {
        let operations = Operations::new(&run.run_id);
        let first = view::state(&run, &configured, 1, Vec::new());
        Self {
            log: None,
            run,
            configured,
            fleet: runners::Fleet::default(),
            operations,
            published: watch::Sender::new(Arc::new(first)),
            writes: write::Writes::default(),
            setting: None,
            destination: Destination::Offline,
            github: None,
            token_calls: VecDeque::new(),
            inspections: tokio::task::JoinSet::new(),
            inspection_calls: VecDeque::new(),
            waiting: Vec::new(),
        }
    }

    pub(super) fn enable_github(&mut self) {
        self.destination = Destination::Github;
    }

    #[cfg(all(test, debug_assertions))]
    pub(super) fn verification_base(&mut self, base: String) {
        self.destination = Destination::Loopback(base);
    }

    /// the state as the connections read it.
    pub(super) fn state(&self) -> watch::Receiver<Arc<State>> {
        self.published.subscribe()
    }

    fn revision(&self) -> u64 {
        self.published.borrow().state_revision
    }

    /// publishes the state under the next revision, when anything in it changed.
    pub(super) fn publish(&mut self) {
        let current = Arc::clone(&self.published.borrow());
        let mut next = view::state(
            &self.run,
            &self.configured,
            current.state_revision,
            self.operations.running(),
        );
        self.fleet.render(&mut next);
        next.configuration.last_apply.clone_from(&self.writes.last);
        if std::mem::take(&mut self.writes.publish_completion) || next != *current {
            self.published.send_replace(Arc::new(State {
                state_revision: current.state_revision + 1,
                ..next
            }));
        }
    }

    /// answers requests until one ends the core, and then answers those that already
    /// arrived, since the connections are told of the end next.
    pub(super) async fn run(
        mut self,
        mut calls: mpsc::UnboundedReceiver<ToHub>,
        store: Arc<dyn TokenStore>,
        profile: Profile,
        shutdown: impl Future<Output = ()>,
        mut engine: impl runners::Engine,
    ) {
        tokio::pin!(shutdown);
        let mut work = tokio::task::JoinSet::new();
        let mut active = None;
        let mut shutting_down = false;
        self.fleet.profile = Some(profile);
        self.writes.store = Some(Arc::clone(&store));
        loop {
            if !shutting_down && !self.fleet.ending {
                self.start_inspections(profile);
            }
            if !shutting_down
                && !self.fleet.ending
                && !self.writes.reading_tokens
                && active.is_none()
                && let Some((request, reply)) = self.token_calls.pop_front()
            {
                if request.read_only() && reply.to.is_closed() {
                    continue;
                }
                let store = Arc::clone(&store);
                let path = self.configured.path.clone();
                let destination = self.destination.clone();
                let connection = reply.to.clone();
                active = Some((reply, request.read_only()));
                work.spawn_blocking(move || {
                    request.execute(store.as_ref(), &path, profile, destination, &connection)
                });
            }
            if !matches!(active, Some((_, false))) {
                self.read_write_tokens();
            }
            let deadline = self.fleet.deadline();
            let mut refresh_pools = false;
            tokio::select! {
                Some(_) = self.inspections.join_next(), if !self.inspections.is_empty() => continue,
                () = &mut shutdown, if !shutting_down => {
                    if !self.fleet.active && self.fleet.collecting.is_none() { break; }
                    shutting_down = true;
                    calls.close();
                    engine.inspect(&mut self.fleet, &mut self.configured);
                    self.shutdown();
                }
                Some(answer) = write::confirmation(&mut self.writes.confirmation) => {
                    engine.inspect(&mut self.fleet, &mut self.configured);
                    self.confirm_publication(answer);
                }
                Some(result) = self.writes.commits.join_next(), if !self.writes.commits.is_empty() => {
                    engine.inspect(&mut self.fleet, &mut self.configured);
                    self.committed(result);
                    refresh_pools = true;
                }
                Some(prepared) = self.writes.work.join_next(), if !self.writes.work.is_empty() => {
                    engine.inspect(&mut self.fleet, &mut self.configured);
                    self.prepared(prepared);
                    refresh_pools = true;
                }
                result = settings::finished(&mut self.setting) => {
                    self.setting_finished(result);
                }
                Some(loaded) = self.fleet.reading.join_next(), if !self.fleet.reading.is_empty() && self.setting.is_none() => {
                    self.loaded(loaded);
                    refresh_pools = true;
                }
                event = engine.next() => {
                    // a store write can already have changed a key before its
                    // answer reaches us. that answer starts a fresh check.
                    if matches!(event, runners::Event::Checked(_)) && matches!(active, Some((_, false))) {
                        continue;
                    }
                    if !matches!(event, runners::Event::Refresh) {
                        // the board is already empty when the runtime ends.
                        // preserve the jobs the wait was still following.
                        let jobs = (matches!(event, runners::Event::Ended(_)) && self.fleet.draining)
                            .then(|| std::mem::take(&mut self.fleet.loss.running_jobs));
                        engine.inspect(&mut self.fleet, &mut self.configured);
                        if let Some(jobs) = jobs {
                            self.fleet.loss.running_jobs = jobs;
                        }
                    }
                    let flow = self.event(event);
                    if self.fleet.launch {
                        refresh_pools = true;
                    } else {
                        engine.inspect(&mut self.fleet, &mut self.configured);
                        self.publish();
                    }
                    if flow == Flow::End { break; }
                }
                () = runners::deadline(deadline) => {
                    engine.inspect(&mut self.fleet, &mut self.configured);
                    self.expired();
                },
                Some(done) = work.join_next(), if active.is_some() => {
                    if let Some((reply, read_only)) = active.take() {
                        if !read_only {
                            self.recheck_tokens();
                        }
                        self.answer_token(done, reply,&mut engine);
                    }
                }
                told = calls.recv(), if !shutting_down => {
                    let Some(told) = told else {
                        if !self.fleet.active && self.fleet.collecting.is_none() { break; }
                        shutting_down = true;
                        self.shutdown();
                        engine.apply(&mut self.fleet, &self.configured);
                        continue;
                    };
                    if let ToHub::Follow(poll) = told {
                        if !self.fleet.ending {
                            self.poll_log(poll);
                        } else {
                            poll.defer();
                        }
                        continue;
                    }
                    engine.inspect(&mut self.fleet, &mut self.configured);
                    let flow = self.take(told);
                    self.publish();
                    if flow == Flow::End { break }
                }
            }
            self.finish_drain();
            engine.apply(&mut self.fleet, &self.configured);
            if refresh_pools {
                // a status request during the read may have restored the old pool rows.
                engine.inspect(&mut self.fleet, &mut self.configured);
            }
            self.publish();
        }
        self.abandon_write(errors::core_stopping());
        self.abandon_check(errors::core_stopping());
        self.fleet.ending = true;
        // closing admission tells new connections to refuse the handshake while a
        // replacement finishes. the ending notice waits for the writer's answer.
        calls.close();
        while let Ok(told) = calls.try_recv() {
            self.take(told);
        }
        for (_, reply) in self.token_calls.drain(..) {
            reply.send(Err::<(), _>(errors::core_stopping()));
        }
        for (_, reply) in self.inspection_calls.drain(..) {
            reply.send(Err::<(), _>(errors::core_stopping()));
        }
        // a worker awaiting consent cannot publish after admission closes.
        self.writes.confirmation = None;
        if self.setting.is_some() {
            let result = settings::finished(&mut self.setting).await;
            self.setting_finished(result);
        }
        if let Some(result) = self.writes.commits.join_next().await {
            self.interrupt_publication(Err(crewshed_client::error::ReasonCode::OperationFailed));
            self.committed(result);
            self.publish();
        }
        if let Some((reply, read_only)) = active {
            // a read can be stuck in the filesystem or the store indefinitely.
            // only a mutation needs to finish before we release the lock.
            if read_only {
                reply.send(Err::<(), _>(errors::core_stopping()));
            } else if let Some(done) = work.join_next().await {
                self.answer_token(done, reply, &mut engine);
            }
        }
    }

    fn answer_token(
        &mut self,
        done: Result<tokens::Answer, tokio::task::JoinError>,
        reply: Reply,
        engine: &mut impl runners::Engine,
    ) {
        match done {
            Ok(tokens::Answer::Changed {
                key,
                owner,
                fact,
                result,
            }) => {
                self.configured.tokens.insert(key.clone(), fact);
                if let Some(requests) = &self.github {
                    requests.invalidate(key.clone());
                }
                self.fleet.changed = Some((key, fact));
                engine.apply(&mut self.fleet, &self.configured);
                engine.inspect(&mut self.fleet, &mut self.configured);
                self.publish();
                reply.send(result.map(|()| crewshed_client::result::TokenChanged {
                    owner,
                    state_revision: self.revision(),
                }));
            }
            Ok(tokens::Answer::Preview(preview)) => {
                reply.send(Ok(
                    OrPreview::<crewshed_client::result::TokenChanged>::Preview { preview },
                ))
            }
            Ok(tokens::Answer::Verified(mut result)) => {
                if let Ok(tokens) = &mut result {
                    tokens::reconcile_verification(tokens, &self.configured);
                }
                reply.send(result);
            }
            Ok(tokens::Answer::Listed(mut list)) => {
                if let Ok(tokens) = &mut list {
                    tokens::reconcile(tokens, &self.configured);
                }
                reply.send(list);
            }
            Ok(tokens::Answer::Refused(error)) => reply.send(Err::<(), _>(error)),
            Err(_) => reply.send(Err::<(), _>(errors::fault())),
        }
    }

    fn take(&mut self, told: ToHub) -> Flow {
        match told {
            ToHub::Call(call) => self.handle(*call),
            ToHub::Follow(poll) => {
                poll.defer();
                Flow::Continue
            }
            ToHub::Left => {
                if let Some(requests) = &self.github {
                    requests.disconnected();
                }
                self.drop_write_preview();
                self.drop_abandoned_preview();
                self.drop_abandoned_counts();
                self.waiting.retain(|(_, reply, _)| !reply.to.is_closed());
                self.token_calls
                    .retain(|(request, reply)| !request.read_only() || !reply.to.is_closed());
                self.inspection_calls
                    .retain(|(_, reply)| !reply.to.is_closed());
                Flow::Continue
            }
        }
    }

    /// answers one request.
    pub(super) fn handle(&mut self, call: Call) -> Flow {
        let Call { origin, ask, reply } = call;
        match ask {
            Ask::Edit(_)
            | Ask::Apply(_)
            | Ask::Reload(_)
            | Ask::Tokens(_)
            | Ask::Inspect(_)
            | Ask::Logs(_)
            | Ask::Diagnostics
            | Ask::Github
            | Ask::Setting(_)
                if self.fleet.ending =>
            {
                reply.send(Err::<(), _>(errors::core_stopping()))
            }
            Ask::Edit(params) => self.write_config(origin, params.into(), reply),
            Ask::Setting(params) => self.set_preference(params, reply),
            Ask::Apply(params) => self.write_config(origin, params.into(), reply),
            Ask::Reload(params) => self.write_config(origin, params.into(), reply),
            Ask::Inspect(params) => self.inspect_config(params, reply),
            Ask::Logs(params) => self.inspect_logs(params, reply),
            Ask::Diagnostics => self.fleet.diagnostics = Some(reply),
            Ask::Github => match &self.github {
                Some(requests) => requests.get(reply),
                None => reply.send(Err::<(), _>(errors::fault())),
            },
            Ask::Collect(params) => self.collect(origin, params, reply),
            Ask::Tokens(request) => {
                const MAX_QUEUED: usize = 32;
                if self.token_calls.len() >= MAX_QUEUED {
                    reply.send(Err::<(), _>(Box::new(RpcError::of(
                        crewshed_client::error::ReasonCode::Busy,
                        "the queue of requests for the token store is full",
                        "Wait for a token request to finish and try again.",
                    ))));
                } else {
                    self.token_calls.push_back((request, reply));
                }
            }
            Ask::Status => {
                self.publish();
                reply.send(Ok(self.status()));
            }
            Ask::Start(_) | Ask::Restart(_) | Ask::StopRunners(_)
                if self.fleet.ending && !self.fleet.active =>
            {
                reply.send(Err::<(), _>(errors::core_stopping()))
            }
            Ask::Start(params) => self.start(origin, params, reply),
            Ask::Restart(params) => self.restart(origin, params, reply),
            Ask::StopRunners(params) => return self.stop(false, origin, params, reply),
            Ask::Stop(params) => return self.stop(true, origin, params, reply),
            Ask::List => reply.send(Ok(crewshed_client::result::Operations {
                operations: self.operations.listed(),
            })),
            Ask::Get(id) => reply.send(self.found(&id)),
            Ask::Wait(id, waits) => match self.operations.find(&id) {
                Ok(operation) if operation.state == OperationState::Running => {
                    match waits.place() {
                        Some(place) => self.waiting.push((id, reply, place)),
                        None => reply.send(Err::<OneOperation, _>(errors::wait_limit())),
                    }
                }
                _ => reply.send(self.found(&id)),
            },
            Ask::Cancel(params) => self.cancel(origin, params, reply),
        }
        Flow::Continue
    }

    fn found(&self, id: &str) -> Result<OneOperation, Box<RpcError>> {
        self.operations
            .find(id)
            .map(|operation| OneOperation { operation })
            .map_err(errors::operation)
    }

    fn status(&self) -> CoreStatus {
        let state = Arc::clone(&self.published.borrow());
        CoreStatus {
            state_revision: state.state_revision,
            core_version: state.core_version.clone(),
            run_id: state.run_id.clone(),
            activity: state.activity.clone(),
            runners: state.runners.clone(),
            build_running: false,
            held_evidence: self.fleet.held,
            leftovers: state.leftovers.clone(),
            operations: self.operations.running(),
        }
    }

    /// answers every request that waits for `operation`, which has finished.
    fn settle(&mut self, operation: Option<&Operation>) {
        let Some(operation) = operation else {
            return;
        };
        let (answered, waiting) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition::<Vec<_>, _>(|(id, _, _)| *id == operation.id);
        self.waiting = waiting;
        for (_, reply, _) in answered {
            reply.send(Ok(OneOperation {
                operation: operation.clone(),
            }));
        }
    }

    /// ends every operation that still runs, as cancelled by the request that ends
    /// the core, so that each request that waits is answered before the end.
    fn end(&mut self, by: &CancelledBy) {
        for operation in self.operations.running() {
            let outcome = Outcome {
                state: OperationState::Cancelled,
                error: None,
                result: None,
                cancelled_by: Some(by.clone()),
                state_revision: self.revision(),
            };
            let finished = self
                .operations
                .finish(&operation.id, outcome, SystemTime::now());
            self.settle(finished.as_ref());
        }
    }
}

#[cfg(test)]
mod tests;
