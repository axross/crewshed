#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use super::*;

const SERVICE: &str = "app.axross.crewshed.test-stand-in";
const ACCOUNT: &str = "github.com/owner/repository";
const TOKEN: &str = "fake-new-token";
const LOCKED: i32 = -25308;
const COMMAND: &str = "security delete-generic-password -s app.axross.crewshed.test-stand-in -a github.com/owner/repository";

/// one read's answer: the value, no entry, or a code.
type Read = Result<Option<&'static str>, i32>;

/// a stand-in for the Keychain and `security` that answers as scripted and records what
/// it was asked. a probe's account is recorded as `probe`, since each one differs.
struct Scripted {
    /// how many items this build may delete, before `delete` answers.
    own_items: Cell<u32>,
    delete: Result<(), i32>,
    /// what a delete answers once `security` ran.
    delete_after_security: Result<(), i32>,
    probe_add: Result<(), i32>,
    probe_delete: Result<(), i32>,
    security: Ended,
    add: Result<(), i32>,
    reads: RefCell<VecDeque<Read>>,
    asked: RefCell<Vec<String>>,
}

impl Scripted {
    /// another build's item, which `security` removes, and a new one that reads back.
    fn another_builds_item() -> Self {
        Self {
            own_items: Cell::new(0),
            delete: Err(ANOTHER_BUILDS_ITEM),
            delete_after_security: Ok(()),
            probe_add: Ok(()),
            probe_delete: Ok(()),
            security: Ended::Exited(Some(0)),
            add: Ok(()),
            reads: RefCell::new(VecDeque::from([Ok(Some(TOKEN))])),
            asked: RefCell::default(),
        }
    }

    fn record(&self, call: impl Into<String>) {
        self.asked.borrow_mut().push(call.into());
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    fn set(&self) -> Result<(), StoreError> {
        set(self, &key(), &Secret::new(TOKEN.to_string()))
    }

    fn remove(&self) -> Result<(), StoreError> {
        remove(self, &key())
    }
}

impl System for Scripted {
    fn service(&self) -> &str {
        SERVICE
    }

    fn read(&self, account: &str) -> Result<Option<Vec<u8>>, Error> {
        self.record(format!("read {account}"));
        let answer = self.reads.borrow_mut().pop_front().expect("one more read");
        answer
            .map(|value| value.map(|value| value.as_bytes().to_vec()))
            .map_err(Error::from_code)
    }

    fn add(&self, account: &str, label: &str, value: &[u8]) -> Result<(), Error> {
        let answer = if account.starts_with("keychain-check/") {
            assert_eq!((label, value), (PROBE_LABEL, PROBE_VALUE));
            self.record("add probe");
            self.probe_add
        } else {
            assert_eq!(
                (label, value),
                ("Crewshed: owner/repository", TOKEN.as_bytes())
            );
            self.record(format!("add {account}"));
            self.add
        };
        answer.map_err(Error::from_code)
    }

    fn delete(&self, account: &str) -> Result<bool, Error> {
        let answer = if account.starts_with("keychain-check/") {
            self.record("delete probe");
            self.probe_delete
        } else {
            let after = self.asked().contains(&format!("security {account}"));
            self.record(format!("delete {account}"));
            if self.own_items.get() > 0 {
                self.own_items.set(self.own_items.get() - 1);
                return Ok(true);
            }
            if after {
                self.delete_after_security
            } else {
                self.delete
            }
        };
        answer.map(|()| false).map_err(Error::from_code)
    }

    fn delete_with_security(&self, account: &str) -> Ended {
        self.record(format!("security {account}"));
        self.security
    }

