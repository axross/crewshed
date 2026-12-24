//! the region's items about the app's own update: an update that did not install, with its
//! reason, and a feed with no entry for this computer. Each is a warning that links to the
//! "Updates" row, shows while that row shows the same, and is announced once.

use crewshed_core::agent::snapshot::Snapshot;
use crewshed_core::github_status::GithubStatus;
use crewshed_view::{
    Announcer, Banner, BannerKind, Connection, Destination, FailedUpdate, GithubFeed, HostWords,
    Input, MACOS, Tab, Tone, UpdateFailureReason as Reason, UpdateOutcome as Outcome, UpdateState,
    View, WINDOWS, build,
};
use serde_json::json;

use crate::support::{at, list, load_json, now, patched};

const AGAIN: &str = "Crewshed checks again at 04:15.";
const HEADING: &str = "The update to 0.4.1 did not install";
const REPORT: &str = "This is a publishing error: report it at github.com/axross/crewshed/issues.";

fn state(latest: Outcome, failed: Option<Reason>) -> UpdateState {
    UpdateState {
        latest,
        failed: failed.map(|reason| FailedUpdate {
            version: "0.4.1".into(),
            reason,
        }),
        checked_ms: Some(at(3, 15, 0)),
        next_check_ms: Some(at(4, 15, 0)),
        cannot_drain: None,
    }
}

fn failed(reason: Reason) -> UpdateState {
    state(Outcome::UpdateFailed, Some(reason))
}

fn waiting() -> Outcome {
    Outcome::Waiting {
        version: "0.4.1".into(),
    }
}

/// a running agent, draining for 0.4.1 when `drain` is set.
fn agent(drain: bool) -> Snapshot {
    patched("running", |value| {
        if drain {
            value["agent"]["update"] = json!({
                "version": "0.4.1", "waiting": 2, "deadline": at(9, 15, 0), "pid": 4242
            });
        }
    })
}

fn view_of(updates: &UpdateState, drain: bool, words: HostWords) -> View {
    let snapshot = agent(drain);
    build(
        &Input::new(Connection::Connected, Some(&snapshot), now())
            .updates(updates)
            .words(words),
    )
}

/// the update items of the region, in its order.
fn items_of(view: &View) -> Vec<Banner> {
    let kinds = [BannerKind::UpdateFailed, BannerKind::FeedMissing];
    let items = &list(view).region.items;
    items
        .iter()
        .filter(|item| kinds.contains(&item.kind))
        .cloned()
        .collect()
}

#[track_caller]
fn only_item(updates: &UpdateState, words: HostWords) -> Banner {
    let mut items = items_of(&view_of(updates, false, words));
    assert_eq!(items.len(), 1, "{updates:?}");
    items.remove(0)
}

fn spoken(heading: &str, first: &str) -> String {
    format!("{heading}. {first}")
}

#[test]
fn each_reason_of_a_failed_update_is_the_first_line_and_the_next_check_the_second() {
    let cases = [
        (
            Reason::SignatureNotVerified,
            "Its download's signature did not verify.",
        ),
        (Reason::InstallerNotStarted, "Its installer did not start."),
        (
            Reason::AgentNotEnded,
            "The agent did not end within 60 s, so its installer was not started.",
        ),
        (
            Reason::AgentNotWatched,
            "Crewshed could not watch the agent end, so its installer was not started.",
        ),
        (
            Reason::BundleNotExchanged("the bundle is in use".into()),
            "The bundle is in use.",
        ),
        (
            Reason::BundleNotExchanged("Access is denied.".into()),
            "Access is denied.",
        ),
        // a file name is written as it is
        (
            Reason::BundleNotExchanged("config.toml is locked".into()),
            "config.toml is locked.",
        ),
    ];
    for (reason, first) in cases {
        for words in [WINDOWS, MACOS] {
            let item = only_item(&failed(reason.clone()), words);
            assert_eq!(
                (item.kind, item.tone),
                (BannerKind::UpdateFailed, Tone::Warning)
            );
            assert_eq!(item.tone_word, "Warning: ");
            assert_eq!(item.heading, HEADING);
            assert_eq!(item.lines, [first, AGAIN], "{reason:?}");
            assert_eq!(item.announcement, spoken(HEADING, first));
            assert!(item.action.is_none());
        }
    }
}

