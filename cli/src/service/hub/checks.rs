//! `host.check` and `images.list`, and the images that the latest of them or a
//! runner start found, which the state carries. each request asks the host on a
//! thread of its own, since a tool, a filesystem or the token store can stall.

use std::collections::BTreeSet;
use std::ffi::OsString;
#[cfg(debug_assertions)]
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::result::{HostCheck, HostCheckEntry, ImageList, diagnostic_label};
use crewshed_client::state::{Image, ImageLine, ImageWarning};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::{JoinError, JoinSet};

use super::{Hub, Reply, errors, tokens};
use crate::image::macos_base::MACOS_BASE;
use crate::macos::softnet::OwnerMode;
use crate::profile::Profile;
use crate::readiness::{self, Budgets, Host};
use crate::runtime::clock::SystemClock;
use crate::runtime::docker::{DockerBackend, DockerConfig, resolve_program};
use crate::runtime::log::StderrLog;
use crate::runtime::pool::image_name;
use crate::runtime::scrub::{HIDDEN, Hidden};
use crate::runtime::tart::client::program_from_environment;
use crate::runtime::tart::{TartClient, TartConfig};
use crate::service::store;
use crate::token_store::{TokenKey, TokenStore};
use crate::validate::Plan;

/// beyond it a request is `busy`.
const MAX_CHECKS: usize = 4;

/// the bound on the token reads of one check together. its programs then take at
/// most 5 s, `docker info` on Windows and the version reads on a Mac, which run
/// together, so the answer comes well within 15 s.
const TOKEN_READS: Duration = Duration::from_secs(3);

/// a place for each thread that reads the token store for a check. a stalled store
/// keeps its thread, and so its place, until it answers.
struct Readers(Arc<Semaphore>);

impl Default for Readers {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(MAX_CHECKS)))
    }
}

/// the programs a check asks, which by default are none.
#[derive(Debug, Clone, Default)]
pub(in crate::service) struct Tools {
    docker: OsString,
    tart: OsString,
    /// where Softnet is found, and the `PATH` that Tart gets.
    path: Option<OsString>,
    sw_vers: OsString,
    softnet_owner_mode: Option<OwnerMode>,
}

impl Tools {
    pub(in crate::service) fn installed() -> Self {
        Self {
            docker: resolve_program(None),
            tart: program_from_environment(),
            path: std::env::var_os("PATH"),
            sw_vers: "sw_vers".into(),
            softnet_owner_mode: None,
        }
    }

