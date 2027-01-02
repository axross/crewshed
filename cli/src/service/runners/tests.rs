#![cfg(debug_assertions)]

#[cfg(unix)]
mod checks;
mod cleanup;
mod collection;
mod restart;
mod waiting;

use super::*;
use crate::instance::lifecycle::NoMonitor;
use crate::instance::roots::Roots;
use crate::macos::fake::FakeSignals;
use crate::macos::gate::NetworkGate;
use crate::macos::monitor::{Cadence, SignalMonitor};
use crate::macos::network::{NetworkReading, PrimaryNetwork};
use crate::profile::Profile;
use crate::runtime::fake::{FakeBackend, FakeContainer, FakeRegistrar};
use crate::runtime::secret::Secret;
use crate::service::connection::Shared;
use crate::service::hub::{Hub, Tools};
use crate::service::testing::{
    Folder, Lines, Peer, RUN_ID, TWO_POOLS, configured_with, reason, run,
};
use crate::token_store::{MemoryTokenStore, StoreError, TokenKey, TokenStore};
use crate::windows_host::monitor::WindowsMonitor;
use serde_json::{Value, json};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Default)]
struct Store {
    memory: MemoryTokenStore,
    gate: Mutex<Option<Gate>>,
}

struct Gate {
    at: u32,
    entered: Arc<Notify>,
    release: std::sync::mpsc::Receiver<()>,
}

impl Store {
    fn hold(&self, at: u32) -> (Arc<Notify>, std::sync::mpsc::Sender<()>) {
        let entered = Arc::new(Notify::new());
        let (send, release) = std::sync::mpsc::channel();
        *self.gate.lock().unwrap() = Some(Gate {
            at,
            entered: entered.clone(),
            release,
        });
        (entered, send)
    }
}

impl TokenStore for Store {
    fn get(&self, key: &TokenKey) -> Result<Option<Secret>, StoreError> {
        let token = self.memory.get(key)?;
        if key == &TokenKey::of("o", "d") {
            let gate = self
                .gate
                .lock()
                .unwrap()
                .take_if(|gate| gate.at == self.memory.reads_of(key));
            if let Some(gate) = gate {
                gate.entered.notify_one();
                gate.release
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(|_| StoreError::new("read timed out"))?;
            }
        }
        if key == &TokenKey::of("o", "r") && token.is_none() {
            Err(StoreError::new("private store failure"))
        } else {
            Ok(token)
        }
    }
    fn set(&self, key: &TokenKey, token: &Secret) -> Result<(), StoreError> {
        self.memory.set(key, token)
    }
    fn remove(&self, key: &TokenKey) -> Result<(), StoreError> {
        self.memory.remove(key)
    }
}

struct Case {
    turn: Arc<tokio::sync::Mutex<()>>,
    reread_pause: Duration,
    readers: Option<Arc<tokio::sync::Semaphore>>,
    store: Arc<Store>,
    registrar: FakeRegistrar,
    listeners: BTreeMap<String, Listener>,
    folder: Folder,
    backend: FakeBackend,
    settings: Current,
    log: Lines,
}

impl Case {
    fn new() -> Self {
        let folder = Folder::new();
        folder.write("config.toml", TWO_POOLS);
        let backend = FakeBackend::default();
        backend.state.borrow_mut().hold_runs = true;
        backend.state.borrow_mut().engine_log = Some(folder.path().join("engine.log"));
        Self {
            turn: Arc::new(tokio::sync::Mutex::new(())),
            reread_pause: Duration::ZERO,
            readers: None,
            store: Arc::new(Store::default()),
            registrar: FakeRegistrar::default(),
            listeners: BTreeMap::new(),
            folder,
            backend,
            settings: Current::default(),
            log: Lines::default(),
        }
    }
    async fn serve(&self, monitor: &impl Monitor, test: impl AsyncFnOnce(Arc<Shared>, Peer)) {
        let store = self.store.clone();
        store
            .set(&TokenKey::of("o", "d"), &Secret::new("planted".into()))
            .unwrap();
        let mut hub = Hub::new(run(), configured_with(&self.folder, &*store, &self.log));
        // no test's core asks an installed program
        hub.use_tools(Tools::under(&self.folder.path().join("tools")));
        hub.fleet.turn = self.turn.clone();
        let marshal = Roots::for_tests(self.folder.path()).marshal_lock();
        hub.fleet.marshal = Some(marshal.clone());
        let host = Host {
            backend: &self.backend,
            registrar: &self.registrar,
            monitor,
            settings: &self.settings,
            log: &self.log,
            marshal,
            tokens: StoreTokens::for_service(store.clone(), self.reread_pause),
            board: Board::default(),
            listeners: watch::Sender::new(self.listeners.clone()),
            recovery: RefCell::default(),
            admitted: watch::Sender::new(false),
            applied: watch::Sender::new(None),
            down: RefCell::default(),
            test_root: self
                .registrar
                .base_override
                .is_none()
                .then_some(self.folder.path()),
        };
        let (calls, requests) = mpsc::unbounded_channel();
        let (_ending, ends) = watch::channel(None);
        let shared = Arc::new(Shared {
            calls,
            state: hub.state(),
            ending: ends,
            limits: Default::default(),
            run_id: RUN_ID.into(),
            core_version: "9.9.9".into(),
        });
        let (finish, done) = tokio::sync::oneshot::channel();
        let client = async {
            let mut peer = Peer::connect(&shared, 64 * 1024);
            peer.hello().await;
            test(shared, peer).await;
            let _ = finish.send(());
        };
        let mut runtime = Runtime::new(&host);
        if let Some(readers) = &self.readers {
            hub.fleet.readers = Some(readers.clone());
        }
        if self
            .readers
            .as_ref()
            .is_some_and(|readers| readers.available_permits() == 0)
        {
            // inspect the first publication after the read, before a tick can repair it.
            runtime.ticker.reset_after(Duration::from_secs(60));
        }
        let service = hub.run(
            requests,
            store,
            Profile::Axpc,
            async {
                let _ = done.await;
            },
            runtime,
        );
        timeout(Duration::from_secs(240), async {
            tokio::join!(client, service)
        })
        .await
        .unwrap();
        assert!(!self.log.text().contains("planted"));
    }
}

#[tokio::test]
async fn diagnostic_counts_follow_recorded_directories_without_claiming_evidence() {
    use crate::runtime::backend::DiagnosticRecord;
    use crate::runtime::fake::Call;
    let case = Case::new();
    case.folder.write(
        "config.toml",
        &format!("{TWO_POOLS}diagnostics = true\ndiagnostic_directory = 'C:\\new'\n"),
    );
    let record = DiagnosticRecord {
        pool: "d".into(),
        directory: r"C:\old".into(),
        raw_records: false,
    };
    let held = case.backend.retained();
    let name = "x".repeat(200);
    held.adopt(&name, &record);
    held.adopt("claimed", &record);
    let _claim = held.claim("claimed").unwrap();
    let _running = held.started("running", &record);
    held.set_unmanaged("r", vec!["manual".into()]);
    let before = held.views();
    case.backend.state.borrow_mut().bundle_counts = [Some(0), Some(11), None, Some(9)].into();
    case.serve(&NoMonitor, async |_, mut peer| {
        let state = peer.ask("state.get", json!({})).await;
        let invalid = peer.ask("diagnostics.list", json!({"unexpected":"planted"})).await;
        assert_eq!(reason(&invalid), "unknown_parameter");
        assert!(!invalid.to_string().contains("planted"));
        let first = peer.ask("diagnostics.list", json!({})).await;
        assert_eq!(first["result"], json!({"pools":[
            {"pool":"d","directory":r"C:\new","retained":[],"bundles":0,"remaining":10},
            {"pool":"d","directory":r"C:\old","retained":["claimed", name],"bundles":11,"remaining":0},
            {"pool":"r","directory":null,"retained":["manual"],"bundles":null,"remaining":null}
        ]}), "{first}");
        let second = peer.ask("diagnostics.list", json!({})).await;
        let rows = &second["result"]["pools"];
        assert_eq!(rows[0]["bundles"], Value::Null);
        assert_eq!(rows[0]["remaining"], Value::Null);
        assert_eq!(rows[1]["remaining"], 1);
        assert_eq!(peer.ask("state.get", json!({})).await["result"], state["result"]);
        assert_eq!(held.views(), before);
        assert!(case.backend.state.borrow().calls.iter().all(|call| matches!(call, Call::CountBundles(_))));
        held.adopt(&"x".repeat(201), &record);
        let refused = peer.ask("diagnostics.list", json!({})).await;
        assert_eq!(reason(&refused), "operation_failed");
        assert!(!refused.to_string().contains(&name));
    }).await;
}

