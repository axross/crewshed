//! the check for a running Marshal under a test root: what a look at its lock finds,
//! and what the foreground core and instance do when it is not free. its names are
//! built from parts in the test support, so a bulk rename cannot change them with the
//! code.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crewshed_core::image::check::ImageCheck;
use crewshed_core::instance::fake::{CoreStep, FakeSource};
use crewshed_core::instance::lifecycle::{Core, CoreFailure, Ending, Instance, StopTimes};
use crewshed_core::instance::marshal::{MarshalState, Remedy};
use crewshed_core::instance::protocol::{Outcome, Request};
use crewshed_core::instance::runtime_core::RuntimeCore;
use crewshed_core::profile::Profile;
use crewshed_core::runtime::backend::{Backend, BackendError};
use crewshed_core::runtime::board::Board;
use crewshed_core::runtime::fake::{
    Call, FakeBackend, FakeClock, FakeContainer, FakeRegistrar, MemoryLog,
};
use crewshed_core::runtime::pool::{pools_from_plan, prepare_admitted};
use crewshed_core::validate::{Plan, validate};
use support::TempDir;
use support::agent::PacedClock;
use support::instance::{Rig, drive};
use support::marshal;
use tokio::sync::{Notify, watch};

const START: u64 = 1_709_618_828_009;