    /// stand-ins in `folder`, so that a test's core never asks an installed program.
    #[cfg(debug_assertions)]
    pub(in crate::service) fn under(folder: &Path) -> Self {
        Self {
            docker: folder.join("docker").into(),
            tart: folder.join("tart").into(),
            path: Some(folder.into()),
            sw_vers: folder.join("sw_vers").into(),
            // no stand-in can be a file of root
            softnet_owner_mode: Some(OwnerMode {
                uid: 0,
                mode: 0o4755,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::service) enum Question {
    Host,
    Images,
}

/// what a check found, as the protocol says it.
pub(super) struct Found {
    /// none for [`Question::Images`].
    check: Option<HostCheck>,
    images: Vec<Image>,
}

/// what the thread of one check takes with it.
struct Inputs {
    question: Question,
    profile: Profile,
    tools: Tools,
    plan: Option<Plan>,
    keys: BTreeSet<TokenKey>,
    store: Arc<dyn TokenStore>,
    readers: Arc<Semaphore>,
}

impl Inputs {
    /// asks the host, none when `cancelled` ends first, which also ends the programs
    /// that the check started.
    fn ask(self, cancelled: oneshot::Receiver<()>) -> Option<Found> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        let found = runtime.block_on(async {
            tokio::select! {
                _ = cancelled => None,
                found = async {
                    let hidden = self.hidden().await;
                    HIDDEN.scope(hidden, self.judge()).await
                } => Some(found),
            }
        });
        // the runtime is not waited for: on windows it reads a child's pipes on blocking
        // threads, which last as long as a grandchild holds a pipe open
        runtime.shutdown_background();
        found
    }

    /// the tokens to mask, read on a thread of its own, which a stalled store can
    /// keep past the check. when one cannot be read, in time or at all, the check
    /// lets no program's text through.
    async fn hidden(&self) -> Hidden {
        let mut hidden = Hidden::default();
        if self.keys.is_empty() {
            return hidden;
        }
        let unread = Hidden {
            incomplete: true,
            ..Hidden::default()
        };
        let Ok(place) = self.readers.clone().try_acquire_owned() else {
            return unread;
        };
        let (keys, store) = (self.keys.clone(), self.store.clone());
        let (send, read) = oneshot::channel();
        // a thread that cannot start drops `send`, which ends the wait
        let _ = std::thread::Builder::new().spawn(move || {
            let tokens: Vec<_> = keys
                .iter()
                .map(|key| store::read(store.as_ref(), key, Duration::ZERO))
                .collect();
            drop(place);
            let _ = send.send(tokens);
        });
        let Ok(Ok(tokens)) = tokio::time::timeout(TOKEN_READS, read).await else {
            return unread;
        };
        for token in tokens {
            match token {
                Ok(Some(token)) => hidden.secrets.add(&token),
                Ok(None) => {}
                Err(_) => hidden.incomplete = true,
            }
        }
        hidden
    }

    async fn judge(&self) -> Found {
        match self.profile {
            Profile::Axpc => {
                let config = DockerConfig {
                    program: self.tools.docker.clone(),
                    ..DockerConfig::default()
                };
                let log = Rc::new(StderrLog::default());
                let docker = DockerBackend::new(config, SystemClock, log);
                self.judge_on(&Host::Windows { docker: &docker }).await
            }
            Profile::Axmc => {
                let tart = TartClient::new(TartConfig {
                    program: self.tools.tart.clone(),
                    path: self.tools.path.clone(),
                    ..TartConfig::default()
                });
                let host = Host::Mac {
                    tart: &tart,
                    softnet_owner_mode: self.tools.softnet_owner_mode,
                    sw_vers: &self.tools.sw_vers,
                    base: &MACOS_BASE,
                };
                self.judge_on(&host).await
            }
        }
    }

    async fn judge_on(&self, host: &Host<'_>) -> Found {
        let (plan, budgets, now) = (self.plan.as_ref(), Budgets::default(), SystemTime::now());
        match self.question {
            Question::Host => {
                let report = readiness::check(host, plan, budgets, now).await;
                Found {
                    check: Some(HostCheck {
                        passed: report.passed(),
                        checks: report.checks.into_iter().map(entry).collect(),
                    }),
                    images: report.images.into_iter().map(image).collect(),
                }
            }
            Question::Images => Found {
                check: None,
                images: readiness::images(host, plan, budgets, now)
                    .await
                    .into_iter()
                    .map(image)
                    .collect(),
            },
        }
    }
}

/// `text` as an answer or the state may hold it: without a token that the core
/// read, and with control and bidirectional characters replaced.
fn clean(text: &str) -> String {
    let masked = HIDDEN.try_with(|hidden| hidden.secrets.apply(text));
    diagnostic_label(masked.as_deref().unwrap_or(text)).unwrap_or_default()
}

fn entry(found: readiness::Check) -> HostCheckEntry {
    HostCheckEntry {
        check: found.kind.word().into(),
        name: found.name.as_deref().map(clean),
        outcome: found.outcome.word().into(),
        message: clean(&found.message),
        next_step: found.next_step.map(|step| clean(&step.text())),
    }
}

fn image(found: readiness::Image) -> Image {
    Image {
        name: clean(&found.name),
        kind: found.kind.word().into(),
        presence: found.presence.word().into(),
        lines: found
            .details
            .into_iter()
            .map(|(name, value)| ImageLine {
                name: name.into(),
                value: clean(&value),
            })
            .collect(),
        warnings: found
            .warnings
            .iter()
            .map(|warning| {
                let (code, days, version) = warning.parts();
                ImageWarning {
                    code: code.into(),
                    days,
                    version: version.map(clean),
                }
            })
            .collect(),
    }
}

/// the images of the check that began last, of those that judged the configuration
/// in use.
#[derive(Default)]
struct Latest {
    plan: Option<Plan>,
    /// when that configuration came into use.
    since: Option<Instant>,
    /// when the check that gave the images began.
    begun: Option<Instant>,
    images: Vec<Image>,
}

impl Latest {
    fn follow(&mut self, plan: Option<&Plan>) {
        if self.plan.as_ref() != plan {
            self.plan = plan.cloned();
            self.since = Some(Instant::now());
            self.images.clear();
        }
    }

    fn take(&mut self, begun: Instant, images: Vec<Image>) {
        if Some(begun) >= self.since.max(self.begun) {
            self.begun = Some(begun);
            self.images = images;
        }
    }
}

struct Asked {
    id: u64,
    reply: Reply,
    /// dropping it ends the check.
    _cancel: oneshot::Sender<()>,
}

pub(super) type Answered = (u64, Instant, Option<Found>);

#[derive(Default)]
pub(super) struct Checks {
    tools: Tools,
    pub running: JoinSet<Answered>,
    asked: Vec<Asked>,
    readers: Readers,
    next: u64,
    latest: Latest,
}

impl Checks {
    /// ends the checks of the callers that are gone.
    pub(super) fn drop_abandoned(&mut self) {
        self.asked.retain(|asked| !asked.reply.to.is_closed());
    }

    pub(super) fn refuse_all(&mut self) {
        for asked in self.asked.drain(..) {
            asked.reply.send(Err::<(), _>(errors::core_stopping()));
        }
    }
}

impl Hub {
    pub(in crate::service) fn use_tools(&mut self, tools: Tools) {
        self.checks.tools = tools;
    }

    pub(super) fn ask_host(&mut self, question: Question, reply: Reply) {
        // what began before the configuration in use is not for the state
        self.publish();
        let plan = self
            .configured
            .loaded
            .in_use
            .as_ref()
            .map(|current| current.plan.clone());
        if question == Question::Images && plan.is_none() {
            return reply.send(Err::<(), _>(tokens::configuration_error(&self.configured)));
        }
        if self.checks.running.len() >= MAX_CHECKS {
            return reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::Busy,
                "the core is already checking the host",
                "Wait for a check to finish and try again.",
            ))));
        }
        let (Some(profile), Some(store)) = (self.fleet.profile, self.writes.store.clone()) else {
            return reply.send(Err::<(), _>(errors::fault()));
        };
        let mut keys: BTreeSet<TokenKey> = self.configured.tokens.keys().cloned().collect();
        keys.extend(
            plan.iter()
                .flat_map(|plan| &plan.entries)
                .map(|entry| TokenKey::for_pool(&entry.target)),
        );
        let inputs = Inputs {
            question,
            profile,
            tools: self.checks.tools.clone(),
            plan,
            keys,
            store,
            readers: self.checks.readers.0.clone(),
        };
        let id = self.checks.next;
        self.checks.next += 1;
        let (cancel, cancelled) = oneshot::channel();
        self.checks.asked.push(Asked {
            id,
            reply,
            _cancel: cancel,
        });
        let begun = Instant::now();
        self.checks.running.spawn(async move {
            let found = tokio::task::spawn_blocking(move || inputs.ask(cancelled));
            (id, begun, found.await.ok().flatten())
        });
    }

    /// publishes the images of the check before its answer goes, so that a client
    /// that reads the state next finds them.
    pub(super) fn host_answered(&mut self, done: Result<Answered, JoinError>) {
        let Ok((id, begun, found)) = done else {
            return;
        };
        self.publish();
        if let Some(found) = &found {
            self.checks.latest.take(begun, found.images.clone());
            self.publish();
        }
        let Some(at) = self.checks.asked.iter().position(|asked| asked.id == id) else {
            return;
        };
        let reply = self.checks.asked.swap_remove(at).reply;
        match found {
            None => reply.send(Err::<(), _>(errors::fault())),
            Some(Found {
                check: Some(check), ..
            }) => reply.send(Ok(check)),
            Some(Found { images, .. }) => reply.send(Ok(ImageList { images })),
        }
    }

    /// brings the images up to the configuration in use and a runner start's check,
    /// and gives them for the state.
    pub(super) fn latest_images(&mut self) -> Vec<Image> {
        let plan = self
            .configured
            .loaded
            .in_use
            .as_ref()
            .map(|current| &current.plan);
        self.checks.latest.follow(plan);
        if let Some(start) = self.fleet.start_check.take()
            && let (Some(profile), Some(plan)) = (self.fleet.profile, plan)
            && image_name(plan) == start.image
        {
            // no token needs masking here: a label longer than 32 characters is not
            // shown, and every token of GitHub is longer
            let images = readiness::images_found(
                profile,
                plan,
                &start.check,
                start.golden_macos.as_ref().map(Option::as_deref),
                &MACOS_BASE,
                SystemTime::now(),
            );
            let images = images.into_iter().map(image).collect();
            self.checks.latest.take(start.begun, images);
        }
        self.checks.latest.images.clone()
    }
}

// the stand-in programs are shell scripts, and only a debug build takes them
#[cfg(test)]
#[cfg(all(unix, debug_assertions))]
mod tests;
