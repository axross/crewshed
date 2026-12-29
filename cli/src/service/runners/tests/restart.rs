use super::*;
use crate::image::check::ImageCheck;

#[tokio::test(start_paused = true)]
async fn a_restart_preview_overlaps_missed_reads_and_skips_new_pools() {
    use crate::token_store::{REREAD_PAUSE, REREADS};
    use std::fmt::Write;

    const CLI_READ_BUDGET: Duration = Duration::from_millis(1300);
    let mut case = Case::new();
    case.reread_pause = REREAD_PAUSE;
    let mut current = TWO_POOLS.to_string();
    let mut added = String::new();
    let mut lost = Vec::new();
    for i in 0..7 {
        let name = format!("p{i}");
        case.store
            .set(&TokenKey::of("o", &name), &Secret::new("planted".into()))
            .unwrap();
        writeln!(
            current,
            "[[pool]]\nname = \"{name}\"\nrepository = \"o/{name}\"\nrunners = 1"
        )
        .unwrap();
        writeln!(
            added,
            "[[pool]]\nname = \"new{i}\"\nrepository = \"o/new{i}\"\nrunners = 1"
        )
        .unwrap();
        lost.push(json!({"pool":name,"slot":1}));
    }
    case.folder.write("config.toml", &current);
    case.serve(&NoMonitor, async |shared, mut peer| {
        let start = peer.ask("runners.start", json!({})).await;
        assert_eq!(wait_for(&mut peer, &start).await["state"], "succeeded");
        let mut state = shared.state.clone();
        let revision = state
            .wait_for(|s| s.runners.up == 8)
            .await
            .unwrap()
            .state_revision;
        let candidate = current.replace("o/p", "o/missing") + &added;
        case.folder.write("config.toml", &candidate);
        let preview = timeout(
            CLI_READ_BUDGET,
            peer.ask(
                "runners.restart",
                json!({"preview":true, "mode":"after_jobs"}),
            ),
        )
        .await
        .unwrap();
        assert_eq!(
            preview["result"]["preview"]["runners"],
            json!(lost),
            "{preview}"
        );
        assert_eq!(state.borrow().state_revision, revision);
        assert_eq!(case.backend.running_containers().len(), 8);
        let reads = |name: &str| case.store.memory.reads_of(&TokenKey::of("o", name));
        for i in 0..7 {
            assert_eq!(reads(&format!("missing{i}")), REREADS + 1);
            assert_eq!(reads(&format!("new{i}")), 0);
        }
    })
    .await;
}

#[tokio::test]
async fn a_lost_image_or_token_since_preview_requires_new_confirmation() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let original = case.backend.running_containers();
        let before = peer.ask("runners.restart", json!({"preview":true})).await;
        let preview = &before["result"]["preview"];
        assert_eq!(preview["runners"], json!([]));
        assert_eq!(preview["running_jobs"], json!([{"pool":"d","slot":1}]));
        let request = json!({"accept":{"loss":preview}});
        let revision = shared.state.borrow().state_revision;
        let candidate = "actions-runner:replacement";
        case.folder.write(
            "config.toml",
            &TWO_POOLS.replace("actions-runner:local", candidate),
        );
        for image in [
            ImageCheck::Missing,
            ImageCheck::Unavailable("no answer".into()),
        ] {
            case.backend
                .state
                .borrow_mut()
                .image_answers
                .push_back(image);
            let refused = peer.ask("runners.restart", request.clone()).await;
            assert_eq!(reason(&refused), "loss_not_accepted");
            assert_eq!(
                case.backend
                    .state
                    .borrow()
                    .image_checks
                    .last()
                    .map(String::as_str),
                Some(candidate)
            );
            assert_eq!(
                refused["error"]["data"]["preview"]["runners"],
                preview["running_jobs"]
            );
        }
        case.store.remove(&TokenKey::of("o", "d")).unwrap();
        let refused = peer.ask("runners.restart", request).await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        assert_eq!(
            refused["error"]["data"]["preview"]["runners"],
            preview["running_jobs"]
        );
        assert_eq!(case.backend.running_containers(), original);
        assert_eq!(case.registrar.seen.borrow().len(), 1);
        assert_eq!(shared.state.borrow().state_revision, revision);
    })
    .await;
}

