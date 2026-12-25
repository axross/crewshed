//! the Mac's Keychain store: one generic password per repository or organization in
//! the user's login keychain, with the service `app.axross.crewshed`, the account
//! `github.com/<owner>/<name>` or `github.com/<org>`, and the label
//! `Crewshed: <owner>/<name>` or `Crewshed: <org> (organisation)`. The agent
//! and the core each add their items themselves, so macOS gives it the default access of an item a signed program
//! adds, and the store turns the Keychain's user interaction off for as long as it
//! lives, so a call that would prompt fails instead; `docs/core/token-store.md` and
//! `docs/security/local-agent.md` describe the item and its trust. a store can also be
//! told to replace and remove an item that another build stored.

mod other_build;

use security_framework::base::Error;
use security_framework::os::macos::keychain::{KeychainUserInteractionLock, SecKeychain};
use security_framework::passwords::{
    PasswordOptions, delete_generic_password_options, generic_password,
    set_generic_password_options,
};

use crate::runtime::secret::Secret;

use super::{StoreError, StoreErrorKind, TokenKey, TokenStore};

/// the service every item carries; it is not the signing identifier, which stays.
pub const SERVICE: &str = "app.axross.crewshed";

const ITEM_NOT_FOUND: i32 = -25300;

/// the codes that mean the keychain needs the user: `errSecInteractionNotAllowed`,
/// `errSecInteractionRequired` and `errSecAuthFailed`, which a locked keychain returns
/// on the macOS releases Apple's sources and forums describe.
const NEEDS_USER: [i32; 3] = [-25308, -25315, -25293];

/// the item's account for `key`.
#[must_use]
pub fn account(key: &TokenKey) -> String {
    format!("github.com/{key}")
}

/// the label Keychain Access shows for `key`'s item.
#[must_use]
pub fn label(key: &TokenKey) -> String {
    // only a repository's key holds a slash
    if key.as_str().contains('/') {
        format!("Crewshed: {key}")
    } else {
        format!("Crewshed: {key} (organisation)")
    }
}

/// the store of this user's login keychain.
pub struct KeychainTokenStore {
    service: String,
    replaces_other_builds: bool,
    _no_prompts: KeychainUserInteractionLock,
}

impl std::fmt::Debug for KeychainTokenStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "KeychainTokenStore({})", self.service)
    }
}

/// the login keychain's store under [`SERVICE`].
pub fn login_keychain() -> Result<KeychainTokenStore, StoreError> {
    KeychainTokenStore::with_service(SERVICE)
}

impl KeychainTokenStore {
    /// a store whose items carry `service`; tests use their own service so they never
    /// touch Crewshed's items.
    pub fn with_service(service: &str) -> Result<Self, StoreError> {
        let off = "the Keychain's prompts cannot be turned off";
        let no_prompts = SecKeychain::disable_user_interaction()
            .map_err(|error| failure(off, || off.to_string(), error))?;
        Ok(Self {
            service: service.to_string(),
            replaces_other_builds: false,
            _no_prompts: no_prompts,
        })
    }

    /// the same store, which also replaces and removes an item that another build of
    /// this program stored, by having `/usr/bin/security` delete it. a failure to
    /// store or remove then says what is left and what to do.
    #[must_use]
    pub fn replacing_other_builds(mut self) -> Self {
        self.replaces_other_builds = true;
        self
    }

    /// whether the store is the one of [`replacing_other_builds`](Self::replacing_other_builds).
    #[cfg(all(test, feature = "service"))]
    pub(crate) fn replaces_other_builds(&self) -> bool {
        self.replaces_other_builds
    }

    fn item(&self, account: &str) -> PasswordOptions {
        PasswordOptions::new_generic_password(&self.service, account)
    }

