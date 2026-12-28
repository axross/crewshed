use super::super::config::{self, TokenFact};
use super::super::time::rfc3339;
use super::*;
use crate::host_config::{Migration, Origin};
use crate::instance::marshal::{MarshalLock, Remedy};
use crate::instance::restart::{RestartPolicy, Verdict};
use crate::token_store::TokenKey;
use crewshed_client::error::{ErrorData, ReasonCode, code};
use crewshed_client::loss::RunnerRef;
use crewshed_client::params::StartParams;
use crewshed_client::state::{Activity, Leftover, Pool, Removed, StopReason};
use std::time::SystemTime;
use tokio::sync::Semaphore;

#[derive(Default)]
pub(in crate::service) struct Fleet {
    pub active: bool,
    pub starting: Option<String>,
    pub stopping: bool,
    pub ending: bool,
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
    pub since: Option<SystemTime>,
    stops: Vec<String>,
    failed_jobs: Vec<RunnerRef>,
    cancelled: Option<CancelledBy>,
    failure: Option<ReasonCode>,
    retry: Option<(tokio::time::Instant, SystemTime)>,
    policy: RestartPolicy,
}

pub(in crate::service) enum Event {
    Refresh,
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
                ("stopping", self.stops.first().cloned())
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
            state.runners.wanted = self.active && !self.stopping;
            state.runners.running = self.active && !self.stopping && word == "none";
            state.runners.reason.clone_from(&self.reason);
            state.runners.restart_due = self.retry.map(|(_, due)| rfc3339(due));
            state.removed.clone_from(&self.removed);
        }
        if !self.pools.is_empty() {
            state.pools.clone_from(&self.pools);
            state.runners.up = state.pools.iter().map(|p| p.runners_up).sum();
        }
    }

    fn preview(&self) -> Loss {
        if !self.active || self.stopping {
            return Loss::default();
        }
        let mut loss = self.loss.clone();
        loss.start =
            self.starting.is_some() || self.retry.is_some() || self.booting || self.preparing;
        loss
    }

    pub(super) fn deadline(&self) -> Option<tokio::time::Instant> {
        self.retry.map(|(at, _)| at)
    }

    fn stop(&mut self, loss: Loss) {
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

fn accepts(accept: &Accept, loss: &Loss) -> bool {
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
        let fleet = &mut self.fleet;
        if fleet.stopping
            || fleet.starting.is_some()
            || fleet.retry.is_some()
            || fleet.booting
            || !fleet.reading.is_empty()
        {
            return reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::Busy,
                "the runners are changing state",
                "Wait for the current operation to finish.",
            ))));
        }
        if let Some(message) = fleet
            .marshal
            .as_ref()
            .and_then(|lock| lock.refusal(Remedy::Start))
        {
            if !fleet.active {
                fleet.since = Some(SystemTime::now());
                fleet.reason = Some(failure(ReasonCode::MarshalRunning));
            }
            return reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::MarshalRunning,
                message,
                "Quit Marshal and run runners start again.",
            ))));
        }
        if !fleet.active {
            let (Some(folder), Some(profile)) = (self.configured.path.parent(), fleet.profile)
            else {
                return reply.send(Err::<(), _>(errors::fault()));
            };
            let folder = folder.to_path_buf();
            let readers = fleet.readers();
            // migration belongs to core launch. a cancelled read must never write.
            fleet.reading.spawn(async move {
                let permit = readers.acquire_owned().await.ok()?;
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    config::load(&folder, profile, false)
                })
                .await
                .ok()
            });
            fleet.preparing = true;
        }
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
        if !self.fleet.preparing {
            return;
        }
        self.fleet.preparing = false;
        let error = match result {
            Ok(Some(mut loaded)) => {
                // a failed write at core launch may have left the validated JSON
                // in use while the TOML file is still absent.
                if loaded.loaded.migration == Migration::Pending
                    && self
                        .configured
                        .loaded
                        .in_use
                        .as_ref()
                        .is_some_and(|current| current.origin == Origin::Json)
                {
                    loaded.loaded.in_use = self.configured.loaded.in_use.take();
                    loaded
                        .loaded
                        .migration
                        .clone_from(&self.configured.loaded.migration);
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

    pub(super) fn stop(
        &mut self,
        core: bool,
        origin: ClientInfo,
        params: StopParams,
        reply: Reply,
    ) -> Flow {
        let method = if core { "core.stop" } else { "runners.stop" };
        let compared = serde_json::to_string(&StopParams {
            mode: params.mode,
            wait_limit_seconds: params.wait_limit_seconds,
            ..StopParams::default()
        })
        .unwrap_or_default();
        if let Some(key) = &params.request_key {
            match self.operations.repeated(key, method, &compared) {
                Ok(Some(operation)) if !params.preview => {
                    reply.send(Ok(OneOperation { operation }));
                    return Flow::Continue;
                }
                Err(code) => {
                    reply.send(Err::<(), _>(errors::operation(code)));
                    return Flow::Continue;
                }
                _ => {}
            }
        }
        let joining = if core && self.fleet.ending {
            // a system shutdown can be stopping the runners without a client operation.
            let Some(operation) = self
                .operations
                .running()
                .into_iter()
                .find(|op| op.method == method)
            else {
                reply.send(Err::<(), _>(errors::core_stopping()));
                return Flow::Continue;
            };
            Some(operation)
        } else {
            None
        };
        let loss = self.fleet.preview();
        if (!core && params.mode != StopMode::Now)
            || (self.fleet.active && params.mode == StopMode::AfterJobs)
        {
            let mut error = RpcError::of(
                ReasonCode::UnknownWord,
                "this stop mode is not supported",
                "Use now.",
            );
            error.code = code::INVALID_PARAMS;
            error.data.place = Some("params.mode".into());
            reply.send(Err::<(), _>(Box::new(error)));
            return Flow::Continue;
        }
        if params.mode == StopMode::IfIdle
            && (!loss.running_jobs.is_empty() || !loss.unknown_jobs.is_empty())
        {
            reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::JobsRunning,
                "jobs may still be running",
                "Wait for them to finish.",
            ))));
            return Flow::Continue;
        }
        if params.preview {
            reply.send(Ok(OrPreview::<OneOperation>::Preview { preview: loss }));
            return Flow::Continue;
        }
        if !accepts(&params.accept, &loss) {
            let mut error = RpcError::of(
                ReasonCode::LossNotAccepted,
                "stopping needs confirmation",
                "Preview the stop and accept the loss.",
            );
            error.data.preview = Some(Box::new(loss));
            reply.send(Err::<(), _>(Box::new(error)));
            return Flow::Continue;
        }
        if let Some(operation) = joining {
            if let Some(key) = params.request_key {
                self.operations
                    .remember(key, method, compared, operation.id.clone());
            }
            reply.send(Ok(OneOperation { operation }));
            return Flow::Continue;
        }
        let mode = match params.mode {
            StopMode::Now => "now",
            StopMode::AfterJobs => "after_jobs",
            StopMode::IfIdle => "if_idle",
        };
        let id =
            self.operations
                .start(method, origin.clone(), Some(mode.into()), SystemTime::now());
        if let Some(key) = params.request_key {
            self.operations.remember(key, method, compared, id.clone());
        }
        let by = CancelledBy {
            method: method.into(),
            origin,
        };
        if self.fleet.active && (!self.fleet.stopping || core) {
            if !self.fleet.stopping {
                self.fleet.stop(loss);
                self.fleet.cancelled = Some(by);
                if let Some(start) = &self.fleet.starting {
                    self.operations.progress(start, "Cancelling the start.");
                }
            }
            self.fleet.ending |= core;
            self.fleet.stops.push(id.clone());
            self.operations.progress(
                &id,
                if core {
                    "Stopping the runners before the core shuts down."
                } else {
                    "Stopping the runners and cleaning up their workloads."
                },
            );
            reply.send(self.found(&id));
            return Flow::Continue;
        }
        let report = Report {
            failed_jobs: Some(Vec::new()),
            leftovers: Some(self.fleet.left.clone()),
            removed: None,
        };
        self.complete(&id, report, None, None, self.revision());
        let ends = core && !self.fleet.active;
        if ends {
            self.end(&by);
        }
        reply.send(self.found(&id));
        if ends { Flow::End } else { Flow::Continue }
    }

    fn complete(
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
        let report = Report {
            removed: Some(
                self.fleet
                    .removed
                    .as_ref()
                    .map(|r| r.items.clone())
                    .unwrap_or_default(),
            ),
            failed_jobs: Some(self.fleet.failed_jobs.clone()),
            leftovers: None,
        };
        let by = self.fleet.cancelled.take();
        self.complete(&id, report, self.fleet.failure, by, self.revision() + 1);
    }

    pub(super) fn event(&mut self, event: Event) -> Flow {
        let now = SystemTime::now();
        match event {
            Event::Refresh => {}
            Event::Started if !self.fleet.stopping => {
                self.fleet.booting = false;
                self.fleet.since = Some(now);
                self.fleet.reason = None;
                self.finish_start();
            }
            Event::Started => {}
            Event::Signal(code) if !self.fleet.stopping => {
                self.fleet.stop(self.fleet.preview());
                self.fleet.failure = Some(code);
            }
            Event::Signal(_) => {}
            Event::Ended(cause) => {
                self.fleet.booting = false;
                self.fleet.since = Some(now);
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
                self.fleet.stopping = false;
                self.fleet.reason = Some(match self.fleet.failure {
                    Some(ReasonCode::OperationFailed) if self.fleet.ending => StopReason {
                        code: "core_stopping".into(),
                        message:
                            "The core is shutting down. Run runners start again after it stops."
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