#[tokio::test]
async fn the_restart_counts_only_the_slots_of_the_unreadable_target_as_lost() {
    let case = Case::new();
    let key = TokenKey::of("o", "r");
    case.store
        .set(&key, &Secret::new("planted".into()))
        .unwrap();
    case.serve(&NoMonitor, async |shared, mut peer| {
        let start = peer.ask("runners.start", json!({})).await;
        assert_eq!(wait_for(&mut peer, &start).await["state"], "succeeded");
        shared
            .state
            .clone()
            .wait_for(|s| s.runners.up == 3)
            .await
            .unwrap();
        case.store.remove(&key).unwrap();
        let refused = peer
            .ask("runners.restart", json!({"mode":"after_jobs"}))
            .await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        assert_eq!(
            refused["error"]["data"]["preview"]["runners"],
            json!([{"pool":"r","slot":1},{"pool":"r","slot":2}])
        );
        assert!(!refused.to_string().contains("private store failure"));
        assert_eq!(case.backend.running_containers().len(), 3);
    })
    .await;
}

#[tokio::test]
async fn removing_a_token_during_the_check_invalidates_its_read_without_blocking_status() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let mut other = Peer::connect(&shared, 64 * 1024);
        other.hello().await;
        let reads = case.store.memory.reads_of(&TokenKey::of("o", "d"));
        let (entered, release) = case.store.hold(reads + 1);
        peer.send("runners.restart", json!({"mode":"after_jobs"}))
            .await;
        timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        let status = other.ask("core.status", json!({})).await;
        assert_eq!(status["result"]["runners"]["running"], true);
        let removed = other
            .ask("tokens.remove", json!({"repository":"o/d","accept":"any"}))
            .await;
        assert!(removed.get("result").is_some(), "{removed}");
        let refused = timeout(Duration::from_secs(2), peer.read()).await.unwrap();
        assert_eq!(reason(&refused), "loss_not_accepted");
        assert_eq!(
            refused["error"]["data"]["preview"]["runners"],
            json!([{"pool":"d","slot":1}])
        );
        release.send(()).unwrap();
        assert_eq!(shared.state.borrow().runners.up, 1);
    })
    .await;
}

#[tokio::test]
async fn a_drain_holds_idle_slots_until_cancellation_then_registers_them_again() {
    let case = Case::new();
    case.folder.write(
        "config.toml",
        &TWO_POOLS.replace("runners = 1", "runners = 2"),
    );
    case.backend.state.borrow_mut().hold_runs_by_name = true;
    case.serve(&NoMonitor, async |shared, mut peer| {
        let start = peer.ask("runners.start", json!({})).await;
        assert_eq!(wait_for(&mut peer, &start).await["state"], "succeeded");
        let mut state = shared.state.clone();
        state.wait_for(|s| s.runners.up == 2).await.unwrap();
        let names = case.backend.running_containers();
        case.backend
            .state
            .borrow_mut()
            .marks
            .get_mut(&names[0])
            .unwrap()
            .job_started = false;
        let wait = peer
            .ask("runners.restart", json!({"mode":"after_jobs"}))
            .await;
        let id = &wait["result"]["operation"]["id"];
        assert!(id.is_string(), "{wait}");
        state
            .wait_for(|s| s.runners.up == 1 && s.activity.word == "waiting")
            .await
            .unwrap();
        assert_eq!(case.backend.running_containers(), names[1..]);
        assert!(
            state
                .borrow()
                .pools
                .iter()
                .flat_map(|pool| &pool.runners)
                .any(|runner| runner.reason.as_deref() == Some("waiting for jobs to finish"))
        );
        assert_eq!(case.registrar.seen.borrow().len(), 2);
        let cancelled = peer.ask("operations.cancel", json!({"operation":id})).await;
        assert!(cancelled.get("result").is_some(), "{cancelled}");
        assert_eq!(wait_for(&mut peer, &wait).await["state"], "cancelled");
        state
            .wait_for(|s| s.runners.up == 2 && s.activity.word == "none")
            .await
            .unwrap();
        assert_eq!(case.registrar.seen.borrow().len(), 3);
        assert!(case.backend.running_containers().contains(&names[1]));
    })
    .await;
}