#[test]
fn a_failure_with_no_known_next_check_has_only_its_reason() {
    let updates = UpdateState {
        next_check_ms: None,
        ..failed(Reason::InstallerNotStarted)
    };
    let item = only_item(&updates, WINDOWS);
    assert_eq!(item.lines, ["Its installer did not start."]);
}

#[test]
fn the_mac_copy_that_cannot_replace_itself_says_why_and_what_to_do() {
    let why = "/Applications/Marshal.app belongs to another user, so it cannot be replaced without a password";
    let item = only_item(&failed(Reason::CannotReplace(why.into())), MACOS);
    let heading = "The update to 0.4.1 cannot install";
    let first = format!("Crewshed cannot replace itself: {why}.");
    assert_eq!(item.heading, heading);
    assert_eq!(
        item.lines,
        [
            first.as_str(),
            "Nothing is downloaded or installed until you own Marshal.app and can change its folder, for example in ~/Applications, or until you install Marshal again from the disk image."
        ]
    );
    assert_eq!(item.announcement, spoken(heading, &first));
}

#[test]
fn the_mac_copy_that_did_not_open_the_new_one_says_why_and_what_to_do() {
    let item = only_item(&failed(Reason::NewAppNotStarted("no shell".into())), MACOS);
    let heading = "The update to 0.4.1 is installed, but Crewshed did not open it";
    assert_eq!(item.heading, heading);
    assert_eq!(
        item.lines,
        ["No shell.", "Quit Crewshed and open it again to run 0.4.1."]
    );
    assert_eq!(item.announcement, spoken(heading, "No shell."));
}

#[test]
fn a_feed_with_no_entry_is_one_item_of_its_own_on_both_hosts() {
    let heading = "The update feed has no entry for this computer";
    for words in [WINDOWS, MACOS] {
        let item = only_item(&state(Outcome::NoEntry, None), words);
        assert_eq!(
            (item.kind, item.tone),
            (BannerKind::FeedMissing, Tone::Warning)
        );
        assert_eq!(item.heading, heading);
        assert_eq!(item.lines, ["Crewshed cannot update itself.", REPORT]);
        assert_eq!(
            item.announcement,
            spoken(heading, "Crewshed cannot update itself.")
        );
    }
}

#[test]
fn both_items_link_to_the_updates_row_and_the_row_carries_the_key_they_name() {
    for updates in [
        failed(Reason::InstallerNotStarted),
        state(Outcome::NoEntry, None),
    ] {
        let item = only_item(&updates, WINDOWS);
        let link = item.link.expect("the item has a link");
        assert_eq!(link.label, "Show Updates");
        assert_eq!(
            link.opens,
            Destination::Jump {
                tab: Tab::Settings,
                target: "crewshed:updates".to_string()
            }
        );
        // the page reads the destination as this
        assert_eq!(
            serde_json::to_value(&link).expect("JSON"),
            json!({
                "label": "Show Updates",
                "opens": { "jump": { "tab": "settings", "target": "crewshed:updates" } }
            })
        );
        let view = view_of(&updates, false, WINDOWS);
        let keyed: Vec<_> = list(&view)
            .settings
            .crewshed
            .rows
            .iter()
            .filter_map(|row| Some((row.term.as_str(), row.key?)))
            .collect();
        assert_eq!(keyed, [("Updates", "crewshed:updates")]);
    }
}

#[test]
fn the_row_keeps_its_plain_words_beside_the_item() {
    let view = view_of(&failed(Reason::SignatureNotVerified), false, WINDOWS);
    let row = &list(&view).settings.crewshed.rows[1];
    assert_eq!(
        row.value,
        "The update to 0.4.1 did not install: its download's signature did not verify."
    );
    assert_eq!(
        (row.note.as_deref(), row.button.is_none()),
        (Some(AGAIN), true)
    );
    assert_eq!(items_of(&view).len(), 1);
    assert!(list(&view).settings.chip.is_none());
}

