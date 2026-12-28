//! the hub must signal a stop in the same turn that checks the accepted loss.
//! another poll could register a runner or start a job.

use crewshed_client::error::ReasonCode;
use crewshed_client::state::Leftover;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::pending;
use std::pin::Pin;
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, watch};
use tokio::time::{interval, timeout};

use super::config::{Configured, TokenFact};
use super::hub::runners::{Engine, Event, Fleet};
use super::time::rfc3339;
use crate::agent::core::AgentCore;
use crate::agent::on_demand::{SessionRecovery, View as Listener};
use crate::agent::tokens::StoreTokens;
use crate::instance::lifecycle::{CatchPanic, Ending, Monitor, StopReason, StopTimes};
use crate::instance::marshal::MarshalLock;
use crate::instance::steps::{Steps, container_steps};
use crate::lifecycle_settings::{Current, InEffect};
use crate::runtime::backend::Backend;
use crate::runtime::board::Board;
use crate::runtime::clock::SystemClock;
use crate::runtime::log::Log;
use crate::runtime::registration::{HttpLimits, Registrar};
use crate::scaleset;
use crate::validate::Plan;

mod host;
mod state;
#[cfg(test)]
mod tests;
pub(super) use host::Service;

const REFRESH: Duration = Duration::from_millis(200);

struct Host<'a, B, R, M> {
    backend: &'a B,
    registrar: &'a R,
    monitor: &'a M,
    settings: &'a Current,
    log: &'a dyn Log,
    marshal: MarshalLock,
    tokens: StoreTokens,
    board: Board,
    listeners: watch::Sender<BTreeMap<String, Listener>>,
    recovery: RefCell<SessionRecovery>,
    admitted: watch::Sender<bool>,
    #[cfg(debug_assertions)]
    test_root: Option<&'a std::path::Path>,
}

type Task<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

struct Runtime<'a, B, R, M> {
    host: &'a Host<'a, B, R, M>,
    cycle: Option<Task<'a, Option<(ReasonCode, SystemTime)>>>,
    signal: Option<Task<'a, StopReason>>,
    stop: watch::Sender<bool>,
    admission: watch::Receiver<bool>,
    starting: bool,
    skips: BTreeMap<String, String>,
    unreleased_vms: RefCell<Vec<String>>,
    ticker: tokio::time::Interval,
}

impl<'a, B: Backend, R: Registrar, M: Monitor> Runtime<'a, B, R, M> {
    fn new(host: &'a Host<'a, B, R, M>) -> Self {
        let mut ticker = interval(REFRESH);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        Self {
            host,
            cycle: None,
            signal: None,
            stop: watch::Sender::new(false),
            admission: host.admitted.subscribe(),
            starting: false,
            skips: BTreeMap::new(),
            unreleased_vms: RefCell::default(),
            ticker,
        }
    }

    fn begin(&mut self, plan: Plan) {
        let host = self.host;
        self.skips.clear();
        host.board.clear();
        host.board.track_removals();
        host.admitted.send_replace(false);
        self.admission = host.admitted.subscribe();
        self.stop = watch::Sender::new(false);
        self.starting = true;
        self.cycle = Some(Box::pin(host.run(plan, self.stop.subscribe())));
    }
}

async fn wait<T>(task: &mut Option<Task<'_, T>>) -> T {
    match task {
        Some(task) => task.await,
        None => pending().await,
    }
}