#[tokio::test(start_paused = true)]
async fn a_stalled_diagnostic_count_leaves_the_core_responsive_and_returns_unknown() {
    let case = Case::new();
    case.backend.state.borrow_mut().stall_counts = true;
    case.folder.write(
        "config.toml",
        &format!("{TWO_POOLS}diagnostics = true\ndiagnostic_directory = 'C:\\sink'\n"),
    );
    case.serve(&NoMonitor, async |_, mut peer| {
        let started = tokio::time::Instant::now();
        let id = peer.send("diagnostics.list", json!({})).await;
        let status = peer.ask("core.status", json!({})).await;
        assert_eq!(status["result"]["run_id"], RUN_ID);
        let state = peer.ask("state.get", json!({})).await;
        assert!(state["result"].is_object());
        let stop = peer.ask("core.stop", json!({"preview":true})).await;
        assert!(stop["result"]["preview"].is_object());
        let second = peer.ask("diagnostics.list", json!({})).await;
        assert_eq!(reason(&second), "busy");
        let answer = peer.read().await;
        assert_eq!(answer["id"], id);
        assert_eq!(
            answer["result"],
            json!({"pools":[
                {"pool":"d","directory":r"C:\sink","retained":[],"bundles":null,"remaining":null}
            ]})
        );
        assert!(started.elapsed() < Duration::from_secs(25));
    })
    .await;
}

#[tokio::test]
async fn diagnostic_labels_are_safe_for_terminal_output_and_exporter_arguments() {
    let case = Case::new();
    let record = crate::runtime::backend::DiagnosticRecord {
        pool: "d".into(),
        directory: r"C:\ghp_plantedplantedplantedplanted".into(),
        raw_records: false,
    };
    case.backend.retained().adopt("held\n\x1b[2J", &record);
    case.serve(&NoMonitor, async |_, mut peer| {
        let answer = peer.ask("diagnostics.list", json!({})).await;
        assert_eq!(
            answer["result"],
            json!({"pools":[{
                "pool":"d","directory":r"C:\<masked>","retained":["held��[2J"],
                "bundles":null,"remaining":null
            }]})
        );
        assert!(case.backend.state.borrow().calls.is_empty());
    })
    .await;
}

async fn wait_for(peer: &mut Peer, op: &Value) -> Value {
    let id = &op["result"]["operation"]["id"];
    assert!(id.is_string(), "{op}");
    peer.ask("operations.wait", json!({"operation":id})).await["result"]["operation"].clone()
}

async fn start(shared: &Shared, peer: &mut Peer) {
    let reply = peer.ask("runners.start", json!({})).await;
    let op = wait_for(peer, &reply).await;
    assert_eq!(op["state"], "succeeded", "{op}");
    shared
        .state
        .clone()
        .wait_for(|s| s.runners.up == 1)
        .await
        .unwrap();
}

#[tokio::test]
async fn one_unreadable_token_and_a_disconnected_starter_leave_other_pools_running() {
    let case = Case::new();
    let stale = "d-1-20250101000000000";
    case.backend
        .state
        .borrow_mut()
        .containers
        .push(FakeContainer {
            name: stale.into(),
            diagnostic: false,
        });
    case.serve(&NoMonitor, async |shared, mut peer| {
        let key = json!({"request_key":"once"});
        let first = peer.ask("runners.start", key.clone()).await;
        drop(peer);
        let mut peer = Peer::connect(&shared, 64 * 1024);
        peer.hello().await;
        let repeated = peer.ask("runners.start", key.clone()).await;
        assert_eq!(
            first["result"]["operation"]["id"],
            repeated["result"]["operation"]["id"]
        );
        let op = wait_for(&mut peer, &repeated).await;
        assert_eq!(
            op["result"]["removed"],
            json!([{"name":stale,"kind":"container"}]),
            "{op}"
        );
        let mut state = shared.state.clone();
        state.wait_for(|s| s.runners.up == 1).await.unwrap();
        assert_eq!(state.borrow().pools[0].state, "skipped");
        assert_eq!(
            state.borrow().removed.as_ref().unwrap().items[0].name,
            stale
        );
        assert!(
            !serde_json::to_string(&**state.borrow())
                .unwrap()
                .contains("planted")
        );
        assert_eq!(
            peer.ask("operations.list", json!({})).await["result"]["operations"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(peer.ask("runners.stop", key).await.get("error").is_some());
        let set = peer
            .ask("tokens.set", json!({"repository":"o/r","token":"planted"}))
            .await;
        assert!(set.get("result").is_some(), "{set}");
        state.wait_for(|s| s.runners.up == 3).await.unwrap();
    })
    .await;
    let log = std::fs::read_to_string(case.folder.path().join("engine.log")).unwrap();
    assert_eq!(log.matches("started ").count(), 3);
    assert_eq!(log.matches("stopped ").count(), 3);
}

#[tokio::test]
async fn changed_loss_refuses_the_preview_and_if_idle_then_now_clears_the_board() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let name = case.backend.state.borrow().running[0].clone();
        case.backend
            .state
            .borrow_mut()
            .marks
            .get_mut(&name)
            .unwrap()
            .job_started = false;
        let before = peer.ask("runners.stop", json!({"preview":true})).await;
        let preview = &before["result"]["preview"];
        assert_eq!(preview["running_jobs"], json!([]));
        assert_eq!(preview["unknown_jobs"], json!([]));
        case.backend
            .state
            .borrow_mut()
            .marks
            .get_mut(&name)
            .unwrap()
            .listening = false;
        let busy = json!([{"pool":"d","slot":1}]);
        for method in ["runners.stop", "core.stop"] {
            let unknown = peer.ask(method, json!({"preview":true})).await;
            assert_eq!(unknown["result"]["preview"]["unknown_jobs"], busy);
            assert_eq!(unknown["result"]["preview"]["running_jobs"], json!([]));
            for accept in [json!({"loss":preview}), json!({"max_failed_jobs":0})] {
                let refused = peer.ask(method, json!({"accept":accept})).await;
                assert_eq!(reason(&refused), "loss_not_accepted");
                assert_eq!(refused["error"]["data"]["preview"]["unknown_jobs"], busy);
            }
        }
        let idle = peer
            .ask("core.stop", json!({"mode":"if_idle","accept":"any"}))
            .await;
        assert_eq!(reason(&idle), "jobs_running");
        assert_eq!(shared.state.borrow().runners.up, 1);
        case.backend
            .state
            .borrow_mut()
            .marks
            .get_mut(&name)
            .unwrap()
            .job_started = true;
        let refused = peer
            .ask("runners.stop", json!({"accept":{"loss":preview}}))
            .await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        assert_eq!(refused["error"]["data"]["preview"]["running_jobs"], busy);
        assert_eq!(
            reason(
                &peer
                    .ask("core.stop", json!({"mode":"if_idle","accept":"any"}))
                    .await
            ),
            "jobs_running"
        );
        let wait = peer
            .ask("core.stop", json!({"mode":"after_jobs","preview":true}))
            .await;
        assert_eq!(wait["result"]["preview"]["running_jobs"], json!([]));
        assert_eq!(shared.state.borrow().runners.up, 1);
        let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
        let op = wait_for(&mut peer, &stop).await;
        assert_eq!(op["result"]["failed_jobs"], busy, "{op}");
        {
            let state = shared.state.borrow();
            assert_eq!(state.runners.up, 0);
            assert_eq!(op["state_revision"], state.state_revision);
            assert!(
                state.pools.iter().all(|p| p.state == "stopped"
                    && p.runners.iter().all(|r| r.registered_name.is_none()))
            );
        }
        start(&shared, &mut peer).await;
    })
    .await;
}

#[tokio::test]
async fn a_stop_ends_a_start_while_another_start_is_busy() {
    let case = Case::new();
    case.folder.write("hold-start", "");
    case.serve(&NoMonitor, async |shared, mut peer| {
        let first = peer.ask("runners.start", json!({})).await;
        assert_eq!(reason(&peer.ask("runners.start", json!({})).await), "busy");
        let preview = peer.ask("runners.stop", json!({"preview":true})).await;
        assert_eq!(preview["result"]["preview"]["start"], true);
        let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
        let cancelled = wait_for(&mut peer, &first).await;
        assert_eq!(cancelled["state"], "cancelled");
        assert_eq!(cancelled["cancelled_by"]["method"], "runners.stop");
        assert!(!shared.state.borrow().runners.wanted);
    })
    .await;
}

