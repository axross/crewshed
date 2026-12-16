//! the region's items about the on-demand listeners that are not listening: GitHub refused the
//! token, the token store failed, another listener holds the scale set, or GitHub rejected the
//! scale set. Each is a warning, at most one for a pool, and links to the token's action on
//! the Tokens tab when a token is the fix; the card keeps its state and detail, and says it
//! in the live region, so the item says nothing.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{
    Announcer, Banner, BannerKind, Connection, Destination, GithubFeed, HostWords, Input, MACOS,
    Tab, Tone, View, WINDOWS, build,
};
use serde_json::{Value, json};

use crate::support::{at, list, load_json, now, patched};

/// the fixture of three always-on pools, with `listener` as the first pool's on-demand block.
fn with_listener(listener: Value) -> Snapshot {
    patched("running", |value| {
        value["pools"][0]["on_demand"] = listener;
    })
}

fn view_of(snapshot: &Snapshot, words: HostWords) -> View {
    build(&Input::new(Connection::Connected, Some(snapshot), now()).words(words))
}

/// the listener items of the region, in its order.
fn items_of(view: &View) -> Vec<Banner> {
    list(view)
        .region
        .items
        .iter()
        .filter(|item| item.kind == BannerKind::NotListening)
        .cloned()
        .collect()
}

#[track_caller]
fn only_item(snapshot: &Snapshot, words: HostWords) -> Banner {
    let mut items = items_of(&view_of(snapshot, words));
    assert_eq!(items.len(), 1, "{items:?}");
    items.remove(0)
}

fn jump_to(target: &str) -> Destination {
    Destination::Jump {
        tab: Tab::Tokens,
        target: target.to_string(),
    }
}

#[track_caller]
fn assert_item(item: &Banner, line: &str, link: Option<&str>) {
    assert_eq!(
        (item.kind, item.tone),
        (BannerKind::NotListening, Tone::Warning)
    );
    assert_eq!(item.tone_word, "Warning: ");
    assert_eq!(item.heading, "app is not listening");
    assert_eq!(item.lines, [line]);
    assert!(item.action.is_none());
    match link {
        Some(target) => {
            let link = item.link.as_ref().expect("a link");
            assert_eq!(link.label, "Show the token");
            assert_eq!(link.opens, jump_to(target));
        }
        None => assert!(item.link.is_none(), "{:?}", item.link),
    }
}

#[test]
fn a_refused_token_is_a_rejected_listener_with_status_401_or_403_and_links_to_the_token() {
    for status in [401, 403] {
        let snapshot = with_listener(json!({
            "name": "app-set", "state": "rejected", "status": status,
            "reason": "rejected by GitHub"
        }));
        for words in [WINDOWS, MACOS] {
            assert_item(
                &only_item(&snapshot, words),
                "GitHub refused its token. Replace it on Tokens.",
                Some("row:owner/app:primary"),
            );
        }
    }
}

#[test]
fn a_failed_token_store_says_the_store_failure_and_links_to_the_token() {
    let kind_and_code = with_listener(json!({
        "name": "app-set", "state": "store_error",
        "store_error_kind": "needs_user", "store_error_code": 1312
    }));
    // the agent's own reason is the Tokens row's words, the store's kind and code in it
    let reason = with_listener(json!({
        "name": "app-set", "state": "store_error",
        "reason": "the token store failed: access was refused (kind access_refused, code 5)",
        "store_error_kind": "access_refused", "store_error_code": 5
    }));
    for words in [WINDOWS, MACOS] {
        assert_item(
            &only_item(&kind_and_code, words),
            "The token store failed: needs_user · code 1312. Replace its token on Tokens.",
            Some("row:owner/app:primary"),
        );
        assert_item(
            &only_item(&reason, words),
            "The token store failed: access was refused (kind access_refused, code 5). Replace its token on Tokens.",
            Some("row:owner/app:primary"),
        );
    }
}

#[test]
fn a_listener_with_no_token_or_an_unreadable_one_says_so_and_links_to_the_token() {
    let cases = [
        // the agent says "no token" for a read that found none
        ("no token", "It has no token. Set it on Tokens."),
        (
            "the token is stored but could not be read",
            "Its token is stored but could not be read. Replace it on Tokens.",
        ),
        (
            "no token store",
            "No token store. Replace its token on Tokens.",
        ),
    ];
    for (reason, line) in cases {
        let snapshot = with_listener(json!({
            "name": "app-set", "state": "store_error", "reason": reason
        }));
        for words in [WINDOWS, MACOS] {
            assert_item(
                &only_item(&snapshot, words),
                line,
                Some("row:owner/app:primary"),
            );
        }
    }
}

