//! the setup list: the state message of a first run, which names what is left to do before
//! the runners can start, in order, each step with its state. It owns when the list shows, so
//! that the state message, the leftover item and the "no token" item cannot disagree; its
//! steps, which it gives the page as data; and its announcement.

use serde::Serialize;

use crate::banner::{
    Banner, BannerKind, Tone, banner, build_control, build_started, spoken, stop_build_control,
};
use crate::clock::elapsed;
use crate::images::{self, ImageState, Images, Kind, Tracked};
use crate::next_step::NextStep;
use crate::state::{Context, Resident, Stop};
use crate::text::{MIGRATES_ON_NEXT_START, counted};
use crate::tokens::token_owners;

const HEADING: &str = "Set up Marshal";

/// what a step says while an earlier one is not done, so that it has nothing to read yet.
const NOT_KNOWN: &str = "Not known until the configuration is read";

/// the image step's words while the build is being stopped, as the message of that state says
/// them.
const STOPPING_THE_BUILD: &str = "Stopping the build. Up to 30 s.";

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

/// one step of the setup list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupStep {
    pub name: &'static str,
    pub progress: StepProgress,
    /// the progress's word, which the page puts before the name, visually hidden.
    pub progress_word: &'static str,
    pub state: String,
}

/// the steps, which tell one another apart by what they are and not by their words, so that a
/// step's words may change while it is the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Id {
    Configuration,
    Image,
    Tokens,
    StartAll,
}

impl Id {
    const fn key(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Image => "image",
            Self::Tokens => "tokens",
            Self::StartAll => "start_all",
        }
    }
}

/// a step before it knows where it stands.
struct Draft {
    id: Id,
    name: &'static str,
    state: String,
    done: bool,
    /// whether there is nothing to read of the step yet, which keeps it from being next: the
    /// step that can be done is.
    waiting: bool,
}

/// the image step's state, and with it the action its words call for.
enum ImageStep {
    /// nothing is known of the image yet.
    Waiting,
    /// an image the configuration needs is not built.
    NotBuilt(String),
    /// a build runs, with the words of the time it has run.
    Building(String),
    /// the build is being stopped.
    Stopping,
    /// every image the configuration needs is built.
    Built(String),
}

/// the images the configuration needs, or none when one of them does not match or failed to
/// build: those keep their own messages, and the list has no words for them.
fn needed<'a, 'b>(images: &'b Images<'a>) -> Option<Vec<&'b Tracked<'a>>> {
    let needed: Vec<_> = images
        .tracked
        .iter()
        .filter(|each| each.checked != ImageState::NotUsed)
        .collect();
    let own_message = needed.iter().any(|each| {
        matches!(
            each.state,
            ImageState::DoesNotMatch | ImageState::BuildFailed
        )
    });
    (!own_message).then_some(needed)
}

/// whether the host has no image yet: an image the configuration needs is missing by its check.
/// An image the snapshot does not list is not missing, it is not checked.
fn no_image_exists(images: &Images<'_>) -> bool {
    needed(images).is_some_and(|needed| {
        needed
            .iter()
            .any(|each| each.checked == ImageState::NotBuilt)
    })
}

/// whether the setup list is the state message. It is for a configuration that is missing, and
/// for a stop by the user or by an image that cannot run jobs, or a build, while no image exists.
/// It is never for the other states, which keep their messages.
pub(crate) fn shows(context: &Context<'_>) -> bool {
    match &context.resident {
        Resident::Stopped(Stop::NoConfiguration) => true,
        Resident::Stopped(Stop::ImageUnusable | Stop::ByYou) | Resident::Building { .. } => {
            no_image_exists(&images::tracked(context))
        }
        _ => false,
    }
}

fn configuration(context: &Context<'_>, configured: bool) -> Draft {
    let state = if configured {
        match context
            .snapshot
            .and_then(|snapshot| snapshot.configuration.in_use.as_ref())
        {
            Some(in_use) => format!("Read {}", context.input.clock.when_with_day(in_use.read_at)),
            None => "Read".to_string(),
        }
    } else {
        let path = &context.configuration_path;
        match NextStep::of(context) {
            NextStep::QuitAndLaunch => format!(
                "{path} does not exist. {MIGRATES_ON_NEXT_START}: {}.",
                NextStep::QuitAndLaunch.choose()
            ),
            step => format!(
                "{path} does not exist. Create it as Marshal's operations document describes, \
                 then {}.",
                step.choose()
            ),
        }
    };
    Draft {
        id: Id::Configuration,
        name: "Configuration",
        state,
        done: configured,
        waiting: false,
    }
}

/// how many seconds a build has run, as the words give it.
fn so_far(context: &Context<'_>) -> String {
    elapsed(
        context
            .input
            .clock
            .now_ms
            .saturating_sub(build_started(context)),
    )
}

