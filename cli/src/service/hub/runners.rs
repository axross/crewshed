use super::super::config::{self, TokenFact};
use super::super::time::rfc3339;
use super::*;
use crate::host_config::{Migration, MigrationFailure};
use crate::instance::marshal::{MarshalLock, Remedy};
use crate::instance::restart::{RestartPolicy, Verdict};
use crate::runtime::board::StartCheck;
use crate::token_store::TokenKey;
use crate::validate::Plan;
use crewshed_client::error::{ErrorData, ReasonCode, code};
use crewshed_client::loss::RunnerRef;
use crewshed_client::params::StartParams;
use crewshed_client::state::{Activity, Leftover, Pool, Removed, StopReason};
use std::time::Duration;
use std::time::SystemTime;
use tokio::sync::Semaphore;
use tokio::time::Instant;

mod collection;
mod requests;
use requests::{Checking, Restart, Waiting, busy};

pub(in crate::service) enum CheckImage {
    Changed(Box<Plan>),
    Restart(Box<Plan>),
}

#[derive(Default)]
pub(in crate::service) struct Fleet {
    pub diagnostics: Option<Reply>,
    count: Option<collection::Pending>,
    pub collecting: Option<(String, SystemTime)>,
    pub deferred_end: Option<Event>,
    pub active: bool,
    pub turn: Arc<tokio::sync::Mutex<()>>,
    pub down: std::collections::BTreeSet<String>,
    pub check_image: Option<CheckImage>,
    pub checking_image: bool,
    pub order: Option<crate::agent::core::ApplyOrder>,
    pub applying: bool,
    pub apply_id: Option<String>,
    pub cancel_apply: Option<watch::Sender<bool>>,
    pub remaining: Option<watch::Receiver<Option<Arc<Plan>>>>,
    pub interrupted: Option<Arc<Plan>>,
    pub preparing_write: bool,
    pub starting: Option<String>,
    pub stopping: bool,
    pub ending: bool,
    pub draining: bool,
    pub checking: bool,
    pub check: Option<Plan>,
    pending: Option<Checking>,
    waiting: Option<Waiting>,
    restart: Option<Restart>,
    cancel_reply: Option<Reply>,
    pub reason: Option<StopReason>,
    pub pools: Vec<Pool>,
    pub loss: Loss,
    pub left: Vec<Leftover>,
    pub removed: Option<Removed>,
    pub held: u32,
    pub marshal: Option<MarshalLock>,
    pub profile: Option<Profile>,
    pub launch: bool,
    pub booting: bool,
    pub reading: tokio::task::JoinSet<Option<Configured>>,
    pub readers: Option<Arc<Semaphore>>,
    pub preparing: bool,
    pub changed: Option<(TokenKey, TokenFact)>,
    pub refresh_tokens: bool,
    pub since: Option<SystemTime>,
    /// the check of a run that the state's images have not taken yet.
    pub start_check: Option<StartCheck>,
    stops: Vec<String>,
    failed_jobs: Vec<RunnerRef>,
    // set when a restart reaches its start, even if no jobs failed.
    restart_jobs: Option<Vec<RunnerRef>>,
    cancelled: Option<CancelledBy>,
    failure: Option<ReasonCode>,
    retry: Option<(tokio::time::Instant, SystemTime)>,
    policy: RestartPolicy,
}

pub(in crate::service) enum Event {
    Refresh,
    Counted(Result<Box<Loss>, Box<RpcError>>),
    Collected {
        pools: Vec<crewshed_client::operation::CollectionPool>,
        stop_failed: bool,
    },
    ImageChecked(Result<Vec<crate::profile::Os>, ReasonCode>),
    Applied(Result<(), ReasonCode>),
    Checked(Result<Vec<RunnerRef>, ReasonCode>),
    Started,
    Signal(ReasonCode),
    Ended(Option<(ReasonCode, SystemTime)>),
}

pub(in crate::service) trait Engine {
    fn inspect(&self, fleet: &mut Fleet, configured: &mut Configured);
    fn apply(&mut self, fleet: &mut Fleet, configured: &Configured);
    fn next(&mut self) -> impl Future<Output = Event>;
}

