//! a restart checks the proposed plan while the old one runs. only after
//! confirmation can it drain or stop the old pools.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Stop,
    Core,
    Restart,
}

impl Action {
    fn method(self) -> &'static str {
        match self {
            Self::Stop => "runners.stop",
            Self::Core => "core.stop",
            Self::Restart => "runners.restart",
        }
    }
}

pub(super) struct Checking {
    origin: ClientInfo,
    params: StopParams,
    reply: Reply,
    loaded: Option<Configured>,
}

pub(super) struct Restart {
    pub(super) id: String,
    configured: Configured,
}

pub(super) struct Waiting {
    pub(super) id: String,
    pub(super) until: Option<Instant>,
    action: Action,
}

pub(super) fn busy() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::Busy,
        "the runners are changing state",
        "Wait for the current operation to finish.",
    ))
}

fn jobs(loss: &Loss) -> bool {
    !loss.running_jobs.is_empty() || !loss.unknown_jobs.is_empty()
}

fn comparison(params: &StopParams) -> String {
    serde_json::to_string(&StopParams {
        mode: params.mode,
        wait_limit_seconds: params.wait_limit_seconds,
        ..StopParams::default()
    })
    .unwrap_or_default()
}

pub(super) fn confirmation(
    reply: Reply,
    preview: bool,
    accept: &Accept,
    loss: Loss,
) -> Option<Reply> {
    if preview {
        reply.send(Ok(OrPreview::<OneOperation>::Preview { preview: loss }));
    } else if !accepts(accept, &loss) {
        let mut error = RpcError::of(
            ReasonCode::LossNotAccepted,
            "this request needs confirmation",
            "Preview the request and accept the loss.",
        );
        error.data.preview = Some(Box::new(loss));
        reply.send(Err::<(), _>(Box::new(error)));
    } else {
        return Some(reply);
    }
    None
}

fn limit(params: &StopParams) -> Result<Option<(Instant, SystemTime)>, Box<RpcError>> {
    let Some(seconds) = params.wait_limit_seconds else {
        return Ok(None);
    };
    let duration = Duration::from_secs(seconds.get());
    let clocks = Instant::now()
        .checked_add(duration)
        .zip(SystemTime::now().checked_add(duration))
        .filter(|(_, due)| {
            due.duration_since(SystemTime::UNIX_EPOCH)
                .is_ok_and(|elapsed| {
                    elapsed.as_millis() <= u128::from(crate::runtime::name::LATEST_UNIX_MILLIS)
                })
        });
    clocks.map(Some).ok_or_else(|| {
        let mut error = RpcError::of(
            ReasonCode::InvalidParameter,
            "the wait limit is too large",
            "Give a shorter wait limit.",
        );
        error.code = code::INVALID_PARAMS;
        error.data.place = Some("params.wait_limit_seconds".into());
        Box::new(error)
    })
}

impl Fleet {
    pub(in crate::service::hub) fn restart_plan(&mut self) -> Option<&mut Configured> {
        if let Some(restart) = &mut self.restart {
            return Some(&mut restart.configured);
        }
        self.pending.as_mut()?.loaded.as_mut()
    }

    pub(in crate::service::hub) fn busy(&self) -> bool {
        self.collecting.is_some()
            || self.preparing_write
            || self.applying
            || self.stopping
            || self.starting.is_some()
            || self.retry.is_some()
            || self.booting
            || self.checking
            || self.draining
            || !self.reading.is_empty()
    }

    pub(super) fn marshal_error(&self) -> Option<Box<RpcError>> {
        self.marshal
            .as_ref()
            .and_then(|lock| lock.refusal(Remedy::Start))
            .map(|message| {
                Box::new(RpcError::of(
                    ReasonCode::MarshalRunning,
                    message,
                    "Quit Marshal and try again.",
                ))
            })
    }
}

