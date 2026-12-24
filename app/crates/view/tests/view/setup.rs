//! the setup list of a first run: when it shows, its steps, what it takes the place of, what
//! the region's count leaves out, what it is announced as, and the messages of a file with no
//! pool and of a file that cannot be read, which it does not replace.

use crewshed_core::agent::machine::NOT_STARTED_AT_LAUNCH;
use crewshed_core::agent::snapshot::Snapshot;
use crewshed_view::{
    Action, Announcer, Banner, BannerKind, Connection, HostWords, Input, Look, MACOS, Pending,
    PendingKind, Tone, View, WINDOWS, build,
};
use serde_json::{Value, json};

use crate::images::image;
use crate::support::*;

const PATH: &str = r"C:\Users\<user>\AppData\Local\crewshed\config.toml";
const NOT_KNOWN: &str = "Not known until the configuration is read";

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
    let listed = if *words == WINDOWS {
        vec![("w", windows)]
    } else {
        vec![("l", mac[0]), ("m", mac[1])]
    };
    listed
        .into_iter()
        .filter(|(_, state)| *state != "none")
        .map(|(kind, state)| image(&format!("{kind}:{state}")))
        .collect()
}

/// one row of the table: a stop and the images' outcomes on each host, and the message that
/// leads the region.
struct Row {
    name: &'static str,
    state: &'static str,
    code: &'static str,
    /// how the latest build ended, when it is not the one that runs.
    build: Option<&'static str>,
    /// the golden VMs the build that runs names, with how each stands.
    golden_vms: &'static [(&'static str, &'static str)],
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
        golden_vms: &[],
        windows,
        mac,
        leads,
    }
}