#[test]
fn a_failure_a_later_outcome_leaves_recorded_shows_its_item_without_the_next_check() {
    let recorded = |latest| state(latest, Some(Reason::SignatureNotVerified));
    for latest in [
        Outcome::NotChecked,
        Outcome::CheckFailed { reason: None },
        waiting(),
        Outcome::UpToDate,
    ] {
        let item = only_item(&recorded(latest.clone()), WINDOWS);
        assert_eq!(item.heading, HEADING, "{latest:?}");
        assert_eq!(
            item.lines,
            ["Its download's signature did not verify."],
            "{latest:?}"
        );
        assert_eq!(
            item.announcement,
            spoken(HEADING, "Its download's signature did not verify.")
        );
    }
    // beside a feed with no entry, both items show, the failed update first
    let kinds: Vec<_> = items_of(&view_of(&recorded(Outcome::NoEntry), false, WINDOWS))
        .iter()
        .map(|item| item.kind)
        .collect();
    assert_eq!(kinds, [BannerKind::UpdateFailed, BannerKind::FeedMissing]);
}

#[test]
fn a_mac_failure_a_later_outcome_leaves_recorded_keeps_its_second_line_and_no_next_check() {
    let not_replaced = Reason::CannotReplace("/Applications cannot be changed".into());
    let not_opened = Reason::NewAppNotStarted("no shell".into());
    let later = |waits: bool| {
        let mut outcomes = vec![
            Outcome::NotChecked,
            Outcome::CheckFailed { reason: None },
            Outcome::UpToDate,
        ];
        outcomes.extend(waits.then(waiting));
        outcomes
    };
    let cases = [
        (
            not_replaced,
            // a copy that cannot replace itself is not named while an update waits
            later(false),
            "The update to 0.4.1 cannot install",
            [
                "Crewshed cannot replace itself: /Applications cannot be changed.",
                "Nothing is downloaded or installed until you own Marshal.app and can change its folder, for example in ~/Applications, or until you install Marshal again from the disk image.",
            ],
        ),
        (
            not_opened,
            later(true),
            "The update to 0.4.1 is installed, but Crewshed did not open it",
            ["No shell.", "Quit Crewshed and open it again to run 0.4.1."],
        ),
    ];
    for (reason, outcomes, heading, lines) in cases {
        for latest in outcomes {
            let item = only_item(&state(latest.clone(), Some(reason.clone())), MACOS);
            assert_eq!(item.heading, heading, "{reason:?} {latest:?}");
            assert_eq!(item.lines, lines, "{reason:?} {latest:?}");
            assert!(!item.lines.iter().any(|line| line.contains("checks again")));
            assert_eq!(item.announcement, spoken(heading, lines[0]));
        }
    }
    // while an update waits, the copy that cannot replace itself has no item at all
    let held = state(waiting(), Some(Reason::CannotReplace("x".into())));
    assert!(items_of(&view_of(&held, false, MACOS)).is_empty());
}

#[test]
fn an_item_shows_only_while_the_row_shows_the_same() {
    let outcomes = [
        Outcome::NotChecked,
        Outcome::UpToDate,
        waiting(),
        Outcome::CheckFailed { reason: None },
        Outcome::UpdateFailed,
        Outcome::NoEntry,
    ];
    let reasons = [
        None,
        Some(Reason::SignatureNotVerified),
        Some(Reason::CannotReplace(
            "/Applications cannot be changed".into(),
        )),
        Some(Reason::NewAppNotStarted("no shell".into())),
    ];
    for drain in [false, true] {
        for latest in &outcomes {
            for reason in &reasons {
                let updates = state(latest.clone(), reason.clone());
                let view = view_of(&updates, drain, WINDOWS);
                let row = &list(&view).settings.crewshed.rows[1];
                let kinds: Vec<_> = items_of(&view).iter().map(|item| item.kind).collect();
                let failure = row.value.starts_with("The update to") || !row.after.is_empty();
                let no_entry = row.value.starts_with("The update feed has no entry");
                let said = format!("{latest:?} {reason:?} drain {drain}: {row:?}");
                assert_eq!(kinds.contains(&BannerKind::UpdateFailed), failure, "{said}");
                assert_eq!(kinds.contains(&BannerKind::FeedMissing), no_entry, "{said}");
            }
        }
    }
}

