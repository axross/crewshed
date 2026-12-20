//! the setup list of a first run: when it shows, its steps in each state they can be read in,
//! what the region's count leaves out, what it is announced as, and the messages of a file with
//! no pool and of a file that cannot be read, which it does not replace.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{
    Action, Announcer, Banner, BannerKind, Connection, Destination, HostWords, Input, MACOS,
    Pending, PendingKind, Tone, View, WINDOWS, build,
};
use serde_json::{Value, json};

use crate::support::*;

const PATH: &str = r"C:\Users\<user>\AppData\Local\marshal\config.toml";
const NOT_KNOWN: &str = "Not known until the configuration is read";

/// the Linux golden VM's entry on the Mac, which is also Windows' runner image, by a check's
/// outcome: `missing`, `ready`, `old`, `mismatch`, `unused` or `unchecked`.
fn linux(outcome: &str) -> Value {
    let verdict = match outcome {
        "missing" => "missing",
        "mismatch" => "mismatch (image 2, CLI 3)",
        "unused" => "not used, no Linux pool",
        "unchecked" => "not checked",
        _ => "3",
    };
    let mut lines = vec![json!({"name": "image-contract", "value": verdict})];
    if matches!(outcome, "ready" | "old") {
        lines.push(json!({"name": "image-built", "value": "2 days ago"}));
    }
    let warnings = if outcome == "old" {
        json!([{"code": "image_old", "days": 9}])
    } else {
        json!([])
    };
    json!({"name": "actions-runner:local", "lines": lines, "warnings": warnings})
}

/// the golden macOS VM's entry, by the same outcomes.
fn macos(outcome: &str) -> Value {
    let verdict = match outcome {
        "missing" => "missing",
        "mismatch" => "mismatch (golden VM version 0, CLI 1)",
        "unused" => "not used, no macOS pool",
        "unchecked" => "not checked",
        _ => "1",
    };
    let mut lines = vec![json!({"name": "golden-vm-version", "value": verdict})];
    if outcome == "ready" {
        lines.push(json!({"name": "image-built", "value": "today"}));
    }
    json!({"name": "golden macOS VM", "lines": lines, "warnings": []})
}

/// a snapshot of an agent in `state`, stopped for `code` unless it is empty, with `images`, and
/// one repository whose token is stored.
fn snapshot(state: &str, code: &str, images: Vec<Value>) -> Value {
    let mut agent = json!({"version": "0.1.0", "state": state, "since": at(3, 41, 0)});
    if !code.is_empty() {
        agent["reason"] = json!({"code": code, "message": code});
    }
    if state == "building" {
        agent["build"] = json!({"started": at(3, 43, 0), "outcome": "building"});
    }
    json!({
        "agent": agent,
        "configuration": {"path": PATH, "problems": [], "status": "valid"},
        "repositories": [{"repository": "owner/app", "has_token": true, "pools": ["app"]}],
        "images": images,
    })
}

fn on(words: HostWords, value: Value) -> View {
    let snapshot: Snapshot = snapshot_of(value);
    build(&Input::new(Connection::Connected, Some(&snapshot), clock_at(3, 52, 0)).words(words))
}

/// the setup list of a view, when it shows.
fn setup(view: &View) -> Option<&Banner> {
    view.banners()
        .into_iter()
        .find(|banner| banner.kind == BannerKind::SetUp)
}

/// what a host's images are in a row of the table below: Windows has the runner image, the Mac
/// the Linux golden VM and the golden macOS VM. "none" is no image listed at all.
fn images(words: &HostWords, windows: &str, mac: [&str; 2]) -> Vec<Value> {
    if words.log_folder == WINDOWS.log_folder {
        return if windows == "none" {
            Vec::new()
        } else {
            vec![linux(windows)]
        };
    }
    if mac[0] == "none" {
        return Vec::new();
    }
    vec![linux(mac[0]), macos(mac[1])]
}

