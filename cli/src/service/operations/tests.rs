use std::time::UNIX_EPOCH;

use super::*;

const RUN: &str = "0123456789abcdef";

fn origin() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "test".to_string(),
        version: "1".to_string(),
    }
}

fn start(operations: &mut Operations) -> String {
    operations.start("core.stop", origin(), None, UNIX_EPOCH)
}

fn finish(operations: &mut Operations, id: &str) -> Option<Operation> {
    let outcome = Outcome {
        error: None,
        state: OperationState::Succeeded,
        result: None,
        cancelled_by: None,
        state_revision: 7,
    };
    operations.finish(id, outcome, UNIX_EPOCH)
}

#[test]
fn an_id_names_its_run() {
    let mut operations = Operations::new(RUN);
    let id = start(&mut operations);
    assert_eq!(id, format!("{RUN}-1"));
    assert_eq!(operations.find(&id).unwrap().state, OperationState::Running);
    assert_eq!(
        operations.find("fedcba9876543210-1"),
        Err(ReasonCode::EarlierRun)
    );
    for unknown in [
        "",
        "1",
        "x-1",
        "fedcba9876543210-",
        "fedcba9876543210-x",
        &format!("{RUN}-2"),
        &format!("{RUN}-01"),
        &format!("{RUN}-+1"),
    ] {
        assert_eq!(
            operations.find(unknown),
            Err(ReasonCode::UnknownOperation),
            "{unknown}"
        );
    }
}

#[test]
fn a_finished_operation_says_when_and_at_which_revision() {
    let mut operations = Operations::new(RUN);
    let id = start(&mut operations);
    let finished = finish(&mut operations, &id).unwrap();
    assert_eq!(finished.state_revision, Some(7));
    assert!(finished.finished_at.is_some());
    assert_eq!(operations.running(), Vec::new());
    assert_eq!(operations.listed(), vec![finished]);
    assert_eq!(finish(&mut operations, &id), None);
}

#[test]
fn the_last_100_finished_operations_are_kept() {
    assert_eq!(KEPT_FINISHED, 100);
    let mut operations = Operations::new(RUN);
    let running = start(&mut operations);
    let ids: Vec<String> = (0..101)
        .map(|_| {
            let id = start(&mut operations);
            finish(&mut operations, &id).unwrap();
            id
        })
        .collect();
    assert_eq!(operations.find(&ids[0]), Err(ReasonCode::UnknownOperation));
    assert!(operations.find(&ids[1]).is_ok());
    assert!(operations.find(&running).is_ok());
    let listed = operations.listed();
    assert_eq!(listed.len(), 101);
    assert_eq!(listed[0].id, running);
    assert_eq!(listed[1].id, ids[1]);
}

#[test]
fn a_request_key_returns_its_operation_and_only_for_the_same_request() {
    let mut operations = Operations::new(RUN);
    assert_eq!(operations.repeated("k", "core.stop", "a"), Ok(None));
    let id = start(&mut operations);
    operations.remember("k".to_string(), "core.stop", "a".to_string(), id.clone());
    let repeated = operations.repeated("k", "core.stop", "a").unwrap();
    assert_eq!(repeated.map(|operation| operation.id), Some(id));
    assert_eq!(
        operations.repeated("k", "core.stop", "b"),
        Err(ReasonCode::RequestKeyReused)
    );
    assert_eq!(
        operations.repeated("k", "runners.stop", "a"),
        Err(ReasonCode::RequestKeyReused)
    );
}

#[test]
fn the_last_10000_request_keys_are_kept_also_after_their_operation() {
    assert_eq!(KEPT_KEYS, 10_000);
    let mut operations = Operations::new(RUN);
    for number in 0..10_001 {
        let id = start(&mut operations);
        finish(&mut operations, &id).unwrap();
        operations.remember(number.to_string(), "core.stop", String::new(), id);
    }
    // the oldest key is forgotten, and a request with it counts as a new one
    assert_eq!(operations.repeated("0", "core.stop", ""), Ok(None));
    // a kept key of a forgotten operation: not found, and still a conflict for
    // another request
    assert_eq!(
        operations.repeated("1", "core.stop", ""),
        Err(ReasonCode::UnknownOperation)
    );
    assert_eq!(
        operations.repeated("1", "core.stop", "other"),
        Err(ReasonCode::RequestKeyReused)
    );
    assert!(
        operations
            .repeated("10000", "core.stop", "")
            .unwrap()
            .is_some()
    );
}

#[test]
fn request_comparisons_bound_the_combined_text_and_check_the_entire_suffix() {
    let mut operations = Operations::new(RUN);
    let id = start(&mut operations);
    let prefix = format!("{}:{}", "é".repeat(180), "a".repeat(75));
    assert!(matches!(
        operations.comparison(&prefix),
        Comparison::Text(_)
    ));
    let long = format!("{prefix}b");
    operations.remember("key".into(), "config.apply", long.clone(), id.clone());
    assert!(matches!(
        operations.keys["key"].params,
        Comparison::Digest(..)
    ));
    assert_eq!(
        operations
            .repeated("key", "config.apply", &long)
            .unwrap()
            .unwrap()
            .id,
        id
    );
    assert_eq!(
        operations.repeated("key", "config.apply", &format!("{prefix}c")),
        Err(ReasonCode::RequestKeyReused)
    );
}