impl<B: Backend, R: Registrar, M: Monitor> Engine for Runtime<'_, B, R, M> {
    fn inspect(&self, fleet: &mut Fleet, configured: &mut Configured) {
        let items = self.host.board.take_removed();
        if self.cycle.is_some() && !items.is_empty() {
            self.unreleased_vms
                .borrow_mut()
                .retain(|vm| !items.iter().any(|(kind, name)| *kind == "vm" && name == vm));
        }
        if !items.is_empty() || (fleet.booting && !self.starting && fleet.removed.is_none()) {
            let report = fleet
                .removed
                .get_or_insert_with(|| crewshed_client::state::Removed {
                    at: rfc3339(SystemTime::now()),
                    items: Vec::new(),
                });
            report
                .items
                .extend(items.into_iter().map(|(kind, name)| Leftover {
                    kind: kind.to_string(),
                    name,
                }));
        }
        self.host.inspect(
            fleet,
            configured,
            &self.skips,
            &self.unreleased_vms.borrow(),
        );
    }

    fn apply(&mut self, fleet: &mut Fleet, configured: &Configured) {
        if let Some((key, fact)) = fleet.changed.take() {
            let result = match fact {
                TokenFact::Stored => Ok(true),
                TokenFact::Missing => Ok(false),
                TokenFact::Unreadable { kind, code } => Err(crate::token_store::StoreError::with(
                    kind,
                    code,
                    "The token could not be read. Run tokens set again.",
                )),
            };
            self.host.tokens.changed_by_service(&key, result);
        }
        if (fleet.preparing || fleet.launch) && !fleet.stopping {
            let lifecycle = configured
                .loaded
                .in_use
                .as_ref()
                .and_then(|current| current.plan.settings.as_ref())
                .map(|s| s.lifecycle)
                .unwrap_or_default();
            self.host.settings.set(InEffect::new(lifecycle));
            if self.signal.is_none() {
                self.host.monitor.begin();
                self.host.monitor.hold();
                self.signal = Some(Box::pin(self.host.monitor.watch()));
            }
        }
        if fleet.stopping {
            self.signal = None;
            self.stop.send_replace(true);
            if self.cycle.is_none() {
                self.cycle = Some(Box::pin(async { None }));
            }
        } else if fleet.launch
            && let Some(current) = &configured.loaded.in_use
        {
            if fleet.starting.is_none() {
                fleet.removed = None;
            }
            self.begin(current.plan.clone());
            fleet.launch = false;
        } else if !fleet.active && self.signal.take().is_some() {
            self.host.monitor.release();
        }
    }

    async fn next(&mut self) -> Event {
        tokio::select! {
            biased;
            reason = wait(&mut self.signal) => {
                self.signal = None;
                Event::Signal(match reason {
                    StopReason::Slept => ReasonCode::Slept,
                    StopReason::NetworkChanged(_) => ReasonCode::NetworkChanged,
                    _ => ReasonCode::OperationFailed,
                })
            }
            cause = wait(&mut self.cycle) => {
                self.cycle = None;
                // a prepared VM is a leftover only after the release steps have ended.
                self.unreleased_vms.replace(self.host.backend.remaining_vms());
                self.skips = self.host.board.pool_rows().into_iter().filter_map(|row| {
                    match row.state {
                        crate::runtime::board::PoolState::Skipped(reason) => Some((row.name, reason)),
                        _ => None,
                    }
                }).collect();
                self.host.board.clear();
                self.starting = false;
                if *self.stop.borrow() { self.host.monitor.release(); }
                Event::Ended(cause)
            }
            Ok(()) = self.admission.changed(), if self.starting => {
                self.starting = false;
                if self.host.board.pool_rows().iter().any(|row|row.state==crate::runtime::board::PoolState::Running) {
                    Event::Started
                } else {
                    Event::Signal(ReasonCode::NoPoolStarted)
                }
            }
            _ = self.ticker.tick(), if self.cycle.is_some() => Event::Refresh,
        }
    }
}