#[cfg(test)]
impl Engine for () {
    fn inspect(&self, _: &mut Fleet, _: &mut Configured) {}
    fn apply(&mut self, _: &mut Fleet, _: &Configured) {}
    async fn next(&mut self) -> Event {
        std::future::pending().await
    }
}

impl Fleet {
    pub(super) fn readers(&mut self) -> Arc<Semaphore> {
        // leave room for a new read beside a cancelled one, but bound the
        // threads a series of cancellations can leave in the filesystem.
        Arc::clone(
            self.readers
                .get_or_insert_with(|| Arc::new(Semaphore::new(2))),
        )
    }

    pub(super) fn render(&self, state: &mut State) {
        state.leftovers.clone_from(&self.left);
        if let Some(since) = self.since {
            let (word, operation) = if self.stopping {
                (
                    "stopping",
                    self.stops
                        .first()
                        .cloned()
                        .or_else(|| self.restart.as_ref().map(|restart| restart.id.clone())),
                )
            } else if let Some(wait) = &self.waiting {
                ("waiting", Some(wait.id.clone()))
            } else if self.applying {
                ("applying", self.apply_id.clone())
            } else if self.starting.is_some()
                || self.retry.is_some()
                || self.booting
                || self.preparing
            {
                ("starting", self.starting.clone())
            } else {
                ("none", None)
            };
            state.activity = Activity {
                word: word.into(),
                since: rfc3339(since),
                operation,
            };
            state.runners.wanted =
                self.active && (self.restart.is_some() || (!self.draining && !self.stopping));
            state.runners.running =
                self.active && !self.stopping && matches!(word, "none" | "waiting" | "applying");
            state.runners.reason.clone_from(&self.reason);
            state.runners.restart_due = self.retry.map(|(_, due)| rfc3339(due));
            state.removed.clone_from(&self.removed);
        }
        if !self.stopping
            && self.waiting.is_none()
            && let Some((id, since)) = &self.collecting
        {
            state.activity = Activity {
                word: "collecting".into(),
                since: rfc3339(*since),
                operation: Some(id.clone()),
            };
        }
        if !self.pools.is_empty() {
            state.pools.clone_from(&self.pools);
            state.runners.up = state.pools.iter().map(|p| p.runners_up).sum();
        }
    }

    fn preview(&self) -> Loss {
        if !self.active || self.stopping {
            return Loss {
                start: self.restart.is_some(),
                ..Loss::default()
            };
        }
        let mut loss = self.loss.clone();
        loss.start =
            self.starting.is_some() || self.retry.is_some() || self.booting || self.preparing;
        loss
    }

    pub(super) fn deadline(&self) -> Option<tokio::time::Instant> {
        self.waiting
            .as_ref()
            .and_then(|wait| wait.until)
            .or_else(|| self.retry.map(|(at, _)| at))
    }

    fn stop(&mut self, loss: Loss) {
        self.applying = false;
        self.order = None;
        self.draining = false;
        self.stopping = true;
        self.since = Some(SystemTime::now());
        self.failed_jobs = loss.running_jobs;
        self.retry = None;
        self.launch = false;
        // a blocking read may outlive its start. drop its receiver so that neither
        // its result nor the wait for it can belong to a later start.
        self.reading = tokio::task::JoinSet::new();
        self.preparing = false;
    }
}

pub(super) fn accepts(accept: &Accept, loss: &Loss) -> bool {
    match accept {
        Accept::Nothing => loss == &Loss::default(),
        Accept::Any => true,
        Accept::MaxFailedJobs(n) => {
            loss.running_jobs.len() + loss.unknown_jobs.len() <= *n as usize
        }
        Accept::Loss(previous) => {
            (!loss.start || previous.start)
                && (!loss.build || previous.build)
                && loss
                    .tokens
                    .iter()
                    .all(|owner| previous.tokens.contains(owner))
                && loss
                    .evidence
                    .iter()
                    .all(|item| previous.evidence.contains(item))
                && loss.export_room.iter().all(|room| {
                    previous.export_room.iter().any(|old| {
                        old.pool == room.pool
                            && match old.room {
                                Some(false) => true,
                                None => room.room != Some(false),
                                Some(true) => room.room == Some(true),
                            }
                    })
                })
                && loss.runners.iter().all(|r| previous.runners.contains(r))
                && loss
                    .running_jobs
                    .iter()
                    .all(|r| previous.running_jobs.contains(r))
                && loss
                    .unknown_jobs
                    .iter()
                    .all(|r| previous.unknown_jobs.contains(r))
        }
    }
}

