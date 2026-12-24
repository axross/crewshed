//! the Keychain store against this user's login keychain, under a service of its own
//! so it never touches Crewshed's items.
#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use crewshed_core::runtime::secret::Secret;
use crewshed_core::token_store::macos::KeychainTokenStore;
use crewshed_core::token_store::{TokenKey, TokenStore};

const SERVICE: &str = "app.axross.crewshed.test-keychain-store";

/// the variable that makes a copy of this test binary store a token, as another build.
const OTHER_BUILD: &str = "CREWSHED_TEST_STORE_AS_ANOTHER_BUILD";

const OTHER_BUILDS_TOKEN: &str = "another-builds-token";

/// one store for every test: each store turns the Keychain's prompts off for the whole
/// process and back on when dropped, so a store per test would let a test that ends
/// turn them on while another still runs.
fn store() -> &'static KeychainTokenStore {
    static STORE: OnceLock<KeychainTokenStore> = OnceLock::new();
    STORE.get_or_init(|| KeychainTokenStore::with_service(SERVICE).unwrap())
}

#[test]
fn a_token_is_set_read_replaced_and_removed() {
    let store = store();
    let key = TokenKey::of("Owner", "Repository");
    store.remove(&key).unwrap();

    assert!(store.get(&key).unwrap().is_none());
    store.set(&key, &Secret::new("first-token".into())).unwrap();
    assert_eq!(store.get(&key).unwrap().unwrap().expose(), "first-token");

    store
        .set(&key, &Secret::new("second-token".into()))
        .unwrap();
    assert_eq!(store.get(&key).unwrap().unwrap().expose(), "second-token");

    let found = attributes_of("github.com/owner/repository");
    store.remove(&key).unwrap();
    assert!(store.get(&key).unwrap().is_none());
    // removing a repository without a token is not an error
    store.remove(&key).unwrap();

    assert!(found.contains("0x00000007 <blob>=\"Crewshed: owner/repository\""));
    assert!(!found.contains("second-token"));
}

#[test]
fn an_organizations_token_is_an_item_apart_from_its_repositories() {
    let store = store();
    let organization = TokenKey::parse_organization("Owner").unwrap();
    let repository = TokenKey::of("Owner", "Other");
    store.remove(&organization).unwrap();
    store.remove(&repository).unwrap();

    store
        .set(&organization, &Secret::new("organization-token".into()))
        .unwrap();
    store
        .set(&repository, &Secret::new("repository-token".into()))
        .unwrap();
    let found = attributes_of("github.com/owner");
    store.remove(&organization).unwrap();
    let kept = store.get(&repository).unwrap();
    store.remove(&repository).unwrap();

    assert!(found.contains("0x00000007 <blob>=\"Crewshed: owner (organisation)\""));
    assert!(!found.contains("organization-token"));
    assert_eq!(kept.unwrap().expose(), "repository-token");
    assert!(store.get(&organization).unwrap().is_none());
}

/// one store for the same reason as [`store`], which also replaces another build's
/// item.
fn replacing_store() -> &'static KeychainTokenStore {
    static STORE: OnceLock<KeychainTokenStore> = OnceLock::new();
    STORE.get_or_init(|| {
        KeychainTokenStore::with_service(SERVICE)
            .unwrap()
            .replacing_other_builds()
    })
}

#[test]
fn another_builds_item_is_replaced_and_removed_only_by_the_store_told_to() {
    let other = AnotherBuild::new();
    let key = TokenKey::of("Owner", "Another-Build");
    let item = Item("github.com/owner/another-build");
    item.delete();

    other.stores_a_token();
    // the Keychain refuses this build each of these
    assert_eq!(store().get(&key).unwrap_err().code(), Some(-25293));
    assert_eq!(store().remove(&key).unwrap_err().code(), Some(-25244));
    let set = store().set(&key, &Secret::new("never-stored".into()));
    assert_eq!(set.unwrap_err().code(), Some(-25244));

    replacing_store()
        .set(&key, &Secret::new("replacing-token".into()))
        .unwrap();
    assert_eq!(
        store().get(&key).unwrap().unwrap().expose(),
        "replacing-token"
    );
    assert!(attributes_of(item.0).contains("0x00000007 <blob>=\"Crewshed: owner/another-build\""));
    store().remove(&key).unwrap();

    other.stores_a_token();
    replacing_store().remove(&key).unwrap();
    assert!(store().get(&key).unwrap().is_none());
    // and with no item left, removing is still not an error
    replacing_store().remove(&key).unwrap();
}

/// runs only as the child of the test above, from a copy signed as another build.
#[test]
fn another_build_stores_a_token() {
    if std::env::var_os(OTHER_BUILD).is_none() {
        return;
    }
    store()
        .set(
            &TokenKey::of("Owner", "Another-Build"),
            &Secret::new(OTHER_BUILDS_TOKEN.into()),
        )
        .unwrap();
}

/// a copy of this test binary under an ad-hoc signature of its own, which the Keychain
/// takes for another program.
struct AnotherBuild(PathBuf);

impl AnotherBuild {
    fn new() -> Self {
        let copy = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("keychain-another-build-{}", std::process::id()));
        std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let other = Self(copy);
        let signed = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--identifier"])
            .arg(format!("{SERVICE}-another-build"))
            .arg(&other.0)
            .output()
            .unwrap();
        assert!(
            signed.status.success(),
            "{}",
            String::from_utf8_lossy(&signed.stderr)
        );
        other
    }

    fn stores_a_token(&self) {
        let ran = Command::new(&self.0)
            .args(["--exact", "another_build_stores_a_token"])
            .env(OTHER_BUILD, "1")
            .output()
            .unwrap();
        let printed = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && printed.contains("1 passed"),
            "{printed}{}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

impl Drop for AnotherBuild {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// the test item of an account, which `security` deletes before and after a test, since
/// a test that failed may have left one that this build cannot delete.
struct Item(&'static str);

impl Item {
    fn delete(&self) {
        let _ = Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", SERVICE, "-a", self.0])
            .output();
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        self.delete();
    }
}

/// the attributes of the test item whose account is `account`; `security` without -g
/// or -w prints them and never the token, and the label is attribute 7, which it
/// prints by number.
fn attributes_of(account: &str) -> String {
    let found = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", SERVICE, "-a", account])
        .output()
        .unwrap();
    assert!(found.status.success(), "no item for {account}");
    String::from_utf8_lossy(&found.stdout).into_owned()
}
