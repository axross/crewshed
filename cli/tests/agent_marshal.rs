//! the resident agent while Marshal runs, on fake seams behind its real channel: what
//! it refuses, what goes on, and what starts again once Marshal has ended. Marshal's
//! names are built from parts in the test support, so a bulk rename cannot change them
//! with the code.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod support;

use std::cell::RefCell;
use std::net::Ipv4Addr;
use std::rc::Rc;
use std::time::Duration;

use crewshed_core::agent::CallError;
use crewshed_core::agent::machine::Launch;
use crewshed_core::image::check::ImageCheck;
use crewshed_core::instance::lifecycle::StopTimes;
use crewshed_core::macos::network::NetworkReading;
use crewshed_core::runtime::backend::BackendError;
use crewshed_core::runtime::fake::{Call, FakeContainer};
use crewshed_core::windows_host::network::{Kind, primary};
use serde_json::{Value, json};
use support::agent::{Conn, ONE_POOL, ONE_POOL_TOML, Rig, TOKEN, TWO_POOLS};
use support::marshal;
use tokio::sync::Notify;

/// the reason code, built from parts like Marshal's name.
const CODE: &str = concat!("mar", "shal_running");

const LEFTOVER: &str = "r-1-20240101000000000";

fn rig() -> Rig {
    let rig = Rig::new(ONE_POOL);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    rig
}

fn runs(rig: &Rig, pool: &str) -> usize {
    let prefix = format!("{pool}-");
    rig.backend
        .calls()
        .iter()
        .filter(|call| matches!(call, Call::RunContainer(spec) if spec.name.starts_with(&prefix)))
        .count()
}

/// whether anything was listed, removed, prepared or started.
fn touched(rig: &Rig) -> bool {
    rig.backend.calls().iter().any(|call| {
        matches!(
            call,
            Call::ListPoolContainers(_)
                | Call::RemoveContainers(_)
                | Call::PrepareVolumes { .. }
                | Call::RunContainer(_)
        )
    })
}

fn leave_container(rig: &Rig) {
    rig.backend
        .state
        .borrow_mut()
        .containers
        .push(FakeContainer {
            name: LEFTOVER.to_string(),
            diagnostic: false,
        });
}

fn logged(rig: &Rig, text: &str) -> bool {
    rig.log.lines().iter().any(|line| line.contains(text))
}

/// how many warnings hold `text`.
fn warned(rig: &Rig, text: &str) -> usize {
    rig.log
        .lines()
        .iter()
        .filter(|line| line.starts_with("WARN: ") && line.contains(text))
        .count()
}

#[tokio::test(flavor = "current_thread")]
async fn a_start_is_refused_while_marshal_runs_and_succeeds_once_it_has_ended() {
    let rig = rig();
    leave_container(&rig);
    let running = marshal::run(rig.root.path());
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        let refusal = marshal::held(marshal::START_AGAIN);
        let reason = conn.until_state("stopped").await.agent.reason.unwrap();
        assert_eq!(
            (reason.code.as_str(), reason.message.as_str()),
            (CODE, refusal.as_str())
        );
        let answer = conn.ok("start_all").await;
        assert_eq!(answer["state"], "stopped");
        assert_eq!(answer["reason"]["message"], refusal.as_str());
        assert!(!touched(rig), "{:?}", rig.backend.calls());
        assert!(logged(rig, &format!("The agent is stopped: {refusal}.")));

        drop(running);
        conn.ok("start_all").await;
        conn.until_runner_runs().await;
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn a_start_whose_lock_cannot_be_looked_at_is_refused_with_the_cause() {
    let rig = rig();
    std::fs::create_dir(rig.root.path().join(marshal::LOCK_FILE)).unwrap();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        let reason = conn.until_state("stopped").await.agent.reason.unwrap();
        assert_eq!(reason.code, CODE);
        assert_eq!(
            reason.message,
            marshal::unreadable(rig.root.path(), marshal::START_AGAIN)
        );
        assert!(!touched(rig), "{:?}", rig.backend.calls());
        conn.ok("quit").await;
    })
    .await;
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn a_start_with_no_lock_runs_and_creates_none() {
    let rig = rig();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
    assert!(!rig.root.path().join(marshal::LOCK_FILE).exists());
}