fn failure(code: ReasonCode) -> StopReason {
    let (word, message) = match code {
        ReasonCode::Slept => ("slept", "The host slept."),
        ReasonCode::NetworkChanged => ("network_changed", "The primary network changed."),
        ReasonCode::MarshalRunning => ("marshal_running", "Quit Marshal first."),
        ReasonCode::HostUnsupported => (
            "host_unsupported",
            "Check the Tart and Softnet prerequisites.",
        ),
        ReasonCode::ImageUnusable => ("image_unusable", "Check the runner image."),
        ReasonCode::NoPoolStarted | ReasonCode::TokenMissing | ReasonCode::TokenUnreadable => (
            "no_pool_started",
            "Check the pools and store missing or unreadable tokens with tokens set.",
        ),
        ReasonCode::OperationFailed => (
            "restart_limit",
            "The runtime failed four times in ten minutes.",
        ),
        _ => ("runtime_failure", "The runtime failed."),
    };
    StopReason {
        code: word.into(),
        message: format!("{message} Run runners start to try again."),
    }
}

impl Hub {
    pub(super) fn start(&mut self, origin: ClientInfo, params: StartParams, reply: Reply) {
        const METHOD: &str = "runners.start";
        if let Some(key) = &params.request_key {
            match self.operations.repeated(key, METHOD, "") {
                Ok(Some(operation)) => return reply.send(Ok(OneOperation { operation })),
                Ok(None) => {}
                Err(code) => return reply.send(Err::<(), _>(errors::operation(code))),
            }
        }
        if self.fleet.busy() {
            return reply.send(Err::<(), _>(busy()));
        }
        if let Some(error) = self.fleet.marshal_error() {
            if !self.fleet.active {
                self.fleet.since = Some(SystemTime::now());
                self.fleet.reason = Some(failure(ReasonCode::MarshalRunning));
            }
            return reply.send(Err::<(), _>(error));
        }
        if !self.fleet.active {
            if let Err(error) = self.read_plan() {
                return reply.send(Err::<(), _>(error));
            }
            self.fleet.preparing = true;
        }
        let fleet = &mut self.fleet;
        let id = self
            .operations
            .start(METHOD, origin, None, SystemTime::now());
        if let Some(key) = params.request_key {
            self.operations
                .remember(key, METHOD, String::new(), id.clone());
        }
        if fleet.active {
            self.complete(
                &id,
                Report {
                    removed: Some(Vec::new()),
                    failed_jobs: Some(Vec::new()),
                    leftovers: None,
                    ..Report::default()
                },
                None,
                None,
                self.revision(),
            );
        } else {
            self.operations
                .progress(&id, "Reading the runner configuration.");
            fleet.policy.clear();
            fleet.since = Some(SystemTime::now());
            fleet.active = true;
            fleet.launch = false;
            fleet.starting = Some(id.clone());
            fleet.reason = None;
            fleet.removed = None;
            fleet.pools.clear();
            fleet.loss = Loss::default();
            fleet.failed_jobs.clear();
        }
        reply.send(self.found(&id));
    }

