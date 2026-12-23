//! the "Updates" row of the "Crewshed" group: the app's update state in plain words, from
//! the session's latest outcome and the update that did not install. The row warns of
//! nothing, offers no link of its own and raises no chip; the region's items of a failed
//! update and of a missing feed entry say the same and link here.

use crate::clock::Clock;
use crate::settings::CrewshedRow;
use crate::state::Context;
use crate::summary::updating;
use crate::text::{Gap, capitalised, plain};

/// what the latest check, or the latest install, found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UpdateOutcome {
    #[default]
    NotChecked,
    UpToDate,
    /// a verified update is held, until it installs or is dropped; the drain, once the
    /// agent has begun it, comes from the snapshot.
    Waiting {
        version: String,
    },
    /// the feed or the download failed; `reason` is there where the failure says why.
    CheckFailed {
        reason: Option<CheckFailureReason>,
    },
    /// an update did not install; [`UpdateState::failed`] says which and why.
    UpdateFailed,
    /// the feed has no entry for this platform.
    NoEntry,
}

/// why a check failed, where the failure says why; any other failed check has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckFailureReason {
    FeedUnreachable,
    /// the feed was reached, but its answer is not a release.
    FeedContentsInvalid,
    DownloadAddressRefused,
    DownloadFailed {
        version: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedUpdate {
    pub version: String,
    pub reason: UpdateFailureReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateFailureReason {
    /// the download's signature did not verify, or names no version.
    SignatureNotVerified,
    InstallerNotStarted,
    /// the agent did not end within 60 s, so its installer was not started.
    AgentNotEnded,
    /// the agent's end could not be watched, so its installer was not started.
    AgentNotWatched,
    /// the Mac app cannot replace itself, so nothing is downloaded: `replaceable`'s reason.
    CannotReplace(String),
    /// the Mac's bundle was not exchanged after the drain: the updater's own reason.
    BundleNotExchanged(String),
    /// the Mac's bundle was exchanged after the drain, but the new app could not be
    /// started: the reason, kept as written.
    NewAppNotStarted(String),
}

/// what the app knows of its own update, as the row shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateState {
    pub latest: UpdateOutcome,
    /// the update that did not install, kept until an update installs or a check finds
    /// this version current, whatever the latest outcome is.
    pub failed: Option<FailedUpdate>,
    /// when the latest check began, in milliseconds since the Unix epoch.
    pub checked_ms: Option<u64>,
    /// when the next check is due, in the same unit.
    pub next_check_ms: Option<u64>,
    /// the version the connected agent said it runs, when it does not drain for an update.
    pub cannot_drain: Option<String>,
}

/// the key of the row on the page, which the jump to it names.
pub(crate) const UPDATES_ROW: &str = "crewshed:updates";

pub(crate) const PUBLISHING_ERROR: &str =
    "This is a publishing error: report it at github.com/axross/crewshed/issues.";

/// what follows the reason a Mac copy cannot replace itself.
pub(crate) const NOTHING_DOWNLOADED: &str = "Nothing is downloaded or installed until you own \
     Marshal.app and can change its folder, for example in ~/Applications, or until you install \
     Marshal again from the disk image.";

/// the words end with a full stop, and only one.
pub(crate) fn with_full_stop(words: String) -> String {
    let words = words.trim_end();
    if words.ends_with('.') {
        words.to_string()
    } else {
        format!("{words}.")
    }
}

/// a first line and, in the low tone, a second.
struct Lines {
    first: String,
    second: Option<String>,
}

impl Lines {
    fn new(first: String, second: impl IntoIterator<Item = Option<String>>) -> Self {
        let second: Vec<String> = second.into_iter().flatten().collect();
        Self {
            first,
            second: (!second.is_empty()).then(|| second.join(" ")),
        }
    }
}

/// the line that says when Crewshed checks again, once the session knows the time.
pub(crate) fn checks_again(info: &UpdateState, clock: &Clock) -> Option<String> {
    info.next_check_ms
        .map(|at| format!("Crewshed checks again {}.", clock.when_ahead(at)))
}

/// a failed update by what its reason says about it, with the reason's words as they stand
/// after the colon of the row's line.
pub(crate) enum Failure {
    /// the update did not install; the reason usually starts in lower case, so the item
    /// capitalises it unless it starts with a file name.
    DidNotInstall(String),
    /// the Mac copy cannot replace itself, so nothing was downloaded.
    CannotReplace(String),
    /// the update is installed, but the new app could not be started.
    NotOpened(String),
}

impl Failure {
    pub(crate) fn of(reason: &UpdateFailureReason) -> Self {
        let did_not_install = |why: &str| Self::DidNotInstall(why.to_string());
        match reason {
            UpdateFailureReason::SignatureNotVerified => {
                did_not_install("its download's signature did not verify")
            }
            UpdateFailureReason::InstallerNotStarted => {
                did_not_install("its installer did not start")
            }
            UpdateFailureReason::AgentNotEnded => did_not_install(
                "the agent did not end within 60 s, so its installer was not started",
            ),
            UpdateFailureReason::AgentNotWatched => did_not_install(
                "Crewshed could not watch the agent end, so its installer was not started",
            ),
            UpdateFailureReason::BundleNotExchanged(reason) => Self::DidNotInstall(plain(reason)),
            UpdateFailureReason::CannotReplace(reason) => Self::CannotReplace(plain(reason)),
            UpdateFailureReason::NewAppNotStarted(reason) => Self::NotOpened(plain(reason)),
        }
    }
}

/// what the new copy's owner does once the new app could not be started.
pub(crate) fn reopen(version: &str) -> String {
    format!("Quit Crewshed and open it again to run {version}.")
}

fn failure(failed: &FailedUpdate, again: Option<String>) -> Lines {
    let version = plain(&failed.version);
    match Failure::of(&failed.reason) {
        Failure::DidNotInstall(why) => Lines::new(
            with_full_stop(format!("The update to {version} did not install: {why}")),
            [again],
        ),
        Failure::CannotReplace(reason) => Lines::new(
            with_full_stop(format!(
                "The update to {version} cannot install, because Crewshed cannot replace itself: \
                 {reason}"
            )),
            [Some(NOTHING_DOWNLOADED.to_string())],
        ),
        Failure::NotOpened(reason) => Lines::new(
            with_full_stop(format!(
                "The update to {version} is installed, but Crewshed did not open it: {reason}"
            )),
            [Some(reopen(&version))],
        ),
    }
}

/// how the row names a failed update.
pub(crate) enum Naming<'a> {
    /// as the latest outcome, in its own lines.
    Latest(&'a FailedUpdate),
    /// as the failure that a later outcome leaves recorded, in a line after the outcome's.
    Recorded(&'a FailedUpdate),
}

/// the failed update the row names, if any, and how. A Mac copy that cannot replace itself is
/// not named while an update waits or drains, because that check found the copy replaceable.
pub(crate) fn naming(info: &UpdateState, draining: bool) -> Option<Naming<'_>> {
    let failed = info.failed.as_ref()?;
    let held = draining || matches!(info.latest, UpdateOutcome::Waiting { .. });
    if !draining && matches!(info.latest, UpdateOutcome::UpdateFailed) {
        Some(Naming::Latest(failed))
    } else if held && matches!(failed.reason, UpdateFailureReason::CannotReplace(_)) {
        None
    } else {
        Some(Naming::Recorded(failed))
    }
}

fn check_failed(reason: Option<&CheckFailureReason>, when: &str, again: Option<String>) -> Lines {
    let (first, publishing) = match reason {
        Some(CheckFailureReason::DownloadFailed { version }) => (
            format!("Could not download the update to {}{when}", plain(version)),
            false,
        ),
        Some(CheckFailureReason::FeedUnreachable) => (
            format!("Could not check for updates{when}: the update feed could not be reached"),
            false,
        ),
        Some(CheckFailureReason::FeedContentsInvalid) => (
            format!("Could not check for updates{when}: the update feed's contents are not valid"),
            true,
        ),
        Some(CheckFailureReason::DownloadAddressRefused) => (
            format!(
                "Could not check for updates{when}: the feed names a download address Crewshed \
                 does not take"
            ),
            true,
        ),
        None => (format!("Could not check for updates{when}"), false),
    };
    let publishing = publishing.then(|| PUBLISHING_ERROR.to_string());
    Lines::new(with_full_stop(first), [publishing, again])
}

/// the lines of a verified update that waits: why nothing installs yet.
fn waiting(state: &UpdateState, version: &str) -> Lines {
    let why = match &state.cannot_drain {
        Some(agent) => format!(
            "The agent, version {}, cannot wait for its runners to finish, so nothing installs \
             while it runs.",
            plain(agent)
        ),
        None => "It installs once the running jobs have finished.".to_string(),
    };
    Lines::new(
        format!("Crewshed {} is downloaded and verified.", plain(version)),
        [Some(why)],
    )
}

/// the row: the drain, whenever the header shows it, else the latest outcome's lines; then
/// the first line of the update that did not install when the latest outcome is another
/// one. A Mac copy that cannot replace itself is not named while an update waits or
/// drains, because that check found the copy replaceable.
pub(crate) fn row(context: &Context<'_>) -> CrewshedRow {
    let default = UpdateState::default();
    let info = context.input.updates.unwrap_or(&default);
    let draining = updating(context, Gap::NoBreak);
    let clock = &context.input.clock;
    let checked = info.checked_ms.map(|at| clock.when_with_day(at));
    let when = checked
        .as_ref()
        .map_or_else(String::new, |time| format!(" {time}"));
    let last_checked = checked.map(|time| format!("Last checked {time}."));
    let again = checks_again(info, clock);
    let lines = match (&draining, &info.latest, &info.failed) {
        (Some(drain), ..) => Lines::new(with_full_stop(capitalised(drain)), []),
        (None, UpdateOutcome::UpdateFailed, Some(failed)) => failure(failed, again),
        // a failed update always records which; with none there is nothing to say
        (None, UpdateOutcome::NotChecked | UpdateOutcome::UpdateFailed, _) => {
            Lines::new("Not checked yet.".to_string(), [])
        }
        (None, UpdateOutcome::UpToDate, _) => Lines::new("Up to date.".to_string(), [last_checked]),
        (None, UpdateOutcome::NoEntry, _) => Lines::new(
            "The update feed has no entry for this computer, so Crewshed cannot update itself."
                .to_string(),
            [Some(PUBLISHING_ERROR.to_string()), last_checked],
        ),
        (None, UpdateOutcome::CheckFailed { reason }, _) => {
            check_failed(reason.as_ref(), &when, again)
        }
        (None, UpdateOutcome::Waiting { version }, _) => waiting(info, version),
    };
    let recorded = match naming(info, draining.is_some()) {
        Some(Naming::Recorded(failed)) => Some(failed),
        _ => None,
    };
    CrewshedRow {
        term: "Updates".to_string(),
        value: lines.first,
        path: false,
        note: lines.second,
        after: recorded
            .map(|failed| failure(failed, None).first)
            .into_iter()
            .collect(),
        button: None,
        key: Some(UPDATES_ROW),
    }
}
