//! the window's wording for K1's configuration: a migration of `config.json`, the
//! last valid configuration while `config.toml` cannot be used, a migration that
//! failed, and one that waits for the next start.

use marshal_view::{
    Action, Announcer, Banner, BannerKind, Connection, HostWords, Input, Look, MACOS, Tone, View,
    WINDOWS, build,
};
use serde_json::json;

use crate::support::*;

const PATH: &str = r"C:\Users\<user>\AppData\Local\marshal\config.toml";

/// `running` with its configuration part replaced.
fn running_with(configuration: serde_json::Value) -> marshal_cli::agent::snapshot::Snapshot {
    patched("running", |value| {
        let mut configuration = configuration;
        configuration["path"] = PATH.into();
        value["configuration"] = configuration;
    })
}

/// the view of `snapshot` in the words of a host, with or without the agent offering the
/// editor.
fn view_with(
    snapshot: &marshal_cli::agent::snapshot::Snapshot,
    words: HostWords,
    editor: bool,
) -> View {
    build(
        &Input::new(Connection::Connected, Some(snapshot), now())
            .words(words)
            .editor(editor),
    )
}

/// the region's items about the configuration.
fn configuration_items(view: &View) -> Vec<&Banner> {
    list(view)
        .region
        .items
        .iter()
        .filter(|item| {
            matches!(
                item.kind,
                BannerKind::ConfigurationLastValid
                    | BannerKind::ConfigurationJson
                    | BannerKind::ConfigurationPending
            )
        })
        .collect()
}

/// the heading and the lines of each of the region's items about the configuration.
fn configuration_words(view: &View) -> Vec<(&str, &[String])> {
    configuration_items(view)
        .into_iter()
        .map(|item| (item.heading.as_str(), item.lines.as_slice()))
        .collect()
}

/// no configuration warning remains in the footer, which keeps its own configuration line.
fn assert_footer_has_no_configuration_warning(view: &View) {
    assert!(
        view.window
            .footer
            .warnings
            .iter()
            .all(|warning| !warning.contains("config.toml") && !warning.contains("config.json")),
        "{:?}",
        view.window.footer.warnings
    );
}

#[test]
fn the_footer_says_when_config_json_was_migrated_and_that_it_is_no_longer_read() {
    let view = view_of(&running_with(json!({
        "status": "valid",
        "in_use": { "source": "file", "read_at": at(3, 15, 0) },
        "migration": { "state": "migrated", "at": at(3, 15, 0) }
    })));
    assert_eq!(
        view.window.footer.configuration,
        format!(
            "Configuration: {PATH}, migrated from config.json today 03:15; \
             config.json is no longer read"
        )
    );
    assert!(configuration_items(&view).is_empty());
}

#[test]
fn a_file_with_problems_warns_that_the_last_valid_configuration_runs() {
    let view = view_of(&running_with(json!({
        "status": "invalid",
        "problems": ["line 9: pool[0].runners: must be an integer from 1 to 16"],
        "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) }
    })));
    assert_eq!(
        configuration_words(&view),
        [(
            "Marshal runs the configuration it read today 01:05",
            [
                "config.toml is not valid (line 9: pool[0].runners: must be an integer from 1 to \
              16). Fix the file, then choose Stop All and Start All."
                    .to_string()
            ]
            .as_slice()
        )]
    );
    let item = configuration_items(&view)[0];
    assert_eq!(
        (item.kind, item.tone),
        (BannerKind::ConfigurationLastValid, Tone::Warning)
    );
    assert_footer_has_no_configuration_warning(&view);
    // the agent runs, so no banner says it is stopped
    assert!(
        view.banners()
            .iter()
            .all(|banner| !banner.heading.starts_with("Stopped"))
    );
}

#[test]
fn a_missing_file_beside_config_json_warns_and_says_how_the_migration_runs() {
    let view = view_of(&running_with(json!({
        "status": "missing",
        "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) },
        "migration": { "state": "pending" }
    })));
    assert_eq!(
        configuration_words(&view),
        [
            (
                "Marshal runs the configuration it read today 01:05",
                [
                    "config.toml is missing. Fix the file, then quit Marshal and launch it again."
                        .to_string()
                ]
                .as_slice()
            ),
            (
                "Marshal migrates config.json when it next starts",
                ["Quit Marshal and launch it again.".to_string()].as_slice()
            )
        ]
    );
    let kinds: Vec<_> = configuration_items(&view)
        .iter()
        .map(|item| item.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            BannerKind::ConfigurationLastValid,
            BannerKind::ConfigurationPending
        ]
    );
    assert_footer_has_no_configuration_warning(&view);
}