    pub(super) fn loaded(&mut self, result: Result<Option<Configured>, tokio::task::JoinError>) {
        if self.fleet.checking {
            self.plan_read(result);
            return;
        }
        if !self.fleet.preparing {
            return;
        }
        self.fleet.preparing = false;
        let error = match result {
            Ok(Some(mut loaded)) => {
                match &loaded.loaded.migration {
                    Migration::Failed(MigrationFailure::JsonRejected(_)) => {
                        loaded.problems = std::mem::take(&mut self.configured.problems);
                        loaded.problems_omitted = self.configured.problems_omitted;
                    }
                    Migration::Failed(_) => {
                        loaded.keep_json(&self.configured);
                    }
                    _ => {}
                }
                // a failed start drops the plan but must not forget the last adopted
                // revision used to detect competing preference writes.
                if loaded.loaded.in_use.is_none() {
                    loaded.revision = self.configured.revision.take();
                }
                loaded.tokens = std::mem::take(&mut self.configured.tokens);
                self.configured = loaded;
                if self.configured.loaded.in_use.is_some() {
                    if let Some(id) = &self.fleet.starting {
                        self.operations.progress(id, "Starting the runner pools.");
                    }
                    self.fleet.booting = true;
                    self.fleet.launch = true;
                    return;
                }
                tokens::configuration_error(&self.configured)
            }
            Ok(None) | Err(_) => errors::fault(),
        };
        self.fleet.active = false;
        self.fleet.since = None;
        self.fleet.pools.clear();
        if let Some(id) = self.fleet.starting.take() {
            let outcome = Outcome {
                state: OperationState::Failed,
                result: None,
                error: Some(Box::new(error.data)),
                cancelled_by: None,
                state_revision: self.revision() + 1,
            };
            let operation = self.operations.finish(&id, outcome, SystemTime::now());
            self.settle(operation.as_ref());
        }
    }

    pub(super) fn complete(
        &mut self,
        id: &str,
        result: Report,
        failed: Option<ReasonCode>,
        cancelled_by: Option<CancelledBy>,
        state_revision: u64,
    ) {
        let error = failed.map(|code| {
            Box::new(ErrorData {
                next_step: self
                    .fleet
                    .reason
                    .as_ref()
                    .map(|reason| reason.message.clone()),
                ..ErrorData::new(code)
            })
        });
        let state = if error.is_some() {
            OperationState::Failed
        } else if cancelled_by.is_some() {
            OperationState::Cancelled
        } else {
            OperationState::Succeeded
        };
        let finished = self.operations.finish(
            id,
            Outcome {
                state,
                result: Some(result),
                error,
                cancelled_by,
                state_revision,
            },
            SystemTime::now(),
        );
        self.settle(finished.as_ref());
    }

    fn finish_start(&mut self) {
        let Some(id) = self.fleet.starting.take() else {
            return;
        };
        let restarting = self
            .operations
            .find(&id)
            .is_ok_and(|op| op.method == "runners.restart");
        let launched = !restarting || self.fleet.restart_jobs.is_some();
        let (jobs, removed) = if launched {
            let mut jobs = self.fleet.restart_jobs.take().unwrap_or_default();
            jobs.extend_from_slice(&self.fleet.failed_jobs);
            let removed = self
                .fleet
                .removed
                .as_ref()
                .map(|r| r.items.clone())
                .unwrap_or_default();
            (jobs, removed)
        } else {
            // the previous start owns the removals. the interrupted restart
            // alone owns any jobs it failed before the later stop arrived.
            (std::mem::take(&mut self.fleet.failed_jobs), Vec::new())
        };
        let report = Report {
            removed: Some(removed),
            failed_jobs: Some(jobs),
            leftovers: restarting.then(|| self.fleet.left.clone()),
            ..Report::default()
        };
        let by = self.fleet.cancelled.take();
        self.complete(&id, report, self.fleet.failure, by, self.revision() + 1);
        if let Some(reply) = self.fleet.cancel_reply.take() {
            reply.send(self.found(&id));
        }
    }