/// one row of the table: a stop and the images' outcomes on each host, and whether the list
/// shows. A Windows outcome of "skip" leaves the row to the Mac.
struct Row {
    name: &'static str,
    state: &'static str,
    code: &'static str,
    /// how the latest build ended, when it is not the one that runs.
    build: Option<&'static str>,
    windows: &'static str,
    mac: [&'static str; 2],
    shows: bool,
}

const fn row(
    (name, state, code): (&'static str, &'static str, &'static str),
    windows: &'static str,
    mac: [&'static str; 2],
    shows: bool,
) -> Row {
    Row {
        name,
        state,
        code,
        build: None,
        windows,
        mac,
        shows,
    }
}

/// when the list shows, by stop code and by the images' states, on both hosts, with every token
/// set.
#[rustfmt::skip]
fn table() -> Vec<Row> {
    let (m, none, skip) = (["missing", "missing"], ["none", "none"], "skip");
    let by_you = |name| (name, "stopped", "by_you");
    let unusable = |name| (name, "stopped", "image_unusable");
    let stopped = |name, code| (name, "stopped", code);
    let state = |name, state| (name, state, "");
    vec![
        row(stopped("no configuration", "no_configuration"), "none", none, true),
        row(stopped("no configuration, an image listed", "no_configuration"), "ready", ["ready", "ready"], true),
        row(unusable("cannot run jobs, none built"), "missing", m, true),
        row(by_you("stopped by you, none built"), "missing", m, true),
        row(state("the first build", "building"), "missing", m, true),
        row(by_you("the Mac, the golden macOS VM not built"), skip, ["ready", "missing"], true),
        row(by_you("the Mac, the Linux golden VM not built"), skip, ["missing", "ready"], true),
        row(by_you("macOS pools only, not built"), skip, ["unused", "missing"], true),
        row(by_you("Linux pools only, not built"), skip, ["missing", "unused"], true),
        row(by_you("the Mac, one mismatched, one missing"), skip, ["mismatch", "missing"], false),
        row(unusable("the Mac, one missing, one mismatched"), skip, ["missing", "mismatch"], false),
        row(unusable("an image that does not match"), "mismatch", ["mismatch", "ready"], false),
        row(by_you("stopped by you, does not match"), "mismatch", ["mismatch", "mismatch"], false),
        row(unusable("cannot run jobs, one built"), "ready", ["ready", "ready"], false),
        row(by_you("stopped by you, out of date"), "old", ["old", "ready"], false),
        row(by_you("stopped by you, built"), "ready", ["ready", "ready"], false),
        row(by_you("stopped by you, not checked"), "unchecked", ["unchecked", "unchecked"], false),
        row(by_you("stopped by you, none listed"), "none", none, false),
        row(by_you("stopped by you, none needed"), "unused", ["unused", "unused"], false),
        row(state("a rebuild of one that does not match", "building"), "mismatch", ["mismatch", "ready"], false),
        row(state("a rebuild of one that is built", "building"), "ready", ["ready", "ready"], false),
        row(stopped("a build failed", "image_build_failed"), "missing", m, false),
        row(stopped("the runtime core failed too often", "restart_limit"), "missing", m, false),
        row(stopped("a sleep", "slept"), "missing", m, false),
        row(stopped("a network change", "network_changed"), "missing", m, false),
        row(stopped("resumed too often", "resumed_too_often"), "missing", m, false),
        row(stopped("an invalid configuration", "invalid_configuration"), "missing", m, false),
        row(stopped("an invalid configuration, none listed", "invalid_configuration"), "none", none, false),
        row(stopped("no pool could start", "no_pool_started"), "missing", m, false),
        row(stopped("a code this reader does not know", "an_unknown_code"), "missing", m, false),
        row(stopped("a stop with no reason", ""), "missing", m, false),
        row(state("running", "running"), "missing", m, false),
        row(state("resuming", "resuming"), "missing", m, false),
        row(state("stopping", "stopping"), "missing", m, false),
        row(state("quitting", "quitting"), "missing", m, false),
        row(state("a state this reader does not know", "an_unknown_state"), "missing", m, false),
        Row { build: Some("failed"), ..row(by_you("stopped by you, the latest build failed"), "missing", m, false) },
        Row { build: Some("cancelled"), ..row(by_you("stopped by you, the build stopped"), "missing", m, true) },
    ]
}

#[test]
fn the_list_shows_by_stop_code_and_by_whether_an_image_exists_on_both_hosts() {
    for words in [WINDOWS, MACOS] {
        for row in table() {
            if words == WINDOWS && row.windows == "skip" {
                continue;
            }
            let mut value = snapshot(row.state, row.code, images(&words, row.windows, row.mac));
            if let Some(outcome) = row.build {
                value["agent"]["build"] = json!({
                    "started": at(3, 43, 0), "outcome": outcome, "finished": at(3, 45, 0)
                });
            }
            let view = on(words, value);
            let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
            let label = format!("{} on {}", row.name, words.log_folder);
            assert_eq!(
                kinds.first() == Some(&BannerKind::SetUp),
                row.shows,
                "{label}: {kinds:?}"
            );
            // the list is the one state message, and never an item
            assert_eq!(
                kinds
                    .iter()
                    .filter(|kind| **kind == BannerKind::SetUp)
                    .count(),
                usize::from(row.shows),
                "{label}"
            );
        }
    }
}

#[test]
fn the_list_never_shows_while_contact_is_lost_or_no_agent_answers() {
    let value = snapshot("stopped", "by_you", vec![linux("missing")]);
    let snapshot = snapshot_of(value);
    for connection in [
        Connection::LostContact {
            last_heard_ms: at(3, 51, 0),
            cause: marshal_view::Cause::Dropped,
        },
        Connection::StartingMarshal,
        Connection::NoAgent,
        Connection::NotAnswering,
        Connection::Quitting,
    ] {
        let view = view_in(connection, Some(&snapshot));
        assert!(
            view.banners()
                .iter()
                .all(|banner| banner.kind != BannerKind::SetUp),
            "{connection:?}"
        );
    }
}

#[test]
fn a_start_in_progress_takes_the_list_away() {
    let snapshot = snapshot_of(snapshot("stopped", "by_you", vec![linux("missing")]));
    let pending = Pending {
        kind: PendingKind::StartAll,
        since_ms: at(3, 52, 0),
    };
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).pending(Some(pending)));
    assert_eq!(first_banner(&view).kind, BannerKind::Starting);
}

/// the steps of the list, as (progress word, name, state).
fn steps(view: &View) -> Vec<(&'static str, &'static str, String)> {
    steps_of(setup(view).expect("the setup list shows"))
}

fn step(view: &View, name: &str) -> (&'static str, String) {
    let (word, _, state) = steps(view)
        .into_iter()
        .find(|(_, step, _)| *step == name)
        .expect("a step of that name");
    (word, state)
}

#[test]
fn the_steps_are_four_in_order_and_the_first_not_done_is_next() {
    let view = on(WINDOWS, snapshot("stopped", "no_configuration", Vec::new()));
    assert_eq!(
        steps(&view),
        [
            (
                "Next: ",
                "Configuration",
                format!(
                    "{PATH} does not exist. Create it as Marshal's operations document \
                     describes, then choose Start All."
                )
            ),
            ("Later: ", "Runner image", NOT_KNOWN.to_string()),
            ("Later: ", "Tokens", NOT_KNOWN.to_string()),
            ("Later: ", "Start All", "Not started yet".to_string()),
        ]
    );
    let view = on(MACOS, snapshot("stopped", "no_configuration", Vec::new()));
    assert_eq!(
        step(&view, "Golden VMs"),
        ("Later: ", NOT_KNOWN.to_string())
    );

    let view = on(
        WINDOWS,
        snapshot("stopped", "by_you", vec![linux("missing")]),
    );
    assert_eq!(
        steps(&view),
        [
            ("Done: ", "Configuration", "Read".to_string()),
            (
                "Next: ",
                "Runner image",
                "Not built yet. Choose Build Image.".to_string()
            ),
            (
                "Done: ",
                "Tokens",
                "Every repository has a token".to_string()
            ),
            ("Later: ", "Start All", "Not started yet".to_string()),
        ]
    );
}

#[test]
fn start_all_is_never_next_and_the_configuration_step_has_no_action() {
    let view = on(WINDOWS, snapshot("stopped", "no_configuration", Vec::new()));
    let banner = setup(&view).expect("the list");
    assert!(banner.action.is_none());
    assert!(banner.link.is_none());
    assert_eq!(banner.tone, Tone::Neutral);
    assert_eq!(banner.tone_word, "Note: ");
    assert_eq!(banner.heading, "Set up Marshal");
    let words: Vec<_> = steps(&view).iter().map(|step| step.0).collect();
    assert_eq!(words, ["Next: ", "Later: ", "Later: ", "Later: "]);
    // the header's own Start All stays the solid action
    assert_eq!(
        header(&view, &Action::StartAll).look,
        marshal_view::Look::Solid
    );
}

#[test]
fn the_configuration_step_says_when_the_file_was_read() {
    let mut value = snapshot("stopped", "by_you", vec![linux("missing")]);
    assert_eq!(
        step(&on(WINDOWS, value.clone()), "Configuration"),
        ("Done: ", "Read".to_string()),
        "an agent that reports no configuration in use"
    );
    value["configuration"]["in_use"] = json!({"source": "file", "read_at": at(3, 15, 0)});
    assert_eq!(
        step(&on(WINDOWS, value.clone()), "Configuration"),
        ("Done: ", "Read today 03:15".to_string())
    );
    value["configuration"]["in_use"] =
        json!({"source": "file", "read_at": at(3, 15, 0) - 86_400_000});
    assert_eq!(
        step(&on(WINDOWS, value), "Configuration"),
        ("Done: ", "Read yesterday 03:15".to_string())
    );
}

#[test]
fn a_migration_waiting_for_the_next_start_keeps_its_instruction_in_the_configuration_step() {
    let mut value = snapshot("stopped", "no_configuration", Vec::new());
    value["configuration"]["status"] = json!("missing");
    value["configuration"]["migration"] = json!({"state": "pending"});
    let view = on(WINDOWS, value);
    assert_eq!(
        step(&view, "Configuration").1,
        format!(
            "{PATH} does not exist. Marshal migrates config.json when it next starts: quit \
             Marshal and launch it again."
        )
    );
}

#[test]
fn the_runner_image_step_says_not_built_building_and_stopping() {
    let value = snapshot("stopped", "image_unusable", vec![linux("missing")]);
    let view = on(WINDOWS, value);
    assert_eq!(
        step(&view, "Runner image"),
        ("Next: ", "Not built yet. Choose Build Image.".to_string())
    );
    let banner = setup(&view).expect("the list");
    let action = banner.action.as_ref().expect("Build Image");
    assert_eq!(
        (action.action.clone(), action.label.as_str(), action.look),
        (Action::BuildImage, "Build Image", marshal_view::Look::Solid)
    );
    assert!(banner.lines.is_empty() && banner.link.is_none());

    let view = on(WINDOWS, snapshot("building", "", vec![linux("missing")]));
    assert_eq!(
        step(&view, "Runner image"),
        ("Next: ", "Building: 9 min 0 s so far.".to_string())
    );
    let banner = setup(&view).expect("the list");
    assert_eq!(
        banner.action.as_ref().map(|action| action.label.as_str()),
        Some("Stop the Build")
    );
    assert_eq!(
        banner.lines,
        [format!(
            "Docker's output goes to the log in {}.",
            WINDOWS.log_folder
        )]
    );
    let link = banner.link.as_ref().expect("Open Log Folder");
    assert_eq!(
        (link.label.as_str(), &link.opens),
        ("Open Log Folder", &Destination::LogFolder)
    );

    let view = on(
        MACOS,
        snapshot("building", "", vec![linux("missing"), macos("ready")]),
    );
    assert_eq!(
        banner_lines(&view),
        [format!(
            "Tart's output goes to the log in {}.",
            MACOS.log_folder
        )]
    );
}

fn banner_lines(view: &View) -> Vec<String> {
    setup(view).expect("the list").lines.clone()
}

/// a build that names the golden VMs it covers, each with its outcome.
fn named(value: &mut Value, linux: &str, macos: &str) {
    value["agent"]["build"]["golden_vms"] = json!([
        {"name": "actions-runner:local", "outcome": linux},
        {"name": "golden macOS VM", "outcome": macos},
    ]);
}

#[test]
fn the_golden_vms_step_sums_the_golden_vms_the_configuration_needs() {
    let not_built = |linux_outcome: &str, macos_outcome: &str| {
        let value = snapshot(
            "stopped",
            "by_you",
            vec![linux(linux_outcome), macos(macos_outcome)],
        );
        step(&on(MACOS, value), "Golden VMs")
    };
    let choose = " Choose Build Image.";
    assert_eq!(
        not_built("missing", "missing"),
        ("Next: ", format!("Neither golden VM is built yet.{choose}"))
    );
    assert_eq!(
        not_built("ready", "missing"),
        (
            "Next: ",
            format!("The golden macOS VM is not built yet.{choose}")
        )
    );
    assert_eq!(
        not_built("missing", "ready"),
        (
            "Next: ",
            format!("The Linux golden VM is not built yet.{choose}")
        )
    );
    // a golden VM no pool uses does not count, so the one that is used has its own words
    assert_eq!(
        not_built("unused", "missing"),
        ("Next: ", format!("Not built yet.{choose}"))
    );
    assert_eq!(
        not_built("missing", "unused"),
        ("Next: ", format!("Not built yet.{choose}"))
    );
}

#[test]
fn a_build_in_progress_wins_over_a_golden_vm_that_is_not_built_yet() {
    let building = |linux_outcome: &str, macos_outcome: &str| {
        let mut value = snapshot("building", "", vec![linux("missing"), macos("missing")]);
        named(&mut value, linux_outcome, macos_outcome);
        step(&on(MACOS, value), "Golden VMs").1
    };
    // the other golden VM may be ready or waiting in the build's list while its check still
    // reads missing, and the step does not offer to build it
    assert_eq!(
        building("building", "not_started"),
        "Building the Linux golden VM: 9 min 0 s so far."
    );
    assert_eq!(
        building("ready", "building"),
        "Building the golden macOS VM: 9 min 0 s so far."
    );
    assert_eq!(
        building("building", "building"),
        "Building the golden VMs: 9 min 0 s so far."
    );
    // a build that names no golden VM covers every golden VM that is missing: an older agent's,
    // or the app's own Build before the agent has answered
    let unnamed = snapshot("building", "", vec![linux("missing"), macos("missing")]);
    assert_eq!(
        step(&on(MACOS, unnamed), "Golden VMs").1,
        "Building the golden VMs: 9 min 0 s so far."
    );
    let stopped = snapshot_of(snapshot(
        "stopped",
        "by_you",
        vec![linux("missing"), macos("missing")],
    ));
    let pending = Pending {
        kind: PendingKind::Build,
        since_ms: at(3, 51, 30),
    };
    let view = build(
        &Input::new(Connection::Connected, Some(&stopped), clock_at(3, 52, 0))
            .words(MACOS)
            .pending(Some(pending)),
    );
    assert_eq!(
        step(&view, "Golden VMs").1,
        "Building the golden VMs: 30 s so far."
    );
    // with one golden VM needed, its words are the image's own
    let mut one = snapshot("building", "", vec![linux("unused"), macos("missing")]);
    one["agent"]["build"]["golden_vms"] =
        json!([{"name": "golden macOS VM", "outcome": "building"}]);
    assert_eq!(
        step(&on(MACOS, one), "Golden VMs").1,
        "Building: 9 min 0 s so far."
    );
}

#[test]
fn the_runner_image_step_stops_while_the_first_build_is_stopped() {
    let value = snapshot_of(snapshot("building", "", vec![linux("missing")]));
    let pending = Pending {
        kind: PendingKind::StopBuild,
        since_ms: at(3, 52, 0),
    };
    let view =
        build(&Input::new(Connection::Connected, Some(&value), now()).pending(Some(pending)));
    assert_eq!(
        step(&view, "Runner image"),
        ("Next: ", "Stopping the build. Up to 30 s.".to_string())
    );
}

/// the Tokens step of a configuration with these repositories and organisations, by whether
/// each has its token.
fn tokens(repositories: &[bool], organisations: &[bool]) -> (&'static str, String) {
    let mut value = snapshot("stopped", "by_you", vec![linux("missing")]);
    value["repositories"] = repositories
        .iter()
        .enumerate()
        .map(|(at, has)| json!({"repository": format!("owner/r{at}"), "has_token": has, "pools": [format!("r{at}")]}))
        .collect();
    value["organizations"] = organisations
        .iter()
        .enumerate()
        .map(|(at, has)| json!({"organization": format!("org{at}"), "has_token": has, "pools": [format!("o{at}")]}))
        .collect();
    step(&on(WINDOWS, value), "Tokens")
}

#[test]
fn the_tokens_step_counts_the_owners_with_no_token_in_the_singular_and_the_plural() {
    let (set, unset) = (true, false);
    for (repositories, organisations, words) in [
        (
            vec![unset, set],
            vec![],
            "1 repository has no token. Set it on Tokens.",
        ),
        (
            vec![unset, unset, unset],
            vec![],
            "3 repositories have no token. Set them on Tokens.",
        ),
        (
            vec![],
            vec![unset],
            "1 organisation has no token. Set it on Tokens.",
        ),
        (
            vec![],
            vec![unset, unset],
            "2 organisations have no token. Set them on Tokens.",
        ),
        (
            vec![unset, unset],
            vec![unset],
            "2 repositories and 1 organisation have no token. Set them on Tokens.",
        ),
        (
            vec![unset],
            vec![unset, set],
            "1 repository and 1 organisation have no token. Set them on Tokens.",
        ),
    ] {
        // the image step is next, so Tokens waits
        assert_eq!(
            tokens(&repositories, &organisations),
            ("Later: ", words.to_string())
        );
    }
}

#[test]
fn the_tokens_step_says_who_has_a_token_when_every_owner_has_one() {
    let (set, none) = (true, Vec::<bool>::new());
    assert_eq!(
        tokens(&[set, set], &none),
        ("Done: ", "Every repository has a token".to_string())
    );
    assert_eq!(
        tokens(&none, &[set]),
        ("Done: ", "Every organisation has a token".to_string())
    );
    assert_eq!(
        tokens(&[set], &[set]),
        (
            "Done: ",
            "Every repository and organisation has a token".to_string()
        )
    );
}

#[test]
fn the_count_leaves_the_list_out_and_counts_a_leftover_item_beside_it() {
    let alone = on(WINDOWS, snapshot("stopped", "no_configuration", Vec::new()));
    assert_eq!(list(&alone).region.count, None);
    assert_eq!(list(&alone).region.heading, "Messages");

    let mut value = snapshot("stopped", "by_you", vec![linux("missing")]);
    value["leftovers"] = json!([{"kind": "container", "name": "app-1-20261104031522114"}]);
    let beside = on(WINDOWS, value);
    let kinds: Vec<_> = beside.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::SetUp, BannerKind::ContainerLeft]);
    assert_eq!(list(&beside).region.count.as_deref(), Some("1 warning"));
}

