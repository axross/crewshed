//! the items about the configuration while the agent holds one that is not the file's: the
//! last valid configuration kept while `config.toml` cannot be used, `config.json` run
//! after a migration that could not write the file, and a migration that waits for the next
//! start. The last valid and the pending items name their step as the Settings tab does,
//! from [`NextStep`].

use crewshed_core::agent::snapshot::ConfigurationInfo;

use crate::banner::{Banner, BannerKind, Tone, banner, spoken};
use crate::control::{Action, Look, control};
use crate::next_step::{NextStep, migration_is};
use crate::state::Context;
use crate::text::{MIGRATES_ON_NEXT_START, capitalised, capitalised_unless_file, plain};

/// what the latest read of `config.toml` found, after "config.toml".
fn file_state(configuration: &ConfigurationInfo) -> String {
    let problems: Vec<String> = configuration.problems.iter().map(|p| plain(p)).collect();
    match configuration.status.as_str() {
        "missing" => "is missing".to_string(),
        "unreadable" => format!("cannot be read ({})", problems.join("; ")),
        _ if problems.is_empty() => "cannot be used".to_string(),
        _ => format!("is not valid ({})", problems.join("; ")),
    }
}

/// a warning item of `kind` with one `line`, announced as its heading and that line.
fn warning(kind: BannerKind, heading: &str, line: String) -> Banner {
    let announcement = spoken(heading, &line);
    banner(kind, Tone::Warning, heading, vec![line], announcement)
}

/// the item that says which configuration runs while the file cannot be used, and how to
/// make Crewshed read the file once it is fixed; only the step Reload config.toml carries its
/// button. The heading holds the day the configuration was read, which moves from "today" to
/// "yesterday" at midnight, so the item is the same one while the configuration that runs and
/// the line stay.
fn file_item(
    context: &Context<'_>,
    configuration: &ConfigurationInfo,
    source: &str,
    heading: &str,
) -> Banner {
    let step = NextStep::of(context);
    let line = format!(
        "config.toml {}. Fix the file, then {}.",
        file_state(configuration),
        step.choose()
    );
    let announce_key = format!("{source}:{line}");
    let mut item = warning(BannerKind::ConfigurationLastValid, heading, line);
    item.announce_key = Some(announce_key);
    if step == NextStep::Reload {
        item.action = Some(control(
            context,
            Action::ReloadConfiguration,
            "Reload config.toml",
            Look::Tonal,
            None,
        ));
    }
    item
}

/// the item that says `config.json` runs because `config.toml` was not written.
fn json_item(configuration: &ConfigurationInfo) -> Banner {
    let heading = "Crewshed runs the configuration of config.json";
    let why = configuration
        .migration
        .as_ref()
        .and_then(|migration| migration.reason.as_deref())
        .map_or_else(
            || "config.toml was not written".to_string(),
            |reason| capitalised_unless_file(&plain(reason)),
        );
    let line = format!(
        "{why}. Crewshed runs the configuration of config.json until it next starts, and tries \
         again then."
    );
    warning(BannerKind::ConfigurationJson, heading, line)
}

/// the item that says the migration of `config.json` runs when Crewshed next starts.
fn pending_item() -> Banner {
    let line = format!("{}.", capitalised(NextStep::QuitAndLaunch.choose()));
    warning(
        BannerKind::ConfigurationPending,
        MIGRATES_ON_NEXT_START,
        line,
    )
}

/// the configuration's items, in the order their kinds take: the file's, then the migration
/// that waits. None while the agent holds no configuration.
pub(crate) fn items(context: &Context<'_>) -> Vec<Banner> {
    let Some(configuration) = context.snapshot.map(|snapshot| &snapshot.configuration) else {
        return Vec::new();
    };
    let Some(in_use) = &configuration.in_use else {
        return Vec::new();
    };
    let read = context.input.clock.when_with_day(in_use.read_at);
    let mut items = Vec::new();
    match in_use.source.as_str() {
        "last_valid" => items.push(file_item(
            context,
            configuration,
            "last_valid",
            &format!("Crewshed runs the configuration it read {read}"),
        )),
        // config.toml appeared after a migration that could not write it
        "json" if configuration.status != "missing" => items.push(file_item(
            context,
            configuration,
            "json",
            &format!("Crewshed runs the configuration of config.json it read {read}"),
        )),
        "json" => items.push(json_item(configuration)),
        _ => {}
    }
    if migration_is(context, "pending") {
        items.push(pending_item());
    }
    items
}
