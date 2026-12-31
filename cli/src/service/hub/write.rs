//! one proposed write at a time, from the first read through runtime acknowledgement.

use super::runners::CheckImage;
use super::*;
use crate::agent::config::{Change, Effect, effects, released};
use crate::agent::core::ApplyOrder;
use crate::instance::marshal::Remedy;
use crate::profile::Os;
use crate::service::{config, time::rfc3339};
use crate::token_store::TokenKey;
use crewshed_client::error::ReasonCode;
use crewshed_client::loss::RunnerRef;
use crewshed_client::params::{ConfigApplyParams, ConfigEditParams, ConfigReloadParams};
use crewshed_client::result::ConfigApplied;
use crewshed_client::state::LastApply;
use std::collections::{BTreeMap, BTreeSet};
use tokio::sync::oneshot;

pub(super) struct Request {
    change: config::Change,
    options: Options,
}

struct Options {
    method: &'static str,
    key: Option<String>,
    compared: String,
    preview: bool,
    accept: Accept,
}

impl From<ConfigEditParams> for Request {
    fn from(params: ConfigEditParams) -> Self {
        let compared = if params.request_key.is_some() {
            serde_json::to_string(&(&params.revision, &params.edits)).unwrap_or_default()
        } else {
            String::new()
        };
        Self {
            change: config::Change::Edit {
                edits: params.edits,
                revision: params.revision,
            },
            options: Options {
                method: "config.edit",
                key: params.request_key,
                compared,
                preview: params.preview,
                accept: params.accept,
            },
        }
    }
}

impl From<ConfigApplyParams> for Request {
    fn from(params: ConfigApplyParams) -> Self {
        let compared = if params.request_key.is_some() {
            serde_json::to_string(&(&params.revision, &params.file)).unwrap_or_default()
        } else {
            String::new()
        };
        let change = match params.revision {
            Some(revision) => config::Change::Apply {
                file: params.file,
                revision,
            },
            None => config::Change::Create(params.file),
        };
        Self {
            change,
            options: Options {
                method: "config.apply",
                key: params.request_key,
                compared,
                preview: params.preview,
                accept: params.accept,
            },
        }
    }
}

impl From<ConfigReloadParams> for Request {
    fn from(params: ConfigReloadParams) -> Self {
        Self {
            change: config::Change::Reload(params.revision.clone()),
            options: Options {
                method: "config.reload",
                key: params.request_key,
                compared: params.revision,
                preview: params.preview,
                accept: params.accept,
            },
        }
    }
}

struct Pending {
    options: Options,
    origin: ClientInfo,
    reply: Reply,
}

pub(super) struct Proposal {
    file: config::Prepared,
    restartable: Vec<Os>,
    reservation: Option<tokio::sync::OwnedMutexGuard<()>>,
    facts: BTreeMap<TokenKey, config::TokenFact>,
    effects: Vec<Effect>,
    released: Vec<String>,
}

type Prepared = Result<Proposal, config::Rejected>;

type Consent = oneshot::Sender<Result<(), Box<RpcError>>>;

pub(super) async fn confirmation(
    request: &mut Option<oneshot::Receiver<Consent>>,
) -> Option<Consent> {
    match request {
        Some(rx) => {
            let result = rx.await.ok();
            *request = None;
            result
        }
        None => std::future::pending().await,
    }
}

struct Publishing {
    returning: BTreeSet<String>,
    revision: String,
    facts: BTreeMap<TokenKey, config::TokenFact>,
    reservation: Option<tokio::sync::OwnedMutexGuard<()>>,
    effects: Vec<Effect>,
    released: Vec<String>,
    interrupted: Option<Result<CancelledBy, ReasonCode>>,
}

type Saved = Result<Configured, Box<RpcError>>;