#[test]
fn leftovers_stand_as_their_own_item_while_the_list_replaces_the_stop_message() {
    let leftovers = json!([
        {"kind": "container", "name": "app-1-20261104031522114"},
        {"kind": "container", "name": "app-2-20261104031522115"},
    ]);
    let mut value = snapshot("stopped", "by_you", vec![linux("missing")]);
    value["leftovers"] = leftovers.clone();
    let view = on(WINDOWS, value);
    let item = view.banners()[1];
    assert_eq!(item.kind, BannerKind::ContainerLeft);
    assert_eq!(item.heading, "Some containers could not be removed");
    assert_eq!(item.tone, Tone::Warning);
    assert_eq!(
        item.lines,
        [
            "app-1-20261104031522114 and app-2-20261104031522115 remain; the next start removes them. The log in %LOCALAPPDATA%\\marshal\\logs\\ says why."
        ]
    );
    assert_eq!(
        item.link.as_ref().map(|link| link.label.as_str()),
        Some("Open Log Folder")
    );
    assert_eq!(
        list(&view)
            .image_card
            .leftovers
            .as_ref()
            .map(|each| each.lines.len()),
        Some(2)
    );

    // where the list does not show, the stop message folds the leftovers in as it did
    let mut value = snapshot("stopped", "by_you", vec![linux("ready")]);
    value["leftovers"] = leftovers;
    let view = on(WINDOWS, value);
    let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::StoppedByYou]);
    assert_eq!(
        first_banner(&view).heading,
        "Runners stopped by you; some containers could not be removed"
    );
}

