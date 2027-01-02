//! what changed between two states, as an `events.update` carries it: in the lists
//! whose entries have a key, only the entries that changed and the keys of those that
//! are gone, and every other field whole.

use crewshed_client::event::{Changes, Removals};
use crewshed_client::state::State;
use crewshed_client::token::{Owner, TokenEntry};

/// the entries of `new` that `old` does not hold as they are, and the keys of those
/// of `old` that `new` has none for.
fn entries<T: Clone + PartialEq>(
    old: &[T],
    new: &[T],
    key: impl Fn(&T) -> &str,
) -> (Vec<T>, Vec<String>) {
    let changed = new
        .iter()
        .filter(|entry| !old.contains(entry))
        .cloned()
        .collect();
    let removed = old
        .iter()
        .filter(|entry| !new.iter().any(|kept| key(kept) == key(entry)))
        .map(|entry| key(entry).to_string())
        .collect();
    (changed, removed)
}

fn owner(entry: &TokenEntry) -> &str {
    match &entry.owner {
        Owner::Repository(name) | Owner::Organization(name) => name,
    }
}

fn whole<T: Clone + PartialEq>(old: &T, new: &T) -> Option<T> {
    (old != new).then(|| new.clone())
}

/// the changes from `old` to `new`. the revision is the update's own.
pub(super) fn between(old: &State, new: &State) -> (Changes, Removals) {
    let (pools, removed_pools) = entries(&old.pools, &new.pools, |pool| &pool.name);
    let (images, removed_images) = entries(&old.images, &new.images, |image| &image.name);
    let (repositories, removed_repositories) = entries(&old.repositories, &new.repositories, owner);
    let (organizations, removed_organizations) =
        entries(&old.organizations, &new.organizations, owner);
    let (operations, removed_operations) =
        entries(&old.operations, &new.operations, |operation| &operation.id);
    let changes = Changes {
        state_revision: None,
        run_id: whole(&old.run_id, &new.run_id),
        core_version: whole(&old.core_version, &new.core_version),
        activity: whole(&old.activity, &new.activity),
        runners: whole(&old.runners, &new.runners),
        configuration: whole(&old.configuration, &new.configuration),
        settings: whole(&old.settings, &new.settings).flatten(),
        login_entry: whole(&old.login_entry, &new.login_entry).flatten(),
        repositories,
        organizations,
        pools,
        images,
        leftovers: whole(&old.leftovers, &new.leftovers),
        // omission means unchanged. the connection sends a snapshot to clear this field.
        removed: whole(&old.removed, &new.removed).flatten(),
        operations,
    };
    let removals = Removals {
        pools: removed_pools,
        images: removed_images,
        operations: removed_operations,
        repositories: removed_repositories,
        organizations: removed_organizations,
    };
    (changes, removals)
}

#[cfg(test)]
mod tests;