#[test]
fn a_migration_that_could_not_write_warns_that_config_json_runs() {
    let view = view_of(&running_with(json!({
        "status": "missing",
        "in_use": { "source": "json", "read_at": at(3, 15, 0) },
        "migration": {
            "state": "failed",
            "reason": "config.toml was not written: could not create config.toml: permission denied"
        }
    })));
    assert_eq!(
        configuration_words(&view),
        [(
            "Marshal runs the configuration of config.json",
            [
                "config.toml was not written: could not create config.toml: permission denied. \
              Marshal runs the configuration of config.json until it next starts, and tries \
              again then."
                    .to_string()
            ]
            .as_slice()
        )]
    );
    assert_eq!(
        configuration_items(&view)[0].kind,
        BannerKind::ConfigurationJson
    );
    assert_footer_has_no_configuration_warning(&view);
}

#[test]
fn a_config_json_run_with_no_reason_gives_the_one_the_footer_gave() {
    let view = view_of(&running_with(json!({
        "status": "missing",
        "in_use": { "source": "json", "read_at": at(3, 15, 0) }
    })));
    assert_eq!(
        configuration_words(&view),
        [(
            "Marshal runs the configuration of config.json",
            [
                "config.toml was not written. Marshal runs the configuration of config.json until \
              it next starts, and tries again then."
                    .to_string()
            ]
            .as_slice()
        )]
    );
}

#[test]
fn a_reason_that_does_not_start_with_a_file_name_starts_with_a_capital() {
    let view = view_of(&running_with(json!({
        "status": "missing",
        "in_use": { "source": "json", "read_at": at(3, 15, 0) },
        "migration": { "state": "failed", "reason": "the converted file was not written" }
    })));
    assert_eq!(
        configuration_items(&view)[0].lines,
        [
            "The converted file was not written. Marshal runs the configuration of config.json \
          until it next starts, and tries again then."
        ]
    );
}

#[test]
fn a_config_toml_that_appeared_after_a_failed_migration_is_named_with_its_problems() {
    let view = view_of(&running_with(json!({
        "status": "invalid",
        "problems": ["line 3: image_name: must be a string"],
        "in_use": { "source": "json", "read_at": at(1, 5, 0) }
    })));
    assert_eq!(
        configuration_words(&view),
        [(
            "Marshal runs the configuration of config.json it read today 01:05",
            [
                "config.toml is not valid (line 3: image_name: must be a string). Fix the file, \
              then choose Stop All and Start All."
                    .to_string()
            ]
            .as_slice()
        )]
    );
    // the same kind as the last valid configuration, which it differs from in what runs
    assert_eq!(
        configuration_items(&view)[0].kind,
        BannerKind::ConfigurationLastValid
    );
}

#[test]
fn a_stop_while_config_json_runs_after_a_failed_write_does_not_blame_config_json() {
    let snapshot = patched("stopped_invalid_configuration", |value| {
        value["configuration"]["in_use"] = json!({ "source": "json", "read_at": at(1, 5, 0) });
        value["configuration"]["migration"] = json!({
            "state": "failed",
            "reason": "config.toml was not written: could not create config.toml: permission denied"
        });
    });
    let banner = first_banner(&view_of(&snapshot)).clone();
    assert_eq!(banner.heading, "Stopped: the configuration is not valid");
}

#[test]
fn no_configuration_with_a_pending_migration_says_to_launch_marshal_again() {
    let snapshot = patched("stopped_no_configuration", |value| {
        value["configuration"]["status"] = "missing".into();
        value["configuration"]["migration"] = json!({ "state": "pending" });
    });
    let view = view_of(&snapshot);
    let banner = first_banner(&view);
    assert_eq!(banner.heading, "Stopped: there is no configuration");
    assert_eq!(
        banner.lines[1],
        "Marshal migrates config.json when it next starts: quit Marshal and launch it again."
    );
}