#[test]
fn a_golden_vm_that_does_not_match_keeps_the_stop_message_with_the_leftovers_folded_in_once() {
    let mut value = snapshot(
        "stopped",
        "by_you",
        vec![linux("mismatch"), macos("missing")],
    );
    value["leftovers"] = json!([{"kind": "vm", "name": "app-1-20261104031522114"}]);
    let kinds: Vec<_> = on(MACOS, value)
        .banners()
        .iter()
        .map(|banner| banner.kind)
        .collect();
    assert_eq!(kinds[0], BannerKind::StoppedByYou);
    assert!(!kinds.contains(&BannerKind::ContainerLeft), "{kinds:?}");
}

#[test]
fn the_list_replaces_the_stop_message_the_not_started_at_launch_line_and_the_no_token_item() {
    let mut value = snapshot("stopped", "by_you", vec![linux("missing")]);
    value["agent"]["reason"]["message"] = json!(marshal_cli::agent::machine::NOT_STARTED_AT_LAUNCH);
    value["repositories"] =
        json!([{"repository": "owner/app", "has_token": false, "pools": ["app"]}]);
    let view = on(WINDOWS, value);
    let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::SetUp]);
    assert_eq!(
        step(&view, "Tokens").1,
        "1 repository has no token. Set it on Tokens."
    );
}