    pub(super) fn event(&mut self, event: Event) -> Flow {
        let now = SystemTime::now();
        match event {
            Event::Refresh => {}
            Event::Counted(loss) => self.counted(loss),
            Event::Collected { pools, stop_failed } => {
                self.collected(pools, stop_failed);
                if let Some(ended) = self.fleet.deferred_end.take() {
                    return self.event(ended);
                }
            }
            Event::ImageChecked(result) => self.image_checked(result),
            Event::Applied(result) => {
                self.fleet.applying = false;
                self.fleet.interrupted = self
                    .fleet
                    .remaining
                    .take()
                    .and_then(|plan| plan.borrow().clone());
                self.finish_write(result.err(), None);
            }
            Event::Checked(result) => self.checked(result),
            Event::Started if !self.fleet.stopping => {
                self.fleet.booting = false;
                self.fleet.since = Some(now);
                self.fleet.reason = None;
                self.finish_start();
                self.fleet.failed_jobs.clear();
            }
            Event::Started => {}
            Event::Signal(code) if !self.fleet.stopping => {
                self.fail_write();
                self.abandon_check(busy());
                self.interrupt_wait(Some(code));
                if !self.fleet.stopping {
                    self.fleet.stop(self.fleet.preview());
                }
                self.fleet.failure = Some(code);
            }
            Event::Signal(_) => {}
            // settle the collection before completing a stop or scheduling a retry.
            Event::Ended(_) if self.fleet.collecting.is_some() => {
                self.fleet.deferred_end = Some(event);
            }
            Event::Ended(cause) => {
                self.fleet.remaining = None;
                self.fleet.interrupted = None;
                self.fail_write();
                self.abandon_check(busy());
                self.interrupt_wait(
                    cause
                        .map(|(code, _)| code)
                        .filter(|code| *code != ReasonCode::OperationFailed),
                );
                self.fleet.booting = false;
                self.fleet.since = Some(now);
                if let Some(restart) = self.fleet.restart.take() {
                    self.launch_checked(restart);
                    return Flow::Continue;
                }
                if !self.fleet.stopping
                    && let Some((ReasonCode::OperationFailed, failed_at)) = cause
                    && let Verdict::RestartAfter(delay) =
                        self.fleet.policy.record_failure(failed_at)
                {
                    self.fleet.retry = Some((tokio::time::Instant::now() + delay, now + delay));
                    if let Some(id) = &self.fleet.starting {
                        self.operations
                            .progress(id, "Waiting to retry after a runtime failure.");
                    }
                    self.fleet.reason = Some(StopReason {
                        code: "runtime_failure".into(),
                        message: "The runtime failed. The runners will restart automatically."
                            .into(),
                    });
                    return Flow::Continue;
                }
                if !self.fleet.stopping {
                    self.fleet.failure = cause.map(|(code, _)| code);
                }
                self.fleet.active = false;
                let stopped_by_event = self.fleet.stopping;
                self.fleet.stopping = false;
                self.fleet.reason = Some(match self.fleet.failure {
                    Some(ReasonCode::OperationFailed) if self.fleet.ending => StopReason {
                        code: "core_stopping".into(),
                        message:
                            "The core is shutting down. Run runners start again after it stops."
                                .into(),
                    },
                    Some(ReasonCode::OperationFailed) if stopped_by_event => StopReason {
                        code: "runtime_failure".into(),
                        message: "An error stopped the runners. Run runners start to try again."
                            .into(),
                    },
                    Some(code) => failure(code),
                    None => StopReason {
                        code: "by_you".into(),
                        message: "Stopped by you.".into(),
                    },
                });
                self.finish_start();
                self.fleet.cancelled = None;
                self.fleet.failure = None;
                for id in std::mem::take(&mut self.fleet.stops) {
                    let report = Report {
                        failed_jobs: Some(self.fleet.failed_jobs.clone()),
                        leftovers: Some(self.fleet.left.clone()),
                        removed: None,
                        ..Report::default()
                    };
                    self.complete(&id, report, None, None, self.revision() + 1);
                }
                if self.fleet.ending {
                    return Flow::End;
                }
            }
        }
        Flow::Continue
    }

    pub(super) fn retry(&mut self) {
        if let Some(id) = &self.fleet.starting {
            self.operations.progress(id, "Retrying the runner pools.");
        }
        self.fleet.retry = None;
        self.fleet.booting = true;
        self.fleet.launch = true;
        self.fleet.reason = None;
        self.fleet.since = Some(SystemTime::now());
    }

    pub(super) fn shutdown(&mut self) {
        self.abandon_count();
        self.fail_write();
        self.abandon_check(errors::core_stopping());
        self.interrupt_wait(Some(ReasonCode::OperationFailed));
        if let Some(restart) = self.fleet.restart.take() {
            self.fleet.starting = Some(restart.id);
            self.fleet.failure = Some(ReasonCode::OperationFailed);
        }
        if !self.fleet.stopping {
            self.fleet.stop(self.fleet.preview());
            self.fleet.failure = Some(ReasonCode::OperationFailed);
        }
        self.fleet.ending = true;
    }
}

pub(super) async fn deadline(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}
