//! the setup list: the state message of a first run, which names what is left to do before the
//! runners can start, in order, each step with its state. It owns when the list shows, so that
//! the state message, the leftover item and the "no token" item cannot disagree; its steps,
//! which it gives the page as data; and its announcement.

use serde::Serialize;

use crate::banner::{
    Banner, BannerKind, Tone, banner, build_control, build_started, spoken, stop_build_control,
};
use crate::clock::elapsed;
use crate::control::Look;
use crate::images::{self, ImageState, Images, Kind, Tracked};
use crate::next_step::NextStep;
use crate::state::{Context, Resident, Stop};
use crate::text::{MIGRATES_ON_NEXT_START, counted};
use crate::tokens::token_owners;

const HEADING: &str = "Set up Crewshed";

/// what a step says while an earlier one is not done, so that it has nothing to read yet.
const NOT_KNOWN: &str = "Not known until the configuration is read";

/// where a step stands: the first step not done is the next one, and the steps after it wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepProgress {
    Done,
    Next,
    Later,
}

impl StepProgress {
    /// the progress as the word that starts a step for assistive technology.
    const fn word(self) -> &'static str {
        match self {
            Self::Done => "Done: ",
            Self::Next => "Next: ",
            Self::Later => "Later: ",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupStep {
    pub name: &'static str,
    pub progress: StepProgress,
    /// the progress's word, which the page puts before the name, visually hidden.
    pub progress_word: &'static str,
    pub state: String,
}

/// what a step is before the list says which one is next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    Done,
    /// not done, with something to do or to watch: the first such step is next.
    Open,
    /// waiting for a step before it, so it is never next.
    Waiting,
}

struct Draft {
    name: &'static str,
    standing: Standing,
    state: String,
}

fn draft(name: &'static str, standing: Standing, state: impl Into<String>) -> Draft {
    Draft {
        name,
        standing,
        state: state.into(),
    }
}

/// what the image step has to say of the images the configuration needs.
enum ImageStep {
    /// nothing is known of them yet.
    Unknown,
    NotBuilt(String),
    /// a build runs, with the words of the time it has run.
    Building(String),
    /// the build is being stopped.
    Stopping,
    Built(String),
}

/// the images the configuration needs: a golden VM no pool uses is none of them.
fn needed<'a, 'b>(images: &'b Images<'a>) -> Vec<&'b Tracked<'a>> {
    images
        .tracked
        .iter()
        .filter(|each| each.checked != ImageState::NotUsed)
        .collect()
}

/// whether no image exists yet: one the configuration needs is not built, and none keeps a
/// message of its own, as one does that its check says does not match, also while a build
/// replaces it, or one the latest build failed on.
fn no_image_exists(images: &Images<'_>) -> bool {
    let needed = needed(images);
    needed
        .iter()
        .any(|each| each.checked == ImageState::NotBuilt)
        && needed.iter().all(|each| {
            each.checked != ImageState::DoesNotMatch && each.state != ImageState::BuildFailed
        })
}

/// whether the setup list is the state message: for a configuration that is missing and, while
/// no image exists, for a stop by the user or by an image that cannot run jobs and for a build.
/// Every other state keeps its own message.
pub(crate) fn shows(context: &Context<'_>) -> bool {
    match &context.resident {
        Resident::Stopped(Stop::NoConfiguration) => true,
        Resident::Stopped(Stop::ImageUnusable | Stop::ByYou) | Resident::Building { .. } => {
            no_image_exists(&images::tracked(context))
        }
        _ => false,
    }
}

/// the Configuration step: when the file was read, or, while it is missing, where it should be
/// and what to do about it.
fn configuration(context: &Context<'_>, configured: bool) -> Draft {
    let (standing, state) = if configured {
        let read = context
            .snapshot
            .and_then(|snapshot| snapshot.configuration.in_use.as_ref())
            .map(|in_use| context.input.clock.when_with_day(in_use.read_at));
        let state = read.map_or_else(|| "Read".to_string(), |when| format!("Read {when}"));
        (Standing::Done, state)
    } else {
        let path = &context.configuration_path;
        let state = match NextStep::of(context) {
            NextStep::QuitAndLaunch => format!(
                "{path} does not exist. {MIGRATES_ON_NEXT_START}: {}.",
                NextStep::QuitAndLaunch.choose()
            ),
            next => format!(
                "{path} does not exist. Create it as Crewshed's operations document describes, \
                 then {}.",
                next.choose()
            ),
        };
        (Standing::Open, state)
    };
    draft("Configuration", standing, state)
}

/// the golden VMs a build is on, as the step names them.
fn building_the(kinds: &[Kind]) -> &'static str {
    match kinds {
        [Kind::GoldenVm] => "the Linux golden VM",
        [Kind::GoldenMacosVm] => "the golden macOS VM",
        _ => "the golden VMs",
    }
}