#[test]
fn a_config_json_refused_at_its_migration_is_named_with_its_problems() {
    let snapshot = patched("stopped_invalid_configuration", |value| {
        value["configuration"]["status"] = "missing".into();
        value["configuration"]["migration"] = json!({
            "state": "failed",
            "reason": "config.json is not valid, so it was not migrated"
        });
    });
    let view = view_of(&snapshot);
    let banner = first_banner(&view);
    assert_eq!(
        banner.heading,
        "Stopped: config.json is not valid, so it was not migrated"
    );
    assert_eq!(
        banner.lines,
        [
            "repositories[1].slots: must be an integer from 1 to 16",
            r"Fix C:\Users\<user>\AppData\Local\marshal\config.json, then quit Marshal and launch it again."
        ]
    );
}

#[test]
fn editing_is_offered_only_with_the_methods_and_reports_transition_and_migration_limits() {
    let running = load("running");
    let input = Input::new(Connection::Connected, Some(&running), now());
    assert!(build(&input).window.editor.is_none());
    let available = build(&input.editor(true)).window.editor.unwrap();
    assert!(available.reason.is_none());
    assert!(available.read_reason.is_none());
    for name in ["resuming", "stopping", "building", "quitting", "restarting"] {
        let snapshot = load(name);
        let editor = build(&Input::new(Connection::Connected, Some(&snapshot), now()).editor(true))
            .window
            .editor
            .unwrap();
        assert!(editor.reason.is_some(), "{name}");
        assert!(editor.read_reason.is_none(), "{name}");
    }
    let snapshot = running_with(json!({
        "status": "valid", "migration": {"state": "pending"}
    }));
    let editor = build(&Input::new(Connection::Connected, Some(&snapshot), now()).editor(true))
        .window
        .editor
        .unwrap();
    assert!(editor.reason.unwrap().contains("migration"));
    let invalid = running_with(json!({
        "status": "invalid",
        "problems": ["line 9: pool[0].runners: must be an integer from 1 to 16"],
        "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) }
    }));
    let view = build(&Input::new(Connection::Connected, Some(&invalid), now()).editor(true));
    assert_eq!(
        configuration_items(&view)[0].lines,
        [
            "config.toml is not valid (line 9: pool[0].runners: must be an integer from 1 to \
             16). Fix the file, then choose Reload config.toml."
        ]
    );
}

#[test]
fn the_editor_fields_follow_each_hosts_schema_without_tokens_or_lifecycle() {
    use marshal_cli::profile::Profile;
    use marshal_view::{Connection, editor_access};
    let running = load("running");
    let windows = editor_access(Profile::Axpc, Connection::Connected, Some(&running));
    let mac = editor_access(Profile::Axmc, Connection::Connected, Some(&running));
    assert!(
        windows
            .settings
            .iter()
            .all(|f| !f.key.starts_with("budget"))
    );
    assert!(mac.settings.iter().any(|f| f.key == "budget.disk_gb"));
    assert!(windows.pool.iter().all(|f| f.key != "disk_gb"));
    assert!(mac.pool.iter().any(|f| f.key == "disk_gb"));
    assert_eq!(
        windows
            .volume
            .iter()
            .map(|f| f.key.as_str())
            .collect::<Vec<_>>(),
        ["suffix", "mount_path"]
    );
    assert!(mac.volume.is_empty());
    for model in [windows, mac] {
        assert!(
            model
                .settings
                .iter()
                .chain(&model.pool)
                .all(|f| !f.key.contains("token")
                    && !f.key.contains("lifecycle")
                    && f.key != "schema_version")
        );
    }
}