/// the golden VMs a running build is on.
fn building_the(kinds: &[Kind]) -> &'static str {
    match kinds {
        [Kind::GoldenVm] => "the Linux golden VM",
        [Kind::GoldenMacosVm] => "the golden macOS VM",
        _ => "the golden VMs",
    }
}

/// the words of every image built: one of them, or the older of two.
fn built_words(needed: &[&Tracked<'_>]) -> String {
    let ages: Option<Vec<u64>> = needed
        .iter()
        .map(|each| images::built_days(each.image))
        .collect();
    let oldest = ages.and_then(|ages| ages.into_iter().max());
    let age = images::age_words(oldest);
    let out_of_date = needed
        .iter()
        .any(|each| each.checked == ImageState::OutOfDate);
    match (needed.len(), oldest) {
        (1, None) => "Built".to_string(),
        (1, Some(_)) if out_of_date => format!("Built {age}, out of date"),
        (1, Some(_)) => format!("Built {age}"),
        (_, None) => "Both built".to_string(),
        (_, Some(0)) => "Both built today".to_string(),
        (_, Some(_)) => format!("Both built, the older {age}"),
    }
}

/// the image step, or none when an image does not match or failed to build, for which the list
/// has no words and does not show.
fn image_step(context: &Context<'_>, images: &Images<'_>) -> Option<ImageStep> {
    let needed = needed(images)?;
    if needed.is_empty() {
        return None;
    }
    if matches!(context.resident, Resident::Building { stopping: true }) {
        return Some(ImageStep::Stopping);
    }
    let missing = |each: &&&Tracked<'_>| each.checked == ImageState::NotBuilt;
    // a build that runs wins over an image still missing by its check: the other golden VM may
    // be ready, or waiting for its turn, in the build's own list while its check reads missing
    if images.build.runs() || matches!(context.resident, Resident::Building { .. }) {
        let mut building: Vec<Kind> = needed
            .iter()
            .filter(|each| {
                each.state == ImageState::Building
                    || (images.build.names_no_golden_vm() && each.checked == ImageState::NotBuilt)
            })
            .map(|each| each.kind)
            .collect();
        if building.is_empty() {
            building = needed
                .iter()
                .filter(missing)
                .map(|each| each.kind)
                .collect();
        }
        if !building.is_empty() {
            let time = so_far(context);
            return Some(ImageStep::Building(if needed.len() == 1 {
                format!("Building: {time} so far.")
            } else {
                format!("Building {}: {time} so far.", building_the(&building))
            }));
        }
    }
    let not_built: Vec<Kind> = needed
        .iter()
        .filter(missing)
        .map(|each| each.kind)
        .collect();
    if !not_built.is_empty() {
        let words = match (needed.len(), not_built.as_slice()) {
            (1, _) => "Not built yet. Choose Build Image.".to_string(),
            (_, [Kind::GoldenMacosVm]) => {
                "The golden macOS VM is not built yet. Choose Build Image.".to_string()
            }
            (_, [Kind::GoldenVm]) => {
                "The Linux golden VM is not built yet. Choose Build Image.".to_string()
            }
            _ => "Neither golden VM is built yet. Choose Build Image.".to_string(),
        };
        return Some(ImageStep::NotBuilt(words));
    }
    if needed
        .iter()
        .any(|each| each.checked == ImageState::NotChecked)
    {
        return Some(ImageStep::Waiting);
    }
    Some(ImageStep::Built(built_words(&needed)))
}

/// the repositories and organisations that have no token, as the Tokens step counts them.
fn missing_tokens(repositories: u32, organisations: u32) -> String {
    let owners = [
        (repositories, "repository", "repositories"),
        (organisations, "organisation", "organisations"),
    ]
    .into_iter()
    .filter(|(count, _, _)| *count > 0)
    .map(|(count, one, many)| counted(count, one, many))
    .collect::<Vec<_>>()
    .join(" and ");
    if repositories + organisations == 1 {
        format!("{owners} has no token. Set it on Tokens.")
    } else {
        format!("{owners} have no token. Set them on Tokens.")
    }
}

/// the Tokens step: what is not known before the configuration is read, then who has no token,
/// or who has one.
fn tokens(context: &Context<'_>, configured: bool) -> Draft {
    let owners = token_owners(context);
    let count = |organisation: bool, token: bool| {
        let found = owners
            .iter()
            .filter(|owner| owner.organization == organisation && owner.has_token == token)
            .count();
        u32::try_from(found).unwrap_or(u32::MAX)
    };
    let (repositories, organisations) = (count(false, false), count(true, false));
    let (state, done) = if !configured || owners.is_empty() {
        (NOT_KNOWN.to_string(), false)
    } else if repositories + organisations > 0 {
        (missing_tokens(repositories, organisations), false)
    } else {
        let who = match (
            owners.iter().any(|owner| !owner.organization),
            owners.iter().any(|owner| owner.organization),
        ) {
            (_, false) => "repository",
            (false, true) => "organisation",
            (true, true) => "repository and organisation",
        };
        (format!("Every {who} has a token"), true)
    };
    Draft {
        id: Id::Tokens,
        name: "Tokens",
        waiting: state == NOT_KNOWN,
        state,
        done,
    }
}

/// the steps of the list in order, and the image step's own state for the action it calls for.
fn drafts(context: &Context<'_>) -> Option<(Vec<Draft>, ImageStep)> {
    let configured = !matches!(context.resident, Resident::Stopped(Stop::NoConfiguration));
    let images = images::tracked(context);
    let image = if configured {
        image_step(context, &images)?
    } else {
        ImageStep::Waiting
    };
    let (state, done) = match &image {
        ImageStep::Waiting => (NOT_KNOWN.to_string(), false),
        ImageStep::NotBuilt(words) | ImageStep::Building(words) => (words.clone(), false),
        ImageStep::Stopping => (STOPPING_THE_BUILD.to_string(), false),
        ImageStep::Built(words) => (words.clone(), true),
    };
    let steps = vec![
        configuration(context, configured),
        Draft {
            id: Id::Image,
            name: images::title(&context.input.words),
            waiting: matches!(image, ImageStep::Waiting),
            state,
            done,
        },
        tokens(context, configured),
        Draft {
            id: Id::StartAll,
            name: "Start All",
            state: "Not started yet".to_string(),
            done: false,
            waiting: false,
        },
    ];
    Some((steps, image))
}

/// the setup list as the state message, when it shows.
pub(crate) fn state_message(context: &Context<'_>) -> Option<Banner> {
    shows(context).then(|| list(context)).flatten()
}

/// the list for the state `context` describes, whether or not it shows there: the steps, the
/// action the next one calls for, and the announcement.
fn list(context: &Context<'_>) -> Option<Banner> {
    let (drafts, image) = drafts(context)?;
    // Start All is never the next step: once the steps before it are done, the list is gone and
    // the header's Start All is the solid action
    let next = drafts
        .iter()
        .position(|draft| !draft.done && !draft.waiting && draft.id != Id::StartAll);
    let announcement = match next.and_then(|at| drafts.get(at)) {
        Some(step) => spoken(HEADING, &format!("Next: {}, {}", step.name, step.state)),
        None => HEADING.to_string(),
    };
    let announce_key = next
        .and_then(|at| drafts.get(at))
        .map(|step| step.id.key().to_string());
    let mut lines = Vec::new();
    let mut action = None;
    if next.and_then(|at| drafts.get(at)).map(|step| step.id) == Some(Id::Image) {
        match &image {
            ImageStep::NotBuilt(_) => action = Some(build_control(context, "Build Image")),
            ImageStep::Building(_) => {
                action = Some(stop_build_control(context));
                lines.push(format!(
                    "{}'s output goes to the log in {}.",
                    context.input.words.engine, context.input.words.log_folder
                ));
            }
            ImageStep::Stopping => action = Some(stop_build_control(context)),
            ImageStep::Waiting | ImageStep::Built(_) => {}
        }
    }
    let steps = drafts
        .into_iter()
        .enumerate()
        .map(|(at, draft)| {
            let progress = if draft.done {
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
    let mut list = banner(
        BannerKind::SetUp,
        Tone::Neutral,
        HEADING,
        lines,
        announcement,
    );
    list.steps = steps;
    list.action = action;
    list.announce_key = announce_key;
    Some(list)
}

#[cfg(test)]
mod tests {
    use marshal_cli::agent::snapshot::Snapshot;
    use serde_json::{Value, json};

    use super::*;
    use crate::clock::Clock;
    use crate::host::{HostWords, MACOS, WINDOWS};
    use crate::input::{Connection, Input};

    const MIDNIGHT: u64 = 1_793_750_400_000;

    /// the list of a host stopped by the user, with these images and repositories, whether or
    /// not the list shows there.
    fn list_of(words: HostWords, images: &Value, repositories: &Value) -> Option<Banner> {
        let snapshot: Snapshot = serde_json::from_value(json!({
            "agent": {"state": "stopped", "reason": {"code": "by_you", "message": "by_you"}},
            "images": images,
            "repositories": repositories,
        }))
        .expect("a snapshot");
        let input = Input::new(
            Connection::Connected,
            Some(&snapshot),
            Clock::new(MIDNIGHT, 0),
        )
        .words(words);
        list(&Context::new(&input))
    }

    fn image(lines: &[(&str, &str)], warnings: &Value) -> Value {
        let lines: Vec<Value> = lines
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect();
        json!({"name": "actions-runner:local", "lines": lines, "warnings": warnings})
    }

    fn built(contract: &str, age: &str) -> Value {
        image(
            &[("image-contract", contract), ("image-built", age)],
            &json!([]),
        )
    }

    fn golden_macos(age: &str) -> Value {
        image(
            &[("golden-vm-version", "1"), ("image-built", age)],
            &json!([]),
        )
    }

    fn tokens_set() -> Value {
        json!([{"repository": "owner/app", "has_token": true, "pools": ["app"]}])
    }

    fn image_step_of(words: HostWords, images: &Value) -> Option<(String, StepProgress)> {
        let list = list_of(words, images, &tokens_set())?;
        let step = list.steps.get(1)?;
        Some((step.state.clone(), step.progress))
    }

    #[test]
    fn a_built_image_is_done_with_its_age_and_out_of_date_when_it_is() {
        let words = |images: Value| image_step_of(WINDOWS, &images);
        let done = |text: &str| Some((text.to_string(), StepProgress::Done));
        assert_eq!(
            words(json!([built("3", "0 days ago")])),
            done("Built today")
        );
        assert_eq!(
            words(json!([built("3", "1 days ago")])),
            done("Built 1 day ago")
        );
        assert_eq!(
            words(json!([built("3", "2 days ago")])),
            done("Built 2 days ago")
        );
        assert_eq!(words(json!([built("3", "unknown")])), done("Built"));
        let old = image(
            &[("image-contract", "3"), ("image-built", "9 days ago")],
            &json!([{"code": "image_old", "days": 9}]),
        );
        assert_eq!(words(json!([old])), done("Built 9 days ago, out of date"));
    }

    #[test]
    fn an_image_not_checked_waits_and_one_that_does_not_match_or_failed_has_no_words() {
        assert_eq!(
            image_step_of(WINDOWS, &json!([built("not checked", "unknown")])),
            Some((NOT_KNOWN.to_string(), StepProgress::Later))
        );
        assert_eq!(
            image_step_of(
                WINDOWS,
                &json!([built("mismatch (image 2, CLI 3)", "unknown")])
            ),
            None
        );
    }

    #[test]
    fn a_tokens_step_with_nothing_to_read_is_never_the_next_one() {
        let list =
            list_of(WINDOWS, &json!([built("3", "0 days ago")]), &json!([])).expect("a list");
        assert_eq!(list.steps[2].state, NOT_KNOWN);
        assert_eq!(list.steps[2].progress, StepProgress::Later);
        assert_eq!(list.announcement, "Set up Marshal");
    }

    #[test]
    fn two_built_golden_vms_say_both_built_with_the_older_age() {
        let words = |linux_age: &str, macos_age: &str| {
            image_step_of(
                MACOS,
                &json!([built("3", linux_age), golden_macos(macos_age)]),
            )
        };
        let done = |text: &str| Some((text.to_string(), StepProgress::Done));
        assert_eq!(words("0 days ago", "0 days ago"), done("Both built today"));
        assert_eq!(
            words("0 days ago", "2 days ago"),
            done("Both built, the older 2 days ago")
        );
        assert_eq!(
            words("1 days ago", "1 days ago"),
            done("Both built, the older 1 day ago")
        );
        assert_eq!(words("0 days ago", "unknown"), done("Both built"));
    }

    #[test]
    fn the_next_step_after_a_built_image_is_the_first_one_not_done_and_never_start_all() {
        let unset = json!([
            {"repository": "owner/a", "has_token": false, "pools": ["a"]},
            {"repository": "owner/b", "has_token": false, "pools": ["b"]},
            {"repository": "owner/c", "has_token": false, "pools": ["c"]},
        ]);
        let list = list_of(WINDOWS, &json!([built("3", "0 days ago")]), &unset).expect("a list");
        let progress: Vec<_> = list.steps.iter().map(|step| step.progress).collect();
        assert_eq!(
            progress,
            [
                StepProgress::Done,
                StepProgress::Done,
                StepProgress::Next,
                StepProgress::Later
            ]
        );
        assert_eq!(
            list.announcement,
            "Set up Marshal. Next: Tokens, 3 repositories have no token. Set them on Tokens."
        );
        assert_eq!(list.announce_key.as_deref(), Some("tokens"));
        assert!(list.action.is_none());
        let all_set =
            list_of(WINDOWS, &json!([built("3", "0 days ago")]), &tokens_set()).expect("a list");
        assert!(
            all_set
                .steps
                .iter()
                .all(|step| step.progress != StepProgress::Next)
        );
        assert_eq!(all_set.announcement, "Set up Marshal");
    }
}
