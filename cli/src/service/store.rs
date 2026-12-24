//! the token store of the core: the platform's, and the check at every start that it
//! can be used.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::runtime::secret::Secret;
use crate::token_store::{REREADS, StoreError, TokenKey, TokenStore};

/// the owner of the entry that a start stores. no repository has it: an owner's name
/// holds no dot.
const CHECK_OWNER: &str = "crewshed.store-check";

/// what that entry holds, which is no secret.
const CHECK_VALUE: &str = "no token";

/// the Credential Manager on Windows.
#[cfg(windows)]
pub(super) fn platform_store() -> Result<Arc<dyn TokenStore>, StoreError> {
    Ok(Arc::new(crate::token_store::windows::credential_manager()?))
}

/// the login keychain, in the way that also replaces and removes an entry that
/// another build stored, which the app does not use.
#[cfg(target_os = "macos")]
pub(super) fn platform_store() -> Result<Arc<dyn TokenStore>, StoreError> {
    Ok(Arc::new(keychain(crate::token_store::macos::SERVICE)?))
}

#[cfg(target_os = "macos")]
fn keychain(service: &str) -> Result<crate::token_store::macos::KeychainTokenStore, StoreError> {
    crate::token_store::macos::KeychainTokenStore::with_service(service)
        .map(crate::token_store::macos::KeychainTokenStore::replacing_other_builds)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn platform_store() -> Result<Arc<dyn TokenStore>, StoreError> {
    Err(StoreError::new("this system has no token store"))
}

/// stores an entry without a secret, reads it back and removes it, under a name that
/// no earlier start used, so that an entry that a killed core left never fails a
/// later one.
pub(super) fn check(store: &dyn TokenStore, pause: Duration) -> Result<(), StoreError> {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let key = TokenKey::of(
        CHECK_OWNER,
        &format!("{:x}-{}", since.as_nanos(), std::process::id()),
    );
    store.set(&key, &Secret::new(CHECK_VALUE.to_string()))?;
    let read = read(store, &key, pause);
    let removed = store.remove(&key);
    match read? {
        Some(value) if value.expose() == CHECK_VALUE => removed,
        _ => Err(StoreError::new(
            "an entry that was just stored cannot be read back",
        )),
    }
}

/// reads `key`, and reads a miss again, since a store can answer "no entry" for a
/// token that it holds.
pub(super) fn read(
    store: &dyn TokenStore,
    key: &TokenKey,
    pause: Duration,
) -> Result<Option<Secret>, StoreError> {
    let mut found = store.get(key)?;
    for _ in 0..REREADS {
        if found.is_some() {
            break;
        }
        std::thread::sleep(pause);
        found = store.get(key)?;
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
