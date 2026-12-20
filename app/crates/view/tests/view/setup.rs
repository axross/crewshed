//! the setup list of a first run: when it shows, its steps, what the region's count leaves out,
//! what it is announced as, and the messages of a file with no pool and of a file that cannot
//! be read, which it does not replace.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{
    Action, Announcer, Banner, BannerKind, Connection, HostWords, Input, MACOS, Pending,
    PendingKind, Tone, View, WINDOWS, build,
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

/// a snapshot of an agent stopped for lack of a configuration, with no image listed.
fn no_configuration() -> Value {
    snapshot("stopped", "no_configuration", Vec::new())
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

/// one row of the table: a stop and the images' outcomes on each host, and the message that
/// leads the region.
struct Row {
    name: &'static str,
    state: &'static str,
    code: &'static str,
    /// how the latest build ended, when it is not the one that runs.
    build: Option<&'static str>,
    windows: &'static str,
    mac: [&'static str; 2],
    /// the kind of the state message, or none for a state with no message at all.
    leads: Option<BannerKind>,
}

const fn row(
    (name, state, code): (&'static str, &'static str, &'static str),
    windows: &'static str,
    mac: [&'static str; 2],
    leads: Option<BannerKind>,
) -> Row {
    Row {
        name,
        state,
        code,
        build: None,
        windows,
        mac,
        leads,
    }
}

/// which message leads the region, by stop code and by the images' states, on both hosts, with
/// every token set. Only a missing configuration shows the setup list: whatever the images are,
/// every other stop keeps its own message.
#[rustfmt::skip]
fn table() -> Vec<Row> {
    use BannerKind::*;
    let (m, none) = (["missing", "missing"], ["none", "none"]);
    let by_you = |name| (name, "stopped", "by_you");
    let unusable = |name| (name, "stopped", "image_unusable");
    let stopped = |name, code| (name, "stopped", code);
    let state = |name, state| (name, state, "");
    vec![
        row(stopped("no configuration", "no_configuration"), "none", none, Some(SetUp)),
        row(stopped("no configuration, an image listed", "no_configuration"), "ready", ["ready", "ready"], Some(SetUp)),
        row(stopped("no configuration, the image missing", "no_configuration"), "missing", m, Some(SetUp)),
        row(unusable("cannot run jobs, none built"), "missing", m, Some(ImageCannotRunJobs)),
        row(by_you("stopped by you, none built"), "missing", m, Some(StoppedByYou)),
        row(state("the first build", "building"), "missing", m, Some(Building)),
        row(by_you("stopped by you, does not match"), "mismatch", ["mismatch", "mismatch"], Some(StoppedByYou)),
        row(unusable("an image that does not match"), "mismatch", ["mismatch", "ready"], Some(ImageCannotRunJobs)),
        row(unusable("cannot run jobs, one built"), "ready", ["ready", "ready"], Some(ImageCannotRunJobs)),
        row(by_you("stopped by you, out of date"), "old", ["old", "ready"], Some(StoppedByYou)),
        row(by_you("stopped by you, built"), "ready", ["ready", "ready"], Some(StoppedByYou)),
        row(by_you("stopped by you, not checked"), "unchecked", ["unchecked", "unchecked"], Some(StoppedByYou)),
        row(by_you("stopped by you, none listed"), "none", none, Some(StoppedByYou)),
        row(state("a rebuild of one that is built", "building"), "ready", ["ready", "ready"], Some(Building)),
        row(stopped("a build failed", "image_build_failed"), "missing", m, Some(BuildFailed)),
        row(stopped("the runtime core failed too often", "restart_limit"), "missing", m, Some(RestartLimit)),
        row(stopped("a sleep", "slept"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("a network change", "network_changed"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("resumed too often", "resumed_too_often"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("an invalid configuration", "invalid_configuration"), "missing", m, Some(InvalidConfiguration)),
        row(stopped("an invalid configuration, none listed", "invalid_configuration"), "none", none, Some(InvalidConfiguration)),
        row(stopped("no pool could start", "no_pool_started"), "missing", m, Some(NoPoolStarted)),
        row(stopped("a code this reader does not know", "an_unknown_code"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("a stop with no reason", ""), "missing", m, Some(StoppedForAnotherReason)),
        row(state("running", "running"), "missing", m, None),
        row(state("resuming", "resuming"), "missing", m, Some(Starting)),
        row(state("stopping", "stopping"), "missing", m, Some(Stopping)),
        row(state("quitting", "quitting"), "missing", m, Some(Quitting)),
        row(state("a state this reader does not know", "an_unknown_state"), "missing", m, Some(UnknownState)),
        Row { build: Some("failed"), ..row(by_you("stopped by you, the latest build failed"), "missing", m, Some(StoppedByYou)) },
        Row { build: Some("cancelled"), ..row(by_you("stopped by you, the build stopped"), "missing", m, Some(StoppedByYou)) },
    ]
}

#[test]
fn the_list_shows_for_a_missing_configuration_only_and_every_other_state_keeps_its_message() {
    let mut mismatches = Vec::new();
    for words in [WINDOWS, MACOS] {
        for row in table() {
            let mut value = snapshot(row.state, row.code, images(&words, row.windows, row.mac));
            if let Some(outcome) = row.build {
                value["agent"]["build"] = json!({
                    "started": at(3, 43, 0), "outcome": outcome, "finished": at(3, 45, 0)
                });
            }
            let view = on(words, value);
            let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
            let label = format!("{} on {}", row.name, words.log_folder);
            if kinds.first() != row.leads.as_ref() {
                mismatches.push(format!("{label}: {kinds:?}"));
            }
            // the list is the one state message, and never an item
            let lists = kinds
                .iter()
                .filter(|kind| **kind == BannerKind::SetUp)
                .count();
            if lists != usize::from(row.leads == Some(BannerKind::SetUp)) {
                mismatches.push(format!("{label}: {lists} lists in {kinds:?}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn the_list_never_shows_while_contact_is_lost_or_no_agent_answers() {
    let snapshot = snapshot_of(no_configuration());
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
    let snapshot = snapshot_of(no_configuration());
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

#[test]
fn the_steps_are_four_in_order_and_the_configuration_is_next_whatever_the_images_are() {
    let first_step = format!(
        "{PATH} does not exist. Create it as Marshal's operations document describes, then \
         choose Start All."
    );
    for (words, image) in [(WINDOWS, "Runner image"), (MACOS, "Golden VMs")] {
        for listed in [Vec::new(), vec![linux("ready"), macos("ready")]] {
            let view = on(words, snapshot("stopped", "no_configuration", listed));
            assert_eq!(
                steps(&view),
                [
                    ("Next: ", "Configuration", first_step.clone()),
                    ("Later: ", image, NOT_KNOWN.to_string()),
                    ("Later: ", "Tokens", NOT_KNOWN.to_string()),
                    ("Later: ", "Start All", "Not started yet".to_string()),
                ]
            );
        }
    }
}

#[test]
fn start_all_is_never_next_and_the_configuration_step_has_no_action() {
    let view = on(WINDOWS, no_configuration());
    let banner = setup(&view).expect("the list");
    assert!(banner.action.is_none());
    assert!(banner.link.is_none());
    assert!(banner.lines.is_empty());
    assert_eq!(banner.tone, Tone::Neutral);
    assert_eq!(banner.tone_word, "Note: ");
    assert_eq!(banner.heading, "Set up Marshal");
    // the header's own Start All stays the solid action
    assert_eq!(
        header(&view, &Action::StartAll).look,
        marshal_view::Look::Solid
    );
}

#[test]
fn a_migration_waiting_for_the_next_start_keeps_its_instruction_in_the_configuration_step() {
    let mut value = no_configuration();
    value["configuration"]["status"] = json!("missing");
    value["configuration"]["migration"] = json!({"state": "pending"});
    let view = on(WINDOWS, value);
    assert_eq!(
        steps(&view)[0].2,
        format!(
            "{PATH} does not exist. Marshal migrates config.json when it next starts: quit \
             Marshal and launch it again."
        )
    );
}

#[test]
fn the_count_leaves_the_list_out_and_counts_a_leftover_item_beside_it() {
    let alone = on(WINDOWS, no_configuration());
    assert_eq!(list(&alone).region.count, None);
    assert_eq!(list(&alone).region.heading, "Messages");

    let mut value = no_configuration();
    value["leftovers"] = json!([{"kind": "container", "name": "app-1-20261104031522114"}]);
    let beside = on(WINDOWS, value);
    let kinds: Vec<_> = beside.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::SetUp, BannerKind::ContainerLeft]);
    assert_eq!(list(&beside).region.count.as_deref(), Some("1 warning"));
}

/// the live region's words for each snapshot in turn, a second apart from 03:52:00.
fn announced(values: Vec<Value>) -> Vec<Vec<String>> {
    let mut announcer = Announcer::new();
    values
        .into_iter()
        .enumerate()
        .map(|(second, value)| {
            let at_ms = at(3, 52, 0) + second as u64 * 1_000;
            let snapshot = snapshot_of(value);
            let view = build(&Input::new(
                Connection::Connected,
                Some(&snapshot),
                marshal_view::Clock::new(at_ms, 0),
            ));
            announcer.update(&view, at_ms).messages
        })
        .collect()
}

#[test]
fn the_list_is_announced_with_its_next_step_once_and_stands_for_the_summary() {
    let running = snapshot("running", "", vec![linux("ready")]);
    let said = announced(vec![running, no_configuration(), no_configuration()]);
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
    let view = on(WINDOWS, no_configuration());
    let json = serde_json::to_value(&view).expect("the view serialises");
    let region = &json["window"]["body"]["region"];
    assert_eq!(region["state"]["kind"], "set_up");
    assert_eq!(region["state"]["tone_word"], "Note: ");
    assert_eq!(
        region["state"]["steps"][1],
        json!({
            "name": "Runner image",
            "progress": "later",
            "progress_word": "Later: ",
            "state": NOT_KNOWN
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
