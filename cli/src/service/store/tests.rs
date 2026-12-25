use std::collections::VecDeque;
use std::sync::Mutex;

use super::*;
use crate::token_store::{MemoryTokenStore, StoreErrorKind};

/// a store that records each call and answers reads as scripted.
#[derive(Default)]
struct Watched {
    held: MemoryTokenStore,
    calls: Mutex<Vec<(&'static str, String)>>,
    /// what the next reads give in place of what is held.
    reads: Mutex<VecDeque<Result<Option<&'static str>, ()>>>,
    /// how a store of an entry fails, after the entry is kept.
    set_fails: Option<StoreError>,
    remove_fails: Option<StoreError>,
}

impl Watched {
    fn called(&self, what: &'static str, key: &TokenKey) {
        self.calls.lock().unwrap().push((what, key.to_string()));
    }

    fn calls(&self) -> Vec<(&'static str, String)> {
        self.calls.lock().unwrap().clone()
    }

    fn scripted(reads: &[Result<Option<&'static str>, ()>]) -> Self {
        Self {
            reads: Mutex::new(reads.iter().cloned().collect()),
            ..Self::default()
        }
    }
}

impl TokenStore for Watched {
    fn get(&self, key: &TokenKey) -> Result<Option<Secret>, StoreError> {
        self.called("get", key);
        match self.reads.lock().unwrap().pop_front() {
            Some(Ok(value)) => Ok(value.map(|value| Secret::new(value.to_string()))),
            Some(Err(())) => Err(StoreError::new("unreadable")),
            None => self.held.get(key),
        }
    }

    fn set(&self, key: &TokenKey, token: &Secret) -> Result<(), StoreError> {
        self.called("set", key);
        assert_eq!(token.expose(), CHECK_VALUE);
        self.held.set(key, token)?;
        self.set_fails.clone().map_or(Ok(()), Err)
    }

    fn remove(&self, key: &TokenKey) -> Result<(), StoreError> {
        self.called("remove", key);
        match &self.remove_fails {
            Some(error) => Err(error.clone()),
            None => self.held.remove(key),
        }
    }
}

fn words(store: &Watched) -> Vec<&'static str> {
    store.calls().iter().map(|(what, _)| *what).collect()
}

#[test]
fn the_check_stores_reads_back_and_removes_an_entry_of_its_own() {
    let store = Watched::default();
    check(&store, Duration::ZERO).unwrap();
    assert_eq!(words(&store), ["set", "get", "remove"]);
    assert_eq!(store.held.keys(), Vec::new());
    let first = store.calls()[0].1.clone();
    assert!(first.starts_with("crewshed.store-check/"), "{first}");
    // each start uses a new name
    check(&store, Duration::ZERO).unwrap();
    assert_ne!(store.calls()[3].1, first);
}

/// a core that was killed in its check left its entry, which no later start reads,
/// writes or waits for.
#[test]
fn an_entry_left_by_an_earlier_start_does_not_matter() {
    let store = Watched::default();
    let left = TokenKey::of(CHECK_OWNER, "1f-4711");
    store
        .held
        .set(&left, &Secret::new("left behind".to_string()))
        .unwrap();
    check(&store, Duration::ZERO).unwrap();
    assert!(
        store
            .calls()
            .iter()
            .all(|(_, key)| *key != left.to_string())
    );
    assert_eq!(store.held.keys(), [left]);
}

#[test]
fn a_read_that_misses_is_read_again() {
    let store = Watched::scripted(&[Ok(None), Ok(None)]);
    check(&store, Duration::ZERO).unwrap();
    assert_eq!(words(&store), ["set", "get", "get", "get", "remove"]);
}

#[test]
fn a_store_that_cannot_give_the_entry_back_fails_and_keeps_nothing() {
    for reads in [
        &[Ok(None), Ok(None), Ok(None)][..],
        &[Ok(Some("something else"))],
        &[Err(())],
    ] {
        let store = Watched::scripted(reads);
        assert!(check(&store, Duration::ZERO).is_err());
        assert_eq!(words(&store).last(), Some(&"remove"), "{reads:?}");
        assert_eq!(store.held.keys(), Vec::new());
    }
}

#[test]
fn a_store_that_fails_fails_the_check() {
    let store = MemoryTokenStore::default();
    store.fail_with(Some("locked"));
    let error = check(&store, Duration::ZERO).unwrap_err();
    assert_eq!(
        error.describe(),
        "an entry without a secret cannot be stored (kind other)"
    );
}

/// what a locked keychain makes the replacing store say.
fn locked() -> StoreError {
    StoreError::with(
        StoreErrorKind::NeedsUser,
        Some(-25308),
        "no usable token is stored now: the login keychain is locked. Run tokens set again",
    )
}

#[test]
fn a_failed_check_gives_the_kind_and_code_and_not_the_words_of_a_stored_token() {
    let failing = [
        (
            "stored",
            Watched {
                set_fails: Some(locked()),
                ..Watched::default()
            },
        ),
        (
            "removed",
            Watched {
                remove_fails: Some(locked()),
                ..Watched::default()
            },
        ),
    ];
    for (step, store) in failing {
        let error = check(&store, Duration::ZERO).unwrap_err();
        assert_eq!(
            error.describe(),
            format!(
                "an entry without a secret cannot be {step}, since the store waits for you \
                 (kind needs_user, code -25308)"
            )
        );
    }
}

#[test]
fn a_store_that_fails_is_asked_to_remove_the_entry_and_the_first_failure_is_given() {
    let store = Watched {
        set_fails: Some(locked()),
        ..Watched::default()
    };
    assert!(check(&store, Duration::ZERO).is_err());
    assert_eq!(words(&store), ["set", "remove"]);
    assert_eq!(store.held.keys(), Vec::new());

    let store = Watched {
        set_fails: Some(locked()),
        remove_fails: Some(StoreError::with(StoreErrorKind::Other, Some(1), "no")),
        ..Watched::default()
    };
    let error = check(&store, Duration::ZERO).unwrap_err();
    assert_eq!(error.code(), Some(-25308));
}

/// the login keychain, under a service of the test's own with fake values: the core
/// turns on the way that replaces another build's entry, and the check leaves
/// nothing behind.
#[cfg(target_os = "macos")]
#[test]
fn the_keychain_of_the_core_passes_the_check_and_keeps_nothing() {
    let service = format!("app.axross.crewshed.test-core-{}", std::process::id());
    // dropped before the next store, since each turns the Keychain's prompts back on
    // when it goes
    let apps = crate::token_store::macos::KeychainTokenStore::with_service(&service).unwrap();
    assert!(!apps.replaces_other_builds());
    drop(apps);
    let store = keychain(&service).unwrap();
    assert!(store.replaces_other_builds());
    check(&store, Duration::ZERO).unwrap();
    let listed = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", &service])
        .output()
        .unwrap();
    assert!(
        !listed.status.success(),
        "an entry was left under {service}"
    );
}