/// the live region's words for each snapshot in turn, a second apart from 03:52:00.
fn announced(words: HostWords, values: Vec<Value>) -> Vec<Vec<String>> {
    let mut announcer = Announcer::new();
    values
        .into_iter()
        .enumerate()
        .map(|(second, value)| {
            let at_ms = at(3, 52, 0) + second as u64 * 1_000;
            let snapshot = snapshot_of(value);
            let view = build(
                &Input::new(
                    Connection::Connected,
                    Some(&snapshot),
                    marshal_view::Clock::new(at_ms, 0),
                )
                .words(words),
            );
            announcer.update(&view, at_ms).messages
        })
        .collect()
}

#[test]
fn the_list_is_announced_with_its_next_step_once_and_again_when_the_next_step_changes() {
    let running = snapshot("running", "", vec![linux("ready")]);
    let no_configuration = snapshot("stopped", "no_configuration", Vec::new());
    let not_built = snapshot("stopped", "by_you", vec![linux("missing")]);
    let building = snapshot("building", "", vec![linux("missing")]);
    let said = announced(
        WINDOWS,
        vec![
            running,
            no_configuration.clone(),
            no_configuration,
            not_built.clone(),
            not_built,
            building.clone(),
            building,
        ],
    );
    assert_eq!(
        said[0],
        Vec::<String>::new(),
        "the first view is the baseline"
    );
    assert_eq!(
        said[1],
        [format!(
            "Set up Marshal. Next: Configuration, {PATH} does not exist. Create it as Marshal's \
             operations document describes, then choose Start All."
        )],
        "the list stands for the summary that changes with it"
    );
    assert!(
        said[2].is_empty(),
        "not again while it shows: {:?}",
        said[2]
    );
    assert_eq!(
        said[3],
        ["Set up Marshal. Next: Runner image, Not built yet. Choose Build Image."],
        "a new next step is announced"
    );
    assert!(said[4].is_empty());
    // Not built to Building keeps the same next step, so the list is not said again
    assert_eq!(said[5], Vec::<String>::new());
    assert!(
        said[6].is_empty(),
        "elapsed time does not announce it again"
    );
}