#[test]
fn an_unset_pool_value_says_what_the_agent_reads_it_as_on_each_host() {
    use marshal_cli::profile::Profile;
    use marshal_view::{Connection, EditorField, editor_access};
    let running = load("running");
    let absent = |profile, key: &str| {
        let access = editor_access(profile, Connection::Connected, Some(&running));
        let field: &EditorField = access
            .pool
            .iter()
            .find(|field| field.key == key)
            .expect("the host offers the field");
        field.absent.clone()
    };
    // both hosts spell the organisation the way the rest of the window does
    for profile in [Profile::Axpc, Profile::Axmc] {
        assert_eq!(
            absent(profile, "repository"),
            "Not set — owner/name, unless the pool names an organisation"
        );
    }
    // a Windows pool is Linux only, and requires its runners
    assert_eq!(absent(Profile::Axpc, "runners"), "Not set — required");
    assert_eq!(absent(Profile::Axpc, "cpus"), "Not set — 2");
    assert_eq!(absent(Profile::Axpc, "memory_gb"), "Not set — 8");
    // a Mac pool is macOS or Linux, which default differently
    assert_eq!(
        absent(Profile::Axmc, "runners"),
        "Not set — 1 for macOS, 2 for Linux"
    );
    assert_eq!(
        absent(Profile::Axmc, "cpus"),
        "Not set — 4 for macOS, 2 for Linux"
    );
    assert_eq!(absent(Profile::Axmc, "memory_gb"), "Not set — 8");
    assert_eq!(
        absent(Profile::Axmc, "disk_gb"),
        "Not set — 50 for macOS, required for Linux"
    );
}

/// `running_with` the last valid configuration kept for a file with a problem, with the
/// pending migration of `config.json` when `pending`.
fn last_valid(snapshot: &str, pending: bool) -> marshal_cli::agent::snapshot::Snapshot {
    patched(snapshot, |value| {
        value["configuration"] = json!({
            "path": PATH,
            "status": "invalid",
            "problems": ["line 9: pool[0].runners: must be an integer from 1 to 16"],
            "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) },
            "migration": pending.then(|| json!({ "state": "pending" })),
        });
    })
}

/// the item's action as its label, action and look, when it has one.
fn button(item: &Banner) -> Option<(&str, &Action, Look)> {
    item.action
        .as_ref()
        .map(|control| (control.label.as_str(), &control.action, control.look))
}

#[test]
fn only_the_item_whose_step_is_reload_carries_the_reload_button() {
    // an item's action is never solid, and the view calls it available whenever the agent
    // answers: the page holds it back for the editor's own reasons, as it does the footer's
    // button, so no editor reason is in the view
    let reload = (
        "Reload config.toml",
        &Action::ReloadConfiguration,
        Look::Tonal,
    );
    // the page dispatches on the action's name
    assert_eq!(
        serde_json::to_value(Action::ReloadConfiguration).unwrap(),
        json!("reload_configuration")
    );
    // the runners run or resume, and the agent offers the editor: Reload config.toml
    for name in ["running", "resuming"] {
        let view = view_with(&last_valid(name, false), WINDOWS, true);
        let item = configuration_items(&view)[0];
        assert!(item.lines[0].ends_with("Fix the file, then choose Reload config.toml."));
        assert_eq!(button(item), Some(reload), "{name}");
        assert!(item.action.as_ref().unwrap().available);
    }
    // the runners run and the agent does not offer the editor: Stop All and Start All
    let view = view_with(&last_valid("running", false), WINDOWS, false);
    let item = configuration_items(&view)[0];
    assert!(item.lines[0].ends_with("Fix the file, then choose Stop All and Start All."));
    assert_eq!(button(item), None);
    // the runners are stopped, whatever the agent offers: Start All
    for editor in [true, false] {
        let view = view_with(&last_valid("stopped_by_you", false), WINDOWS, editor);
        let item = configuration_items(&view)[0];
        assert!(item.lines[0].ends_with("Fix the file, then choose Start All."));
        assert_eq!(button(item), None);
    }
    // a migration waits for the next start: quit and launch again, and no button on either item
    let view = view_with(&last_valid("running", true), WINDOWS, true);
    let items = configuration_items(&view);
    assert_eq!(items.len(), 2);
    assert!(items[0].lines[0].ends_with("Fix the file, then quit Marshal and launch it again."));
    assert!(items.iter().all(|item| button(item).is_none()));
    // config.json run beside a config.toml that appeared, after a migration that failed to
    // write: Stop All and Start All, though the agent offers the editor
    let json = patched("running", |value| {
        value["configuration"] = json!({
            "path": PATH,
            "status": "invalid",
            "problems": ["line 3: image_name: must be a string"],
            "in_use": { "source": "json", "read_at": at(1, 5, 0) },
            "migration": { "state": "failed", "reason": "config.toml was not written: denied" },
        });
    });
    let view = view_with(&json, WINDOWS, true);
    let item = configuration_items(&view)[0];
    assert!(item.lines[0].ends_with("Fix the file, then choose Stop All and Start All."));
    assert_eq!(button(item), None);
}

