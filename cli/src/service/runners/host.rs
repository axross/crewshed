use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use super::super::hub::{Hub, ToHub};
use super::*;
use crate::agent::log::AgentLog;
#[cfg(any(not(windows), debug_assertions))]
use crate::instance::lifecycle::NoMonitor;
use crate::instance::roots::Roots;
use crate::macos::gate::NetworkGate;
use crate::macos::monitor::{Cadence, SignalMonitor};
use crate::macos::signals::Signals;
use crate::profile::Profile;
use crate::runtime::docker::{DockerBackend, DockerConfig, resolve_program};
use crate::runtime::registration::GitHubRegistrar;
use crate::runtime::tart::client::program_from_environment;
use crate::runtime::tart::{TartBackend, TartClient, TartConfig, TartTimings};
use crate::start::{contain, vm_launcher};
use crate::token_store::{REREAD_PAUSE, TokenStore};

pub(in crate::service) struct Service<'a> {
    pub hub: Hub,
    pub calls: mpsc::UnboundedReceiver<ToHub>,
    pub store: Arc<dyn TokenStore>,
    pub profile: Profile,
    pub roots: &'a Roots,
    pub log: Rc<AgentLog>,
    pub test_root: Option<&'a Path>,
}

impl Service<'_> {
    pub(in crate::service) async fn run(
        self,
        shutdown: impl Future<Output = ()>,
    ) -> Result<(), String> {
        let settings = Current::default();
        #[cfg(debug_assertions)]
        if let Some(root) = self.test_root {
            use crate::runtime::fake::{FakeBackend, FakeRegistrar};
            let backend = FakeBackend::default();
            backend.state.borrow_mut().count_program = std::env::current_exe().ok();
            backend.state.borrow_mut().engine_log = Some(root.join("engine.log"));
            backend.state.borrow_mut().hold_runs = true;
            backend.state.borrow_mut().hold_runs_by_name = true;
            self.serve(
                &backend,
                &FakeRegistrar::default(),
                &NoMonitor,
                &settings,
                shutdown,
            )
            .await;
            return Ok(());
        }
        let launcher = contain()?;
        let registrar =
            GitHubRegistrar::new(None, HttpLimits::default()).map_err(|error| error.to_string())?;
        let log = self.log.clone();
        match self.profile {
            Profile::Axpc => {
                let backend = DockerBackend::new(
                    DockerConfig {
                        program: resolve_program(None),
                        launcher,
                        exporter: std::env::current_exe().ok(),
                        ..DockerConfig::default()
                    },
                    SystemClock,
                    self.log.clone(),
                );
                #[cfg(windows)]
                let monitor = crate::agent::run::windows_monitor(None, &settings, &*log);
                #[cfg(not(windows))]
                let monitor = NoMonitor;
                self.serve(&backend, &registrar, &monitor, &settings, shutdown)
                    .await;
            }
            Profile::Axmc => {
                let gate = NetworkGate::new();
                let backend = TartBackend::new(
                    TartClient::new(TartConfig {
                        program: program_from_environment(),
                        ..TartConfig::default()
                    }),
                    vm_launcher(&launcher),
                    TartTimings::default(),
                    SystemClock,
                    self.log.clone(),
                )
                .with_exporter(std::env::current_exe().ok(), None)
                .with_network_gate(gate.clone());
                let signals = Signals::from_environment();
                let cadence = Cadence::for_source(signals.is_scripted());
                let monitor = SignalMonitor::new(signals, &SystemClock, &*log, gate, cadence)
                    .with_settings(&settings);
                self.serve(&backend, &registrar, &monitor, &settings, shutdown)
                    .await;
            }
        }
        Ok(())
    }

    async fn serve<B: Backend, R: Registrar, M: Monitor>(
        mut self,
        backend: &B,
        registrar: &R,
        monitor: &M,
        settings: &Current,
        shutdown: impl Future<Output = ()>,
    ) {
        let marshal = self.roots.marshal_lock();
        self.hub.fleet.marshal = Some(marshal.clone());
        let host = Host {
            backend,
            registrar,
            monitor,
            settings,
            marshal,
            log: &*self.log,
            tokens: StoreTokens::for_service(
                self.store.clone(),
                if self.test_root.is_some() {
                    Duration::ZERO
                } else {
                    REREAD_PAUSE
                },
            ),
            board: Board::default(),
            recovery: RefCell::default(),
            listeners: watch::Sender::new(BTreeMap::new()),
            admitted: watch::Sender::new(false),
            applied: watch::Sender::new(None),
            down: RefCell::default(),
            #[cfg(debug_assertions)]
            test_root: self.test_root,
        };
        let github = self
            .hub
            .github(self.store.clone(), host.log, host.listeners.subscribe());
        let service = self.hub.run(
            self.calls,
            self.store,
            self.profile,
            shutdown,
            Runtime::new(&host),
        );
        tokio::select! {
            () = service => {}
            () = github => {}
        }
    }
}