/// the words once every image the configuration needs is built: one image's age, or the older
/// of two golden VMs'.
fn built_words(needed: &[&Tracked<'_>]) -> String {
    let age = needed
        .iter()
        .map(|each| images::built_days(each.image))
        .collect::<Option<Vec<_>>>()
        .and_then(|days| days.into_iter().max());
    let words = |days| images::age_words(Some(days));
    match (needed, age) {
        ([one], Some(days)) if one.checked == ImageState::OutOfDate => {
            format!("Built {}, out of date", words(days))
        }
        ([_], Some(days)) => format!("Built {}", words(days)),
        ([_], None) => "Built".to_string(),
        (_, None) => "Both built".to_string(),
        (_, Some(0)) => "Both built today".to_string(),
        (_, Some(days)) => format!("Both built, the older {}", words(days)),
    }
}

fn image_step(context: &Context<'_>, images: &Images<'_>) -> ImageStep {
    if matches!(context.resident, Resident::Building { stopping: true }) {
        return ImageStep::Stopping;
    }
    let needed = needed(images);
    let kinds = |keep: &dyn Fn(&Tracked<'_>) -> bool| -> Vec<Kind> {
        needed
            .iter()
            .filter(|each| keep(each))
            .map(|each| each.kind)
            .collect()
    };
    let not_built = kinds(&|each| each.checked == ImageState::NotBuilt);
    // a build that runs wins over an image its check still reads as missing: in the build's own
    // list that golden VM may be built already, while the other one is being built
    if images.build.runs() {
        let mut on = kinds(&|each| {
            each.state == ImageState::Building
                || (images.build.names_no_golden_vm() && each.checked == ImageState::NotBuilt)
        });
        if on.is_empty() {
            on.clone_from(&not_built);
        }
        if !on.is_empty() {
            let started = build_started(context);
            let time = elapsed(context.input.clock.now_ms.saturating_sub(started));
            return ImageStep::Building(if needed.len() == 1 {
                format!("Building: {time} so far.")
            } else {
                format!("Building {}: {time} so far.", building_the(&on))
            });
        }
    }
    if !not_built.is_empty() {
        let what = match (needed.len(), not_built.as_slice()) {
            (1, _) => "Not built yet",
            (_, [Kind::GoldenMacosVm]) => "The golden macOS VM is not built yet",
            (_, [Kind::GoldenVm]) => "The Linux golden VM is not built yet",
            _ => "Neither golden VM is built yet",
        };
        return ImageStep::NotBuilt(format!("{what}. Choose Build Image."));
    }
    if needed
        .iter()
        .any(|each| each.checked == ImageState::NotChecked)
    {
        return ImageStep::Unknown;
    }
    ImageStep::Built(built_words(&needed))
}

/// the repositories and organisations that have no token, as the Tokens step counts them.
fn missing_tokens(repositories: usize, organisations: usize) -> String {
    let owners = [
        (repositories, "repository", "repositories"),
        (organisations, "organisation", "organisations"),
    ]
    .into_iter()
    .filter(|(count, _, _)| *count > 0)
    .map(|(count, one, many)| counted(u32::try_from(count).unwrap_or(u32::MAX), one, many))
    .collect::<Vec<_>>()
    .join(" and ");
    if repositories + organisations == 1 {
        format!("{owners} has no token. Set it on Tokens.")
    } else {
        format!("{owners} have no token. Set them on Tokens.")
    }
}

/// the Tokens step: who has no token, or that everyone has one, once the configuration says who
/// there is.
fn tokens(context: &Context<'_>, configured: bool) -> Draft {
    const NAME: &str = "Tokens";
    let owners = token_owners(context);
    if !configured || owners.is_empty() {
        return draft(NAME, Standing::Waiting, NOT_KNOWN);
    }
    let missing = |organisation: bool| {
        owners
            .iter()
            .filter(|owner| owner.organization == organisation && !owner.has_token)
            .count()
    };
    let (repositories, organisations) = (missing(false), missing(true));
    if repositories + organisations > 0 {
        return draft(
            NAME,
            Standing::Open,
            missing_tokens(repositories, organisations),
        );
    }
    let who = match (
        owners.iter().any(|owner| !owner.organization),
        owners.iter().any(|owner| owner.organization),
    ) {
        (_, false) => "repository",
        (false, true) => "organisation",
        (true, true) => "repository and organisation",
    };
    draft(NAME, Standing::Done, format!("Every {who} has a token"))
}

/// the setup list of the state `context` describes: its steps, the action the next one calls
/// for and its announcement. [`shows`] says whether it is the state message.
pub(crate) fn list(context: &Context<'_>) -> Banner {
    let configured = !matches!(context.resident, Resident::Stopped(Stop::NoConfiguration));
    let image = if configured {
        image_step(context, &images::tracked(context))
    } else {
        ImageStep::Unknown
    };
    let (standing, state) = match &image {
        ImageStep::Unknown => (Standing::Waiting, NOT_KNOWN),
        ImageStep::NotBuilt(words) | ImageStep::Building(words) => (Standing::Open, words.as_str()),
        ImageStep::Stopping => (Standing::Open, "Stopping the build. Up to 30 s."),
        ImageStep::Built(words) => (Standing::Done, words.as_str()),
    };
    let drafts = [
        configuration(context, configured),
        draft(images::title(&context.input.words), standing, state),
        tokens(context, configured),
        // once the steps before it are done the list is gone, and the header's Start All is the
        // solid action
        draft("Start All", Standing::Waiting, "Not started yet"),
    ];
    let next = drafts
        .iter()
        .position(|draft| draft.standing == Standing::Open);
    let step = next.and_then(|at| drafts.get(at));
    let announcement = step.map_or_else(
        || HEADING.to_string(),
        |step| spoken(HEADING, &format!("Next: {}, {}", step.name, step.state)),
    );
    // the list is said again for another next step, and not for other words of the same one
    let announce_key = step.map(|step| step.name.to_string());
    // only the image step has an action here, and it is next whenever it has one
    let (action, lines) = match image {
        ImageStep::NotBuilt(_) => (Some(build_control(context, "Build Image")), Vec::new()),
        ImageStep::Building(_) => {
            let words = &context.input.words;
            let line = format!(
                "{}'s output goes to the log in {}.",
                words.engine, words.log_folder
            );
            (Some(stop_build_control(context, Look::Neutral)), vec![line])
        }
        ImageStep::Stopping => (Some(stop_build_control(context, Look::Neutral)), Vec::new()),
        ImageStep::Unknown | ImageStep::Built(_) => (None, Vec::new()),
    };
    let mut list = banner(
        BannerKind::SetUp,
        Tone::Neutral,
        HEADING,
        lines,
        announcement,
    );
    list.action = action;
    list.announce_key = announce_key;
    list.steps = drafts
        .into_iter()
        .enumerate()
        .map(|(at, draft)| {
            let progress = if draft.standing == Standing::Done {
                StepProgress::Done
            } else if next == Some(at) {
                StepProgress::Next
            } else {
                StepProgress::Later
            };
            SetupStep {
                name: draft.name,
                progress,
                progress_word: progress.word(),
                state: draft.state,
            }
        })
        .collect();
    list
}

#[cfg(test)]
mod tests {
    use crewshed_core::agent::snapshot::Snapshot;
    use serde_json::{Value, json};

    use super::*;
    use crate::clock::Clock;
    use crate::host::{HostWords, MACOS, WINDOWS};
    use crate::input::{Connection, Input};

    /// the list of a host stopped by the user with these images and repositories, whether or
    /// not the list shows there: no state the list shows in has every image built.
    fn list_of(words: HostWords, images: &Value, repositories: &Value) -> Banner {
        let snapshot: Snapshot = serde_json::from_value(json!({
            "agent": {"state": "stopped", "reason": {"code": "by_you", "message": "by_you"}},
            "images": images,
            "repositories": repositories,
        }))
        .expect("a snapshot");
        let input = Input::new(Connection::Connected, Some(&snapshot), Clock::new(0, 0));
        list(&Context::new(&input.words(words)))
    }

    /// a Linux image, built and checked unless `verdict` says otherwise.
    fn linux(verdict: &str, age: &str) -> Value {
        json!({"name": "actions-runner:local", "lines": [
            {"name": "image-contract", "value": verdict},
            {"name": "image-built", "value": age},
        ]})
    }

    fn macos(age: &str) -> Value {
        json!({"name": "golden macOS VM", "lines": [
            {"name": "golden-vm-version", "value": "1"},
            {"name": "image-built", "value": age},
        ]})
    }

    fn owners(tokens: &[bool]) -> Value {
        tokens
            .iter()
            .enumerate()
            .map(|(at, has)| json!({"repository": format!("owner/r{at}"), "has_token": has}))
            .collect()
    }

    fn image_step_of(words: HostWords, images: &Value) -> Option<(String, StepProgress)> {
        let list = list_of(words, images, &owners(&[true]));
        let step = list.steps.get(1)?;
        Some((step.state.clone(), step.progress))
    }

    fn done(words: &str) -> Option<(String, StepProgress)> {
        Some((words.to_string(), StepProgress::Done))
    }

    #[test]
    fn a_built_image_is_done_with_its_age_and_says_when_it_is_out_of_date() {
        let of = |image: Value| image_step_of(WINDOWS, &json!([image]));
        assert_eq!(of(linux("3", "0 days ago")), done("Built today"));
        assert_eq!(of(linux("3", "1 days ago")), done("Built 1 day ago"));
        assert_eq!(of(linux("3", "2 days ago")), done("Built 2 days ago"));
        assert_eq!(of(linux("3", "unknown")), done("Built"));
        let mut old = linux("3", "9 days ago");
        old["warnings"] = json!([{"code": "image_old", "days": 9}]);
        assert_eq!(of(old), done("Built 9 days ago, out of date"));
    }

    #[test]
    fn two_built_golden_vms_are_said_with_the_older_age() {
        let of = |linux_age: &str, macos_age: &str| {
            image_step_of(MACOS, &json!([linux("3", linux_age), macos(macos_age)]))
        };
        assert_eq!(of("0 days ago", "0 days ago"), done("Both built today"));
        assert_eq!(
            of("0 days ago", "2 days ago"),
            done("Both built, the older 2 days ago")
        );
        assert_eq!(
            of("1 days ago", "0 days ago"),
            done("Both built, the older 1 day ago")
        );
        assert_eq!(of("0 days ago", "unknown"), done("Both built"));
    }

    #[test]
    fn an_image_not_checked_is_a_later_step_with_nothing_to_read() {
        assert_eq!(
            image_step_of(WINDOWS, &json!([linux("not checked", "unknown")])),
            Some((NOT_KNOWN.to_string(), StepProgress::Later))
        );
    }

    #[test]
    fn the_next_step_is_the_first_one_not_done_and_never_start_all() {
        let built = json!([linux("3", "0 days ago")]);
        let progress =
            |list: &Banner| -> Vec<_> { list.steps.iter().map(|step| step.progress).collect() };
        use StepProgress::{Done, Later, Next};
        let unset = list_of(WINDOWS, &built, &owners(&[false, false, false]));
        assert_eq!(progress(&unset), [Done, Done, Next, Later]);
        assert_eq!(
            unset.announcement,
            "Set up Crewshed. Next: Tokens, 3 repositories have no token. Set them on Tokens."
        );
        assert_eq!(unset.announce_key.as_deref(), Some("Tokens"));
        assert!(unset.action.is_none());
        let all_set = list_of(WINDOWS, &built, &owners(&[true]));
        assert_eq!(progress(&all_set), [Done, Done, Done, Later]);
        assert_eq!(all_set.announcement, "Set up Crewshed");
    }

    #[test]
    fn each_progress_has_its_hidden_word_and_the_name_the_page_reads() {
        for (progress, word, name) in [
            (StepProgress::Done, "Done: ", "done"),
            (StepProgress::Next, "Next: ", "next"),
            (StepProgress::Later, "Later: ", "later"),
        ] {
            assert_eq!(progress.word(), word);
            assert_eq!(serde_json::json!(progress), name);
        }
    }
}