    fn pause(&self, pause: Duration) {
        self.record(format!("pause {}", pause.as_millis()));
    }
}

fn key() -> TokenKey {
    TokenKey::of("Owner", "Repository")
}

fn refused(result: Result<(), StoreError>) -> (StoreErrorKind, Option<i64>, String) {
    let error = result.unwrap_err();
    let words = error.to_string();
    assert!(!words.contains(TOKEN), "{words}");
    (error.kind(), error.code(), words)
}

#[test]
fn an_item_this_build_may_delete_asks_nothing_more() {
    let system = Scripted {
        own_items: Cell::new(1),
        delete: Ok(()),
        ..Scripted::another_builds_item()
    };
    system.remove().unwrap();
    let delete = format!("delete {ACCOUNT}");
    assert_eq!(system.asked(), [delete.as_str(), &delete]);
}

#[test]
fn another_builds_item_behind_one_this_build_may_delete_is_deleted_too() {
    let system = Scripted {
        own_items: Cell::new(1),
        ..Scripted::another_builds_item()
    };
    system.remove().unwrap();
    let delete = format!("delete {ACCOUNT}");
    let security = format!("security {ACCOUNT}");
    assert_eq!(
        system.asked(),
        [
            &delete,
            &delete,
            "add probe",
            "delete probe",
            &security,
            &delete
        ]
    );
}

#[test]
fn an_item_that_is_left_after_security_ran_is_not_removed_and_nothing_is_stored() {
    let system = Scripted {
        delete_after_security: Err(ANOTHER_BUILDS_ITEM),
        ..Scripted::another_builds_item()
    };
    let (_, code, words) = refused(system.set());
    assert_eq!(code, Some(i64::from(ANOTHER_BUILDS_ITEM)));
    assert!(words.contains("did not remove every item"), "{words}");
    assert!(words.contains(COMMAND), "{words}");
    assert!(
        !system
            .asked()
            .iter()
            .any(|call| call.starts_with("add github"))
    );
}

#[test]
fn a_check_after_security_that_fails_in_another_way_keeps_its_own_code() {
    let system = Scripted {
        delete_after_security: Err(LOCKED),
        ..Scripted::another_builds_item()
    };
    let (kind, code, words) = refused(system.set());
    assert_eq!(
        (kind, code),
        (StoreErrorKind::NeedsUser, Some(i64::from(LOCKED)))
    );
    assert!(words.starts_with("the token is not stored: "), "{words}");
    assert!(words.contains("may already be gone"), "{words}");
    assert!(words.contains("Unlock the login keychain"), "{words}");
    assert!(
        words.ends_with("Run tokens set or tokens remove again"),
        "{words}"
    );
}

#[test]
fn another_builds_item_is_deleted_by_security_after_the_lock_check() {
    for status in [0, SECURITY_ITEM_NOT_FOUND] {
        let system = Scripted {
            security: Ended::Exited(Some(status)),
            ..Scripted::another_builds_item()
        };
        system.remove().unwrap();
        assert_eq!(
            system.asked(),
            [
                &format!("delete {ACCOUNT}"),
                "add probe",
                "delete probe",
                &format!("security {ACCOUNT}"),
                &format!("delete {ACCOUNT}"),
            ]
        );
    }
}

#[test]
fn each_lock_check_uses_an_account_of_its_own() {
    struct Accounts(RefCell<Vec<String>>);
    impl System for Accounts {
        fn service(&self) -> &str {
            SERVICE
        }
        fn read(&self, _: &str) -> Result<Option<Vec<u8>>, Error> {
            Ok(None)
        }
        fn add(&self, account: &str, _: &str, _: &[u8]) -> Result<(), Error> {
            self.0.borrow_mut().push(account.to_string());
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<bool, Error> {
            Ok(true)
        }
        fn delete_with_security(&self, _: &str) -> Ended {
            Ended::NotRun
        }
        fn pause(&self, _: Duration) {}
    }

    let accounts = Accounts(RefCell::default());
    check_unlocked(&accounts).unwrap();
    check_unlocked(&accounts).unwrap();
    let accounts = accounts.0.into_inner();
    assert_ne!(accounts.first(), accounts.last());
}

#[test]
fn security_is_not_run_while_the_keychain_is_locked() {
    let system = Scripted {
        probe_add: Err(LOCKED),
        ..Scripted::another_builds_item()
    };
    let (kind, code, words) = refused(system.remove());
    assert_eq!(
        (kind, code),
        (StoreErrorKind::NeedsUser, Some(i64::from(LOCKED)))
    );
    assert!(words.contains("the login keychain is locked"), "{words}");
    assert!(words.contains(COMMAND), "{words}");
    assert_eq!(system.asked(), [&format!("delete {ACCOUNT}"), "add probe"]);
}

#[test]
fn security_is_not_run_when_the_lock_check_fails_in_another_way() {
    for (probe_add, probe_delete) in [(Err(-25299), Ok(())), (Ok(()), Err(-25299))] {
        let system = Scripted {
            probe_add,
            probe_delete,
            ..Scripted::another_builds_item()
        };
        let (kind, code, words) = refused(system.remove());
        assert_eq!((kind, code), (StoreErrorKind::Other, Some(-25299)));
        assert!(words.contains("cannot be shown to be unlocked"), "{words}");
        assert!(words.contains(COMMAND), "{words}");
        assert!(
            !system
                .asked()
                .iter()
                .any(|call| call.starts_with("security"))
        );
    }
}

#[test]
fn a_delete_refused_for_another_reason_runs_nothing_and_gives_the_command() {
    for (delete, kind, words) in [
        (LOCKED, StoreErrorKind::NeedsUser, "the Keychain needs you"),
        (-25299, StoreErrorKind::Other, "the Keychain refused"),
    ] {
        let system = Scripted {
            delete: Err(delete),
            ..Scripted::another_builds_item()
        };
        let (found, code, message) = refused(system.remove());
        assert_eq!((found, code), (kind, Some(i64::from(delete))));
        assert!(message.contains(words), "{message}");
        assert!(message.contains(COMMAND), "{message}");
        assert_eq!(system.asked(), [format!("delete {ACCOUNT}")]);
    }
}

#[test]
fn a_security_that_fails_keeps_the_refusals_code_and_gives_the_command() {
    for (security, words) in [
        (
            Ended::Exited(Some(1)),
            "/usr/bin/security ended with status 1",
        ),
        (
            Ended::Exited(None),
            "/usr/bin/security was ended by a signal",
        ),
        (
            Ended::TimedOut,
            "/usr/bin/security did not end within 10 seconds",
        ),
        (Ended::NotRun, "/usr/bin/security could not be run"),
    ] {
        let system = Scripted {
            security,
            ..Scripted::another_builds_item()
        };
        let (kind, code, message) = refused(system.remove());
        assert_eq!(
            (kind, code),
            (StoreErrorKind::Other, Some(i64::from(ANOTHER_BUILDS_ITEM)))
        );
        assert!(message.contains(words), "{message}");
        assert!(message.contains(COMMAND), "{message}");
    }
}

#[test]
fn a_token_is_set_after_the_old_item_is_removed() {
    let system = Scripted::another_builds_item();
    system.set().unwrap();
    assert_eq!(
        system.asked(),
        [
            &format!("delete {ACCOUNT}"),
            "add probe",
            "delete probe",
            &format!("security {ACCOUNT}"),
            &format!("delete {ACCOUNT}"),
            &format!("add {ACCOUNT}"),
            &format!("read {ACCOUNT}"),
        ]
    );
}

#[test]
fn nothing_is_stored_when_the_old_item_cannot_be_removed() {
    let system = Scripted {
        security: Ended::TimedOut,
        ..Scripted::another_builds_item()
    };
    let (_, code, words) = refused(system.set());
    assert_eq!(code, Some(i64::from(ANOTHER_BUILDS_ITEM)));
    assert!(words.starts_with("the token is not stored: "), "{words}");
    assert!(words.contains(COMMAND), "{words}");
    assert!(
        !system
            .asked()
            .iter()
            .any(|call| call.starts_with("add github"))
    );
}

#[test]
fn an_add_that_fails_after_the_removal_says_no_token_is_stored() {
    for (add, kind) in [
        (LOCKED, StoreErrorKind::NeedsUser),
        (-25299, StoreErrorKind::Other),
    ] {
        let system = Scripted {
            add: Err(add),
            ..Scripted::another_builds_item()
        };
        let (found, code, words) = refused(system.set());
        assert_eq!((found, code), (kind, Some(i64::from(add))));
        assert!(
            words.starts_with("no usable token is stored now: "),
            "{words}"
        );
        assert!(words.ends_with("Run tokens set again"), "{words}");
    }
}

#[test]
fn the_read_back_allows_for_a_miss_and_the_earlier_value() {
    let system = Scripted {
        reads: RefCell::new(VecDeque::from([
            Ok(None),
            Ok(Some("fake-earlier-token")),
            Ok(Some(TOKEN)),
        ])),
        ..Scripted::another_builds_item()
    };
    system.set().unwrap();
    let asked = system.asked();
    assert_eq!(
        asked[asked.len() - 5..],
        [
            format!("read {ACCOUNT}"),
            "pause 100".to_string(),
            format!("read {ACCOUNT}"),
            "pause 100".to_string(),
            format!("read {ACCOUNT}"),
        ]
    );
}

#[test]
fn a_token_that_is_never_read_back_is_not_stored() {
    let system = Scripted {
        reads: RefCell::new(VecDeque::from([
            Ok(None),
            Ok(Some("fake-earlier-token")),
            Ok(None),
        ])),
        ..Scripted::another_builds_item()
    };
    let (kind, code, words) = refused(system.set());
    assert_eq!((kind, code), (StoreErrorKind::Other, None));
    assert!(
        words.starts_with("no usable token is stored now: "),
        "{words}"
    );
    assert!(words.ends_with("Run tokens set again"), "{words}");
    assert!(system.reads.borrow().is_empty());
}

#[test]
fn a_read_back_the_keychain_refuses_is_not_read_again() {
    let system = Scripted {
        reads: RefCell::new(VecDeque::from([Err(-25293)])),
        ..Scripted::another_builds_item()
    };
    let (kind, code, words) = refused(system.set());
    assert_eq!((kind, code), (StoreErrorKind::NeedsUser, Some(-25293)));
    assert!(
        words.starts_with("no usable token is stored now: "),
        "{words}"
    );
    assert!(words.contains("unlock the login keychain"), "{words}");
    assert!(!system.asked().iter().any(|call| call.starts_with("pause")));
}

#[test]
fn security_is_given_the_items_names() {
    assert_eq!(SECURITY, "/usr/bin/security");
    assert_eq!(
        delete_arguments(SERVICE, ACCOUNT),
        ["delete-generic-password", "-s", SERVICE, "-a", ACCOUNT]
    );
}

#[test]
fn a_program_that_ends_gives_its_status() {
    let long = Duration::from_secs(60);
    assert_eq!(
        run_within("/usr/bin/true", &[], long),
        Ended::Exited(Some(0))
    );
    assert_eq!(
        run_within("/usr/bin/false", &[], long),
        Ended::Exited(Some(1))
    );
    assert_eq!(
        run_within("/bin/sh", &["-c", "kill -9 $$"], long),
        Ended::Exited(None)
    );
    assert_eq!(
        run_within("/nonexistent/security", &[], long),
        Ended::NotRun
    );
}

#[test]
fn a_program_that_reads_its_input_finds_it_empty() {
    assert_eq!(
        run_within("/bin/cat", &[], Duration::from_secs(60)),
        Ended::Exited(Some(0))
    );
}

#[test]
fn a_program_that_outlasts_its_limit_is_killed() {
    let started = Instant::now();
    assert_eq!(
        run_within("/bin/sleep", &["60"], Duration::from_millis(50)),
        Ended::TimedOut
    );
    assert!(started.elapsed() < Duration::from_secs(30));
}