#[tokio::test]
async fn marshal_refuses_a_start_without_disrupting_the_current_runner() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let _held = hold_marshal(&case);
        assert_eq!(
            reason(&peer.ask("runners.start", json!({})).await),
            "marshal_running"
        );
        for preview in [true, false] {
            let refused = peer
                .ask("runners.restart", json!({"preview":preview,"accept":"any"}))
                .await;
            assert_eq!(reason(&refused), "marshal_running");
        }
        assert_eq!(shared.state.borrow().runners.up, 1);
    })
    .await;
}

fn hold_marshal(case: &Case) -> impl Sized {
    let lock = Roots::for_tests(case.folder.path()).marshal_lock();
    #[cfg(unix)]
    {
        let file = std::fs::File::create(lock.file()).unwrap();
        file.lock().unwrap();
        file
    }
    #[cfg(windows)]
    {
        tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(true)
            .create(lock.pipe_name())
            .unwrap()
    }
}

async fn replacement(peer: &mut Peer, file: &str) -> Value {
    let disk = peer.ask("config.read", json!({})).await;
    json!({"file":file, "revision":disk["result"]["revision"], "accept":"any"})
}

#[tokio::test]
async fn scaling_stops_only_the_highest_slot_and_keeps_the_first_job() {
    let case = Case::new();
    case.backend.state.borrow_mut().hold_runs_by_name = true;
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let originals = case.backend.running_containers();
        let more = TWO_POOLS.replace("runners = 1", "runners = 2");
        let params = replacement(&mut peer, &more).await;
        let added = peer.ask("config.apply", params).await;
        let done = wait_for(&mut peer, &added).await;
        assert_eq!(done["state"], "succeeded", "{done}");
        let mut state = shared.state.clone();
        state.wait_for(|s| s.runners.up == 2).await.unwrap();
        assert!(case.backend.running_containers().contains(&originals[0]));
        let _held = hold_marshal(&case);
        let params = replacement(&mut peer, TWO_POOLS).await;
        let reduced = peer.ask("config.apply", params).await;
        let done = wait_for(&mut peer, &reduced).await;
        assert_eq!(done["state"], "succeeded", "{done}");
        assert_eq!(
            done["result"]["failed_jobs"],
            json!([{"pool":"d","slot":2}])
        );
        assert_eq!(case.backend.running_containers(), originals);
    })
    .await;
}

#[tokio::test]
async fn an_edit_stops_only_the_confirmed_slot_and_publishes_the_saved_revision() {
    let case = Case::new();
    case.backend.state.borrow_mut().hold_runs_by_name = true;
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let originals = case.backend.running_containers();
        let revision = crewshed_config::inspect::revision(TWO_POOLS.as_bytes());
        let mut params = json!({"revision":revision, "edits":[
            {"op":"set","pool":"d","key":"runners","value":2}
        ]});
        let added = peer.ask("config.edit", params.clone()).await;
        let done = wait_for(&mut peer, &added).await;
        assert_eq!(done["state"], "succeeded", "{done}");
        let mut state = shared.state.clone();
        state.wait_for(|s| s.runners.up == 2).await.unwrap();
        params["revision"] = added["result"]["revision"].clone();
        params["edits"][0]["value"] = json!(1);
        let refused = peer.ask("config.edit", params.clone()).await;
        assert_eq!(reason(&refused), "loss_not_accepted", "{refused}");
        let loss = &refused["error"]["data"]["preview"];
        assert_eq!(loss["running_jobs"], json!([{"pool":"d","slot":2}]));
        assert_eq!(case.backend.running_containers().len(), 2);
        params["accept"] = json!({"loss":loss});
        let reduced = peer.ask("config.edit", params).await;
        let done = wait_for(&mut peer, &reduced).await;
        assert_eq!(done["state"], "succeeded", "{done}");
        assert_eq!(done["result"]["failed_jobs"], loss["running_jobs"]);
        assert_eq!(done["result"]["revision"], revision);
        assert_eq!(case.backend.running_containers(), originals);
        let fresh = peer.ask("state.get", json!({})).await;
        assert_eq!(fresh["result"]["configuration"]["revision"], revision);
    })
    .await;
}

#[tokio::test]
async fn an_idle_slot_needs_confirmation_if_its_new_target_lacks_a_readable_token() {
    for (target, remove_after_preview) in [("missing", false), ("r", false), ("new", true)] {
        let case = Case::new();
        let original = TWO_POOLS.replace("o/r", "o/other");
        case.folder.write("config.toml", &original);
        let key = TokenKey::of("o", target);
        if remove_after_preview {
            case.store
                .set(&key, &Secret::new("planted".into()))
                .unwrap();
        }
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let names = case.backend.running_containers();
            case.backend
                .state
                .borrow_mut()
                .marks
                .get_mut(&names[0])
                .unwrap()
                .job_started = false;
            let next = original.replace("o/d", &format!("o/{target}"));
            let disk = peer.ask("config.read", json!({})).await;
            let mut params = json!({"file":next, "revision":disk["result"]["revision"]});
            let mut preview = params.clone();
            preview["preview"] = json!(true);
            let answer = peer.ask("config.apply", preview).await;
            let loss = &answer["result"]["preview"];
            let slot = json!([{"pool":"d","slot":1}]);
            assert_eq!(loss["running_jobs"], json!([]), "{answer}");
            assert_eq!(loss["unknown_jobs"], json!([]), "{answer}");
            if remove_after_preview {
                assert_eq!(loss["runners"], json!([]), "{answer}");
                params["accept"] = json!({"loss":loss});
                case.store.remove(&key).unwrap();
            } else {
                assert_eq!(loss["runners"], slot, "{answer}");
            }
            let refused = peer.ask("config.apply", params).await;
            assert_eq!(reason(&refused), "loss_not_accepted", "{refused}");
            assert_eq!(refused["error"]["data"]["preview"]["runners"], slot);
            assert_eq!(case.backend.running_containers(), names);
            assert_eq!(case.registrar.seen.borrow().len(), 1);
            assert_eq!(
                std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
                original
            );
        })
        .await;
    }
}

#[tokio::test]
async fn a_missing_macos_golden_vm_does_not_hide_a_restartable_linux_pool() {
    use crate::image::check::GoldenCheck;
    use crate::runtime::fake::matching_labels;

    let case = Case::new();
    let config = configured_with(&case.folder, &*case.store, &case.log);
    let mut plan = config.loaded.in_use.as_ref().unwrap().plan.clone();
    plan.profile = Profile::Axmc;
    plan.image_name = None;
    plan.entries[0].os = Some(Os::Macos);
    plan.entries[1].os = Some(Os::Linux);
    case.backend.state.borrow_mut().image_answers.extend([
        ImageCheck::Golden(GoldenCheck::Matching {
            name: "linux".into(),
            labels: matching_labels(),
        }),
        ImageCheck::Golden(GoldenCheck::Missing),
    ]);
    let checked = check_images(&case.backend, CheckImage::Restart(Box::new(plan)))
        .await
        .unwrap();
    assert_eq!(checked.restartable, [Os::Linux]);
    assert!(case.backend.state.borrow().image_answers.is_empty());
}

#[tokio::test]
async fn an_idle_restart_needs_confirmation_when_the_image_cannot_be_verified() {
    for (next, image) in [
        (
            format!("{TWO_POOLS}labels = [\"changed\"]\n"),
            "actions-runner:local",
        ),
        (
            TWO_POOLS.replace("actions-runner:local", "actions-runner:other"),
            "actions-runner:other",
        ),
    ] {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let names = case.backend.running_containers();
            case.backend
                .state
                .borrow_mut()
                .marks
                .get_mut(&names[0])
                .unwrap()
                .job_started = false;
            let disk = peer.ask("config.read", json!({})).await;
            let params = json!({"file":next, "revision":disk["result"]["revision"]});
            let mut preview = params.clone();
            preview["preview"] = json!(true);
            let before = peer.ask("config.apply", preview.clone()).await;
            let accepted = &before["result"]["preview"];
            assert_eq!(accepted["runners"], json!([]), "{before}");
            let slot = json!([{"pool":"d","slot":1}]);
            let mut apply = params.clone();
            apply["accept"] = json!({"loss":accepted});
            for (is_preview, request) in [(true, preview), (false, apply)] {
                case.backend
                    .state
                    .borrow_mut()
                    .image_answers
                    .push_back(ImageCheck::Unavailable("no answer".into()));
                let answer = peer.ask("config.apply", request).await;
                let loss = if is_preview {
                    &answer["result"]["preview"]
                } else {
                    assert_eq!(reason(&answer), "loss_not_accepted", "{answer}");
                    &answer["error"]["data"]["preview"]
                };
                assert_eq!(loss["runners"], slot, "{answer}");
                assert_eq!(loss["running_jobs"], json!([]));
                assert_eq!(loss["unknown_jobs"], json!([]));
                assert_eq!(
                    case.backend
                        .state
                        .borrow()
                        .image_checks
                        .last()
                        .map(String::as_str),
                    Some(image)
                );
                assert_eq!(case.backend.running_containers(), names);
                assert_eq!(case.registrar.seen.borrow().len(), 1);
                assert_eq!(
                    std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
                    TWO_POOLS
                );
            }
            let applied = peer.ask("config.apply", params).await;
            let done = wait_for(&mut peer, &applied).await;
            assert_eq!(done["state"], "succeeded", "{done}");
            assert_eq!(done["result"]["failed_jobs"], json!([]));
            shared
                .state
                .clone()
                .wait_for(|s| s.runners.up == 1)
                .await
                .unwrap();
            assert_eq!(case.registrar.seen.borrow().len(), 2);
            assert_eq!(
                std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
                next
            );
        })
        .await;
    }
}

