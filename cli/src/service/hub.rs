//! the one owner of what the core holds: it answers the requests that reach it from
//! every connection, keeps the operations, publishes the state with its revision,
//! and says when the core ends.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use crewshed_client::envelope::{Id, JsonRpc, Outcome as Answer, Response};
use crewshed_client::error::RpcError;
use crewshed_client::loss::{Accept, Loss};
use crewshed_client::operation::{CancelledBy, Operation, OperationState, Report};
use crewshed_client::params::{CancelParams, ClientInfo, StopMode, StopParams};
use crewshed_client::result::{CoreStatus, OneOperation, OrPreview};
use crewshed_client::state::State;
use serde::Serialize;
use tokio::sync::{mpsc, watch};

use super::config::Configured;
use super::errors;
use super::operations::{Operations, Outcome};
use super::tokens;
use super::view::{self, Run};
use crate::profile::Profile;
use crate::token_store::TokenStore;

/// a request that the hub answers, its parameters already read.
pub(super) enum Ask {
    Tokens(tokens::Request),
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
    pub to: mpsc::UnboundedSender<Response>,
}

impl Reply {
    pub(super) fn send<T: Serialize>(self, result: Result<T, Box<RpcError>>) {
        // a connection that has ended takes no answer
        let _ = self.to.send(response(Some(self.id), result));
    }
}

