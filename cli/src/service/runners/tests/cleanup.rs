use super::*;
use crate::runtime::backend::{BackendError, DiagnosticRecord, ExportOutcome};

fn diagnostic() -> DiagnosticRecord {
    DiagnosticRecord {
        pool: "d".into(),
        directory: "private".into(),
        raw_records: false,
    }
}

#[tokio::test]
async fn a_stop_requires_acceptance_of_newly_held_evidence_even_when_export_fails() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let name = "d-1-20250101000000000";
        let retained = case.backend.retained();
        let running = retained.started(name, &diagnostic());
        let before = peer.ask("runners.stop", json!({"preview":true})).await;
        let preview = &before["result"]["preview"];
        assert_eq!(preview["evidence"], json!([]));
        drop(running);
        let refused = peer
            .ask("runners.stop", json!({"accept":{"loss":preview}}))
            .await;
        assert_eq!(reason(&refused), "loss_not_accepted");
        let loss = &refused["error"]["data"]["preview"];
        assert_eq!(loss["evidence"], json!([{"pool":"d","name":name}]));
        assert!(retained.contains(name));
        assert_eq!(
            peer.ask("core.status", json!({})).await["result"]["held_evidence"],
            1
        );
        case.backend
            .state
            .borrow_mut()
            .export_results
            .push_back(ExportOutcome::Failed);
        let stop = peer
            .ask("runners.stop", json!({"accept":{"loss":loss}}))
            .await;
        assert_eq!(wait_for(&mut peer, &stop).await["state"], "succeeded");
        assert!(!retained.contains(name));
        assert!(case.log.text().contains("Diagnostic gap"));
    })
    .await;
}

async fn stop(peer: &mut Peer) -> Value {
    let reply = peer.ask("runners.stop", json!({"accept":"any"})).await;
    let operation = wait_for(peer, &reply).await;
    assert_eq!(operation["state"], "succeeded", "{operation}");
    operation["result"]["leftovers"].clone()
}

#[tokio::test]
async fn a_leftover_survives_an_unrelated_start_and_a_failed_cleanup_until_removed() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let name = case.backend.state.borrow().running[0].clone();
        let failure = BackendError::new("removal refused");
        case.backend.state.borrow_mut().remove_error = Some(failure.clone());
        let expected = json!([{"kind":"container","name":name}]);
        assert_eq!(stop(&mut peer).await, expected);
        case.backend
            .state
            .borrow_mut()
            .containers
            .push(FakeContainer {
                name: name.clone(),
                diagnostic: false,
            });
        case.backend.state.borrow_mut().remove_error = None;
        case.folder.write(
            "config.toml",
            &TWO_POOLS.replace("name = \"d\"", "name = \"other\""),
        );
        start(&shared, &mut peer).await;
        assert_eq!(stop(&mut peer).await, expected);
        case.folder.write("config.toml", TWO_POOLS);
        case.backend.state.borrow_mut().remove_error = Some(failure);
        start(&shared, &mut peer).await;
        case.backend.state.borrow_mut().remove_error = None;
        assert_eq!(stop(&mut peer).await, expected);
        start(&shared, &mut peer).await;
        assert_eq!(
            shared.state.borrow().removed.as_ref().unwrap().items[0].name,
            name
        );
        assert_eq!(stop(&mut peer).await, json!([]));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_stop_deadline_does_not_restore_an_already_removed_container() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        let ordinary = case.backend.state.borrow().running[0].clone();
        case.backend
            .retained()
            .adopt("d-1-20250101000000000", &diagnostic());
        case.backend.state.borrow_mut().export_gate = Some(Rc::new(tokio::sync::Notify::new()));
        let left = stop(&mut peer).await;
        assert!(
            left.as_array()
                .unwrap()
                .iter()
                .all(|item| item["name"] != ordinary)
        );
        assert!(case.log.text().contains("before the deadline"));
    })
    .await;
}

#[tokio::test]
async fn a_successful_listing_clears_a_leftover_the_operator_already_removed() {
    let case = Case::new();
    case.serve(&NoMonitor, async |shared, mut peer| {
        start(&shared, &mut peer).await;
        case.backend.state.borrow_mut().remove_error = Some(BackendError::new("removal refused"));
        assert_eq!(stop(&mut peer).await.as_array().unwrap().len(), 1);
        case.backend.state.borrow_mut().remove_error = None;
        start(&shared, &mut peer).await;
        assert!(shared.state.borrow().leftovers.is_empty());
        assert!(
            shared
                .state
                .borrow()
                .removed
                .as_ref()
                .unwrap()
                .items
                .is_empty()
        );
    })
    .await;
}