#[test]
fn a_lock_nothing_holds_is_free_and_looking_creates_none() {
    let root = TempDir::new();
    assert_eq!(marshal::lock(root.path()).state(), MarshalState::Free);
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn a_held_lock_is_held_until_its_holder_ends() {
    let root = TempDir::new();
    let lock = marshal::lock(root.path());
    let running = marshal::run(root.path());
    assert_eq!(lock.state(), MarshalState::Held);
    assert_eq!(
        lock.refusal(Remedy::Start).unwrap(),
        marshal::held(marshal::START_AGAIN)
    );
    drop(running);
    assert_eq!(lock.state(), MarshalState::Free);
    // the look kept nothing, so Marshal can take its lock again
    let _running = marshal::run(root.path());
    assert_eq!(lock.state(), MarshalState::Held);
}

#[cfg(windows)]
#[test]
fn a_pipe_whose_name_only_holds_the_locks_name_is_not_the_lock() {
    use interprocess::os::windows::named_pipe::{PipeListenerOptions, PipeMode, pipe_mode};

    let root = TempDir::new();
    let lock = marshal::lock(root.path());
    let name = lock.pipe_name();
    let longer = [
        format!("{name}-1"),
        name.replace(r"\\.\pipe\", r"\\.\pipe\my-"),
    ];
    let _others = longer.map(|other| {
        PipeListenerOptions::new()
            .path(std::ffi::OsStr::new(&other))
            .mode(PipeMode::Bytes)
            .create_duplex::<pipe_mode::Bytes>()
            .unwrap()
    });
    assert_eq!(lock.state(), MarshalState::Free);
    let _running = marshal::run(root.path());
    assert_eq!(lock.state(), MarshalState::Held);
}

/// a look that misses the pipe while others come and go would read a held lock as free.
#[cfg(windows)]
#[test]
fn a_held_pipe_is_never_missed_while_other_pipes_come_and_go() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Instant;

    use interprocess::os::windows::named_pipe::{PipeListenerOptions, PipeMode, pipe_mode};

    const LOOKING: Duration = Duration::from_secs(3);
    const KEPT_AT_ONCE: usize = 16;

    let root = TempDir::new();
    let lock = marshal::lock(root.path());
    let name = lock.pipe_name();
    // ends the threads also when this one panics, which would otherwise wait for them
    let last = Instant::now() + LOOKING * 5;
    let done = AtomicBool::new(false);
    let made = AtomicUsize::new(0);
    let (looks, missed, made_meanwhile) = std::thread::scope(|scope| {
        for side in ["0", "z"] {
            let (name, done, made) = (&name, &done, &made);
            scope.spawn(move || {
                // named to sort on either side of the lock's pipe
                let prefix = name.replace(r"\\.\pipe\", &format!(r"\\.\pipe\{side}-"));
                let mut kept = std::collections::VecDeque::new();
                let mut count = 0_usize;
                while !done.load(Ordering::Relaxed) && Instant::now() < last {
                    count += 1;
                    let other = format!("{prefix}-{count}");
                    let pipe = PipeListenerOptions::new()
                        .path(std::ffi::OsStr::new(&other))
                        .mode(PipeMode::Bytes)
                        .create_duplex::<pipe_mode::Bytes>();
                    if let Ok(pipe) = pipe {
                        made.fetch_add(1, Ordering::Relaxed);
                        kept.push_back(pipe);
                    }
                    if kept.len() > KEPT_AT_ONCE {
                        kept.pop_front();
                    }
                }
            });
        }
        // taken among the others, so that it is not simply the first in the listing
        while made.load(Ordering::Relaxed) < KEPT_AT_ONCE && Instant::now() < last {
            std::thread::yield_now();
        }
        let _running = marshal::run(root.path());
        let before = made.load(Ordering::Relaxed);
        let end = Instant::now() + LOOKING;
        let (mut looks, mut missed) = (0_usize, Vec::new());
        while Instant::now() < end {
            looks += 1;
            let state = lock.state();
            if state != MarshalState::Held {
                missed.push(state);
            }
        }
        done.store(true, Ordering::Relaxed);
        (looks, missed, made.load(Ordering::Relaxed) - before)
    });
    println!("{looks} looks, {made_meanwhile} other pipes made meanwhile");
    assert!(missed.is_empty(), "{missed:?} in {looks} looks");
    assert!(looks > 10 && made_meanwhile > 100, "too little happened");
}

#[cfg(unix)]
#[test]
fn a_lock_that_cannot_be_looked_at_cannot_tell_and_says_why() {
    use std::os::unix::fs::PermissionsExt;

    let root = TempDir::new();
    let path = root.path().join(marshal::LOCK_FILE);
    let lock = marshal::lock(root.path());

    std::fs::create_dir(&path).unwrap();
    assert_eq!(
        lock.refusal(Remedy::Start).unwrap(),
        marshal::unreadable(root.path(), marshal::START_AGAIN)
    );
    std::fs::remove_dir(&path).unwrap();

    // a link is not followed, even to a file that could be locked
    std::fs::write(root.path().join("other"), b"").unwrap();
    std::os::unix::fs::symlink(root.path().join("other"), &path).unwrap();
    assert!(
        matches!(lock.state(), MarshalState::Unknown(_)),
        "a link was followed"
    );
    std::fs::remove_file(&path).unwrap();

    std::fs::write(&path, b"").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    // root reads a file of any mode, so the refusal is asserted only where it happens
    if std::fs::File::open(&path).is_err() {
        assert!(matches!(lock.state(), MarshalState::Unknown(_)));
    } else {
        assert_ne!(
            std::env::var("GITHUB_ACTIONS").as_deref(),
            Ok("true"),
            "CI runs as a user a file's mode refuses"
        );
        println!("skipped: this user reads a file of mode 0000");
    }
}

/// a runtime core on fakes, with Marshal's lock under its own scratch directory.
struct CoreRig {
    scratch: TempDir,
    backend: FakeBackend,
    clock: PacedClock,
    registrar: FakeRegistrar,
    log: MemoryLog,
}

impl CoreRig {
    fn new() -> Self {
        let scratch = TempDir::new();
        scratch.write_token("token", b"ghp_marshaltoken\n");
        let backend = FakeBackend::default();
        backend.state.borrow_mut().hold_runs = true;
        Self {
            scratch,
            backend,
            clock: PacedClock {
                fake: FakeClock::at(START),
                pause: Cell::new(Duration::from_millis(5)),
                real: Cell::new(false),
            },
            registrar: FakeRegistrar::default(),
            log: MemoryLog::default(),
        }
    }

    fn core(&self) -> RuntimeCore<'_, FakeBackend, PacedClock, FakeRegistrar> {
        RuntimeCore::new(
            &self.backend,
            &self.clock,
            &self.registrar,
            &self.log,
            marshal::lock(self.scratch.path()),
        )
    }

    fn plan(&self, pools: &[&str]) -> Plan {
        let entries: Vec<String> = pools
            .iter()
            .map(|pool| {
                format!(
                    r#"{{"owner":"o","repository":"{pool}","name":"{pool}","slots":1,"tokenPath":"C:\\{pool}.token","volumes":[]}}"#
                )
            })
            .collect();
        let config = format!(
            r#"{{"imageName":"actions-runner:local","repositories":[{}]}}"#,
            entries.join(",")
        );
        let mut plan = validate(config.as_bytes(), Profile::Axpc, None)
            .outcome
            .unwrap();
        for entry in &mut plan.entries {
            entry.token_path = Some(
                self.scratch
                    .path()
                    .join("token")
                    .to_str()
                    .unwrap()
                    .to_string(),
            );
        }
        plan
    }

    fn started(&self, pool: &str) -> usize {
        let prefix = format!("{pool}-");
        self.backend
            .calls()
            .iter()
            .filter(
                |call| matches!(call, Call::RunContainer(spec) if spec.name.starts_with(&prefix)),
            )
            .count()
    }

    fn changed_nothing(&self) -> bool {
        !self.backend.calls().iter().any(|call| {
            matches!(
                call,
                Call::RemoveContainers(_)
                    | Call::StopContainers(_)
                    | Call::PrepareVolumes { .. }
                    | Call::RunContainer(_)
            )
        })
    }

    fn warned(&self, text: &str) -> usize {
        self.log
            .lines()
            .iter()
            .filter(|line| line.starts_with("WARN: ") && line.contains(text))
            .count()
    }

    fn count(&self, call: &Call) -> usize {
        self.backend
            .calls()
            .iter()
            .filter(|made| *made == call)
            .count()
    }

    /// Marshal starts as `pool`'s containers are first listed, and runs until it is
    /// taken from what this returns.
    fn marshal_starts_at(&self, pool: &'static str) -> Rc<RefCell<Option<marshal::Running>>> {
        let running: Rc<RefCell<Option<marshal::Running>>> = Rc::default();
        let held = Rc::clone(&running);
        let root = self.scratch.path().to_path_buf();
        let mut once = true;
        self.backend.state.borrow_mut().on_list = Some(Box::new(move |listed| {
            if listed == pool && std::mem::take(&mut once) {
                *held.borrow_mut() = Some(marshal::run(&root));
            }
        }));
        running
    }

    fn logged(&self, text: &str) -> bool {
        self.log.lines().iter().any(|line| line.contains(text))
    }

    fn leave_container(&self, name: &str) {
        self.backend
            .state
            .borrow_mut()
            .containers
            .push(FakeContainer {
                name: name.to_string(),
                diagnostic: false,
            });
    }
}

async fn until(what: &str, ready: impl Fn() -> bool) {
    let waiting = async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), waiting)
        .await
        .unwrap_or_else(|_| panic!("never saw {what}"));
}