#[test]
fn no_item_shows_while_the_app_knows_nothing_of_its_update() {
    let snapshot = crate::support::calm_running();
    let view = build(&Input::new(Connection::Connected, Some(&snapshot), now()));
    assert!(list(&view).region.items.is_empty());
}

fn heard(announcer: &mut Announcer, view: &View, seconds: u64) -> Vec<String> {
    let at_ms = at(3, 52, 0) + seconds * 1_000;
    announcer.update(view, at_ms).messages
}

#[test]
fn a_failed_update_is_announced_once_and_not_at_each_hourly_check() {
    let at_hour = |checked: u64, updates: UpdateState| UpdateState {
        checked_ms: Some(at(checked, 15, 0)),
        next_check_ms: Some(at(checked + 1, 15, 0)),
        ..updates
    };
    let failure = failed(Reason::SignatureNotVerified);
    let mut announcer = Announcer::new();
    let quiet = view_of(&state(Outcome::UpToDate, None), false, WINDOWS);
    heard(&mut announcer, &quiet, 0);
    let appears = view_of(&at_hour(3, failure.clone()), false, WINDOWS);
    assert_eq!(
        heard(&mut announcer, &appears, 1),
        [spoken(HEADING, "Its download's signature did not verify.")]
    );
    // each hourly check moves the check's time and the next-check time, and the item stays
    for (seconds, checked) in [(60, 3), (3_600, 4), (7_200, 5)] {
        let view = view_of(&at_hour(checked, failure.clone()), false, WINDOWS);
        assert!(
            heard(&mut announcer, &view, seconds).is_empty(),
            "{checked}"
        );
    }
    // a later check that fails leaves the failure recorded, which is the same item
    let later = state(
        Outcome::CheckFailed { reason: None },
        Some(Reason::SignatureNotVerified),
    );
    assert!(heard(&mut announcer, &view_of(&later, false, WINDOWS), 7_300).is_empty());
    // another reason is another item
    let installer = view_of(&failed(Reason::InstallerNotStarted), false, WINDOWS);
    assert_eq!(
        heard(&mut announcer, &installer, 7_400),
        [spoken(HEADING, "Its installer did not start.")]
    );
}

#[test]
fn a_feed_with_no_entry_is_announced_once_whatever_the_time_of_the_check() {
    let missing = |checked: u64| UpdateState {
        checked_ms: Some(at(checked, 15, 0)),
        next_check_ms: Some(at(checked + 1, 15, 0)),
        ..state(Outcome::NoEntry, None)
    };
    let mut announcer = Announcer::new();
    heard(
        &mut announcer,
        &view_of(&state(Outcome::UpToDate, None), false, WINDOWS),
        0,
    );
    assert_eq!(
        heard(&mut announcer, &view_of(&missing(3), false, WINDOWS), 1),
        ["The update feed has no entry for this computer. Crewshed cannot update itself."]
    );
    assert!(heard(&mut announcer, &view_of(&missing(4), false, WINDOWS), 3_600).is_empty());
}

#[test]
fn an_update_item_does_not_stand_for_the_summary_that_changes_with_it() {
    // GitHub's first value arrives with the failure and adds the running jobs to the summary
    let snapshot = agent(false);
    let status: GithubStatus =
        serde_json::from_value(load_json("github/running")).expect("a value");
    let feed = |status| GithubFeed::Live {
        opened_ms: at(3, 50, 0),
        status,
    };
    let before =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(feed(None)));
    let updates = failed(Reason::InstallerNotStarted);
    let after = build(
        &Input::new(Connection::Connected, Some(&snapshot), now())
            .github(feed(Some(&status)))
            .updates(&updates),
    );
    assert_ne!(before.summary.spoken, after.summary.spoken);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &before, 0);
    // the item first, then the summary
    assert_eq!(
        heard(&mut announcer, &after, 10),
        [
            spoken(HEADING, "Its installer did not start."),
            after.summary.spoken.clone()
        ]
    );
}
