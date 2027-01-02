use crewshed_client::state::{Image, Leftover, Removed};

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
    let image = |name: &str, presence: &str| Image {
        name: name.into(),
        kind: "golden_linux".into(),
        presence: presence.into(),
        lines: Vec::new(),
        warnings: Vec::new(),
    };
    let mut old = state_of(Some(TWO_POOLS));
    old.images = vec![
        image("changed", "missing"),
        image("unchanged", "present"),
        image("removed", "present"),
    ];
    let mut new = old.clone();
    new.images = vec![image("changed", "present"), image("unchanged", "present")];
    new.pools.remove(0);
    new.pools[0].has_token = true;
    new.repositories.pop();
    new.activity.word = "stopping".to_string();
    new.configuration.status = "invalid".to_string();
    let (changed, removed) = between(&old, &new);
    assert_eq!(changed.pools, vec![new.pools[0].clone()]);
    assert_eq!(removed.pools, ["r"]);
    assert_eq!(changed.images, vec![new.images[0].clone()]);
    assert_eq!(removed.images, ["removed"]);
    assert_eq!(changed.repositories, Vec::new());
    assert_eq!(removed.repositories, ["o/r"]);
    assert_eq!(changed.activity, Some(new.activity.clone()));
    assert_eq!(changed.configuration, Some(new.configuration.clone()));
    assert_eq!(changed.runners, None);
    assert_eq!(changed.run_id, None);
    assert_eq!(changed.leftovers, None);
}

#[test]
fn what_a_start_removed_is_given_whole_also_when_a_later_start_removed_nothing() {
    let none = state_of(Some(TWO_POOLS));
    let mut first = none.clone();
    first.removed = Some(Removed {
        at: "2026-12-24T00:00:00.000Z".to_string(),
        items: vec![Leftover {
            kind: "container".to_string(),
            name: "left".to_string(),
        }],
    });
    let mut second = first.clone();
    second.removed = Some(Removed {
        at: "2026-12-24T01:00:00.000Z".to_string(),
        items: Vec::new(),
    });
    assert_eq!(between(&none, &first).0.removed, first.removed);
    assert_eq!(between(&first, &second).0.removed, second.removed);
    assert_eq!(between(&second, &second).0.removed, None);
}