    /// the item's value, or `None` when the account has no item.
    fn read_item(&self, account: &str) -> Result<Option<Vec<u8>>, Error> {
        match generic_password(self.item(account)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn add_item(&self, account: &str, label: &str, value: &[u8]) -> Result<(), Error> {
        let mut options = self.item(account);
        options.set_label(label);
        set_generic_password_options(value, options)
    }

    /// whether there was an item to delete.
    fn delete_item(&self, account: &str) -> Result<bool, Error> {
        match delete_generic_password_options(self.item(account)) {
            Ok(()) => Ok(true),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// what a code that needs the user may mean: a read returns -25293 for an item another
/// ad-hoc build of Crewshed added, and may for a locked keychain, so the words name both.
const LOCKED_OR_OTHER_BUILD: &str =
    "the login keychain is locked, or another build of Crewshed stored this token";

/// the arguments that make `/usr/bin/security` delete an item: names only, so that no
/// token is ever an argument.
fn delete_arguments<'a>(service: &'a str, account: &'a str) -> [&'a str; 5] {
    ["delete-generic-password", "-s", service, "-a", account]
}

/// the command a person runs to delete the item by hand.
fn delete_command(service: &str, account: &str) -> String {
    format!("security {}", delete_arguments(service, account).join(" "))
}

/// the words for a delete the Keychain refused: unlock it, or delete the item by hand.
fn delete_by_hand(service: &str, key: &TokenKey) -> String {
    format!(
        "the stored token cannot be deleted: {LOCKED_OR_OTHER_BUILD}. Unlock the login keychain in Keychain Access, or delete the item with {} or in Keychain Access, then enter the token again",
        delete_command(service, &account(key))
    )
}

/// the store error for a Keychain failure, with Apple's code; a code that needs the
/// user gets `needs_user`'s words, its cause and its fix, instead of `words`.
fn failure(words: &str, needs_user: impl FnOnce() -> String, error: Error) -> StoreError {
    let kind = kind_of(error.code());
    let code = Some(i64::from(error.code()));
    if kind == StoreErrorKind::NeedsUser {
        StoreError::with(kind, code, needs_user())
    } else {
        StoreError::with(kind, code, words)
    }
}

fn kind_of(code: i32) -> StoreErrorKind {
    if NEEDS_USER.contains(&code) {
        StoreErrorKind::NeedsUser
    } else {
        StoreErrorKind::Other
    }
}

impl TokenStore for KeychainTokenStore {
    fn get(&self, key: &TokenKey) -> Result<Option<Secret>, StoreError> {
        match self.read_item(&account(key)) {
            Ok(Some(bytes)) => String::from_utf8(bytes)
                .map(|token| Some(Secret::new(token)))
                .map_err(|_| StoreError::new("the stored token is not UTF-8")),
            Ok(None) => Ok(None),
            Err(error) => Err(failure(
                "the token cannot be read from the Keychain",
                || {
                    format!(
                        "the token cannot be read: {LOCKED_OR_OTHER_BUILD}. Unlock the login keychain in Keychain Access, or enter the token again in Tokens"
                    )
                },
                error,
            )),
        }
    }

    fn set(&self, key: &TokenKey, token: &Secret) -> Result<(), StoreError> {
        if self.replaces_other_builds {
            return other_build::set(self, key, token);
        }
        self.remove(key)?;
        self.add_item(&account(key), &label(key), token.expose().as_bytes())
            .map_err(|error| {
                failure(
                    "the token cannot be added to the Keychain",
                    || {
                        "the token cannot be added: the login keychain is locked. Unlock it in Keychain Access".to_string()
                    },
                    error,
                )
            })
    }

    fn remove(&self, key: &TokenKey) -> Result<(), StoreError> {
        if self.replaces_other_builds {
            return other_build::remove(self, key);
        }
        self.delete_item(&account(key)).map(drop).map_err(|error| {
            failure(
                "the token cannot be deleted from the Keychain",
                || delete_by_hand(&self.service, key),
                error,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_named_for_the_lower_case_repository() {
        let key = TokenKey::of("Axross", "Crewshed");
        assert_eq!(account(&key), "github.com/axross/crewshed");
        assert_eq!(SERVICE, "app.axross.crewshed");
        assert_eq!(label(&key), "Crewshed: axross/crewshed");
    }

    #[test]
    fn an_item_is_named_for_the_lower_case_organization() {
        let key = TokenKey::parse_organization("Axross").unwrap();
        assert_eq!(account(&key), "github.com/axross");
        assert_eq!(label(&key), "Crewshed: axross (organisation)");
    }

    #[test]
    fn a_locked_keychain_needs_the_user_and_other_codes_do_not() {
        for code in NEEDS_USER {
            assert_eq!(kind_of(code), StoreErrorKind::NeedsUser);
        }
        assert_eq!(kind_of(-25299), StoreErrorKind::Other);
        assert_eq!(kind_of(ITEM_NOT_FOUND), StoreErrorKind::Other);
    }

    #[test]
    fn a_refusal_that_needs_the_user_names_both_causes_and_the_fix() {
        let key = TokenKey::of("Axross", "Crewshed");
        let refused = failure(
            "the token cannot be deleted from the Keychain",
            || delete_by_hand(SERVICE, &key),
            Error::from_code(-25308),
        );
        assert_eq!(refused.kind(), StoreErrorKind::NeedsUser);
        let words = refused.describe();
        assert!(words.contains("locked, or another build"), "{words}");
        assert!(
            words.contains(
                "security delete-generic-password -s app.axross.crewshed -a github.com/axross/crewshed"
            ),
            "{words}"
        );
        assert!(words.ends_with("(kind needs_user, code -25308)"), "{words}");

        let other = failure(
            "the token cannot be deleted from the Keychain",
            || unreachable!("only a code that needs the user words its cause"),
            Error::from_code(-25299),
        );
        assert_eq!(
            other.describe(),
            "the token cannot be deleted from the Keychain (kind other, code -25299)"
        );
    }
}
