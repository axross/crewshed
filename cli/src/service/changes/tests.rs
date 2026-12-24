use super::super::testing::{TWO_POOLS, state_of};
use super::*;

#[test]
fn nothing_changed_says_nothing() {
    let state = state_of(Some(TWO_POOLS));
    let (changed, removed) = between(&state, &state);
    assert_eq!(changed, Changes::default());
    assert_eq!(removed, Removals::default());
}

#[test]
fn lists_give_the_changed_entries_and_the_removed_keys_and_other_fields_whole() {
    let old = state_of(Some(TWO_POOLS));
    let mut new = old.clone();
    new.pools.remove(0);
    new.pools[0].has_token = true;
    new.repositories.pop();
    new.activity.word = "stopping".to_string();
    new.configuration.status = "invalid".to_string();
    let (changed, removed) = between(&old, &new);
    assert_eq!(changed.pools, vec![new.pools[0].clone()]);
    assert_eq!(removed.pools, ["r"]);
    assert_eq!(changed.repositories, Vec::new());
    assert_eq!(removed.repositories, ["o/r"]);
    assert_eq!(changed.activity, Some(new.activity.clone()));
    assert_eq!(changed.configuration, Some(new.configuration.clone()));
    assert_eq!(changed.runners, None);
    assert_eq!(changed.run_id, None);
    assert_eq!(changed.leftovers, None);
}