#[test]
fn another_listener_holding_the_scale_set_has_no_link() {
    let snapshot = with_listener(json!({
        "name": "app-set", "state": "another_listener", "status": 409,
        "reason": "the scale set has a session"
    }));
    for words in [WINDOWS, MACOS] {
        assert_item(
            &only_item(&snapshot, words),
            "Another listener holds its scale set, for example Marshal on another computer.",
            None,
        );
    }
}

#[test]
fn any_other_rejected_listener_is_a_rejected_scale_set_with_the_cards_detail_and_no_link() {
    let cases = [
        // no status: a label mismatch, an invalid input or a setup failure invents none
        (
            json!({ "name": "app-set", "state": "rejected", "reason": "scale-set label mismatch" }),
            "GitHub rejected its scale set: scale-set label mismatch.",
        ),
        (
            json!({ "name": "app-set", "state": "rejected", "status": 404, "reason": "not found" }),
            "GitHub rejected its scale set: not found · HTTP 404.",
        ),
        (
            json!({
                "name": "app-set", "state": "rejected",
                "reason": "refused host", "refused_host": "example.com"
            }),
            "GitHub rejected its scale set: refused host · Refused host: example.com.",
        ),
        // a reason that ends in a full stop gets no second
        (
            json!({ "name": "app-set", "state": "rejected", "reason": "pool app is not owned." }),
            "GitHub rejected its scale set: pool app is not owned.",
        ),
        // the agent's words are kept as written
        (
            json!({ "name": "app-set", "state": "rejected", "reason": "app-set: not allowed" }),
            "GitHub rejected its scale set: app-set: not allowed.",
        ),
        (
            json!({ "name": "app-set", "state": "rejected" }),
            "GitHub rejected its scale set.",
        ),
    ];
    for (listener, line) in cases {
        let snapshot = with_listener(listener);
        for words in [WINDOWS, MACOS] {
            assert_item(&only_item(&snapshot, words), line, None);
        }
    }
}

#[test]
fn a_listener_that_listens_backs_off_or_stopped_or_is_unknown_has_no_item() {
    for state in ["listening", "backing_off", "stopped", "paused"] {
        let snapshot = with_listener(json!({
            "name": "app-set", "state": state, "reason": "service could not be reached"
        }));
        assert!(items_of(&view_of(&snapshot, WINDOWS)).is_empty(), "{state}");
    }
    // a pool that is not an on-demand pool has none either
    assert!(items_of(&view_of(&patched("running", |_| {}), WINDOWS)).is_empty());
}

#[test]
fn each_pool_has_at_most_one_item_in_the_pools_order() {
    let snapshot = patched("on_demand", |value| {
        value["pools"][0]["on_demand"] =
            json!({ "name": "app-set", "state": "rejected", "status": 403 });
        // a listener with a token store failure and a refusal in its fields is one item
        value["pools"][4]["on_demand"] = json!({
            "name": "retry-set", "state": "store_error", "status": 401,
            "store_error_kind": "other"
        });
    });
    let view = view_of(&snapshot, WINDOWS);
    let items = items_of(&view);
    // the cards keep their state and detail beside the items
    let card = list(&view).pools[3].on_demand.as_ref().expect("a listener");
    assert_eq!(card.line, "On demand · axpc-store · Token store error");
    assert_eq!(
        card.detail.as_deref(),
        Some("Token store: needs_user · code 1312")
    );
    let headings: Vec<_> = items.iter().map(|item| item.heading.as_str()).collect();
    assert_eq!(
        headings,
        [
            "app is not listening",
            "shared is not listening",
            "labels is not listening",
            "store is not listening",
            "retry is not listening"
        ]
    );
    assert_eq!(
        items[0].lines,
        ["GitHub refused its token. Replace it on Tokens."]
    );
    assert_eq!(
        items[1].lines,
        ["Another listener holds its scale set, for example Marshal on another computer."]
    );
    assert_eq!(
        items[2].lines,
        ["GitHub rejected its scale set: scale-set label mismatch."]
    );
    assert_eq!(
        items[3].lines,
        ["The token store failed: needs_user · code 1312. Replace its token on Tokens."]
    );
    assert_eq!(
        items[4].lines,
        ["The token store failed: other. Replace its token on Tokens."]
    );
}