#[test]
fn the_items_of_the_configuration_say_the_same_in_each_hosts_words() {
    let last_valid_and_pending = last_valid("running", true);
    let json = running_with(json!({
        "status": "missing",
        "in_use": { "source": "json", "read_at": at(3, 15, 0) },
        "migration": { "state": "failed", "reason": "config.toml was not written: denied" }
    }));
    for words in [WINDOWS, MACOS] {
        let both = view_with(&last_valid_and_pending, words, true);
        assert_eq!(
            configuration_words(&both),
            [
                (
                    "Marshal runs the configuration it read today 01:05",
                    [
                        "config.toml is not valid (line 9: pool[0].runners: must be an integer \
                      from 1 to 16). Fix the file, then quit Marshal and launch it again."
                            .to_string()
                    ]
                    .as_slice()
                ),
                (
                    "Marshal migrates config.json when it next starts",
                    ["Quit Marshal and launch it again.".to_string()].as_slice()
                )
            ]
        );
        let reload = view_with(&last_valid("running", false), words, true);
        assert_eq!(
            configuration_items(&reload)[0].lines,
            [
                "config.toml is not valid (line 9: pool[0].runners: must be an integer from 1 to \
                 16). Fix the file, then choose Reload config.toml."
            ]
        );
        let json = view_with(&json, words, true);
        assert_eq!(
            configuration_words(&json),
            [(
                "Marshal runs the configuration of config.json",
                [
                    "config.toml was not written: denied. Marshal runs the configuration of \
                  config.json until it next starts, and tries again then."
                        .to_string()
                ]
                .as_slice()
            )]
        );
        for view in [&both, &reload, &json] {
            assert_footer_has_no_configuration_warning(view);
        }
    }
}

#[test]
fn each_item_is_announced_once_when_it_appears_as_its_heading_and_first_line() {
    let calm = view_with(&running_with(json!({ "status": "valid" })), WINDOWS, true);
    let kept = view_with(&last_valid("running", true), WINDOWS, true);
    let mut announcer = Announcer::new();
    let at_ms = |seconds: u64| at(3, 52, 0) + seconds * 1_000;
    assert!(announcer.update(&calm, at_ms(0)).messages.is_empty());
    assert_eq!(
        announcer.update(&kept, at_ms(1)).messages,
        [
            "Marshal runs the configuration it read today 01:05. config.toml is not valid \
             (line 9: pool[0].runners: must be an integer from 1 to 16). Fix the file, then \
             quit Marshal and launch it again.",
            "Marshal migrates config.json when it next starts. Quit Marshal and launch it again."
        ]
    );
    assert!(announcer.update(&kept, at_ms(30)).messages.is_empty());
}

#[test]
fn an_item_is_not_announced_again_when_only_the_day_of_its_heading_changes() {
    let snapshot = last_valid("running", false);
    let view_at = |hours| {
        build(
            &Input::new(
                Connection::Connected,
                Some(&snapshot),
                clock_at(hours, 10, 0),
            )
            .editor(true),
        )
    };
    let before = view_at(23);
    let after = view_at(24);
    assert_eq!(
        configuration_items(&before)[0].heading,
        "Marshal runs the configuration it read today 01:05"
    );
    assert_eq!(
        configuration_items(&after)[0].heading,
        "Marshal runs the configuration it read yesterday 01:05"
    );
    let mut announcer = Announcer::new();
    assert!(announcer.update(&before, at(23, 10, 0)).messages.is_empty());
    assert!(announcer.update(&after, at(24, 10, 0)).messages.is_empty());
    // a change of what the item says is another item
    let other = patched("running", |value| {
        value["configuration"]["problems"] = json!(["line 3: image_name: must be a string"]);
        value["configuration"]["in_use"] =
            json!({ "source": "last_valid", "read_at": at(1, 5, 0) });
        value["configuration"]["status"] = json!("invalid");
        value["configuration"]["path"] = PATH.into();
    });
    let changed =
        build(&Input::new(Connection::Connected, Some(&other), clock_at(24, 11, 0)).editor(true));
    assert_eq!(announcer.update(&changed, at(24, 11, 0)).messages.len(), 1);
}