#[derive(Default)]
pub(super) struct Writes {
    pub(super) confirmation: Option<oneshot::Receiver<Consent>>,
    pub(super) commits: tokio::task::JoinSet<Saved>,
    publishing: Option<Publishing>,
    pub(super) work: tokio::task::JoinSet<Option<Prepared>>,
    pub(super) store: Option<Arc<dyn TokenStore>>,
    pub(super) last: Option<LastApply>,
    pub(super) publish_completion: bool,
    pub(super) reading_tokens: bool,
    need_tokens: bool,
    pending: Option<Pending>,
    checked: Option<Proposal>,
    stopped_jobs: Option<watch::Receiver<Vec<(String, u32)>>>,
}

pub(super) fn busy() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::Busy,
        "the core is changing the configuration or runners",
        "Wait for the current change to finish.",
    ))
}

impl Hub {
    pub(super) fn write_config(&mut self, origin: ClientInfo, request: Request, reply: Reply) {
        let Request { change, options } = request;
        if let Some(key) = &options.key {
            match self
                .operations
                .repeated(key, options.method, &options.compared)
            {
                Ok(Some(operation)) if !options.preview => {
                    let Some(mut answer) =
                        self.operations.configurations.get(&operation.id).cloned()
                    else {
                        return reply.send(Err::<(), _>(errors::fault()));
                    };
                    answer.operation = operation;
                    return reply.send(Ok(answer));
                }
                Err(code) => return reply.send(Err::<(), _>(errors::operation(code))),
                _ => {}
            }
        }
        if self.fleet.busy() || self.setting.is_some() {
            return reply.send(Err::<(), _>(busy()));
        }
        let Some(profile) = self.fleet.profile else {
            return reply.send(Err::<(), _>(errors::fault()));
        };
        let path = self.configured.path.clone();
        let current = self.configured.loaded.clone();
        let interrupted = self.fleet.interrupted.clone();
        let readers = self.fleet.readers();
        self.fleet.preparing_write = true;
        self.writes.pending = Some(Pending {
            options,
            origin,
            reply,
        });
        self.writes.work.spawn(async move {
            let permit = readers.acquire_owned().await.ok()?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let before = current.in_use.as_ref().map(|c| &c.plan);
                config::prepare(path, profile, current.clone(), change).map(|file| Proposal {
                    effects: effects(interrupted.as_deref().or(before), &file.plan),
                    released: released(before, &file.plan),
                    file,
                    facts: BTreeMap::new(),
                    restartable: Vec::new(),
                    reservation: None,
                })
            })
            .await
            .ok()
        });
    }

    pub(super) fn drop_write_preview(&mut self) {
        if self
            .writes
            .pending
            .as_ref()
            .is_some_and(|p| p.options.preview && p.reply.to.is_closed())
        {
            self.abandon_write(busy());
        }
    }

    fn take_write(&mut self) -> Option<Pending> {
        self.fleet.checking_image = false;
        self.fleet.check_image = None;
        self.fleet.preparing_write = false;
        self.writes.work = tokio::task::JoinSet::new();
        self.writes.checked = None;
        self.writes.confirmation = None;
        self.writes.need_tokens = false;
        self.writes.reading_tokens = false;
        self.writes.pending.take()
    }

    pub(super) fn abandon_write(&mut self, error: Box<RpcError>) {
        if self.writes.publishing.is_some() {
            return;
        }
        if let Some(pending) = self.take_write() {
            pending.reply.send(Err::<(), _>(error));
        }
    }

    pub(super) fn prepared(&mut self, done: Result<Option<Prepared>, tokio::task::JoinError>) {
        let proposal = match done {
            Ok(Some(Ok(proposal))) => proposal,
            Ok(Some(Err(rejected))) => {
                if let Some(mut invalid) = rejected.invalid_reload
                    && self
                        .writes
                        .pending
                        .as_ref()
                        .is_some_and(|p| !p.options.preview)
                {
                    invalid.revision = self.configured.revision.take();
                    invalid.tokens = std::mem::take(&mut self.configured.tokens);
                    self.configured = *invalid;
                    self.publish();
                }
                return self.abandon_write(rejected.error);
            }
            _ => return self.abandon_write(errors::fault()),
        };
        if let Err(error) = self.check_marshal(&proposal) {
            return self.abandon_write(error);
        }
        if self.writes.reading_tokens {
            self.accept_write(proposal);
            return;
        }
        let previous = self
            .fleet
            .interrupted
            .as_deref()
            .or_else(|| self.configured.loaded.in_use.as_ref().map(|c| &c.plan))
            .and_then(|plan| plan.image_name.as_ref());
        if self.fleet.active {
            let plan = &proposal.file.plan;
            if previous != plan.image_name.as_ref() {
                self.fleet.check_image = Some(CheckImage::Changed(Box::new(plan.clone())));
            } else {
                let restarting: std::collections::BTreeSet<_> = proposal
                    .effects
                    .iter()
                    .filter(|e| e.change == Change::Restarted)
                    .map(|e| e.pool.as_str())
                    .collect();
                if !restarting.is_empty() {
                    let mut candidate = plan.clone();
                    candidate
                        .entries
                        .retain(|entry| restarting.contains(entry.name.as_str()));
                    self.fleet.check_image = Some(CheckImage::Restart(Box::new(candidate)));
                }
            }
        }
        self.fleet.checking_image = self.fleet.check_image.is_some();
        self.writes.checked = Some(proposal);
        if !self.fleet.checking_image {
            self.image_checked(Ok(Vec::new()));
        }
    }

    fn check_marshal(&self, proposal: &Proposal) -> Result<(), Box<RpcError>> {
        if self.fleet.active
            && proposal.effects.iter().any(|e| match e.change {
                Change::Added | Change::Restarted | Change::RunnersAdded => true,
                Change::RunnersRemoved => self.fleet.down.contains(&e.pool),
                Change::Unchanged | Change::Removed => false,
            })
            && let Some(message) = self
                .fleet
                .marshal
                .as_ref()
                .and_then(|lock| lock.refusal(Remedy::Change))
        {
            return Err(Box::new(RpcError::of(
                ReasonCode::MarshalRunning,
                message,
                "Quit Marshal and try again.",
            )));
        }
        Ok(())
    }

    pub(super) fn image_checked(&mut self, result: Result<Vec<Os>, ReasonCode>) {
        let Some(proposal) = self.writes.checked.as_ref() else {
            return;
        };
        if let Err(error) = self.check_marshal(proposal) {
            return self.abandon_write(error);
        }
        let restartable = match result {
            Ok(ready) => ready,
            Err(code) => {
                return self.abandon_write(Box::new(RpcError::of(
                    code,
                    "the proposed runner image cannot be used",
                    "Check the image and try again.",
                )));
            }
        };
        if let Some(proposal) = self.writes.checked.as_mut() {
            proposal.restartable = restartable;
        }
        self.writes.need_tokens = true;
    }

    // after a slow image check, read the proposed targets with token writes
    // excluded until the loss is checked. a concurrent stop can still interrupt.
    pub(super) fn read_write_tokens(&mut self) {
        if !std::mem::take(&mut self.writes.need_tokens) {
            return;
        }
        let (Some(mut proposal), Some(store)) =
            (self.writes.checked.take(), self.writes.store.clone())
        else {
            return self.abandon_write(errors::fault());
        };
        let readers = self.fleet.readers();
        self.writes.reading_tokens = true;
        let turn = self.fleet.active.then(|| self.fleet.turn.clone());
        let stage = self
            .writes
            .pending
            .as_ref()
            .is_some_and(|p| !p.options.preview);
        #[cfg(test)]
        let path = self.configured.path.clone();
        self.writes.work.spawn(async move {
            let reservation = if let Some(turn) = turn {
                #[cfg(test)]
                if turn.try_lock().is_err() {
                    std::fs::write(path.with_file_name("waiting-for-turn"), []).unwrap();
                }
                Some(turn.lock_owned().await)
            } else {
                None
            };
            let permit = readers.acquire_owned().await.ok()?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                if stage {
                    proposal.file.stage()?;
                }
                proposal.facts = config::token_facts(&proposal.file.plan, store.as_ref());
                proposal.file.check_precondition()?;
                Ok(proposal)
            })
            .await
            .ok()
            .map(|result: Prepared| {
                result.map(|mut proposal| {
                    proposal.reservation = reservation;
                    proposal
                })
            })
        });
    }

    fn accept_write(&mut self, proposal: Proposal) {
        let Some(pending) = &self.writes.pending else {
            return;
        };
        let options = &pending.options;
        let previous = self
            .fleet
            .interrupted
            .as_deref()
            .or_else(|| self.configured.loaded.in_use.as_ref().map(|c| &c.plan));
        let returning = returning_pools(&proposal);
        let loss = affected(&proposal.effects, &returning, &self.fleet.loss, previous);
        if options.preview {
            if let Some(pending) = self.take_write() {
                pending
                    .reply
                    .send(Ok(OrPreview::<ConfigApplied>::Preview { preview: loss }));
            }
            return;
        }
        if let Err(error) = confirm_loss(&options.accept, loss) {
            return self.abandon_write(error);
        }
        let recheck = self.fleet.active
            && proposal.effects.iter().any(Effect::stops_runners)
            && !matches!(options.accept, Accept::Any);
        let Proposal {
            file,
            facts,
            reservation,
            effects,
            released,
            ..
        } = proposal;
        self.writes.publishing = Some(Publishing {
            returning,
            revision: file.revision.clone(),
            facts,
            reservation,
            effects,
            released,
            interrupted: None,
        });
        let request = recheck.then(|| {
            let (tx, rx) = oneshot::channel();
            self.writes.confirmation = Some(rx);
            tx
        });
        self.writes.commits.spawn_blocking(move || {
            file.commit_if(|| {
                if let Some(request) = request {
                    let (answer, result) = oneshot::channel();
                    request.send(answer).map_err(|_| errors::core_stopping())?;
                    return result
                        .blocking_recv()
                        .unwrap_or_else(|_| Err(errors::core_stopping()));
                }
                Ok(())
            })
        });
    }

    pub(super) fn confirm_publication(&mut self, answer: Consent) {
        let result = match (&self.writes.publishing, &self.writes.pending) {
            (Some(save), Some(pending)) => self.recheck_loss(save, &pending.options.accept),
            _ => Err(errors::fault()),
        };
        let _ = answer.send(result);
    }

    fn recheck_loss(&self, save: &Publishing, accept: &Accept) -> Result<(), Box<RpcError>> {
        if save.interrupted.is_some() {
            return Ok(());
        }
        let previous = self
            .fleet
            .interrupted
            .as_deref()
            .or_else(|| self.configured.loaded.in_use.as_ref().map(|c| &c.plan));
        confirm_loss(
            accept,
            affected(&save.effects, &save.returning, &self.fleet.loss, previous),
        )
    }

    pub(super) fn publishing_with_key(&self, key: &str) -> bool {
        self.writes.publishing.is_some()
            && self
                .writes
                .pending
                .as_ref()
                .and_then(|p| p.options.key.as_deref())
                == Some(key)
    }

    // once publication starts, stopping can cancel runtime application but
    // cannot retract the rename. keep the writer until its result is known.
    pub(super) fn interrupt_publication(&mut self, cause: Result<CancelledBy, ReasonCode>) {
        if let Some(save) = &mut self.writes.publishing {
            save.interrupted.get_or_insert(cause);
            save.reservation = None;
        }
    }

    pub(super) fn committed(&mut self, result: Result<Saved, tokio::task::JoinError>) {
        let Some(save) = self.writes.publishing.take() else {
            return self.abandon_write(errors::fault());
        };
        let Some(pending) = self.take_write() else {
            return;
        };
        let answer = result
            .map_err(|_| errors::fault())
            .and_then(|saved| self.apply_saved(saved?, save, pending.options, pending.origin));
        pending.reply.send(answer);
    }

    fn apply_saved(
        &mut self,
        mut configured: Configured,
        save: Publishing,
        options: Options,
        origin: ClientInfo,
    ) -> Result<OrPreview<ConfigApplied>, Box<RpcError>> {
        let mut save = save;
        if self.recheck_loss(&save, &options.accept).is_err() {
            save.interrupted = Some(Err(ReasonCode::LossNotAccepted));
        }
        let Publishing {
            returning: _,
            revision,
            mut facts,
            reservation,
            effects,
            released,
            interrupted,
        } = save;
        let previous = self
            .fleet
            .interrupted
            .as_deref()
            .or_else(|| self.configured.loaded.in_use.as_ref().map(|c| &c.plan));
        let dispatch = self.fleet.active && effects.iter().any(|e| e.change != Change::Unchanged);
        let prior = if dispatch {
            previous.cloned().map(Arc::new)
        } else {
            None
        };
        if interrupted.is_none() {
            self.fleet.interrupted = None;
        } else if dispatch {
            self.fleet.interrupted = prior.clone();
        }
        for (key, previous) in std::mem::take(&mut self.configured.tokens) {
            if let Some(fact) = facts.get_mut(&key) {
                *fact = fact.after_read(previous);
            } else if previous.known_stored() {
                facts.insert(key, previous);
            }
        }
        self.fleet.refresh_tokens = true;
        configured.tokens = facts;
        self.configured = configured;
        let now = SystemTime::now();
        let id = self.operations.start(options.method, origin, None, now);
        let rows = inspect::project(effects.clone(), &self.fleet.loss.runners);
        self.fleet.apply_id = Some(id.clone());
        self.writes.last = Some(LastApply {
            revision: revision.clone(),
            at: rfc3339(now),
            outcome: "applying".into(),
            reason: None,
        });
        if let Some(cause) = interrupted {
            match cause {
                Ok(by) => self.finish_write(None, Some(by)),
                Err(code) => self.finish_write(Some(code), None),
            }
        } else if dispatch {
            let (stopped_jobs, jobs) = watch::channel(Vec::new());
            self.writes.stopped_jobs = Some(jobs);
            self.fleet.since = Some(now);
            self.fleet.applying = true;
            let (cancel, cancelled) = watch::channel(false);
            self.fleet.cancel_apply = Some(cancel);
            let (remaining, progress) = watch::channel(prior);
            self.fleet.remaining = Some(progress);
            self.fleet.order = self.configured.loaded.in_use.as_ref().map(|c| ApplyOrder {
                plan: c.plan.clone(),
                effects,
                cancelled,
                reservation,
                stopped_jobs,
                check_jobs: Some(job_check(options.accept)),
                remaining,
                #[cfg(test)]
                test_root: self.configured.path.parent().map(std::path::Path::to_owned),
            });
            self.operations
                .progress(&id, "Applying the configuration to running pools.");
        } else {
            if !self.fleet.active {
                self.fleet.pools.clear();
            }
            self.finish_write(None, None);
        }
        let operation = self.operations.find(&id).map_err(errors::operation)?;
        let answer = ConfigApplied {
            revision,
            effects: rows,
            repositories_released: released,
            operation,
        };
        if let Some(key) = options.key {
            self.operations
                .remember(key, options.method, options.compared, id.clone());
            self.operations.configurations.insert(id, answer.clone());
        }
        Ok(OrPreview::Done(answer))
    }

    pub(super) fn fail_write(&mut self) {
        self.interrupt_publication(Err(ReasonCode::OperationFailed));
        self.abandon_write(busy());
        self.fleet.applying = false;
        self.fleet.order = None;
        self.finish_write(Some(ReasonCode::OperationFailed), None);
    }

    pub(super) fn finish_write(&mut self, failure: Option<ReasonCode>, by: Option<CancelledBy>) {
        if let Some(cancel) = self.fleet.cancel_apply.take()
            && by.is_some()
        {
            cancel.send_replace(true);
        }
        let Some(id) = self.fleet.apply_id.take() else {
            return;
        };
        let Some(last) = &mut self.writes.last else {
            return;
        };
        let (outcome, reason) = if failure.is_some() {
            (
                "failed",
                Some("The runtime could not apply the saved configuration.".into()),
            )
        } else if by.is_some() {
            (
                "abandoned",
                Some("A stop interrupted application of the saved configuration.".into()),
            )
        } else {
            ("applied", None)
        };
        last.at = rfc3339(SystemTime::now());
        last.outcome = outcome.into();
        last.reason = reason;
        let report = Report {
            revision: Some(last.revision.clone()),
            applied: Some(failure.is_none() && by.is_none()),
            failed_jobs: Some(
                self.writes
                    .stopped_jobs
                    .take()
                    .map_or_else(Vec::new, |jobs| {
                        jobs.borrow()
                            .iter()
                            .map(|(pool, slot)| RunnerRef {
                                pool: pool.clone(),
                                slot: *slot,
                            })
                            .collect()
                    }),
            ),
            ..Report::default()
        };
        self.writes.publish_completion = true;
        self.complete(&id, report, failure, by, self.revision() + 1);
    }
}

