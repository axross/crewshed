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

use marshal_cli::agent::CallError;
use marshal_cli::agent::machine::Launch;
use marshal_cli::image::check::ImageCheck;
use marshal_cli::macos::network::NetworkReading;
use marshal_cli::runtime::fake::{Call, FakeContainer};
use marshal_cli::windows_host::network::{Kind, primary};
use serde_json::Value;
use support::agent::{ONE_POOL, ONE_POOL_TOML, Rig, TOKEN, TWO_POOLS};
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