#[test]
fn a_summary_that_changes_while_the_list_stays_is_still_said() {
    let not_built = snapshot("stopped", "by_you", vec![linux("missing")]);
    let building = snapshot("building", "", vec![linux("missing")]);
    let mut announcer = Announcer::new();
    let mut update = |value: Value, second: u64| {
        let snapshot = snapshot_of(value);
        let at_ms = at(3, 52, 0) + second * 1_000;
        let view = build(&Input::new(
            Connection::Connected,
            Some(&snapshot),
            marshal_view::Clock::new(at_ms, 0),
        ));
        (
            view.summary.spoken.clone(),
            announcer.update(&view, at_ms).messages,
        )
    };
    update(not_built, 0);
    let (spoken, said) = update(building, 10);
    assert_eq!(spoken, "Building the runner image");
    assert_eq!(said, ["Building the runner image"]);
}

#[test]
fn a_first_build_stopped_early_shows_the_list_with_the_stopped_build_beside_it() {
    let mut value = snapshot("stopped", "by_you", vec![linux("missing")]);
    value["agent"]["since"] = json!(at(3, 45, 0));
    value["agent"]["build"] = json!({
        "started": at(3, 43, 0), "outcome": "cancelled", "finished": at(3, 45, 0),
        "message": "the build was cancelled"
    });
    let view = on(WINDOWS, value);
    let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::SetUp, BannerKind::BuildStopped]);
}