fn confirm_loss(accept: &Accept, loss: Loss) -> Result<(), Box<RpcError>> {
    if runners::accepts(accept, &loss) {
        return Ok(());
    }
    let mut error = RpcError::of(
        ReasonCode::LossNotAccepted,
        "this configuration change needs confirmation",
        "Preview the request and accept the loss.",
    );
    error.data.preview = Some(Box::new(loss));
    Err(Box::new(error))
}

fn job_check(accept: Accept) -> crate::agent::core::JobCheck {
    Box::new(move |jobs| {
        use crate::runtime::job_marks::Activity;
        let mut loss = Loss::default();
        for ((pool, slot), activity) in jobs {
            let target = match activity {
                Activity::Idle => continue,
                Activity::Busy => &mut loss.running_jobs,
                Activity::Unknown => &mut loss.unknown_jobs,
            };
            target.push(RunnerRef {
                pool: pool.clone(),
                slot: *slot,
            });
        }
        runners::accepts(&accept, &loss)
    })
}

fn returning_pools(proposal: &Proposal) -> BTreeSet<String> {
    proposal
        .file
        .plan
        .entries
        .iter()
        .filter(|entry| {
            proposal
                .restartable
                .contains(&entry.os.unwrap_or(Os::Linux))
        })
        .filter(|entry| {
            proposal.facts.get(&TokenKey::for_pool(&entry.target))
                == Some(&config::TokenFact::Stored)
        })
        .map(|entry| entry.name.clone())
        .collect()
}