#[tokio::test(flavor = "current_thread")]
async fn a_start_is_refused_before_anything_while_marshal_runs() {
    let rig = CoreRig::new();
    rig.leave_container("r-1-20240101000000000");
    let _running = marshal::run(rig.scratch.path());
    let (_stop, receiver) = watch::channel(false);

    let failure = run_to_its_end(&rig, receiver).await;

    assert_eq!(failure.ending, Ending::MarshalRefused);
    assert_eq!(failure.message, marshal::held(marshal::START_AGAIN));
    assert_eq!(rig.backend.calls(), Vec::new());
    assert_eq!(
        rig.backend.state.borrow().image_checks,
        Vec::<String>::new()
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn a_start_whose_lock_cannot_be_looked_at_is_refused_with_the_cause() {
    let rig = CoreRig::new();
    std::fs::create_dir(rig.scratch.path().join(marshal::LOCK_FILE)).unwrap();
    let (_stop, receiver) = watch::channel(false);

    let failure = run_to_its_end(&rig, receiver).await;

    assert_eq!(failure.ending, Ending::MarshalRefused);
    assert_eq!(
        failure.message,
        marshal::unreadable(rig.scratch.path(), marshal::START_AGAIN)
    );
    assert_eq!(rig.backend.calls(), Vec::new());
}

/// the core's run, which must end by itself: a run that was not refused holds its
/// job for good.
async fn run_to_its_end(rig: &CoreRig, stop: watch::Receiver<bool>) -> CoreFailure {
    let core = rig.core();
    let plan = rig.plan(&["r"]);
    tokio::time::timeout(Duration::from_secs(10), core.run(&plan, stop))
        .await
        .expect("the core was not refused")
        .unwrap_err()
}

/// runs the core up to `gate`, lets Marshal start, opens the gate and returns the
/// failure the core ends with.
async fn refused_at(rig: &CoreRig, gate: &Notify, reached: impl Fn() -> bool) -> (Ending, String) {
    let (_stop, receiver) = watch::channel(false);
    let script = async {
        until("the gate", reached).await;
        let running = marshal::run(rig.scratch.path());
        gate.notify_one();
        running
    };
    let (failure, _running) = tokio::join!(run_to_its_end(rig, receiver), script);
    (failure.ending, failure.message)
}

#[tokio::test(flavor = "current_thread")]
async fn marshal_starting_during_the_wait_for_docker_refuses_before_anything_is_removed() {
    let rig = CoreRig::new();
    rig.leave_container("r-1-20240101000000000");
    let gate = Rc::new(Notify::new());
    rig.backend.state.borrow_mut().available_gate = Some(Rc::clone(&gate));

    let (ending, message) = refused_at(&rig, &gate, || {
        rig.backend.calls().contains(&Call::WaitUntilAvailable)
    })
    .await;

    assert_eq!(ending, Ending::MarshalRefused);
    assert_eq!(message, marshal::held(marshal::START_AGAIN));
    assert!(rig.changed_nothing(), "{:?}", rig.backend.calls());
    assert_eq!(rig.backend.state.borrow().containers.len(), 1);
    // the pool shows why too
    assert!(rig.logged(&format!(
        "is not started and gets no slots: {}",
        marshal::held(marshal::START_AGAIN)
    )));
}

#[tokio::test(flavor = "current_thread")]
async fn an_unusable_image_while_marshal_runs_reports_marshal() {
    let rig = CoreRig::new();
    let gate = Rc::new(Notify::new());
    {
        let mut state = rig.backend.state.borrow_mut();
        state.image_gate = Some(Rc::clone(&gate));
        state.image_answers.push_back(ImageCheck::Missing);
    }

    let (ending, message) = refused_at(&rig, &gate, || {
        !rig.backend.state.borrow().image_checks.is_empty()
    })
    .await;

    assert_eq!(ending, Ending::MarshalRefused);
    assert_eq!(message, marshal::held(marshal::START_AGAIN));
}

#[tokio::test(flavor = "current_thread")]
async fn a_pool_refused_while_another_runs_waits_and_starts_by_itself() {
    let rig = CoreRig::new();
    rig.leave_container("beta-1-20240101000000000");
    let running: Rc<RefCell<Option<marshal::Running>>> = Rc::default();
    let started = Cell::new(false);
    {
        // Marshal starts between the two pools' preparations
        let running = Rc::clone(&running);
        let root = rig.scratch.path().to_path_buf();
        let mut once = true;
        rig.backend.state.borrow_mut().on_list = Some(Box::new(move |pool| {
            if pool == "beta" && std::mem::take(&mut once) {
                *running.borrow_mut() = Some(marshal::run(&root));
            }
        }));
    }
    let core = rig.core();
    let plan = rig.plan(&["alpha", "beta"]);
    let (_stop, receiver) = watch::channel(false);
    let waiting = format!(
        "is not started and gets no slots: {}",
        marshal::held(marshal::BY_ITSELF)
    );

    let script = async {
        until("beta refused", || rig.logged(&waiting)).await;
        until("alpha running", || rig.started("alpha") == 1).await;
        // several looks pass while Marshal runs
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(rig.started("beta"), 0);
        assert_eq!(rig.backend.state.borrow().containers.len(), 1);
        running.borrow_mut().take();
        until("beta running", || rig.started("beta") == 1).await;
        assert!(rig.backend.state.borrow().containers.is_empty());
        started.set(true);
    };
    tokio::select! {
        result = core.run(&plan, receiver) => panic!("the core ended: {result:?}"),
        () = script => {}
    }
    assert!(started.get());
    // the pool looked again only within a minute's reach of Marshal ending
    assert!(
        rig.clock
            .fake
            .sleeps()
            .iter()
            .all(|wait| *wait < Duration::from_secs(60))
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_pool_waiting_for_marshal_ends_at_a_stop() {
    let rig = CoreRig::new();
    let running: Rc<RefCell<Option<marshal::Running>>> = Rc::default();
    {
        let running = Rc::clone(&running);
        let root = rig.scratch.path().to_path_buf();
        rig.backend.state.borrow_mut().on_list = Some(Box::new(move |pool| {
            if pool == "beta" && running.borrow().is_none() {
                *running.borrow_mut() = Some(marshal::run(&root));
            }
        }));
    }
    let core = rig.core();
    let plan = rig.plan(&["alpha", "beta"]);
    let (stop, receiver) = watch::channel(false);
    let script = async {
        until("alpha running", || rig.started("alpha") == 1).await;
        stop.send_replace(true);
        // what a stop of the instance does to the containers that still run
        rig.backend
            .remove_containers(&[], Duration::ZERO)
            .await
            .unwrap();
    };
    let both = async { tokio::join!(core.run(&plan, receiver), script) };
    let stopped = tokio::select! {
        (result, ()) = both => result,
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("the stop did not end the core"),
    };
    assert!(stopped.is_ok());
    assert_eq!(rig.started("beta"), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn a_held_pool_waits_for_the_engine_and_stays_held_until_its_containers_are_listed() {
    let rig = CoreRig::new();
    let running = rig.marshal_starts_at("beta");
    let gate = Rc::new(Notify::new());
    let core = rig.core();
    let plan = rig.plan(&["alpha", "beta"]);
    let (_stop, receiver) = watch::channel(false);
    let listed = || rig.count(&Call::ListPoolContainers("beta".to_string()));

    let script = async {
        until("alpha running", || rig.started("alpha") == 1).await;
        rig.backend.state.borrow_mut().available_gate = Some(Rc::clone(&gate));
        let waits = rig.count(&Call::WaitUntilAvailable);
        running.borrow_mut().take();
        until("the wait for the engine", || {
            rig.count(&Call::WaitUntilAvailable) > waits
        })
        .await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(listed(), 1, "listed before the engine answered");

        *running.borrow_mut() = Some(marshal::run(rig.scratch.path()));
        gate.notify_one();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(listed(), 1, "listed although Marshal started meanwhile");

        rig.backend.state.borrow_mut().list_error = Some(BackendError::new("no listing"));
        running.borrow_mut().take();
        until("the listing failing again and again", || {
            gate.notify_one();
            listed() >= 4
        })
        .await;
        assert_eq!(
            rig.warned("is not started and gets no slots: no listing"),
            1
        );
        assert!(shows(&core, "beta", "skipped: no listing"));
        rig.backend.state.borrow_mut().list_error = None;
        until("beta running", || {
            gate.notify_one();
            rig.started("beta") == 1
        })
        .await;
    };
    tokio::select! {
        result = core.run(&plan, receiver) => panic!("the core ended: {result:?}"),
        () = script => {}
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_held_pool_that_waits_for_the_engine_ends_at_a_stop() {
    let rig = CoreRig::new();
    let running = rig.marshal_starts_at("beta");
    let core = rig.core();
    let plan = rig.plan(&["alpha", "beta"]);
    let (stop, receiver) = watch::channel(false);
    let script = async {
        until("alpha running", || rig.started("alpha") == 1).await;
        // a gate nothing opens: the engine never answers
        rig.backend.state.borrow_mut().available_gate = Some(Rc::new(Notify::new()));
        let waits = rig.count(&Call::WaitUntilAvailable);
        running.borrow_mut().take();
        until("the wait for the engine", || {
            rig.count(&Call::WaitUntilAvailable) > waits
        })
        .await;
        stop.send_replace(true);
        rig.backend
            .remove_containers(&[], Duration::ZERO)
            .await
            .unwrap();
    };
    let both = async { tokio::join!(core.run(&plan, receiver), script) };
    let stopped = tokio::select! {
        (result, ()) = both => result,
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("the stop did not end the core"),
    };
    assert!(stopped.is_ok());
    assert_eq!(rig.started("beta"), 0);
}

/// whether `status` shows `pool` in `state`.
fn shows(core: &impl Core, pool: &str, state: &str) -> bool {
    core.report()
        .iter()
        .any(|(_, value)| value.starts_with(pool) && value.contains(state))
}

#[tokio::test(flavor = "current_thread")]
async fn a_pool_refused_again_and_again_for_marshal_is_warned_of_once() {
    let rig = CoreRig::new();
    let running: Rc<RefCell<Option<marshal::Running>>> = Rc::default();
    {
        let running = Rc::clone(&running);
        let root = rig.scratch.path().to_path_buf();
        rig.backend.state.borrow_mut().on_list = Some(Box::new(move |pool| {
            if pool == "beta" && running.borrow().is_none() {
                *running.borrow_mut() = Some(marshal::run(&root));
            }
        }));
    }
    let core = rig.core();
    let plan = rig.plan(&["alpha", "beta"]);
    let (_stop, receiver) = watch::channel(false);
    let refusal = marshal::held(marshal::BY_ITSELF);
    let script = async {
        // Marshal ends between the looks and is back at each listing
        until("beta refused again and again", || {
            running.borrow_mut().take();
            rig.count(&Call::ListPoolContainers("beta".to_string())) >= 4
        })
        .await;
        assert_eq!(rig.warned(&format!("gets no slots: {refusal}")), 1);
        assert!(shows(&core, "beta", &format!("skipped: {refusal}")));
        assert_eq!(rig.started("beta"), 0);
    };
    tokio::select! {
        result = core.run(&plan, receiver) => panic!("the core ended: {result:?}"),
        () = script => {}
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_restart_of_an_instance_reports_marshal_ahead_of_a_missing_image() {
    let rig = CoreRig::new();
    let core = rig.core();
    let plan = rig.plan(&["alpha"]);
    let source = FakeSource::new(plan.clone());
    // the fake's held runs outlast the container steps, so the stop ends by its deadline
    let instance = Instance::new(
        Rig::settings(),
        &rig.backend,
        &rig.clock,
        &core,
        &source,
        &rig.log,
    )
    .with_stop_times(StopTimes {
        exit_deadline: Duration::from_millis(500),
        ..StopTimes::default()
    });
    let rig = &rig;
    drive(
        &instance,
        plan,
        Duration::from_secs(10),
        |control| async move {
            until("alpha running", || rig.started("alpha") == 1).await;
            let _running = marshal::run(rig.scratch.path());
            rig.backend
                .state
                .borrow_mut()
                .image_answers
                .push_back(ImageCheck::Missing);
            let restart = control.ask(Request::Restart).await;
            assert_eq!(restart.outcome, Outcome::Refused);
            let status = control.ask(Request::Status).await;
            let refusal = marshal::held(marshal::START_AGAIN);
            assert_eq!(status.field("reason"), Some(refusal.as_str()));
            control.stop().await;
        },
    )
    .await;
}

/// the leftovers of one pool: two probes Marshal left, two containers of its own and
/// one that holds evidence.
const LEFTOVERS: [&str; 5] = [
    "alpha-cpu-probe-1",
    "alpha-cpu-probe-2",
    "alpha-1-20240101000000000",
    "alpha-2-20240101000000000",
    "alpha-3-20240101000000000",
];

/// prepares `alpha` over `leftovers`, with Marshal starting at the first log line that
/// holds `at`, and returns what was removed, what was stopped and whether the pool was
/// refused for Marshal.
async fn clean(
    leftovers: &[&str],
    unexported: bool,
    at: Option<&str>,
) -> (Vec<String>, Vec<String>, bool) {
    let rig = CoreRig::new();
    {
        let mut state = rig.backend.state.borrow_mut();
        state.unexported = unexported;
        for name in leftovers {
            if name.contains("cpu-probe") {
                state.marshal_probes.push((*name).to_string());
            } else {
                state.containers.push(FakeContainer {
                    name: (*name).to_string(),
                    diagnostic: name.starts_with("alpha-3-"),
                });
            }
        }
    }
    let log = marshal::StartsAt::new(&rig.log, rig.scratch.path(), at);
    let preparation = prepare_admitted(
        &rig.backend,
        pools_from_plan(&rig.plan(&["alpha"])).unwrap(),
        &marshal::lock(rig.scratch.path()),
        &log,
        &Board::default(),
    )
    .await;
    let refused = preparation.is_ok_and(|preparation| !preparation.refused.is_empty());
    let mut removed = Vec::new();
    let mut stopped = Vec::new();
    for call in rig.backend.calls() {
        match call {
            Call::RemoveContainers(names) => removed.extend(names),
            Call::StopContainers(request) => stopped.extend(request.names),
            _ => {}
        }
    }
    (removed, stopped, refused)
}

#[tokio::test(flavor = "current_thread")]
async fn nothing_more_of_a_pools_leftovers_is_touched_once_marshal_starts() {
    let (removed, stopped, refused) = clean(&LEFTOVERS, false, None).await;
    assert_eq!(removed, LEFTOVERS[..4]);
    assert_eq!(stopped, LEFTOVERS[4..]);
    assert!(!refused);

    // Marshal starts as each removal in turn is logged, which still ends
    for (at, name) in LEFTOVERS[..4].iter().enumerate() {
        let line = format!("Removing stale container '{name}'");
        let (removed, stopped, refused) = clean(&LEFTOVERS, false, Some(&line)).await;
        assert_eq!(removed, LEFTOVERS[..=at], "{name}");
        assert!(stopped.is_empty(), "{name}: {stopped:?}");
        assert!(refused, "{name}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn no_further_job_vm_is_deleted_once_marshal_starts() {
    let vms = &LEFTOVERS[2..4];
    let line = format!("Deleting job VM '{}'", vms[0]);
    let (removed, _, refused) = clean(vms, true, Some(&line)).await;
    assert_eq!(removed, vms[..1]);
    assert!(refused);
}

#[tokio::test(flavor = "current_thread")]
async fn a_start_while_marshal_runs_ends_the_instance_before_the_core_runs() {
    let rig = Rig::new();
    rig.core
        .marshal_checks
        .borrow_mut()
        .push_back(Err("refused".to_string()));
    let (ended, ()) = rig.drive(|_control| async {}).await;
    assert_eq!(ended.ending, Ending::MarshalRefused);
    assert_eq!(rig.core.runs.get(), 0);
    assert_eq!(rig.core.prerequisites_checked.get(), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn a_restart_while_marshal_runs_leaves_the_instance_stopped_with_the_refusal() {
    let rig = Rig::new();
    rig.core
        .marshal_checks
        .borrow_mut()
        .extend([Ok(()), Err("the lock is not free".to_string())]);
    let (_, ()) = rig
        .drive(|control| async move {
            let restart = control.ask(Request::Restart).await;
            assert_eq!(restart.outcome, Outcome::Refused);
            let status = control.ask(Request::Status).await;
            assert_eq!(status.field("state"), Some("stopped"));
            assert_eq!(status.field("reason"), Some("the lock is not free"));
            // stopping works whether or not Marshal runs
            assert_eq!(control.stop().await.outcome, Outcome::Ok);
        })
        .await;
    assert_eq!(rig.core.runs.get(), 1);
    assert_eq!(rig.core.prerequisites_checked.get(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn a_resume_reports_marshal_ahead_of_an_unusable_image() {
    let rig = Rig::new();
    // free at the start and before the image check, held when the image is refused
    rig.core.marshal_checks.borrow_mut().extend([
        Ok(()),
        Ok(()),
        Err("the lock is not free".to_string()),
    ]);
    rig.core
        .image_checks
        .borrow_mut()
        .push_back(Err("the image is missing".to_string()));
    let (_, ()) = rig
        .drive(|control| async move {
            control.ask(Request::Restart).await;
            let status = control.ask(Request::Status).await;
            assert_eq!(status.field("reason"), Some("the lock is not free"));
            control.stop().await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_core_restart_refused_for_marshal_stops_the_instance() {
    let rig = Rig::new();
    rig.core
        .push(crewshed_core::instance::fake::FakeCore::failure(
            "the core broke",
        ));
    rig.core
        .push(CoreStep::RefuseMarshal("the lock is not free".to_string()));
    let (_, ()) = rig
        .drive(|control| async move {
            control.wait_for_state("stopped").await;
            let status = control.ask(Request::Status).await;
            assert_eq!(status.field("reason"), Some("the lock is not free"));
            control.stop().await;
        })
        .await;
    assert_eq!(rig.core.runs.get(), 2);
}