#[test]
fn the_item_of_an_organisation_pool_links_to_its_organisations_token() {
    let snapshot = patched("running", |value| {
        value["pools"][0]["on_demand"] = json!({
            "name": "app-set", "state": "rejected", "status": 401
        });
        value["pools"][0]["organization"] = "owner".into();
    });
    assert_item(
        &only_item(&snapshot, WINDOWS),
        "GitHub refused its token. Replace it on Tokens.",
        Some("row:owner:primary"),
    );
}

#[test]
fn the_jump_reaches_the_page_as_a_tab_and_a_target_the_tokens_row_carries() {
    let snapshot = with_listener(json!({ "name": "app-set", "state": "rejected", "status": 403 }));
    let view = view_of(&snapshot, WINDOWS);
    let link = only_item(&snapshot, WINDOWS).link.expect("a link");
    assert_eq!(
        serde_json::to_value(&link).expect("JSON"),
        json!({
            "label": "Show the token",
            "opens": { "jump": { "tab": "tokens", "target": "row:owner/app:primary" } }
        })
    );
    assert_eq!(list(&view).tokens.rows[0].repository, "owner/app");
}

#[test]
fn an_item_beside_another_item_keeps_its_place_between_paused_checks_and_configuration() {
    let snapshot = patched("running", |value| {
        value["pools"][0]["on_demand"] = json!({ "name": "app-set", "state": "another_listener" });
        value["omitted"] = json!({ "runners": 2 });
        value["configuration"]["in_use"] =
            json!({ "source": "last_valid", "read_at": at(1, 5, 0) });
        value["configuration"]["status"] = "invalid".into();
    });
    let kinds: Vec<_> = list(&view_of(&snapshot, WINDOWS))
        .region
        .items
        .iter()
        .map(|item| item.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            BannerKind::Truncated,
            BannerKind::NotListening,
            BannerKind::ConfigurationLastValid
        ]
    );
}

fn heard(announcer: &mut Announcer, view: &View, seconds: u64) -> Vec<String> {
    announcer
        .update(view, at(3, 52, 0) + seconds * 1_000)
        .messages
}

#[test]
fn the_item_says_nothing_and_the_card_says_it_once() {
    let listening = with_listener(json!({ "name": "app-set", "state": "listening" }));
    let refused = with_listener(json!({
        "name": "app-set", "state": "rejected", "status": 403, "reason": "rejected by GitHub (403)"
    }));
    assert_eq!(only_item(&refused, WINDOWS).announcement, "");
    let view = view_of(&refused, WINDOWS);
    let card = "Pool app: On demand · app-set · Rejected · rejected by GitHub (403)";
    assert!(view.attention.iter().any(|each| each.text == card));
    let mut announcer = Announcer::new();
    heard(&mut announcer, &view_of(&listening, WINDOWS), 0);
    // the card's announcement and nothing for the item, and not the summary as well
    assert_eq!(heard(&mut announcer, &view, 1), [card]);
    assert!(heard(&mut announcer, &view, 2).is_empty());
    assert!(heard(&mut announcer, &view_of(&refused, WINDOWS), 60).is_empty());
}

#[test]
fn an_item_that_shows_does_not_hold_back_a_summary_that_changes_later() {
    // GitHub's first value adds the running jobs to the summary while the item shows
    let refused = with_listener(json!({ "name": "app-set", "state": "rejected", "status": 403 }));
    let status: GithubStatus =
        serde_json::from_value(load_json("github/running")).expect("a value");
    let feed = |status| GithubFeed::Live {
        opened_ms: at(3, 50, 0),
        status,
    };
    let build_with = |status| {
        build(
            &Input::new(Connection::Connected, Some(&refused), now())
                .words(WINDOWS)
                .github(feed(status)),
        )
    };
    let (before, after) = (build_with(None), build_with(Some(&status)));
    assert_ne!(before.summary.spoken, after.summary.spoken);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &before, 0);
    assert_eq!(heard(&mut announcer, &after, 10), [after.summary.spoken]);
}