fn affected(
    effects: &[Effect],
    returning: &BTreeSet<String>,
    current: &Loss,
    previous: Option<&crate::validate::Plan>,
) -> Loss {
    let changes: BTreeMap<_, _> = effects
        .iter()
        .filter(|e| e.stops_runners())
        .map(|e| (e.pool.as_str(), e))
        .collect();
    let ending = |r: &&RunnerRef| {
        changes
            .get(r.pool.as_str())
            .is_some_and(|e| e.change == Change::Restarted || r.slot > e.runners_after)
    };
    let prefixes: BTreeMap<_, _> = previous
        .into_iter()
        .flat_map(|plan| &plan.entries)
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.scale_set.as_deref().unwrap_or(&entry.name),
            )
        })
        .collect();
    let leaving: std::collections::BTreeSet<_> = current
        .runners
        .iter()
        .filter(ending)
        .filter_map(|r| Some((*prefixes.get(r.pool.as_str())?, r.slot)))
        .collect();
    Loss {
        evidence: current
            .evidence
            .iter()
            .filter(|item| {
                crate::agent::core::container_slot(&item.name)
                    .is_some_and(|slot| leaving.contains(&slot))
            })
            .cloned()
            .collect(),
        runners: current
            .runners
            .iter()
            .filter(|r| {
                changes.get(r.pool.as_str()).is_some_and(|e| {
                    r.slot > e.runners_after
                        || (e.change == Change::Restarted && !returning.contains(r.pool.as_str()))
                })
            })
            .cloned()
            .collect(),
        running_jobs: current
            .running_jobs
            .iter()
            .filter(ending)
            .cloned()
            .collect(),
        unknown_jobs: current
            .unknown_jobs
            .iter()
            .filter(ending)
            .cloned()
            .collect(),
        ..Loss::default()
    }
}