#[tokio::test]
async fn a_missing_image_and_a_held_marshal_lock_each_refuse_the_write() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let originals = case.backend.running_containers();
        let next = TWO_POOLS.replace("actions-runner:local", "actions-runner:other");
        let params = replacement(&mut peer, &next).await;
        let checks = case.backend.state.borrow().image_checks.len();
        let held = hold_marshal(&case);
        let refused = peer.ask("config.apply", params.clone()).await;
        assert_eq!(reason(&refused), "marshal_running");
        assert_eq!(case.backend.state.borrow().image_checks.len(), checks);
        drop(held);
        case.backend
            .state
            .borrow_mut()
            .image_answers
            .push_back(ImageCheck::Missing);
        let refused = peer.ask("config.apply", params).await;
        assert_eq!(reason(&refused), "image_unusable");
        assert_eq!(
            std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
            TWO_POOLS
        );
        assert_eq!(case.backend.running_containers(), originals);
    })
    .await;
}

#[tokio::test]
async fn a_paused_image_check_rechecks_the_revision_and_marshal_for_preview_and_apply() {
    for (marshal, preview) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let originals = case.backend.running_containers();
            let next = TWO_POOLS.replace("actions-runner:local", "actions-runner:other");
            let mut params = replacement(&mut peer, &next).await;
            if preview {
                params.as_object_mut().unwrap().remove("accept");
                params["preview"] = json!(true);
            }
            case.folder.write("hold-image", "");
            peer.send("config.apply", params).await;
            tokio::select! {
                answer = peer.read() => panic!("image was not checked: {answer}"),
                () = async {
                    while !case.folder.path().join("checking-image").exists() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                } => {}
            }
            let held = marshal.then(|| hold_marshal(&case));
            let expected = if held.is_some() {
                TWO_POOLS.to_string()
            } else {
                let competing = format!("{TWO_POOLS}\n# newer\n");
                case.folder.write("config.toml", &competing);
                competing
            };
            std::fs::remove_file(case.folder.path().join("hold-image")).unwrap();
            let refused = peer.read().await;
            assert_eq!(
                reason(&refused),
                if marshal {
                    "marshal_running"
                } else {
                    "config_changed"
                }
            );
            assert_eq!(
                std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
                expected
            );
            assert_eq!(case.backend.running_containers(), originals);
        })
        .await;
    }
}

async fn queue_restart_of_d(case: &Case, peer: &mut Peer, accept: Value) {
    let next = format!("{TWO_POOLS}labels = [\"changed\"]\n");
    let mut params = replacement(peer, &next).await;
    params["accept"] = accept;
    peer.send("config.apply", params).await;
    tokio::select! {
        answer = peer.read() => panic!("apply did not wait for the runtime: {answer}"),
        () = async {
            while !case.folder.path().join("waiting-for-turn").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        } => {}
    }
}

async fn assert_original_job_and_file(case: &Case, peer: &mut Peer, names: &[String], file: &str) {
    let status = peer.ask("runners.stop", json!({"preview":true})).await;
    assert_eq!(
        status["result"]["preview"]["running_jobs"],
        json!([{"pool":"d","slot":1}]),
        "{status}"
    );
    assert_eq!(case.backend.running_containers(), names);
    assert_eq!(case.registrar.seen.borrow().len(), 1);
    assert_eq!(
        std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
        file
    );
}

#[tokio::test]
async fn a_waiting_stop_refuses_a_queued_apply_before_saving_even_if_the_stop_is_cancelled() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let names = case.backend.running_containers();
        let turn = case.turn.lock().await;
        queue_restart_of_d(&case, &mut peer, json!("any")).await;
        let mut other = Peer::connect(&shared, 64 * 1024);
        other.hello().await;
        let stop = other
            .ask("runners.stop", json!({"mode":"after_jobs","accept":"any"}))
            .await;
        assert_eq!(shared.state.borrow().activity.word, "waiting", "{stop}");
        let refused = peer.read().await;
        assert_eq!(reason(&refused), "busy", "{refused}");
        assert_eq!(
            std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
            TWO_POOLS
        );
        let cancelled = other
            .ask(
                "operations.cancel",
                json!({"operation":stop["result"]["operation"]["id"]}),
            )
            .await;
        let operation = &cancelled["result"]["operation"];
        assert_eq!(operation["state"], "cancelled", "{cancelled}");
        assert_eq!(operation["result"]["failed_jobs"], json!([]));
        drop(turn);
        assert_original_job_and_file(&case, &mut other, &names, TWO_POOLS).await;
    })
    .await;
}

#[tokio::test]
async fn a_job_that_starts_while_apply_waits_for_the_runtime_needs_confirmation() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let names = case.backend.running_containers();
        let mark = |busy| {
            case.backend
                .state
                .borrow_mut()
                .marks
                .get_mut(&names[0])
                .unwrap()
                .job_started = busy;
        };
        mark(false);
        let turn = case.turn.lock().await;
        queue_restart_of_d(&case, &mut peer, json!({"max_failed_jobs":0})).await;
        mark(true);
        drop(turn);
        let refused = peer.read().await;
        assert_eq!(reason(&refused), "loss_not_accepted", "{refused}");
        assert_eq!(
            refused["error"]["data"]["preview"]["running_jobs"],
            json!([{"pool":"d","slot":1}])
        );
        assert_original_job_and_file(&case, &mut peer, &names, TWO_POOLS).await;
    })
    .await;
}

#[tokio::test]
async fn a_job_starting_during_publication_prevents_an_unconfirmed_restart() {
    for (hold, marker, published) in [
        ("hold-commit", "committing", false),
        ("hold-published", "published", true),
        ("hold-before-stop", "before-stop", true),
    ] {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let names = case.backend.running_containers();
            let mark = |busy| {
                case.backend
                    .state
                    .borrow_mut()
                    .marks
                    .get_mut(&names[0])
                    .unwrap()
                    .job_started = busy;
            };
            mark(false);
            let next = format!("{TWO_POOLS}labels = [\"changed\"]\n");
            let mut params = replacement(&mut peer, &next).await;
            let dispatched = marker == "before-stop";
            params["accept"] = if dispatched { json!("none") } else { json!({"max_failed_jobs":0}) };
            case.folder.write(hold, "");
            peer.send("config.apply", params).await;
            tokio::select! {
                () = tokio::time::sleep(Duration::from_secs(5)) => panic!("apply did not reach {marker}"),
                () = async {
                    while !case.folder.path().join(marker).exists() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                } => {}
            }
            let expected = if published { next.as_str() } else { TWO_POOLS };
            assert_eq!(
                std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
                expected
            );
            mark(true);
            std::fs::remove_file(case.folder.path().join(hold)).unwrap();
            let answer = peer.read().await;
            let refused = if published {
                let revision = crewshed_config::inspect::revision(next.as_bytes());
                assert_eq!(answer["result"]["revision"], revision, "{answer}");
                let operation = wait_for(&mut peer, &answer).await;
                assert_eq!(operation["state"], "failed", "{operation}");
                let reason = if dispatched { "operation_failed" } else { "loss_not_accepted" };
                assert_eq!(operation["error"]["reason"], reason);
                assert_eq!(operation["result"]["revision"], revision);
                assert_eq!(operation["result"]["applied"], false);
                assert_eq!(operation["result"]["failed_jobs"], json!([]));
                peer.ask("config.reload", json!({"revision":revision}))
                    .await
            } else {
                answer
            };
            assert_eq!(reason(&refused), "loss_not_accepted", "{refused}");
            assert_eq!(
                refused["error"]["data"]["preview"]["running_jobs"],
                json!([{"pool":"d","slot":1}])
            );
            assert_original_job_and_file(&case, &mut peer, &names, expected).await;
        })
        .await;
    }
}