impl Hub {
    pub(in crate::service::hub) fn read_plan(&mut self) -> Result<(), Box<RpcError>> {
        let (Some(folder), Some(profile)) = (self.configured.path.parent(), self.fleet.profile)
        else {
            return Err(errors::fault());
        };
        let folder = folder.to_path_buf();
        let readers = self.fleet.readers();
        let read = self.configured.runner_read();
        // dropping the task cancels the receiver. the permit stays with the
        // filesystem read until it ends and no read here can migrate a file.
        self.fleet.reading.spawn(async move {
            let permit = readers.acquire_owned().await.ok()?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                config::load(&folder, profile, read)
            })
            .await
            .ok()
        });
        Ok(())
    }

    fn replay(&self, reply: Reply, action: Action, params: &StopParams) -> Option<Reply> {
        let Some(key) = &params.request_key else {
            return Some(reply);
        };
        if self.publishing_with_key(key) {
            reply.send(Err::<(), _>(busy()));
            return None;
        }
        match self
            .operations
            .repeated(key, action.method(), &comparison(params))
        {
            Ok(Some(operation)) if !params.preview => reply.send(Ok(OneOperation { operation })),
            Err(code) => reply.send(Err::<(), _>(errors::operation(code))),
            _ => return Some(reply),
        }
        None
    }

    pub(in crate::service::hub) fn restart(
        &mut self,
        origin: ClientInfo,
        params: StopParams,
        reply: Reply,
    ) {
        let Some(reply) = self.replay(reply, Action::Restart, &params) else {
            return;
        };
        if self.fleet.busy() {
            return reply.send(Err::<(), _>(busy()));
        }
        if let Some(error) = self.fleet.marshal_error() {
            return reply.send(Err::<(), _>(error));
        }
        if let Err(error) = self.read_plan() {
            return reply.send(Err::<(), _>(error));
        }
        self.fleet.pending = Some(Checking {
            origin,
            params,
            reply,
            loaded: None,
        });
        self.fleet.checking = true;
    }

    pub(in crate::service::hub) fn drop_abandoned_preview(&mut self) {
        if self
            .fleet
            .pending
            .as_ref()
            .is_some_and(|check| check.params.preview && check.reply.to.is_closed())
        {
            self.abandon_check(busy());
        }
    }

    pub(in crate::service::hub) fn abandon_check(&mut self, error: Box<RpcError>) {
        if let Some(check) = self.fleet.pending.take() {
            self.fleet.reading = tokio::task::JoinSet::new();
            self.fleet.checking = false;
            self.fleet.check = None;
            check.reply.send(Err::<(), _>(error));
        }
    }

    pub(super) fn plan_read(&mut self, result: Result<Option<Configured>, tokio::task::JoinError>) {
        let Ok(Some(mut loaded)) = result else {
            return self.abandon_check(errors::fault());
        };
        match loaded.loaded.migration {
            Migration::Failed(MigrationFailure::JsonRejected(_)) => {
                loaded.problems.clone_from(&self.configured.problems);
                loaded.problems_omitted = self.configured.problems_omitted;
            }
            Migration::Failed(_) => {
                loaded.keep_json(&self.configured);
            }
            _ => {}
        }
        let Some(current) = &loaded.loaded.in_use else {
            return self.abandon_check(tokens::configuration_error(&loaded));
        };
        if let Some(check) = &mut self.fleet.pending {
            self.fleet.check = Some(current.plan.clone());
            check.loaded = Some(loaded);
        }
    }

    pub(in crate::service::hub) fn recheck_tokens(&mut self) {
        if let Some(current) = self
            .fleet
            .pending
            .as_ref()
            .and_then(|p| p.loaded.as_ref())
            .and_then(|c| c.loaded.in_use.as_ref())
        {
            self.fleet.check = Some(current.plan.clone());
        }
    }

    pub(super) fn checked(&mut self, result: Result<Vec<RunnerRef>, ReasonCode>) {
        let Some(Checking {
            origin,
            params,
            reply,
            loaded,
        }) = self.fleet.pending.take()
        else {
            return;
        };
        self.fleet.checking = false;
        self.fleet.check = None;
        let Some(configured) = loaded else {
            return reply.send(Err::<(), _>(errors::fault()));
        };
        if self.fleet.busy() || self.fleet.ending {
            return reply.send(Err::<(), _>(busy()));
        }
        if let Some(error) = self.fleet.marshal_error() {
            return reply.send(Err::<(), _>(error));
        }
        let returned = match result {
            Ok(returned) => returned,
            Err(code) => {
                return reply.send(Err::<(), _>(Box::new(RpcError::of(
                    code,
                    "the proposed runner plan could not be checked",
                    &failure(code).message,
                ))));
            }
        };
        self.change(
            Action::Restart,
            origin,
            params,
            reply,
            Some((configured, returned)),
        );
    }

    pub(in crate::service::hub) fn stop(
        &mut self,
        core: bool,
        origin: ClientInfo,
        params: StopParams,
        reply: Reply,
    ) -> Flow {
        let action = if core { Action::Core } else { Action::Stop };
        let Some(reply) = self.replay(reply, action, &params) else {
            return Flow::Continue;
        };
        self.change(action, origin, params, reply, None)
    }

    fn change(
        &mut self,
        action: Action,
        origin: ClientInfo,
        params: StopParams,
        reply: Reply,
        restart: Option<(Configured, Vec<RunnerRef>)>,
    ) -> Flow {
        let core = action == Action::Core;
        let method = action.method();
        if !core
            && self
                .fleet
                .waiting
                .as_ref()
                .is_some_and(|wait| wait.action == Action::Core)
        {
            reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::StopWaiting,
                "a core stop is waiting",
                "Wait for the core stop or cancel it.",
            ))));
            return Flow::Continue;
        }
        let joining = if core && self.fleet.ending {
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
        let until = match limit(&params) {
            Ok(until) => until,
            Err(error) => {
                reply.send(Err::<(), _>(error));
                return Flow::Continue;
            }
        };
        let mut loss = self.fleet.preview();
        if params.mode == StopMode::IfIdle && jobs(&loss) {
            reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::JobsRunning,
                "jobs may still be running",
                "Wait for them to finish.",
            ))));
            return Flow::Continue;
        }
        if let Some((_, returned)) = &restart {
            let slots: std::collections::BTreeSet<_> =
                returned.iter().map(|r| (r.pool.as_str(), r.slot)).collect();
            loss.runners
                .retain(|slot| !slots.contains(&(slot.pool.as_str(), slot.slot)));
        }
        let wait = params.mode == StopMode::AfterJobs && jobs(&loss);
        if wait && until.is_none() {
            loss.running_jobs.clear();
            loss.unknown_jobs.clear();
        }
        let Some(reply) = confirmation(reply, params.preview, &params.accept, loss) else {
            return Flow::Continue;
        };
        let compared = comparison(&params);
        if let Some(operation) = joining {
            if let Some(key) = params.request_key {
                self.operations
                    .remember(key, method, compared, operation.id.clone());
            }
            reply.send(Ok(OneOperation { operation }));
            return Flow::Continue;
        }
        self.abandon_count();
        self.abandon_check(busy());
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
        self.interrupt_publication(Ok(by.clone()));
        self.abandon_write(busy());
        self.finish_write(None, Some(by.clone()));
        self.cancel_wait(by.clone());
        let interrupt_restart = self.fleet.restart.is_some();
        if let Some((configured, _)) = restart {
            self.fleet.failed_jobs.clear();
            let restart = Restart {
                id: id.clone(),
                configured,
            };
            if !self.fleet.active {
                self.launch_checked(restart);
                reply.send(self.found(&id));
                return Flow::Continue;
            }
            self.fleet.restart = Some(restart);
        } else if let Some(restart) = self.fleet.restart.take() {
            self.fleet.starting = Some(restart.id);
            self.fleet.cancelled = Some(by.clone());
        }
        if self.fleet.collecting.is_some()
            || (self.fleet.active && (!self.fleet.stopping || core || interrupt_restart))
        {
            if wait {
                self.fleet.waiting = Some(Waiting {
                    id: id.clone(),
                    action,
                    until: until.map(|(at, _)| at),
                });
                self.fleet.draining = true;
                self.fleet.since = Some(SystemTime::now());
                if let Some((_, due)) = until {
                    self.operations.deadline(&id, due);
                }
                self.operations.progress(&id, "Waiting for jobs to finish.");
            } else {
                self.begin_stop(action, &id, Some(by));
            }
            reply.send(self.found(&id));
            return Flow::Continue;
        }
        let report = Report {
            failed_jobs: Some(Vec::new()),
            leftovers: Some(self.fleet.left.clone()),
            removed: None,
            ..Report::default()
        };
        self.complete(&id, report, None, None, self.revision());
        if core {
            self.end(&by);
        }
        reply.send(self.found(&id));
        if core { Flow::End } else { Flow::Continue }
    }

    fn begin_stop(&mut self, action: Action, id: &str, by: Option<CancelledBy>) {
        if !self.fleet.stopping {
            self.fleet.stop(self.fleet.preview());
            if let Some(start) = &self.fleet.starting {
                self.fleet.cancelled = by;
                self.operations.progress(start, "Cancelling the start.");
            }
        }
        if action != Action::Restart {
            self.fleet.ending |= action == Action::Core;
            self.fleet.stops.push(id.to_string());
        }
        self.operations
            .progress(id, "Stopping the runners and cleaning up their workloads.");
    }

    pub(super) fn launch_checked(&mut self, mut restart: Restart) {
        restart.configured.tokens = std::mem::take(&mut self.configured.tokens);
        self.configured = restart.configured;
        self.operations
            .progress(&restart.id, "Starting the checked runner pools.");
        let fleet = &mut self.fleet;
        fleet.restart_jobs = Some(std::mem::take(&mut fleet.failed_jobs));
        fleet.since = Some(SystemTime::now());
        fleet.starting = Some(restart.id);
        fleet.stopping = false;
        fleet.active = true;
        fleet.booting = true;
        fleet.launch = true;
        fleet.removed = None;
        fleet.reason = None;
        fleet.loss = Loss::default();
        fleet.pools.clear();
        fleet.policy.clear();
    }

    fn cancel_wait(&mut self, by: CancelledBy) {
        let Some(wait) = self.fleet.waiting.take() else {
            return;
        };
        self.fleet.since = Some(SystemTime::now());
        self.fleet.draining = false;
        self.fleet.restart = None;
        self.complete(
            &wait.id,
            Report {
                failed_jobs: Some(Vec::new()),
                leftovers: Some(Vec::new()),
                removed: (wait.action == Action::Restart).then(Vec::new),
                ..Report::default()
            },
            None,
            Some(by),
            self.revision() + 1,
        );
    }

    pub(in crate::service::hub) fn cancel(
        &mut self,
        origin: ClientInfo,
        params: CancelParams,
        reply: Reply,
    ) {
        let id = &params.operation;
        if let Err(error) = self.found(id) {
            return reply.send(Err::<(), _>(error));
        }
        let waiting = self
            .fleet
            .waiting
            .as_ref()
            .is_some_and(|wait| wait.id == *id);
        let starting = self.fleet.starting.as_ref() == Some(id) && !self.fleet.stopping;
        if !waiting && !starting {
            return reply.send(Err::<(), _>(errors::not_cancellable()));
        }
        let loss = if waiting {
            Loss::default()
        } else {
            self.fleet.preview()
        };
        let Some(reply) = confirmation(reply, params.preview, &params.accept, loss) else {
            return;
        };
        let by = CancelledBy {
            method: "operations.cancel".into(),
            origin,
        };
        if waiting {
            self.cancel_wait(by);
            reply.send(self.found(id));
        } else {
            self.fleet.stop(self.fleet.preview());
            self.fleet.cancelled = Some(by);
            self.fleet.cancel_reply = Some(reply);
            self.operations.progress(id, "Cancelling the start.");
        }
    }

    pub(in crate::service::hub) fn finish_drain(&mut self) {
        if self.fleet.draining && !jobs(&self.fleet.loss) {
            self.interrupt_wait(None);
        }
    }

    pub(super) fn interrupt_wait(&mut self, event: Option<ReasonCode>) {
        let Some(wait) = self.fleet.waiting.take() else {
            return;
        };
        let by = self.operations.find(&wait.id).ok().map(|op| CancelledBy {
            method: op.method,
            origin: op.origin,
        });
        self.begin_stop(wait.action, &wait.id, by);
        if let Some(code) = event
            && let Some(restart) = self.fleet.restart.take()
        {
            self.fleet.starting = Some(restart.id);
            self.fleet.failure = Some(code);
        }
    }

    pub(in crate::service::hub) fn expired(&mut self) {
        if self.fleet.draining {
            self.interrupt_wait(None);
        } else {
            self.retry();
        }
    }
}
