//! `host.check` and `images.list` while the runners are in each of their states.

use super::*;
use crate::runtime::backend::{DiagnosticRecord, JobHost};
use crate::service::testing::stand_in;

/// asks both questions, which must leave the activity, the containers and the
/// configuration as they were.
async fn asked(case: &Case, shared: &Shared, peer: &mut Peer, word: &str) {
    let before = (
        case.backend.running_containers(),
        std::fs::read(case.folder.path().join("config.toml")).unwrap(),
    );
    assert_eq!(shared.state.borrow().activity.word, word);
    let checked = peer.ask("host.check", json!({})).await;
    assert!(checked["result"]["checks"].is_array(), "{word}: {checked}");
    let listed = peer.ask("images.list", json!({})).await;
    assert!(listed["result"]["images"].is_array(), "{word}: {listed}");
    assert_eq!(shared.state.borrow().activity.word, word);
    let after = (
        case.backend.running_containers(),
        std::fs::read(case.folder.path().join("config.toml")).unwrap(),
    );
    assert_eq!(before, after, "{word}");
}

async fn until_word(shared: &Shared, word: &str) {
    let mut state = shared.state.clone();
    state
        .wait_for(|state| state.activity.word == word)
        .await
        .unwrap();
}

#[tokio::test]
async fn checks_answer_while_the_runners_are_stopped_starting_running_and_waiting() {
    let case = Case::new();
    let gate = Rc::new(Notify::new());
    case.backend.state.borrow_mut().available_gate = Some(gate.clone());
    case.serve(&NoMonitor, async |shared, mut peer| {
        asked(&case, &shared, &mut peer, "none").await;
        let reply = peer.ask("runners.start", json!({})).await;
        until_word(&shared, "starting").await;
        asked(&case, &shared, &mut peer, "starting").await;
        case.backend.state.borrow_mut().available_gate = None;
        gate.notify_waiters();
        let started = wait_for(&mut peer, &reply).await;
        assert_eq!(started["state"], "succeeded", "{started}");
        shared
            .state
            .clone()
            .wait_for(|state| state.runners.up == 1)
            .await
            .unwrap();
        until_word(&shared, "none").await;
        asked(&case, &shared, &mut peer, "none").await;
        let stop = peer
            .ask("runners.stop", json!({"mode":"after_jobs","accept":"any"}))
            .await;
        until_word(&shared, "waiting").await;
        asked(&case, &shared, &mut peer, "waiting").await;
        let cancel = json!({"operation": stop["result"]["operation"]["id"]});
        peer.ask("operations.cancel", cancel).await;
    })
    .await;
}

#[tokio::test]
async fn checks_answer_while_a_configuration_is_applied() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let next = TWO_POOLS.replace("runners = 1", "runners = 2");
        let params = replacement(&mut peer, &next).await;
        case.folder.write("hold-apply-before-start", "");
        let apply = peer.ask("config.apply", params).await;
        until_word(&shared, "applying").await;
        while !case.folder.path().join("apply-before-start").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        asked(&case, &shared, &mut peer, "applying").await;
        std::fs::remove_file(case.folder.path().join("hold-apply-before-start")).unwrap();
        let applied = wait_for(&mut peer, &apply).await;
        assert_eq!(applied["state"], "succeeded", "{applied}");
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn checks_answer_while_diagnostics_are_collected() {
    let case = Case::new();
    let gate = Rc::new(Notify::new());
    case.backend.state.borrow_mut().export_gate = Some(gate.clone());
    case.serve(&NoMonitor, async |shared, mut peer| {
        let record = DiagnosticRecord {
            pool: "d".into(),
            directory: "old".into(),
            raw_records: true,
        };
        case.backend.retained().adopt("ended", &record);
        let reply = peer
            .ask("diagnostics.collect", json!({"accept":"any"}))
            .await;
        until_word(&shared, "collecting").await;
        asked(&case, &shared, &mut peer, "collecting").await;
        gate.notify_one();
        wait_for(&mut peer, &reply).await;
    })
    .await;
}

#[tokio::test]
async fn checks_answer_while_runners_stop_for_a_runners_or_a_core_stop() {
    for method in ["runners.stop", "core.stop"] {
        let case = Case::new();
        case.serve(&NoMonitor, async |shared, mut peer| {
            start(&shared, &mut peer).await;
            let entered = Rc::new(Notify::new());
            let (allow, gate) = tokio::sync::watch::channel(false);
            {
                let mut backend = case.backend.state.borrow_mut();
                let host = JobHost {
                    pool: "d".into(),
                    slot: 1,
                };
                backend.job_vms = vec![(host, "d-1-20250101000000000".into())];
                backend.release_gate = Some((entered.clone(), gate));
            }
            peer.ask(method, json!({"accept":"any"})).await;
            timeout(Duration::from_secs(5), entered.notified())
                .await
                .unwrap();
            asked(&case, &shared, &mut peer, "stopping").await;
            allow.send_replace(true);
        })
        .await;
    }
}

#[tokio::test]
async fn a_runner_start_gives_the_state_the_image_it_checked_and_asks_nothing_more() {
    for (answer, presence) in [
        (None, "present"),
        (Some(crate::image::check::ImageCheck::Missing), "missing"),
    ] {
        let case = Case::new();
        case.backend.state.borrow_mut().image_answers.extend(answer);
        case.serve(&NoMonitor, async |shared, mut peer| {
            let reply = peer.ask("runners.start", json!({})).await;
            wait_for(&mut peer, &reply).await;
            let mut state = shared.state.clone();
            let found = state
                .wait_for(|state| !state.images.is_empty())
                .await
                .unwrap();
            // no stand-in Docker is installed, so a check of its own would say unknown
            assert_eq!(found.images.len(), 1);
            assert_eq!(found.images[0].kind, "runner_image");
            assert_eq!(found.images[0].presence, presence);
        })
        .await;
    }
}

#[tokio::test]
async fn a_check_that_began_before_a_runner_start_does_not_replace_what_it_found() {
    let case = Case::new();
    let tools = case.folder.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    stand_in(
        &tools,
        "docker",
        r#"if [ "$1 $2" = "image inspect" ]; then
  : > "$d/asked"
  while [ ! -e "$d/release" ]; do /bin/sleep 0.02; done
  exit 1
fi"#,
    );
    case.serve(&NoMonitor, async |shared, mut peer| {
        let mut early = Peer::connect(&shared, 64 * 1024);
        early.hello().await;
        early.send("images.list", json!({})).await;
        while !tools.join("asked").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        start(&shared, &mut peer).await;
        std::fs::write(tools.join("release"), "").unwrap();
        let older = early.read().await;
        assert_eq!(
            older["result"]["images"][0]["presence"], "missing",
            "{older}"
        );
        assert_eq!(shared.state.borrow().images[0].presence, "present");
    })
    .await;
}