impl<B: Backend, R: Registrar, M: Monitor> Host<'_, B, R, M> {
    async fn run(
        &self,
        plan: Plan,
        mut stop: watch::Receiver<bool>,
    ) -> Option<(ReasonCode, SystemTime)> {
        #[cfg(debug_assertions)]
        if let Some(root) = self.test_root {
            while root.join("hold-start").exists() {
                tokio::select! {
                    _ = tokio::time::sleep(REFRESH) => {}
                    _ = stop.wait_for(|stop| *stop) => return None,
                }
            }
        }
        if *stop.borrow() {
            return None;
        }
        use crate::runtime::select::Runtime as PoolRuntime;
        if plan
            .entries
            .iter()
            .any(|entry| PoolRuntime::of_pool(plan.profile, entry.os) == Some(PoolRuntime::TartVm))
        {
            self.backend.use_plan(&plan);
            tokio::select! {
                biased;
                _=stop.wait_for(|stop| *stop)=>return None,
                result=self.backend.check_prerequisites(crate::macos::prerequisites::VERSION_BUDGET)=>{
                    if result.is_err(){return Some((ReasonCode::HostUnsupported, SystemTime::now()));}
                }
            }
        }
        let times = StopTimes::reserving(self.backend.release_budget());
        let force = watch::Sender::new(false);
        let removed = Cell::new(true);
        let steps = || Steps {
            backend: self.backend,
            log: self.log,
            times,
            force: &force,
            containers_removed: &removed,
            left: Some(&self.board.container_leftovers),
        };
        let drain = watch::Sender::new(false);
        let applied = watch::Sender::new(None);
        let down = RefCell::default();
        let client = if self.is_test() {
            Err(scaleset::Error::new(scaleset::ErrorKind::Setup))
        } else {
            scaleset::Client::new(self.registrar.base_override(), HttpLimits::default())
        };
        let core = AgentCore {
            backend: self.backend,
            clock: &SystemClock,
            registrar: self.registrar,
            tokens: &self.tokens,
            log: self.log,
            board: &self.board,
            admitted: &self.admitted,
            wait_for_recovery: true,
            drain: &drain,
            times,
            steps: steps(),
            applied: &applied,
            client: &client,
            listeners: &self.listeners,
            session_recovery: &self.recovery,
            host: plan.profile.name(),
            marshal: &self.marshal,
            down: &down,
        };
        self.backend
            .retained()
            .retain_unmanaged(|pool| plan.entries.iter().any(|entry| entry.name == pool));
        let (_orders, received) = mpsc::unbounded_channel();
        let mut work = CatchPanic(Box::pin(core.run(&plan, stop.clone(), received)));
        let ended = tokio::select! {
            biased;
            _ = stop.wait_for(|asked| *asked) => None,
            result = &mut work => Some(result),
        };
        // cleanup may take the failure past the end of the restart window.
        let failed_at = SystemTime::now();
        let cause = match &ended {
            Some(Ok(Err(failure))) => Some(match failure.ending {
                Ending::ImageRefused => ReasonCode::ImageUnusable,
                Ending::MarshalRefused => ReasonCode::MarshalRunning,
                Ending::NothingToRun => self.no_pool(&plan),
                Ending::PrerequisiteRefused => ReasonCode::HostUnsupported,
                Ending::Ordinary => ReasonCode::OperationFailed,
            }),
            Some(_) => Some(ReasonCode::OperationFailed),
            None => None,
        };
        let containers = self.backend.running_containers();
        let stopping = steps();
        let cleanup = async {
            let remaining = async {
                if ended.is_none() {
                    let _ = work.await;
                }
            };
            tokio::join!(container_steps(&stopping, containers), remaining);
        };
        if timeout(times.exit_deadline, cleanup).await.is_err() {
            self.log
                .warn("The runtime did not finish its stop before the deadline.");
        }
        if cause.is_some() {
            self.log
                .warn("The runner runtime ended without a stop request.");
        }
        cause.map(|code| (code, failed_at))
    }

    fn is_test(&self) -> bool {
        #[cfg(debug_assertions)]
        {
            self.test_root.is_some()
        }
        #[cfg(not(debug_assertions))]
        {
            false
        }
    }

    fn no_pool(&self, plan: &Plan) -> ReasonCode {
        let mut reasons = plan.entries.iter().map(|entry| {
            let key = crate::token_store::TokenKey::for_pool(&entry.target);
            if self.tokens.error(&key).is_some() {
                ReasonCode::TokenUnreadable
            } else if self.tokens.admitted_token(&key) == Some(false) {
                ReasonCode::TokenMissing
            } else {
                ReasonCode::NoPoolStarted
            }
        });
        let first = reasons.next().unwrap_or(ReasonCode::NoPoolStarted);
        if reasons.all(|r| r == first) {
            first
        } else {
            ReasonCode::NoPoolStarted
        }
    }
}