#[tokio::test]
async fn cancelling_a_waiting_stop_does_not_resume_an_abandoned_slot_addition() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let original = case.backend.running_containers();
        let next = TWO_POOLS.replace("runners = 1", "runners = 2");
        let params = replacement(&mut peer, &next).await;
        case.folder.write("hold-apply-before-start", "");
        let apply = peer.ask("config.apply", params).await;
        assert_eq!(shared.state.borrow().activity.word, "applying", "{apply}");
        while !case.folder.path().join("apply-before-start").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let stop = peer
            .ask("runners.stop", json!({"mode":"after_jobs","accept":"any"}))
            .await;
        assert_eq!(shared.state.borrow().activity.word, "waiting", "{stop}");
        let abandoned = wait_for(&mut peer, &apply).await;
        assert_eq!(abandoned["state"], "cancelled", "{abandoned}");
        assert_eq!(abandoned["result"]["applied"], false);
        let cancelled = peer
            .ask(
                "operations.cancel",
                json!({"operation":stop["result"]["operation"]["id"]}),
            )
            .await;
        assert_eq!(
            cancelled["result"]["operation"]["state"], "cancelled",
            "{cancelled}"
        );
        assert!(shared.state.borrow().runners.wanted);
        std::fs::remove_file(case.folder.path().join("hold-apply-before-start")).unwrap();
        loop {
            let check = peer
                .ask(
                    "config.reload",
                    json!({
                        "revision":apply["result"]["revision"], "preview":true
                    }),
                )
                .await;
            if check["result"]["preview"].is_object() {
                break;
            }
            assert_eq!(reason(&check), "busy", "{check}");
            tokio::time::sleep(REFRESH).await;
        }
        assert_eq!(wait_for(&mut peer, &apply).await, abandoned);
        {
            let state = shared.state.borrow();
            assert_eq!(
                state.configuration.last_apply.as_ref().unwrap().outcome,
                "abandoned"
            );
            assert_eq!(state.activity.word, "none");
            assert!(state.runners.wanted && state.runners.running);
            assert_eq!(state.runners.up, 1);
            assert_eq!(case.backend.running_containers(), original);
            assert_eq!(case.registrar.seen.borrow().len(), 1);
        }
        let retry = peer
            .ask(
                "config.reload",
                json!({"revision":apply["result"]["revision"]}),
            )
            .await;
        let done = wait_for(&mut peer, &retry).await;
        assert_eq!(done["result"]["applied"], true, "{done}");
        timeout(Duration::from_secs(5), async {
            shared
                .state
                .clone()
                .wait_for(|s| s.runners.up == 2)
                .await
                .unwrap();
        })
        .await
        .expect("a reload starts the outstanding slot");
        assert!(case.backend.running_containers().contains(&original[0]));
        assert_eq!(case.registrar.seen.borrow().len(), 2);
        assert_eq!(wait_for(&mut peer, &apply).await, abandoned);
    })
    .await;
}

#[tokio::test]
async fn a_stop_cancels_the_apply_and_keeps_the_saved_configuration() {
    for mode in ["now", "after_jobs"] {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let originals = case.backend.running_containers();
            let next = if mode == "now" {
                case.backend.state.borrow_mut().stop_hangs = true;
                TWO_POOLS.rsplit_once("[[pool]]").unwrap().0.to_string()
            } else {
                case.folder.write("hold-apply", "");
                TWO_POOLS.replace("runners = 2", "runners = 1")
            };
            let params = replacement(&mut peer, &next).await;
            let apply = peer.ask("config.apply", params).await;
            assert_eq!(shared.state.borrow().activity.word, "applying", "{apply}");
            if mode == "now" {
                let mut state = shared.state.clone();
                state
                    .wait_for(|s| {
                        s.pools.iter().any(|pool| {
                            pool.name == "d"
                                && pool.slots == 0
                                && pool.runners.len() == 1
                                && pool.runners[0].reason.as_deref()
                                    == Some(crate::agent::core::LEAVING)
                        })
                    })
                    .await
                    .unwrap();
                case.backend.state.borrow_mut().stop_hangs = false;
            }
            let stop = peer
                .ask("runners.stop", json!({"mode":mode,"accept":"any"}))
                .await;
            let cancelled = wait_for(&mut peer, &apply).await;
            assert_eq!(cancelled["state"], "cancelled", "{cancelled}");
            assert_eq!(cancelled["result"]["applied"], false);
            assert_eq!(
                std::fs::read_to_string(case.folder.path().join("config.toml")).unwrap(),
                next
            );
            if mode == "after_jobs" {
                assert_eq!(shared.state.borrow().activity.word, "waiting");
                assert_eq!(case.backend.running_containers(), originals);
                for mark in case.backend.state.borrow_mut().marks.values_mut() {
                    mark.job_started = false;
                    mark.listening = true;
                }
            }
            let done = wait_for(&mut peer, &stop).await;
            assert_eq!(done["state"], "succeeded", "{done}");
            assert!(case.backend.running_containers().is_empty());
        })
        .await;
    }
}

fn network(interface: &str) -> NetworkReading {
    NetworkReading::Primary(PrimaryNetwork {
        interface: interface.into(),
        router: None,
        hardware: None,
    })
}