#[tokio::test(flavor = "current_thread")]
async fn an_unusable_image_while_marshal_runs_reports_marshal() {
    let rig = rig();
    let gate = Rc::new(Notify::new());
    {
        let mut state = rig.backend.state.borrow_mut();
        state.image_gate = Some(Rc::clone(&gate));
        state.image_answers.push_back(ImageCheck::Missing);
    }
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.eventually("the image check", || {
            !rig.backend.state.borrow().image_checks.is_empty()
        })
        .await;
        let _running = marshal::run(rig.root.path());
        gate.notify_one();
        let reason = conn.until_state("stopped").await.agent.reason.unwrap();
        assert_eq!(reason.code, CODE);
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn marshal_starting_during_the_wait_for_docker_refuses_before_anything_is_removed() {
    let rig = rig();
    leave_container(&rig);
    let gate = Rc::new(Notify::new());
    rig.backend.state.borrow_mut().available_gate = Some(Rc::clone(&gate));
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.eventually("the wait for Docker", || {
            rig.backend.calls().contains(&Call::WaitUntilAvailable)
        })
        .await;
        let _running = marshal::run(rig.root.path());
        gate.notify_one();
        let snapshot = conn.until_state("stopped").await;
        assert_eq!(snapshot.agent.reason.unwrap().code, CODE);
        assert_eq!(rig.backend.state.borrow().containers.len(), 1);
        assert!(!rig.backend.calls().iter().any(|call| matches!(
            call,
            Call::RemoveContainers(_) | Call::PrepareVolumes { .. } | Call::RunContainer(_)
        )));
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_core_restart_while_marshal_runs_is_refused() {
    let rig = rig();
    let held: Rc<RefCell<Option<marshal::Running>>> = Rc::default();
    {
        // the first job's start brings Marshal up and breaks the core
        let held = Rc::clone(&held);
        let root = rig.root.path().to_path_buf();
        rig.backend.state.borrow_mut().on_run = Some(Box::new(move || {
            *held.borrow_mut() = Some(marshal::run(&root));
            panic!("the core broke");
        }));
    }
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        let reason = conn.until_state("stopped").await.agent.reason.unwrap();
        assert_eq!(reason.code, CODE);
        assert_eq!(reason.message, marshal::held(marshal::START_AGAIN));
        assert_eq!(runs(rig, "r"), 1);
        conn.ok("quit").await;
    })
    .await;
}

fn network(kind: Kind, index: u32, router: u8) -> NetworkReading {
    NetworkReading::Primary(primary(
        kind,
        index,
        Some(Ipv4Addr::new(192, 0, 2, router)),
        Some([2, 0, 0, 0, 0, router]),
    ))
}