/// the answer with `id`.
pub(super) fn response<T: Serialize>(id: Option<Id>, result: Result<T, Box<RpcError>>) -> Response {
    let outcome = match result.map(serde_json::to_value) {
        Ok(Ok(value)) => Answer::Result(value),
        Ok(Err(_)) => Answer::Error(errors::fault()),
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
    run: Run,
    configured: Configured,
    pub(super) operations: Operations,
    published: watch::Sender<Arc<State>>,
    token_calls: VecDeque<(tokens::Request, Reply)>,
    /// the `operations.wait` requests that wait, each for its operation.
    waiting: Vec<(String, Reply, WaitPlace)>,
}

impl Hub {
    pub(super) fn new(run: Run, configured: Configured) -> Self {
        let operations = Operations::new(&run.run_id);
        let first = view::state(&run, &configured, 1, Vec::new());
        Self {
            run,
            configured,
            operations,
            published: watch::Sender::new(Arc::new(first)),
            token_calls: VecDeque::new(),
            waiting: Vec::new(),
        }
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
        let next = view::state(
            &self.run,
            &self.configured,
            current.state_revision,
            self.operations.running(),
        );
        if next != *current {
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
    ) {
        tokio::pin!(shutdown);
        let mut work = tokio::task::JoinSet::new();
        let mut active = None;
        loop {
            if active.is_none()
                && let Some((request, reply)) = self.token_calls.pop_front()
            {
                if request.read_only() && reply.to.is_closed() {
                    continue;
                }
                let store = Arc::clone(&store);
                let path = self.configured.path.clone();
                active = Some((reply, request.read_only()));
                work.spawn_blocking(move || request.execute(store.as_ref(), &path, profile));
            }
            tokio::select! {
                () = &mut shutdown => break,
                Some(done) = work.join_next(), if active.is_some() => {
                    if let Some((reply, _)) = active.take() {
                        self.answer_token(done, reply);
                    }
                }
                told = calls.recv() => {
                    let Some(told) = told else { break };
                    let flow = self.take(told);
                    self.publish();
                    if flow == Flow::End { break }
                }
            }
        }
        // closing admission tells new connections to refuse the handshake while a
        // replacement finishes. the ending notice waits for the writer's answer.
        calls.close();
        while let Ok(told) = calls.try_recv() {
            self.take(told);
        }
        for (_, reply) in self.token_calls.drain(..) {
            reply.send(Err::<(), _>(errors::core_stopping()));
        }
        if let Some((reply, read_only)) = active {
            // a read can be stuck in the filesystem or the store indefinitely.
            // only a mutation needs to finish before we release the lock.
            if read_only {
                reply.send(Err::<(), _>(errors::core_stopping()));
            } else if let Some(done) = work.join_next().await {
                self.answer_token(done, reply);
            }
        }
    }

    fn answer_token(&mut self, done: Result<tokens::Answer, tokio::task::JoinError>, reply: Reply) {
        match done {
            Ok(tokens::Answer::Changed {
                key,
                owner,
                fact,
                result,
            }) => {
                if let Some(entry) = self.configured.tokens.get_mut(&key) {
                    *entry = fact;
                }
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
            Ok(tokens::Answer::Listed(list)) => reply.send(list),
            Ok(tokens::Answer::Refused(error)) => reply.send(Err::<(), _>(error)),
            Err(_) => reply.send(Err::<(), _>(errors::fault())),
        }
    }

    fn take(&mut self, told: ToHub) -> Flow {
        match told {
            ToHub::Call(call) => self.handle(*call),
            ToHub::Left => {
                self.waiting.retain(|(_, reply, _)| !reply.to.is_closed());
                self.token_calls
                    .retain(|(request, reply)| !request.read_only() || !reply.to.is_closed());
                Flow::Continue
            }
        }
    }

    /// answers one request.
    pub(super) fn handle(&mut self, call: Call) -> Flow {
        let Call { origin, ask, reply } = call;
        match ask {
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
            Ask::Status => reply.send(Ok(self.status())),
            Ask::Stop(params) => return self.stop(origin, params, reply),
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
            // no operation of this slice waits for anything, so none can be ended
            Ask::Cancel(params) => reply.send(
                self.found(&params.operation)
                    .and_then(|_| Err::<OneOperation, _>(errors::not_cancellable())),
            ),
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
            held_evidence: 0,
            leftovers: state.leftovers.clone(),
            operations: self.operations.running(),
        }
    }

    /// `core.stop` of a core that runs no runners and no build: nothing is lost and
    /// nothing is waited for, so each mode succeeds at once.
    fn stop(&mut self, origin: ClientInfo, params: StopParams, reply: Reply) -> Flow {
        let preview = params.preview;
        let key = params.request_key.clone();
        // what a repeat of a request key is compared with
        let compared = serde_json::to_string(&StopParams {
            preview: false,
            accept: Accept::Nothing,
            request_key: None,
            ..params.clone()
        })
        .unwrap_or_default();
        let repeated = match &key {
            Some(key) => self.operations.repeated(key, "core.stop", &compared),
            None => Ok(None),
        };
        let repeated = match repeated {
            Ok(repeated) => repeated,
            Err(code) => {
                reply.send(Err::<OneOperation, _>(errors::operation(code)));
                return Flow::Continue;
            }
        };
        if preview {
            reply.send(Ok(OrPreview::<OneOperation>::Preview {
                preview: Loss::default(),
            }));
            return Flow::Continue;
        }
        if let Some(operation) = repeated {
            reply.send(Ok(OneOperation { operation }));
            return Flow::Continue;
        }
        let mode = match params.mode {
            StopMode::Now => "now",
            StopMode::AfterJobs => "after_jobs",
            StopMode::IfIdle => "if_idle",
        };
        let now = SystemTime::now();
        let id = self
            .operations
            .start("core.stop", origin.clone(), Some(mode.to_string()), now);
        if let Some(key) = key {
            self.operations
                .remember(key, "core.stop", compared, id.clone());
        }
        let outcome = Outcome {
            state: OperationState::Succeeded,
            result: Some(Report {
                removed: None,
                failed_jobs: Some(Vec::new()),
                leftovers: Some(Vec::new()),
            }),
            cancelled_by: None,
            state_revision: self.revision(),
        };
        let finished = self.operations.finish(&id, outcome, now);
        self.settle(finished.as_ref());
        self.end(&CancelledBy {
            method: "core.stop".to_string(),
            origin,
        });
        match finished {
            Some(operation) => reply.send(Ok(OneOperation { operation })),
            None => reply.send(Err::<OneOperation, _>(errors::fault())),
        }
        Flow::End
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
