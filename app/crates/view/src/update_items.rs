//! the items about the app's own update: an update that did not install and a feed with no
//! entry for this computer. Each says what the "Updates" row of the "Marshal" group says, and
//! links to that row; the row keeps its own plain words.
//!
//! An item is announced from its heading and its first line, which hold no time, so the
//! hourly check does not announce it again: "Marshal checks again at …" is a second line.

use crate::banner::{Banner, BannerKind, Tone, banner, spoken};
use crate::state::Context;
use crate::summary::updating;
use crate::text::{Gap, capitalised_unless_file, plain};
use crate::update_row::{
    Failure, NOTHING_DOWNLOADED, Naming, PUBLISHING_ERROR, UPDATES_ROW, UpdateOutcome, UpdateState,
    naming, reopen, with_full_stop,
};
use crate::view::{MessageLink, Tab};

/// a warning item that links to the "Updates" row, announced as its heading and first line.
fn warning(kind: BannerKind, heading: &str, lines: Vec<String>) -> Banner {
    let announcement = spoken(heading, lines.first().map_or("", String::as_str));
    let mut item = banner(kind, Tone::Warning, heading, lines, announcement);
    item.link = Some(MessageLink::jump(
        "Show Updates",
        Tab::Settings,
        UPDATES_ROW,
    ));
    item
}

/// the item of a failed update: its reason, then, for the failure that is the latest outcome,
/// when Marshal checks again. A failure that a later outcome leaves recorded has no such line,
/// as the row's own line of it has none.
fn failed_update(info: &UpdateState, naming: &Naming<'_>, context: &Context<'_>) -> Banner {
    let (failed, again) = match naming {
        Naming::Latest(failed) => (
            failed,
            info.next_check_ms.map(|at| {
                format!(
                    "Marshal checks again {}.",
                    context.input.clock.when_ahead(at)
                )
            }),
        ),
        Naming::Recorded(failed) => (failed, None),
    };
    let version = plain(&failed.version);
    let (heading, lines) = match Failure::of(&failed.reason) {
        Failure::DidNotInstall(why) => (
            format!("The update to {version} did not install"),
            vec![with_full_stop(capitalised_unless_file(&why))]
                .into_iter()
                .chain(again)
                .collect(),
        ),
        Failure::CannotReplace(reason) => (
            format!("The update to {version} cannot install"),
            vec![
                with_full_stop(format!("Marshal cannot replace itself: {reason}")),
                NOTHING_DOWNLOADED.to_string(),
            ],
        ),
        Failure::NotOpened(reason) => (
            format!("The update to {version} is installed, but Marshal did not open it"),
            vec![
                with_full_stop(capitalised_unless_file(&reason)),
                reopen(&version),
            ],
        ),
    };
    warning(BannerKind::UpdateFailed, &heading, lines)
}

/// the item of a feed that has no entry for this computer.
fn feed_missing() -> Banner {
    warning(
        BannerKind::FeedMissing,
        "The update feed has no entry for this computer",
        vec![
            "Marshal cannot update itself.".to_string(),
            PUBLISHING_ERROR.to_string(),
        ],
    )
}

/// the update items, in the order their kinds take, while the "Updates" row shows the same: a
/// drain stands in the row in place of a no-entry outcome, so it shows no item of it.
pub(crate) fn items(context: &Context<'_>) -> Vec<Banner> {
    let Some(info) = context.input.updates else {
        return Vec::new();
    };
    let draining = updating(context, Gap::NoBreak).is_some();
    let failed = naming(info, draining).map(|naming| failed_update(info, &naming, context));
    let missing = (!draining && matches!(info.latest, UpdateOutcome::NoEntry)).then(feed_missing);
    failed.into_iter().chain(missing).collect()
}