#[tokio::test(flavor = "current_thread")]
async fn an_automatic_resume_while_marshal_runs_leaves_the_runners_stopped() {
    let rig = Rig::new("");
    rig.remove("config.json");
    rig.write_toml(&format!(
        "{ONE_POOL_TOML}\n[lifecycle]\nresume_after_stop = true\n"
    ));
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    rig.signals.set_network(network(Kind::WiFi, 12, 1));
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        rig.mark_running();
        rig.signals.sleep();
        rig.signals.set_network(network(Kind::Ethernet, 3, 2));
        conn.until_state("stopped").await;
        let started = runs(rig, "r");
        let _running = marshal::run(rig.root.path());
        rig.signals.set_network(network(Kind::WiFi, 12, 1));
        conn.until("the refused resume", |snapshot| {
            snapshot
                .agent
                .reason
                .as_ref()
                .is_some_and(|reason| reason.code == CODE)
        })
        .await;
        assert_eq!(conn.status().await.agent.state, "stopped");
        assert_eq!(runs(rig, "r"), started);
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_build_is_refused_before_it_starts_while_marshal_runs() {
    let rig = rig();
    let running = marshal::run(rig.root.path());
    let rig = &rig;
    rig.drive(Launch::Stopped, |conn| async move {
        let refusal = marshal::held(marshal::BUILD_AGAIN);
        let Err(CallError::Agent(error)) = conn.call("build", Value::Null).await else {
            panic!("the build was not refused");
        };
        assert_eq!(
            (error.code.as_str(), error.message.as_str()),
            ("refused", refusal.as_str())
        );
        assert!(rig.builder.images.borrow().is_empty());
        assert!(logged(rig, &format!("The build was refused: {refusal}.")));
        let snapshot = conn.status().await;
        assert_eq!(snapshot.agent.state, "stopped");
        assert!(snapshot.agent.build.is_none());

        drop(running);
        conn.ok("build").await;
        conn.eventually("the build", || !rig.builder.images.borrow().is_empty())
            .await;
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_change_that_adds_runners_is_refused_whole_while_marshal_runs() {
    let rig = rig();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        rig.mark_running();
        let file = rig.root.path().join("config.toml");
        let before = std::fs::read(&file).unwrap();
        let _running = marshal::run(rig.root.path());
        let refusal = marshal::held(marshal::CHANGE_AGAIN);

        for check in [true, false] {
            let Err(CallError::Agent(error)) = conn.edit_first_pool_runners(check).await else {
                panic!("the change was not refused, check {check}");
            };
            assert_eq!(
                (error.code.as_str(), error.message.as_str()),
                ("refused", refusal.as_str())
            );
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);
        let snapshot = conn.status().await;
        assert_eq!(snapshot.agent.state, "running");
        assert_eq!(snapshot.runners_wanted, 1);
        assert_eq!(runs(rig, "r"), 1);
        assert!(logged(
            rig,
            &format!("The configuration change was refused: {refusal}.")
        ));
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_held_pool_waits_for_the_engine_and_stays_held_until_its_containers_are_listed() {
    let rig = Rig::new(TWO_POOLS);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        let running = marshal::run(rig.root.path());
        conn.set_token("o/d", TOKEN).await.unwrap();
        conn.eventually("the refused pool", || logged(rig, "gets no slots: "))
            .await;
        let listed = Call::ListPoolContainers("d".to_string());
        let count = |call: &Call| {
            rig.backend
                .calls()
                .iter()
                .filter(|made| *made == call)
                .count()
        };
        let gate = Rc::new(Notify::new());
        rig.backend.state.borrow_mut().available_gate = Some(Rc::clone(&gate));
        let (waits, listings) = (count(&Call::WaitUntilAvailable), count(&listed));
        drop(running);
        conn.eventually("the wait for the engine", || {
            count(&Call::WaitUntilAvailable) > waits
        })
        .await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            count(&listed),
            listings,
            "listed before the engine answered"
        );

        // an edit is applied while the engine is away
        rig.mark_running();
        edit(&conn, &set("pool[0].runners", json!(2)), false)
            .await
            .unwrap();
        conn.eventually("the second runner", || runs(rig, "r") == 2)
            .await;

        let running = marshal::run(rig.root.path());
        gate.notify_one();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            count(&listed),
            listings,
            "listed although Marshal started meanwhile"
        );

        rig.backend.state.borrow_mut().list_error = Some(BackendError::new("no listing"));
        let listings = count(&listed);
        drop(running);
        conn.eventually("the listing failing again and again", || {
            gate.notify_one();
            count(&listed) >= listings + 3
        })
        .await;
        assert_eq!(warned(rig, "gets no slots: no listing"), 1);
        conn.until("the failed pool", |snapshot| {
            snapshot.pools[1].reason.as_deref() == Some("no listing")
        })
        .await;
        rig.backend.state.borrow_mut().list_error = None;
        conn.eventually("the pool starting", || {
            gate.notify_one();
            runs(rig, "d") == 1
        })
        .await;
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_held_pool_refused_again_and_again_for_marshal_is_warned_of_once() {
    let rig = Rig::new(TWO_POOLS);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        let running = Rc::new(RefCell::new(Some(marshal::run(rig.root.path()))));
        conn.set_token("o/d", TOKEN).await.unwrap();
        let refusal = marshal::held(marshal::BY_ITSELF);
        let warning = format!("gets no slots: {refusal}");
        conn.eventually("the refused pool", || logged(rig, &warning))
            .await;
        {
            let running = Rc::clone(&running);
            let root = rig.root.path().to_path_buf();
            rig.backend.state.borrow_mut().on_list = Some(Box::new(move |pool| {
                if pool == "d" && running.borrow().is_none() {
                    *running.borrow_mut() = Some(marshal::run(&root));
                }
            }));
        }
        let listed = || {
            rig.backend
                .calls()
                .iter()
                .filter(|call| **call == Call::ListPoolContainers("d".to_string()))
                .count()
        };
        let listings = listed();
        // Marshal ends between the looks and is back at each listing
        conn.eventually("the pool refused again and again", || {
            running.borrow_mut().take();
            listed() >= listings + 3
        })
        .await;
        assert_eq!(warned(rig, &warning), 1);
        conn.until("the refused pool shown", |snapshot| {
            snapshot.pools[1].reason.as_deref() == Some(refusal.as_str())
        })
        .await;
        assert_eq!(runs(rig, "d"), 0);
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn lowering_runners_is_refused_while_a_restarted_core_prepares_its_pools() {
    let rig = rig();
    rig.write_toml(SEVERAL_RUNNERS);
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until("the first pool", |snapshot| snapshot.runners_up == 2)
            .await;
        rig.mark_running();
        let file = rig.root.path().join("config.toml");
        let before = std::fs::read(&file).unwrap();
        // long enough to shut the engine before the core starts again
        rig.clock.pause.set(Duration::from_millis(500));
        let mut broken = false;
        rig.backend.state.borrow_mut().on_run = Some(Box::new(move || {
            assert!(std::mem::replace(&mut broken, true), "the core broke");
        }));
        rig.end_jobs().await;
        conn.eventually("the failed core", || {
            logged(rig, "Restarting the runtime core in")
        })
        .await;
        let gate = Rc::new(Notify::new());
        rig.backend.state.borrow_mut().available_gate = Some(Rc::clone(&gate));
        let waits = || {
            rig.backend
                .calls()
                .iter()
                .filter(|call| **call == Call::WaitUntilAvailable)
                .count()
        };
        let waited = waits();
        conn.eventually("the preparation of the restarted core", || waits() > waited)
            .await;

        let _running = marshal::run(rig.root.path());
        let lowered = set("pool[0].runners", json!(1));
        for check in [true, false] {
            let what = format!("a pool being prepared, check {check}");
            assert_refused_for_marshal(edit(&conn, &lowered, check).await, &what);
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);
        gate.notify_one();
        conn.ok("quit").await;
    })
    .await;
}

/// calls `config_edit` with one edit at the file's current revision.
async fn edit(conn: &Conn, edit: &Value, check: bool) -> Result<Value, CallError> {
    let revision = conn.config_revision().await;
    conn.call(
        "config_edit",
        json!({"revision": revision, "check": check, "edits": [edit]}),
    )
    .await
}

fn set(path: &str, value: Value) -> Value {
    json!({"op": "set", "path": path, "value": value})
}

fn assert_refused_for_marshal(answer: Result<Value, CallError>, what: &str) {
    let Err(CallError::Agent(error)) = answer else {
        panic!("not refused: {what}");
    };
    let refusal = marshal::held(marshal::CHANGE_AGAIN);
    assert_eq!(
        (error.code.as_str(), error.message.as_str()),
        ("refused", refusal.as_str()),
        "{what}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_change_that_adds_or_restarts_a_pool_is_refused_whole_while_marshal_runs() {
    let rig = rig();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        rig.mark_running();
        let file = rig.root.path().join("config.toml");
        let before = std::fs::read(&file).unwrap();
        let _running = marshal::run(rig.root.path());
        let added = json!({"op": "add_entry", "array": "pool",
            "values": {"name": "n", "repository": "o/n", "runners": 1}});
        for change in [added, set("pool[0].labels", json!(["big"]))] {
            for check in [true, false] {
                let what = format!("{change}, check {check}");
                assert_refused_for_marshal(edit(&conn, &change, check).await, &what);
            }
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(runs(rig, "r"), 1);
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn marshal_starting_during_the_image_check_of_a_change_refuses_it() {
    let rig = rig();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        rig.mark_running();
        let file = rig.root.path().join("config.toml");
        let before = std::fs::read(&file).unwrap();
        let gate = Rc::new(Notify::new());
        rig.backend.state.borrow_mut().image_gate = Some(Rc::clone(&gate));
        let held = RefCell::new(None);
        let change = set("image_name", json!("other:1"));
        let (answer, ()) = tokio::join!(edit(&conn, &change, false), async {
            conn.eventually("the image check of the change", || {
                let checked = &rig.backend.state.borrow().image_checks;
                checked.iter().any(|image| image == "other:1")
            })
            .await;
            *held.borrow_mut() = Some(marshal::run(rig.root.path()));
            gate.notify_one();
        });
        assert_refused_for_marshal(answer, "a new image");
        assert_eq!(std::fs::read(&file).unwrap(), before);
        conn.ok("quit").await;
    })
    .await;
}

/// two pools with runners to spare, so that lowering one keeps the pool.
const SEVERAL_RUNNERS: &str = r#"schema_version = 1
routing_label = "axpc"
image_name = "actions-runner:local"

[[pool]]
name = "r"
repository = "o/r"
runners = 2

[[pool]]
name = "d"
repository = "o/d"
runners = 3
"#;

#[tokio::test(flavor = "current_thread")]
async fn lowering_runners_is_refused_only_where_it_would_start_a_pool() {
    let rig = rig();
    rig.write_toml(SEVERAL_RUNNERS);
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until("the first pool", |snapshot| snapshot.runners_up == 2)
            .await;
        rig.mark_running();
        let file = rig.root.path().join("config.toml");

        // a pool that waits for its token goes on waiting, so nothing would start
        let running = marshal::run(rig.root.path());
        edit(&conn, &set("pool[1].runners", json!(2)), false)
            .await
            .unwrap();
        conn.until("the apply done", |snapshot| {
            snapshot
                .configuration
                .last_apply
                .as_ref()
                .is_some_and(|apply| apply.outcome == "applied")
        })
        .await;
        drop(running);

        // the pool's preparation fails, so it runs nothing and waits for nothing
        rig.backend.state.borrow_mut().list_error = Some(BackendError::new("no listing"));
        conn.set_token("o/d", TOKEN).await.unwrap();
        conn.until("the failed pool", |snapshot| {
            snapshot.pools[1].reason.as_deref() == Some("no listing")
        })
        .await;
        rig.backend.state.borrow_mut().list_error = None;

        let _running = marshal::run(rig.root.path());
        let before = std::fs::read(&file).unwrap();
        let lowered = set("pool[1].runners", json!(1));
        for check in [true, false] {
            let what = format!("the failed pool, check {check}");
            assert_refused_for_marshal(edit(&conn, &lowered, check).await, &what);
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);

        edit(&conn, &set("pool[0].runners", json!(1)), false)
            .await
            .unwrap();
        conn.until("one slot left", |snapshot| snapshot.runners_up == 1)
            .await;
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn lowering_the_runners_of_a_deferred_pool_is_refused_while_marshal_runs() {
    let rig = rig();
    rig.write_toml(SEVERAL_RUNNERS);
    rig.times.set(StopTimes {
        exit_deadline: Duration::from_secs(1),
        ..StopTimes::default()
    });
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until("the first pool", |snapshot| snapshot.runners_up == 2)
            .await;
        rig.mark_running();
        rig.backend.state.borrow_mut().stop_hangs = true;
        edit(&conn, &set("pool[0].labels", json!(["big"])), false)
            .await
            .unwrap();
        conn.until("the deferred pool", |snapshot| {
            snapshot.pools[0]
                .reason
                .as_deref()
                .is_some_and(|reason| reason.starts_with("the edit restarts it once"))
        })
        .await;
        conn.until("the apply done", |snapshot| {
            snapshot
                .configuration
                .last_apply
                .as_ref()
                .is_some_and(|apply| apply.outcome == "applied")
        })
        .await;

        let _running = marshal::run(rig.root.path());
        let lowered = set("pool[0].runners", json!(1));
        assert_refused_for_marshal(edit(&conn, &lowered, false).await, "the deferred pool");
        rig.backend.state.borrow_mut().stop_hangs = false;
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn running_pools_go_on_and_stop_while_marshal_runs() {
    let rig = rig();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        let _running = marshal::run(rig.root.path());
        // the job ends, and the slot takes another
        rig.end_jobs().await;
        conn.eventually("a further job", || runs(rig, "r") == 2)
            .await;
        rig.mark_running();
        conn.ok("stop_all").await;
        let snapshot = conn.until_state("stopped").await;
        assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
        conn.ok("quit").await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_pool_let_in_while_marshal_runs_waits_and_starts_by_itself() {
    let rig = Rig::new(TWO_POOLS);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    rig.drive(Launch::Running, |conn| async move {
        conn.until_runner_runs().await;
        let running = marshal::run(rig.root.path());
        conn.set_token("o/d", TOKEN).await.unwrap();
        let refusal = marshal::held(marshal::BY_ITSELF);
        let snapshot = conn
            .until("the refused pool", |snapshot| {
                snapshot
                    .pools
                    .iter()
                    .any(|pool| pool.reason.as_deref() == Some(refusal.as_str()))
            })
            .await;
        assert_eq!(snapshot.agent.state, "running");
        assert!(
            logged(rig, &format!("gets no slots: {refusal}")),
            "{:?}",
            rig.log.lines()
        );
        // several looks pass while Marshal runs
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(runs(rig, "d"), 0);
        assert_eq!(runs(rig, "r"), 1);

        drop(running);
        conn.eventually("the pool starting", || runs(rig, "d") == 1)
            .await;
        rig.mark_running();
        conn.ok("quit").await;
    })
    .await;
    assert!(
        rig.clock
            .fake
            .sleeps()
            .iter()
            .all(|wait| *wait <= Duration::from_secs(60))
    );
}