/// which message leads the region, by stop code and by the images' states, on both hosts, with
/// every token set. A missing configuration shows the setup list whatever the images are; a stop
/// by the user, one for an image that cannot run jobs and a build show it while no image exists;
/// every other state keeps its own message.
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
        row(stopped("no configuration, an image listed", "no_configuration"), "ok", ["ok", "ok"], Some(SetUp)),
        row(stopped("no configuration, the image missing", "no_configuration"), "missing", m, Some(SetUp)),
        row(unusable("cannot run jobs, none built"), "missing", m, Some(SetUp)),
        row(by_you("stopped by you, none built"), "missing", m, Some(SetUp)),
        row(state("the first build", "building"), "missing", m, Some(SetUp)),
        // on the Mac one golden VM the configuration needs is enough to be without an image, and
        // a golden VM no pool uses is not needed; Windows' image stands beside each as missing
        row(by_you("the golden macOS VM not built"), "missing", ["ok", "missing"], Some(SetUp)),
        row(by_you("the Linux golden VM not built"), "missing", ["missing", "ok"], Some(SetUp)),
        row(by_you("macOS pools only, not built"), "missing", ["unused", "missing"], Some(SetUp)),
        row(by_you("Linux pools only, not built"), "missing", ["missing", "unused"], Some(SetUp)),
        row(by_you("none needed"), "unused", ["unused", "unused"], Some(StoppedByYou)),
        row(by_you("one mismatched, one missing"), "mismatch", ["mismatch", "missing"], Some(StoppedByYou)),
        row(unusable("one missing, one mismatched"), "mismatch", ["missing", "mismatch"], Some(ImageCannotRunJobs)),
        row(state("a rebuild of one that does not match", "building"), "mismatch", ["mismatch", "missing"], Some(Building)),
        row(by_you("stopped by you, does not match"), "mismatch", ["mismatch", "mismatch"], Some(StoppedByYou)),
        row(unusable("an image that does not match"), "mismatch", ["mismatch", "ok"], Some(ImageCannotRunJobs)),
        row(unusable("cannot run jobs, one built"), "ok", ["ok", "ok"], Some(ImageCannotRunJobs)),
        row(by_you("stopped by you, out of date"), "old", ["old", "ok"], Some(StoppedByYou)),
        row(by_you("stopped by you, built"), "ok", ["ok", "ok"], Some(StoppedByYou)),
        row(by_you("stopped by you, not checked"), "unchecked", ["unchecked", "unchecked"], Some(StoppedByYou)),
        row(by_you("stopped by you, none listed"), "none", none, Some(StoppedByYou)),
        row(state("a rebuild of one that is built", "building"), "ok", ["ok", "ok"], Some(Building)),
        row(stopped("a build failed", "image_build_failed"), "missing", m, Some(BuildFailed)),
        row(stopped("the runtime core failed too often", "restart_limit"), "missing", m, Some(RestartLimit)),
        row(stopped("a sleep", "slept"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("a network change", "network_changed"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("resumed too often", "resumed_too_often"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("an invalid configuration", "invalid_configuration"), "missing", m, Some(InvalidConfiguration)),
        row(stopped("an invalid configuration, none listed", "invalid_configuration"), "none", none, Some(InvalidConfiguration)),
        row(stopped("no pool could start", "no_pool_started"), "missing", m, Some(NoPoolStarted)),
        row(stopped("the other product runs", concat!("mar", "shal_running")), "missing", m, Some(MarshalRunning)),
        row(stopped("a code this reader does not know", "an_unknown_code"), "missing", m, Some(StoppedForAnotherReason)),
        row(stopped("a stop with no reason", ""), "missing", m, Some(StoppedForAnotherReason)),
        row(state("running", "running"), "missing", m, None),
        row(state("resuming", "resuming"), "missing", m, Some(Starting)),
        row(state("stopping", "stopping"), "missing", m, Some(Stopping)),
        row(state("quitting", "quitting"), "missing", m, Some(Quitting)),
        row(state("a state this reader does not know", "an_unknown_state"), "missing", m, Some(UnknownState)),
        Row { build: Some("failed"), ..row(by_you("stopped by you, the latest build failed"), "missing", m, Some(StoppedByYou)) },
        // an image the build failed on keeps the list away while it still runs on the other
        Row { golden_vms: &[(LINUX_VM, "failed"), (MACOS_VM, "building")], ..row(state("a build whose Linux golden VM failed", "building"), "mismatch", m, Some(Building)) },
        Row { build: Some("cancelled"), ..row(by_you("stopped by you, the build stopped"), "missing", m, Some(SetUp)) },
    ]
}

#[test]
fn the_list_shows_by_stop_code_and_by_whether_an_image_exists_and_the_rest_keep_their_messages() {
    let mut mismatches = Vec::new();
    for words in [WINDOWS, MACOS] {
        for row in table() {
            let mut value = snapshot(row.state, row.code, images(&words, row.windows, row.mac));
            if let Some(outcome) = row.build {
                value["agent"]["build"] = json!({
                    "started": at(3, 43, 0), "outcome": outcome, "finished": at(3, 45, 0)
                });
            }
            if !row.golden_vms.is_empty() {
                let golden_vms = row.golden_vms.iter();
                value["agent"]["build"]["golden_vms"] = golden_vms
                    .map(|(name, outcome)| json!({"name": name, "outcome": outcome}))
                    .collect();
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
            cause: crewshed_view::Cause::Dropped,
        },
        Connection::StartingCrewshed,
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
        "{PATH} does not exist. Create it as Crewshed's operations document describes, then \
         choose Start All."
    );
    for (words, image_step) in [(WINDOWS, "Runner image"), (MACOS, "Golden VMs")] {
        for listed in [Vec::new(), vec![image("l:ok"), image("m:ok")]] {
            let view = on(words, snapshot("stopped", "no_configuration", listed));
            assert_eq!(
                steps(&view),
                [
                    ("Next: ", "Configuration", first_step.clone()),
                    ("Later: ", image_step, NOT_KNOWN.to_string()),
                    ("Later: ", "Tokens", NOT_KNOWN.to_string()),
                    ("Later: ", "Start All", "Not started yet".to_string()),
                ]
            );
        }
    }
}

fn step(view: &View, name: &str) -> (&'static str, String) {
    let (word, _, state) = steps(view)
        .into_iter()
        .find(|(_, step, _)| *step == name)
        .expect("a step of that name");
    (word, state)
}

/// a first run stopped by the user, with these images.
fn stopped_with(images: &[&str]) -> Value {
    let images = images.iter().map(|token| image(token)).collect();
    snapshot("stopped", "by_you", images)
}

/// a first run whose build started at 03:43, naming `golden_vms` by the outcome each has.
fn building_with(images: &[&str], golden_vms: &[(&str, &str)]) -> Value {
    let images = images.iter().map(|token| image(token)).collect();
    let mut value = snapshot("building", "", images);
    if !golden_vms.is_empty() {
        value["agent"]["build"]["golden_vms"] = golden_vms
            .iter()
            .map(|(name, outcome)| json!({"name": name, "outcome": outcome}))
            .collect();
    }
    value
}

const LINUX_VM: &str = "actions-runner:local";
const MACOS_VM: &str = "golden macOS VM";

#[test]
fn once_the_file_is_read_the_runner_image_is_next_with_build_image() {
    let mut value = stopped_with(&["w:missing"]);
    assert_eq!(
        step(&on(WINDOWS, value.clone()), "Configuration"),
        ("Done: ", "Read".to_string()),
        "a snapshot that names no configuration in use, as the recorded fixtures do, gives the \
         step no time to say"
    );
    value["configuration"]["in_use"] = json!({"source": "file", "read_at": at(3, 15, 0)});
    let view = on(WINDOWS, value);
    assert_eq!(
        steps(&view),
        [
            ("Done: ", "Configuration", "Read today 03:15".to_string()),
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
    let banner = setup(&view).expect("the list");
    let action = banner.action.as_ref().expect("Build Image");
    assert_eq!(
        (&action.action, action.label.as_str(), action.look),
        (&Action::BuildImage, "Build Image", Look::Solid)
    );
    assert!(banner.lines.is_empty() && banner.link.is_none());
    assert_eq!(header(&view, &Action::StartAll).look, Look::Neutral);
}

#[test]
fn the_first_build_carries_a_neutral_stop_the_build_and_the_log_folder() {
    for (words, images, engine) in [
        (WINDOWS, vec!["w:missing"], "Docker"),
        (MACOS, vec!["l:missing", "m:unused"], "Tart"),
    ] {
        let view = on(words, building_with(&images, &[]));
        let banner = setup(&view).expect("the list");
        assert_eq!(steps(&view)[1].2, "Building: 9 min 0 s so far.");
        let stop = banner.action.as_ref().expect("Stop the Build");
        assert_eq!(
            (&stop.action, stop.label.as_str(), stop.look),
            (&Action::StopBuild, "Stop the Build", Look::Neutral)
        );
        assert!(stop.available && stop.confirmation.is_some());
        let folder = words.log_folder;
        assert_eq!(
            banner.lines,
            [format!("{engine}'s output goes to the log in {folder}.")]
        );
        assert_eq!(
            banner.link.as_ref().map(|link| link.label.as_str()),
            Some("Open Log Folder")
        );
    }
}

#[test]
fn the_golden_vms_step_names_the_one_not_built_or_says_neither_is() {
    for (images, words) in [
        (["l:missing", "m:missing"], "Neither golden VM is built yet"),
        (
            ["l:ok", "m:missing"],
            "The golden macOS VM is not built yet",
        ),
        (
            ["l:missing", "m:ok"],
            "The Linux golden VM is not built yet",
        ),
        // a golden VM no pool uses is not counted, so the one in use has the plain words
        (["l:unused", "m:missing"], "Not built yet"),
        (["l:missing", "m:unused"], "Not built yet"),
    ] {
        assert_eq!(
            step(&on(MACOS, stopped_with(&images)), "Golden VMs"),
            ("Next: ", format!("{words}. Choose Build Image.")),
            "{images:?}"
        );
    }
}

#[test]
fn a_build_in_progress_names_the_golden_vms_it_is_on() {
    let of = |golden_vms: &[(&str, &str)]| {
        let value = building_with(&["l:missing", "m:missing"], golden_vms);
        step(&on(MACOS, value), "Golden VMs").1
    };
    let building = |what: &str| format!("Building {what}: 9 min 0 s so far.");
    // a golden VM that is built may still be missing by its check, which the agent reads again
    // once the build ends
    assert_eq!(
        of(&[(LINUX_VM, "ready"), (MACOS_VM, "building")]),
        building("the golden macOS VM")
    );
    assert_eq!(
        of(&[(LINUX_VM, "building"), (MACOS_VM, "not_started")]),
        building("the Linux golden VM")
    );
    // the agent reports the golden VM that waits behind the other as building too
    assert_eq!(
        of(&[(LINUX_VM, "building"), (MACOS_VM, "building")]),
        building("the golden VMs")
    );
    // a build that names none covers every golden VM that is missing: an older agent's, or
    // the app's own Build before the agent has answered
    assert_eq!(of(&[]), building("the golden VMs"));
    // a macOS pool added by a write, whose golden VM no check has answered for when the
    // build begins, is built while the snapshot lists the Linux one alone
    let unlisted = building_with(
        &["l:missing"],
        &[(LINUX_VM, "ready"), (MACOS_VM, "building")],
    );
    assert_eq!(
        step(&on(MACOS, unlisted), "Golden VMs").1,
        "Building: 9 min 0 s so far."
    );
    let stopped = snapshot_of(stopped_with(&["l:missing", "m:missing"]));
    let pending = Pending {
        kind: PendingKind::Build,
        since_ms: at(3, 51, 30),
    };
    let view = build(
        &Input::new(Connection::Connected, Some(&stopped), now())
            .words(MACOS)
            .pending(Some(pending)),
    );
    assert_eq!(
        step(&view, "Golden VMs").1,
        "Building the golden VMs: 30 s so far."
    );
}

#[test]
fn a_first_build_that_is_being_stopped_says_so_in_the_image_step() {
    let value = snapshot_of(building_with(&["w:missing"], &[]));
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
    let banner = setup(&view).expect("the list");
    let stop = banner.action.as_ref().expect("Stop the Build");
    assert_eq!(reason(stop), "Unavailable: the build is stopping.");
    assert_eq!(stop.look, Look::Neutral);
    assert!(banner.lines.is_empty() && banner.link.is_none());
}

#[test]
fn the_tokens_step_counts_the_owners_with_no_token_or_says_who_has_one() {
    let of = |repositories: &[bool], organisations: &[bool]| {
        let owners = |key: &str, tokens: &[bool]| -> Value {
            tokens
                .iter()
                .enumerate()
                .map(|(at, has)| json!({key: format!("owner{at}"), "has_token": has}))
                .collect()
        };
        let mut value = stopped_with(&["w:missing"]);
        value["repositories"] = owners("repository", repositories);
        value["organizations"] = owners("organization", organisations);
        step(&on(WINDOWS, value), "Tokens")
    };
    let (set, unset) = (true, false);
    // the image step is next, so the Tokens step is later whatever it says
    let missing = |words: &str| ("Later: ", words.to_string());
    assert_eq!(
        of(&[unset, set], &[]),
        missing("1 repository has no token. Set it on Tokens.")
    );
    assert_eq!(
        of(&[unset, unset, unset], &[]),
        missing("3 repositories have no token. Set them on Tokens.")
    );
    assert_eq!(
        of(&[], &[unset]),
        missing("1 organisation has no token. Set it on Tokens.")
    );
    assert_eq!(
        of(&[unset, unset], &[unset]),
        missing("2 repositories and 1 organisation have no token. Set them on Tokens.")
    );
    let done = |who: &str| ("Done: ", format!("Every {who} has a token"));
    assert_eq!(of(&[set, set], &[]), done("repository"));
    assert_eq!(of(&[], &[set]), done("organisation"));
    assert_eq!(of(&[set], &[set]), done("repository and organisation"));
}

#[test]
fn the_list_takes_the_place_of_the_not_started_line_and_of_the_no_token_item() {
    let mut value = stopped_with(&["w:missing"]);
    value["agent"]["reason"]["message"] = json!(NOT_STARTED_AT_LAUNCH);
    value["repositories"][0]["has_token"] = json!(false);
    let view = on(WINDOWS, value.clone());
    let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::SetUp]);
    assert!(setup(&view).expect("the list").lines.is_empty());
    // with an image, the stop's own message and the item are back
    value["images"] = json!([image("w:ok")]);
    let view = on(WINDOWS, value);
    let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds, [BannerKind::StoppedByYou, BannerKind::NoTokens]);
}

#[test]
fn what_the_stop_left_stands_as_its_own_item_while_the_list_replaces_the_stop_message() {
    for (words, images, leftovers, heading) in [
        (
            WINDOWS,
            vec!["w:missing"],
            json!([{"kind": "container", "name": "app-1"}]),
            "A container could not be removed",
        ),
        (
            MACOS,
            vec!["l:ok", "m:missing"],
            json!([{"kind": "vm", "name": "app-1"}, {"kind": "vm", "name": "app-2"}]),
            "Some VMs could not be removed",
        ),
        (
            MACOS,
            vec!["l:missing", "m:unused"],
            json!([
                {"kind": "vm_unconfigured_pool", "name": "old-1"},
                {"kind": "vm_unconfigured_pool", "name": "old-2"},
            ]),
            "Some VMs of pools no longer configured remain",
        ),
    ] {
        let mut value = stopped_with(&images);
        value["leftovers"] = leftovers;
        let view = on(words, value.clone());
        let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
        assert_eq!(kinds, [BannerKind::SetUp, BannerKind::ContainerLeft]);
        let item = view.banners()[1];
        assert_eq!((item.heading.as_str(), item.tone), (heading, Tone::Warning));
        assert_eq!(list(&view).region.count.as_deref(), Some("1 warning"));
        // an image that does not match keeps the stop's message, which folds them in once
        let mismatched = [image("w:mismatch"), image("l:mismatch"), image("m:missing")];
        value["images"] = if words == WINDOWS {
            json!([mismatched[0]])
        } else {
            json!([mismatched[1], mismatched[2]])
        };
        let view = on(words, value);
        let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
        assert!(kinds.contains(&BannerKind::StoppedByYou), "{kinds:?}");
        assert!(!kinds.contains(&BannerKind::ContainerLeft), "{kinds:?}");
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
    assert_eq!(banner.heading, "Set up Crewshed");
    // the header's own Start All stays the solid action
    assert_eq!(
        header(&view, &Action::StartAll).look,
        crewshed_view::Look::Solid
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
            "{PATH} does not exist. Crewshed migrates config.json when it next starts: quit \
             Crewshed and launch it again."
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
                crewshed_view::Clock::new(at_ms, 0),
            ));
            announcer.update(&view, at_ms).messages
        })
        .collect()
}