#[tokio::test(start_paused = true)]
async fn windows_obeys_the_network_setting_and_the_mac_always_stops() {
    for enabled in [false, true] {
        for windows in [false, true] {
            let case = Case::new();
            let stale = "d-1-20250101000000000";
            case.backend
                .state
                .borrow_mut()
                .containers
                .push(FakeContainer {
                    name: stale.into(),
                    diagnostic: false,
                });
            case.folder.write(
                "config.toml",
                &format!("{TWO_POOLS}\n[lifecycle]\nstop_on_network_change = {enabled}\n"),
            );
            let signals = Rc::new(FakeSignals::new());
            signals.set_network(network("one"));
            let check = async |shared: Arc<Shared>, mut peer: Peer| {
                start(&shared, &mut peer).await;
                signals.set_network(network("two"));
                let reason = if windows && !enabled {
                    tokio::time::sleep(Duration::from_secs(20)).await;
                    assert_eq!(shared.state.borrow().runners.up, 1);
                    signals.sleep();
                    "slept"
                } else {
                    "network_changed"
                };
                let mut state = shared.state.clone();
                state
                    .wait_for(|s| !s.runners.wanted && s.runners.up == 0)
                    .await
                    .unwrap();
                assert_eq!(state.borrow().runners.reason.as_ref().unwrap().code, reason);
                let stopped = state.borrow().runners.reason.clone();
                let removed = state.borrow().removed.clone().unwrap();
                assert_eq!(removed.items[0].name, stale);
                case.folder.write(
                    "config.toml",
                    &TWO_POOLS.replace("runners = 1", "runners = 2"),
                );
                let disk = peer.ask("config.read", json!({})).await;
                let reload = peer
                    .ask(
                        "config.reload",
                        json!({"revision":disk["result"]["revision"]}),
                    )
                    .await;
                assert_eq!(wait_for(&mut peer, &reload).await["state"], "succeeded");
                let current = state.borrow();
                assert!(
                    current
                        .pools
                        .iter()
                        .any(|pool| pool.name == "d" && pool.slots == 2)
                );
                assert_eq!(current.runners.reason, stopped);
                assert_eq!(current.removed.as_ref(), Some(&removed));
                assert!(!current.runners.wanted);
                assert_eq!(current.runners.up, 0);
            };
            if windows {
                case.serve(
                    &WindowsMonitor::new(
                        signals.clone(),
                        &case.settings,
                        &SystemClock,
                        &case.log,
                        Cadence::default(),
                    ),
                    check,
                )
                .await;
            } else {
                case.serve(
                    &SignalMonitor::new(
                        signals.clone(),
                        &SystemClock,
                        &case.log,
                        NetworkGate::new(),
                        Cadence::default(),
                    )
                    .with_settings(&case.settings),
                    check,
                )
                .await;
            }
            assert!(!signals.is_held());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn signals_fail_a_start_while_docker_is_unavailable() {
    for event in ["slept", "network_changed"] {
        let case = Case::new();
        let signals = Rc::new(FakeSignals::new());
        signals.set_network(network("one"));
        case.backend.state.borrow_mut().available_gate = Some(Rc::default());
        let monitor = SignalMonitor::new(
            signals.clone(),
            &SystemClock,
            &case.log,
            NetworkGate::new(),
            Cadence::default(),
        );
        case.serve(&monitor, async |shared, mut peer| {
            let start = peer.ask("runners.start", json!({})).await;
            while signals.network_reads() == 0 {
                tokio::task::yield_now().await;
            }
            if event == "slept" {
                signals.sleep()
            } else {
                signals.set_network(network("two"))
            }
            let op = wait_for(&mut peer, &start).await;
            assert_eq!(op["state"], "failed", "{op}");
            assert_eq!(op["error"]["reason"], event, "{op}");
            assert_eq!(
                shared.state.borrow().runners.reason.as_ref().unwrap().code,
                event
            );
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_runtime_failure_retries_three_times_then_fails_the_start() {
    let case = Case::new();
    let tries = Rc::new(RefCell::new(Vec::new()));
    let failures = tries.clone();
    case.backend.state.borrow_mut().on_list = Some(Box::new(move |_| {
        failures.borrow_mut().push(tokio::time::Instant::now());
        panic!("stand-in engine failure");
    }));
    case.serve(&NoMonitor, async |shared, mut peer| {
        let first = peer.ask("runners.start", json!({})).await;
        let mut state = shared.state.clone();
        state
            .wait_for(|s| s.runners.restart_due.is_some())
            .await
            .unwrap();
        assert!(!state.borrow().runners.running);
        tokio::time::sleep(Duration::from_secs(50)).await;
        peer.ask("core.ping", json!({})).await;
        let failed = wait_for(&mut peer, &first).await;
        assert_eq!(failed["state"], "failed", "{failed}");
        assert_eq!(failed["error"]["reason"], "operation_failed");
        assert_eq!(
            state.borrow().runners.reason.as_ref().unwrap().code,
            "restart_limit"
        );
        assert!(!state.borrow().runners.wanted);
        assert!(state.borrow().runners.restart_due.is_none());
        let starts = tries.borrow().clone();
        assert_eq!(starts.len(), 4);
        for (pair, seconds) in starts.windows(2).zip([10, 30, 60]) {
            assert_eq!(pair[1] - pair[0], Duration::from_secs(seconds));
        }
        let again = peer.ask("runners.start", json!({})).await;
        state
            .wait_for(|s| s.runners.restart_due.is_some())
            .await
            .unwrap();
        let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
        assert_eq!(wait_for(&mut peer, &again).await["state"], "cancelled");
        tokio::time::sleep(Duration::from_secs(65)).await;
        assert_eq!(tries.borrow().len(), 5);
        assert!(state.borrow().runners.restart_due.is_none());
    })
    .await;
}

#[tokio::test]
async fn a_status_during_a_slow_read_does_not_mix_old_pools_with_the_new_file() {
    let mut case = Case::new();
    let readers = Arc::new(tokio::sync::Semaphore::new(0));
    case.readers = Some(readers.clone());
    case.folder.write("hold-start", "");
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let config = TWO_POOLS
            .rsplit_once("[[pool]]")
            .unwrap()
            .0
            .replace("name = \"r\"", "name = \"new\"")
            .replace("runners = 2", "runners = 4");
        case.folder.write("config.toml", &config);
        let first = peer.ask("runners.start", json!({})).await;
        let status = peer.ask("core.status", json!({})).await;
        assert_eq!(status["result"]["runners"]["slots"], 3);
        assert_eq!(shared.state.borrow().pools.len(), 2);
        let mut state = shared.state.clone();
        readers.add_permits(1);
        {
            let loaded = state.wait_for(|s| s.repositories.len() == 1).await.unwrap();
            assert_eq!(loaded.runners.slots, 4);
            assert_eq!(loaded.pools.len(), 1);
            assert_eq!(loaded.pools[0].name, "new");
            assert_eq!(loaded.pools[0].slots, 4);
        }
        let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
        assert_eq!(wait_for(&mut peer, &first).await["state"], "cancelled");
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn a_token_seen_at_launch_that_later_misses_skips_only_its_pool() {
    let case = Case::new();
    case.store
        .set(&TokenKey::of("o", "r"), &Secret::new("planted".into()))
        .unwrap();
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let key = TokenKey::of("o", "d");
        case.store
            .memory
            .script_reads(&key, &[crate::token_store::MISS; 3]);
        let first = peer.ask("runners.start", json!({})).await;
        assert_eq!(wait_for(&mut peer, &first).await["state"], "succeeded");
        let mut state = shared.state.clone();
        {
            let started = state.wait_for(|s| s.runners.up == 2).await.unwrap();
            assert_eq!(started.pools[0].state, "running");
            assert_eq!(started.pools[1].state, "skipped");
            assert!(
                started.pools[1]
                    .reason
                    .as_ref()
                    .unwrap()
                    .contains(crate::agent::tokens::STORED_UNREADABLE)
            );
            assert!(started.repositories[0].token_error.is_some());
        }
        let saved = peer
            .ask("tokens.set", json!({"repository":"o/d","token":"planted"}))
            .await;
        assert!(saved["result"].is_object());
        let repaired = state.wait_for(|s| s.runners.up == 3).await.unwrap();
        assert!(repaired.repositories[0].token_error.is_none());
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn reloading_an_unchanged_pool_refreshes_token_errors_even_after_runtime_inspection() {
    use crate::token_store::{MISS, REREADS};

    for running in [false, true] {
        let case = Case::new();
        let only_d = TWO_POOLS.replace(
            "[[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 2\n",
            "",
        );
        case.folder.write("config.toml", &only_d);
        case.serve(&NoMonitor, async |shared, mut peer| {
            if running {
                start(&shared, &mut peer).await;
            }
            let original = case.backend.running_containers();
            let key = TokenKey::of("o", "d");
            let memory = &case.store.memory;
            let disk = peer.ask("config.read", json!({})).await;
            let params = json!({"revision":disk["result"]["revision"]});
            let mut preview = params.clone();
            preview["preview"] = json!(true);
            assert!(shared.state.borrow().repositories[0].has_token);
            assert!(shared.state.borrow().repositories[0].token_error.is_none());
            memory.fail_with(Some("private store failure"));
            let before = shared.state.borrow().repositories.clone();
            let checked = peer.ask("config.reload", preview).await;
            assert!(checked["result"]["preview"].is_object(), "{checked}");
            assert_eq!(shared.state.borrow().repositories, before);
            for observation in ["unreadable", "missing", "stored"] {
                if observation == "missing" {
                    memory.fail_with(None);
                    memory.script_reads(&key, &[MISS; 2 * (1 + REREADS as usize)]);
                }
                let reload = peer.ask("config.reload", params.clone()).await;
                assert_eq!(wait_for(&mut peer, &reload).await["state"], "succeeded");
                tokio::time::sleep(REFRESH * 2).await;
                let state = peer.ask("state.get", json!({})).await;
                let row = &state["result"]["repositories"][0];
                assert_eq!(row["repository"], "o/d");
                assert_eq!(row["has_token"], true);
                if observation == "stored" {
                    assert!(row.get("token_error").is_none(), "{row}");
                } else {
                    assert_eq!(row["token_error"]["reason"], "token_unreadable", "{row}");
                }
                let list = peer.ask("tokens.list", json!({})).await;
                assert_eq!(&list["result"]["tokens"][0], row);
                assert_eq!(json!(shared.state.borrow().repositories[0]), *row);
                assert_eq!(case.backend.running_containers(), original);
            }
        })
        .await;
    }
}

#[tokio::test]
async fn a_stored_token_that_keeps_missing_is_unreadable_until_repaired() {
    use crate::token_store::{MISS, REREADS};

    let case = Case::new();
    let only_d = TWO_POOLS.replace(
        "[[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 2\n",
        "",
    );
    case.folder.write("config.toml", &only_d);
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let key = TokenKey::of("o", "d");
        let save = json!({"repository":"o/d","token":"planted"});
        let saved = peer.ask("tokens.set", save.clone()).await;
        assert!(saved["result"].is_object());
        let reads = case.store.memory.reads_of(&key);
        case.store.memory.script_reads(&key, &[MISS; 6]);
        let first = peer.ask("runners.start", json!({})).await;
        let failed = wait_for(&mut peer, &first).await;
        assert_eq!(case.store.memory.reads_of(&key), reads + 1 + REREADS);
        assert_eq!(failed["error"]["reason"], "token_unreadable");
        let state = peer.ask("state.get", json!({})).await;
        let row = &state["result"]["repositories"][0];
        assert_eq!(row["has_token"], true);
        assert_eq!(row["token_error"]["reason"], "token_unreadable");
        assert!(
            row["token_error"]["next_step"]
                .as_str()
                .unwrap()
                .contains("tokens set")
        );
        assert_eq!(state["result"]["pools"][0]["has_token"], true);
        assert!(!state.to_string().contains("store_error_kind"));
        case.folder.write(
            "config.toml",
            &only_d.replace("name = \"d\"", "name = \"renamed\""),
        );
        let list = peer.ask("tokens.list", json!({})).await;
        let listed = &list["result"]["tokens"][0];
        assert_eq!(listed["has_token"], true);
        assert_eq!(listed["token_error"], row["token_error"]);
        assert_eq!(listed["pools"], json!(["renamed"]));
        assert_eq!(shared.state.borrow().pools[0].name, "d");
        assert!(!list.to_string().contains("planted"));
        let fresh = peer.ask("tokens.list", json!({})).await;
        let readable = &fresh["result"]["tokens"][0];
        assert_eq!(readable["has_token"], true);
        assert!(readable.get("token_error").is_none());
        assert!(peer.ask("tokens.set", save).await["result"].is_object());
        assert!(shared.state.borrow().repositories[0].token_error.is_none());
        start(&shared, &mut peer).await;
        assert_eq!(shared.state.borrow().pools[0].name, "renamed");
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn rejected_json_keeps_its_safe_problems_until_toml_replaces_it() {
    let case = Case::new();
    let path = case.folder.path().join("config.toml");
    std::fs::remove_file(&path).unwrap();
    let keys: String = (0..101).map(|i| format!(r#""planted{i}":1,"#)).collect();
    case.folder.write(
        "config.json",
        &format!(r#"{{"imageName":"i","repositories":[{{{keys}"planted":1}}]}}"#),
    );
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let initial = peer.ask("state.get", json!({})).await;
        let configuration = &initial["result"]["configuration"];
        assert_eq!(configuration["migration"]["state"], "failed");
        assert_eq!(configuration["problems"].as_array().unwrap().len(), 100);
        let omitted = configuration["problems_omitted"].as_u64().unwrap();
        assert!(omitted >= 2);
        assert!(!initial.to_string().contains("planted"));
        for _ in 0..2 {
            let first = peer.ask("runners.start", json!({})).await;
            let op = wait_for(&mut peer, &first).await;
            assert_eq!(op["error"]["reason"], "config_invalid");
            assert!(
                op["error"]["next_step"]
                    .as_str()
                    .unwrap()
                    .contains("config.json")
            );
            assert_eq!(op["error"]["problems"], configuration["problems"]);
            assert_eq!(op["error"]["problems_omitted"], omitted);
            assert!(!op.to_string().contains("planted"));
            let state = peer.ask("state.get", json!({})).await;
            assert_eq!(state["result"]["configuration"], *configuration);
            assert_eq!(
                reason(&peer.ask("tokens.list", json!({})).await),
                "no_configuration"
            );
            assert!(!path.exists());
        }
        case.folder.write("config.toml", TWO_POOLS);
        start(&shared, &mut peer).await;
        let state = shared.state.borrow();
        assert!(state.configuration.problems.is_empty());
        assert!(state.configuration.migration.is_none());
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn a_successful_migration_is_remembered_but_never_repeated_on_start() {
    let case = Case::new();
    let path = case.folder.path().join("config.toml");
    std::fs::remove_file(&path).unwrap();
    case.folder.write("config.json", r#"{"imageName":"actions-runner:local","repositories":[
        {"owner":"o","repository":"d","name":"d","slots":1,"tokenPath":"C:\\no-such.token","volumes":[]}]}"#);
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        let migrated = shared
            .state
            .borrow()
            .configuration
            .migration
            .clone()
            .unwrap();
        assert_eq!(migrated.state, "migrated");
        start(&shared, &mut peer).await;
        assert_eq!(
            shared.state.borrow().configuration.migration.as_ref(),
            Some(&migrated)
        );
        let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
        std::fs::remove_file(&path).unwrap();
        let first = peer.ask("runners.start", json!({})).await;
        assert_eq!(
            wait_for(&mut peer, &first).await["error"]["reason"],
            "no_configuration"
        );
        assert_eq!(
            reason(&peer.ask("tokens.list", json!({})).await),
            "no_configuration"
        );
        assert!(!path.exists());
        let state = shared.state.borrow();
        assert!(state.configuration.in_use.is_none());
        assert!(state.pools.is_empty());
        assert_eq!(
            state.configuration.migration.as_ref().unwrap().state,
            "pending"
        );
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn a_bad_file_a_missing_token_and_a_refused_listener_start_nothing() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        for (configuration, reason) in [
            (None, "no_configuration"),
            (Some("unknown_planted = 1".into()), "config_invalid"),
            (
                Some(TWO_POOLS.replace("o/d", "o/new").replace("o/r", "o/newer")),
                "token_missing",
            ),
            (
                Some(TWO_POOLS.replace("runners = 1", "runners = 1\nscale_set = \"axpc-linux\"")),
                "no_pool_started",
            ),
        ] {
            if let Some(text) = configuration {
                case.folder.write("config.toml", &text);
            } else {
                std::fs::remove_file(case.folder.path().join("config.toml")).unwrap();
            }
            let first = peer.ask("runners.start", json!({})).await;
            let op = wait_for(&mut peer, &first).await;
            assert_eq!(op["state"], "failed", "{op}");
            assert_eq!(op["error"]["reason"], reason, "{op}");
            assert!(!shared.state.borrow().runners.wanted);
            assert!(case.backend.state.borrow().running.is_empty());
        }
        case.folder.write("config.toml", TWO_POOLS);
        start(&shared, &mut peer).await;
    })
    .await;
}

#[tokio::test]
async fn an_image_refusal_ends_the_start_with_no_retry() {
    let case = Case::new();
    case.backend
        .state
        .borrow_mut()
        .image_answers
        .push_back(crate::image::check::ImageCheck::Missing);
    case.serve(&NoMonitor, async |shared, mut peer| {
        let first = peer.ask("runners.start", json!({})).await;
        let op = wait_for(&mut peer, &first).await;
        assert_eq!(op["error"]["reason"], "image_unusable", "{op}");
        let state = shared.state.borrow();
        assert!(!state.runners.wanted);
        assert!(state.runners.restart_due.is_none());
        assert_eq!(
            state.runners.reason.as_ref().unwrap().code,
            "image_unusable"
        );
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn connected_callers_share_the_core_stop_and_its_final_leftovers() {
    let case = Case::new();
    case.backend.state.borrow_mut().stop_hangs = true;
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let mut other = Peer::connect(&shared, 64 * 1024);
        other.hello().await;
        let key = json!({"request_key":"first", "accept":"any"});
        let first = peer.ask("core.stop", key.clone()).await;
        assert_eq!(first["result"]["operation"]["state"], "running");
        let repeated = other.ask("core.stop", key).await;
        assert_eq!(repeated["result"], first["result"]);
        let preview = other.ask("core.stop", json!({"preview":true})).await;
        assert!(preview["result"]["preview"].is_object());
        let second = other
            .ask("core.stop", json!({"request_key":"second"}))
            .await;
        assert_eq!(second["result"], first["result"]);
        let conflict = other
            .ask(
                "core.stop",
                json!({"request_key":"second","mode":"if_idle"}),
            )
            .await;
        assert_eq!(reason(&conflict), "request_key_reused");
        let (done, joined) =
            tokio::join!(wait_for(&mut peer, &first), wait_for(&mut other, &second));
        assert_eq!(done, joined);
        assert_eq!(done["state"], "succeeded");
        assert_eq!(done["result"]["leftovers"][0]["kind"], "container");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_core_stop_joins_a_runner_stop_and_refuses_fresh_connections() {
    let case = Case::new();
    case.backend.state.borrow_mut().stop_hangs = true;
    case.serve(&NoMonitor,async |shared,mut peer|{
        start(&shared,&mut peer).await;
        let stopping=peer.ask("runners.stop",json!({"accept":"any"})).await;
        assert_eq!(stopping["result"]["operation"]["state"],"running");
        assert_eq!(reason(&peer.ask("runners.start",json!({})).await),"busy");
        let again=peer.ask("runners.stop",json!({})).await;
        assert_eq!(again["result"]["operation"]["state"],"succeeded");
        let core=peer.ask("core.stop",json!({})).await;
        let mut other=Peer::connect(&shared,64*1024);
        other.send("core.hello",json!({"versions":[3],"client":{"kind":"command_line","name":"test","version":"1"}})).await;
        assert_eq!(reason(&other.read().await),"core_stopping");
        assert_eq!(reason(&peer.ask("tokens.set",json!({"repository":"o/d","token":"planted"})).await),"core_stopping");
        let op=wait_for(&mut peer,&core).await;
        assert_eq!(op["state"],"succeeded","{op}");
        assert_eq!(op["result"]["leftovers"][0]["kind"],"container");
        assert!(!shared.state.borrow().runners.wanted);
    }).await;
}

#[tokio::test]
async fn neither_admission_nor_registration_holds_status_or_stop_behind_the_store() {
    // the first read fills the initial configuration. the next two are
    // admission and the worker's own registration.
    for at in [2, 3] {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            let (entered, release) = case.store.hold(at);
            peer.ask("runners.start", json!({})).await;
            timeout(Duration::from_secs(2), entered.notified())
                .await
                .unwrap();
            let status = peer.ask("core.status", json!({})).await;
            assert_eq!(status["result"]["runners"]["wanted"], true);
            let stop = peer.ask("runners.stop", json!({"accept":"any"})).await;
            assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
            assert!(!shared.state.borrow().runners.wanted);
            release.send(()).unwrap();
            assert!(case.registrar.seen.borrow().is_empty());
        })
        .await;
    }
}

#[tokio::test]
async fn a_completed_set_invalidates_an_earlier_registration_read() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        let (entered, release) = case.store.hold(3);
        peer.ask("runners.start", json!({})).await;
        timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        let set = peer
            .ask(
                "tokens.set",
                json!({"repository":"o/d","token":"replacement"}),
            )
            .await;
        assert!(set.get("result").is_some(), "{set}");
        let mut state = shared.state.clone();
        timeout(
            Duration::from_secs(2),
            state.wait_for(|state| state.runners.up == 1),
        )
        .await
        .unwrap()
        .unwrap();
        release.send(()).unwrap();
        let seen = case.registrar.seen.borrow();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].token == "replacement");
    })
    .await;
}

#[tokio::test]
async fn a_completed_removal_invalidates_an_earlier_admission_read() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        let (entered, release) = case.store.hold(2);
        let start = peer.ask("runners.start", json!({})).await;
        timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        let removed = peer
            .ask("tokens.remove", json!({"repository":"o/d","accept":"any"}))
            .await;
        assert!(removed.get("result").is_some(), "{removed}");
        let operation = wait_for(&mut peer, &start).await;
        assert_eq!(operation["state"], "failed", "{operation}");
        assert!(!shared.state.borrow().runners.wanted);
        assert!(case.registrar.seen.borrow().is_empty());
        release.send(()).unwrap();
    })
    .await;
}

fn pending_registration() -> Listener {
    use crate::agent::on_demand::{IncompleteRegistration, ListenerState};
    Listener {
        logical_name: "d".into(),
        owner: "o".into(),
        repository: "d".into(),
        scale_set: "axpc-linux".into(),
        state: ListenerState::Stopped,
        status: None,
        refused_host: None,
        reason: None,
        statistics: None,
        active_reservations: 0,
        occupied_capacity: 0,
        incomplete_registrations: vec![IncompleteRegistration {
            slot: 1,
            runner_id: Some(19),
            name: "axpc-linux-1-20240101123456789".into(),
        }],
        session_cleanup_incomplete: false,
    }
}

#[tokio::test]
async fn a_missing_or_invalid_file_keeps_only_unresolved_cleanup() {
    let mut case = Case::new();
    case.listeners.insert("d".into(), pending_registration());
    let trial = case.serve(&NoMonitor, async |shared, mut peer| {
        for reason in ["no_configuration", "config_invalid"] {
            if reason == "no_configuration" {
                std::fs::remove_file(case.folder.path().join("config.toml")).unwrap();
            } else {
                case.folder.write("config.toml", "unknown_planted = 1");
            }
            let first = peer.ask("runners.start", json!({})).await;
            let op = wait_for(&mut peer, &first).await;
            assert_eq!(op["error"]["reason"], reason, "{op}");
            let state = shared.state.borrow();
            assert!(state.repositories.is_empty());
            assert_eq!(state.pools.len(), 1);
            let pool = &state.pools[0];
            assert_eq!(pool.name, "d");
            assert_eq!(pool.slots, 0);
            assert_eq!(pool.repository.as_deref(), Some("o/d"));
            let demand = pool.on_demand.as_ref().unwrap();
            assert!(demand.cleanup_incomplete);
            assert_eq!(demand.registrations[0].runner_id, Some(19));
        }
    });
    timeout(Duration::from_secs(10), trial).await.unwrap();
}

#[tokio::test]
async fn removed_and_retargeted_pools_keep_the_old_registration_and_its_token_status() {
    for (removed, stored) in [(true, true), (false, true), (false, false)] {
        let mut case = Case::new();
        case.store
            .set(&TokenKey::of("o", "r"), &Secret::new("planted".into()))
            .unwrap();
        case.listeners.insert("d".into(), pending_registration());
        let trial = case.serve(&NoMonitor, async |shared, mut peer| {
            if !stored {
                let removed = peer
                    .ask("tokens.remove", json!({"repository":"o/d","accept":"any"}))
                    .await;
                assert!(removed.get("result").is_some());
                let added = peer
                    .ask(
                        "tokens.set",
                        json!({"repository":"o/new","token":"planted"}),
                    )
                    .await;
                assert!(added.get("result").is_some());
            }
            let config = if removed {
                TWO_POOLS.rsplit_once("[[pool]]").unwrap().0.to_string()
            } else {
                TWO_POOLS.replace("o/d", "o/new")
            };
            case.folder.write("config.toml", &config);
            let first = peer.ask("runners.start", json!({})).await;
            assert_eq!(wait_for(&mut peer, &first).await["state"], "succeeded");
            let state = shared.state.borrow();
            assert_eq!(state.pools.len(), 2);
            let pool = state.pools.iter().find(|pool| pool.name == "d").unwrap();
            assert_eq!(pool.repository.as_deref(), Some("o/d"));
            assert_eq!(pool.has_token, stored);
            let demand = pool.on_demand.as_ref().unwrap();
            assert!(demand.cleanup_incomplete);
            assert_eq!(demand.registrations[0].runner_id, Some(19));
            if removed {
                assert_eq!(pool.state, "stopped");
                assert_eq!(pool.slots, 0);
                assert_eq!(state.repositories.len(), 1);
            } else {
                let current = state
                    .repositories
                    .iter()
                    .find(|row| {
                        row.owner == crewshed_client::token::Owner::Repository("o/new".into())
                    })
                    .unwrap();
                assert_eq!(current.has_token, !stored);
            }
        });
        timeout(Duration::from_secs(10), trial).await.unwrap();
    }
}

#[tokio::test]
async fn a_start_waits_for_registration_cleanup_only_when_it_has_no_other_pool() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    for sibling in [false, true] {
        let endpoint = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut case = Case::new();
        case.registrar.base_override = Some(format!("http://{}", endpoint.local_addr().unwrap()));
        let mut config =
            TWO_POOLS.replace("runners = 1", "runners = 1\nscale_set = \"axpc-linux\"");
        if sibling {
            case.store
                .set(&TokenKey::of("o", "r"), &Secret::new("planted".into()))
                .unwrap();
        } else {
            config = config.replace(
                "[[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 2\n",
                "",
            );
        }
        case.folder.write("config.toml", &config);
        case.listeners.insert("d".into(), pending_registration());
        let trial = case.serve(&NoMonitor, async |shared, mut peer| {
            let first = peer.ask("runners.start", json!({})).await;
            let (stream, _) = timeout(Duration::from_secs(3), endpoint.accept())
                .await
                .unwrap()
                .unwrap();
            let mut input = BufReader::new(stream);
            let mut line = String::new();
            input.read_line(&mut line).await.unwrap();
            assert!(line.starts_with("GET /repos/o/d/actions/runners/19 "));
            loop {
                line.clear();
                assert_ne!(input.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
            }
            let mut state = shared.state.clone();
            if sibling {
                assert_eq!(wait_for(&mut peer, &first).await["state"], "succeeded");
                state.wait_for(|s| s.runners.up == 2).await.unwrap();
            } else {
                let id = &first["result"]["operation"]["id"];
                let current = peer.ask("operations.get", json!({"operation":id})).await;
                assert_eq!(current["result"]["operation"]["state"], "running");
            }
            // the stand-in confirms that the registration no longer exists.
            input
                .get_mut()
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await
                .unwrap();
            assert_eq!(wait_for(&mut peer, &first).await["state"], "succeeded");
            timeout(
                Duration::from_secs(3),
                state.wait_for(|s| {
                    s.pools
                        .iter()
                        .any(|p| p.name == "d" && p.state == "running")
                }),
            )
            .await
            .unwrap()
            .unwrap();
        });
        timeout(Duration::from_secs(10), trial).await.unwrap();
    }
}