#[test]
fn a_configuration_with_no_pools_is_refused_with_the_agents_line_under_the_not_valid_heading() {
    let mut value = snapshot("stopped", "invalid_configuration", vec![linux("missing")]);
    value["configuration"]["status"] = json!("invalid");
    value["configuration"]["problems"] = json!(["line 1: pool: required key is missing"]);
    let view = on(WINDOWS, value);
    let banner = first_banner(&view);
    assert_eq!(banner.kind, BannerKind::InvalidConfiguration);
    assert_eq!(banner.heading, "Stopped: the configuration is not valid");
    assert_eq!(
        banner.lines,
        [
            "line 1: pool: required key is missing".to_string(),
            format!("Fix {PATH}, then choose Start All."),
        ]
    );
}

#[test]
fn an_unreadable_configuration_file_keeps_the_not_valid_heading_with_the_agents_line() {
    let mut value = snapshot("stopped", "invalid_configuration", vec![linux("missing")]);
    value["configuration"]["status"] = json!("unreadable");
    value["configuration"]["problems"] =
        json!(["config.toml could not be read: permission denied"]);
    let view = on(WINDOWS, value);
    let banner = first_banner(&view);
    assert_eq!(banner.heading, "Stopped: the configuration is not valid");
    assert_eq!(
        banner.lines,
        [
            "config.toml could not be read: permission denied".to_string(),
            format!("Fix {PATH}, then choose Start All."),
        ]
    );
    assert_eq!(
        view.summary.line,
        "Stopped since today 03:41 · the configuration is not valid"
    );
}

#[test]
fn the_list_serialises_its_steps_and_no_other_message_does() {
    let view = on(
        WINDOWS,
        snapshot("stopped", "by_you", vec![linux("missing")]),
    );
    let json = serde_json::to_value(&view).expect("the view serialises");
    let region = &json["window"]["body"]["region"];
    assert_eq!(region["state"]["kind"], "set_up");
    assert_eq!(region["state"]["tone_word"], "Note: ");
    assert_eq!(
        region["state"]["steps"][1],
        json!({
            "name": "Runner image",
            "progress": "next",
            "progress_word": "Next: ",
            "state": "Not built yet. Choose Build Image."
        })
    );
    let calm = on(WINDOWS, snapshot("stopped", "by_you", vec![linux("ready")]));
    let json = serde_json::to_value(&calm).expect("the view serialises");
    assert!(
        json["window"]["body"]["region"]["state"]
            .get("steps")
            .is_none()
    );
}