#[test]
fn the_list_is_announced_with_its_next_step_once_and_stands_for_the_summary() {
    let mut migration_waits = no_configuration();
    migration_waits["configuration"]["status"] = json!("missing");
    migration_waits["configuration"]["migration"] = json!({"state": "pending"});
    let said = announced(vec![
        load_json("running"),
        no_configuration(),
        no_configuration(),
        migration_waits,
    ]);
    assert_eq!(
        said[0],
        Vec::<String>::new(),
        "the first view is the baseline"
    );
    assert_eq!(
        said[1],
        [format!(
            "Set up Crewshed. Next: Configuration, {PATH} does not exist. Create it as Crewshed's \
             operations document describes, then choose Start All."
        )],
        "the list stands for the summary that changes with it"
    );
    assert!(
        said[2].is_empty(),
        "not again while it shows: {:?}",
        said[2]
    );
    assert!(
        said[3].is_empty(),
        "not again for other words of the same next step: {:?}",
        said[3]
    );
}

#[test]
fn the_list_is_announced_again_only_when_the_next_step_changes() {
    let said = announced(vec![
        no_configuration(),
        stopped_with(&["w:missing"]),
        building_with(&["w:missing"], &[]),
        building_with(&["w:missing"], &[]),
    ]);
    assert_eq!(
        said[1],
        ["Set up Crewshed. Next: Runner image, Not built yet. Choose Build Image."]
    );
    // the build keeps the same next step, so neither its start nor the time it has run says the
    // list again
    assert!(said[2].is_empty() && said[3].is_empty(), "{said:?}");
}

#[test]
fn a_summary_that_changes_while_the_list_stays_is_still_said() {
    let mut announcer = Announcer::new();
    let mut update = |value: Value, second: u64| {
        let snapshot = snapshot_of(value);
        let at_ms = at(3, 52, second);
        let view = build(&Input::new(
            Connection::Connected,
            Some(&snapshot),
            crewshed_view::Clock::new(at_ms, 0),
        ));
        announcer.update(&view, at_ms).messages
    };
    update(stopped_with(&["w:missing"]), 0);
    assert_eq!(
        update(building_with(&["w:missing"], &[]), 10),
        ["Building the runner image"]
    );
}

#[test]
fn a_configuration_with_no_pools_is_refused_with_the_agents_line_under_the_not_valid_heading() {
    let mut value = snapshot("stopped", "invalid_configuration", vec![image("w:missing")]);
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
    let mut value = snapshot("stopped", "invalid_configuration", vec![image("w:missing")]);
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
    let calm = on(WINDOWS, snapshot("stopped", "by_you", vec![image("w:ok")]));
    let json = serde_json::to_value(&calm).expect("the view serialises");
    assert!(
        json["window"]["body"]["region"]["state"]
            .get("steps")
            .is_none()
    );
}
