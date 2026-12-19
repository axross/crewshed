//! each image the agent tracks, as the image card's data: its state, and the rows that state
//! calls for. Windows has one image and the Mac up to two golden VMs, the Linux one and the
//! golden macOS VM. The state is the first of Building, Build failed, Does not match, Not
//! built, Not used, Not checked, Out of date and Ready that applies.

use marshal_cli::agent::snapshot::{
    BuildInfo, GoldenVmBuild, ImageInfo, ImageLine, Leftover, WarningKind,
};
use marshal_cli::image::macos_golden::IMAGE_NAME;
use serde::Serialize;
use std::sync::LazyLock;

use crate::banner::build_started;
use crate::clock::elapsed;
use crate::host::{HostWords, Platform};
use crate::state::{CONTRACT_LINE, Context, Resident};
use crate::text::plain;

/// where a golden macOS VM's check reads its version, which a Linux image reads as a contract.
const VERSION_LINE: &str = "golden-vm-version";

const UNNAMED_IMAGE: &str = "Image name not known";

/// the key of the card's heading, which the image items' jump names and the page gives the
/// heading.
pub(crate) const IMAGE_CARD: &str = "image-card";

/// what the next start removes of a leftover, which is what a leftover that is not of a pool
/// no longer configured says.
const REMOVED_AT_THE_NEXT_START: &str = "the next start removes it.";

/// the card's note while no configuration can be used, which is why no image name is known.
const NO_CONFIGURATION_NOTE_WINDOWS: &str =
    "The image's name comes from config.toml, which Marshal cannot use now.";
const NO_CONFIGURATION_NOTE_MACOS: &str = "A golden VM's name comes from Marshal's version, the runner and the build time, not from config.toml.";

/// how an image stands, as the card's state word says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageState {
    Building,
    BuildFailed,
    DoesNotMatch,
    NotBuilt,
    NotUsed,
    NotChecked,
    OutOfDate,
    Ready,
}

/// the tone of a state word and its mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageTone {
    Neutral,
    Busy,
    Warning,
    Error,
}

impl ImageState {
    /// the state as the card words it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Building => "Building",
            Self::BuildFailed => "Build failed",
            Self::DoesNotMatch => "Does not match",
            Self::NotBuilt => "Not built",
            Self::NotUsed => "Not used",
            Self::NotChecked => "Not checked",
            Self::OutOfDate => "Out of date",
            Self::Ready => "Ready",
        }
    }

    #[must_use]
    pub const fn tone(self) -> ImageTone {
        match self {
            Self::Building => ImageTone::Busy,
            Self::BuildFailed | Self::DoesNotMatch => ImageTone::Error,
            Self::OutOfDate => ImageTone::Warning,
            Self::NotBuilt | Self::NotUsed | Self::NotChecked | Self::Ready => ImageTone::Neutral,
        }
    }
}

/// one row of an image's block: a term and its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageRow {
    pub term: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageBlock {
    /// the image's name on Windows, "Golden VM" or "Golden macOS VM" on the Mac.
    pub label: String,
    pub state: ImageState,
    /// the state's word and tone, as the card draws them.
    pub word: &'static str,
    pub tone: ImageTone,
    pub rows: Vec<ImageRow>,
}

/// the containers or VMs a stop could not remove, one line each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageLeftovers {
    /// "Leftover containers" on Windows, "Leftover VMs" on the Mac.
    pub heading: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageCard {
    /// "Runner image" on Windows, "Golden VMs" on the Mac.
    pub title: &'static str,
    /// what the heading of the card is found by, which the image items jump to.
    pub key: &'static str,
    pub images: Vec<ImageBlock>,
    /// what a stop left behind, none when nothing is.
    pub leftovers: Option<ImageLeftovers>,
    /// what says why no image name is known, while no configuration can be used.
    pub note: Option<&'static str>,
    /// whether an image is missing, does not match or is out of date by its check, or its latest
    /// build failed on it, which is when the header offers Build Image. A build that runs
    /// shows an image as Building and hides its check, so this is read before that.
    #[serde(skip)]
    calls_for_a_build: bool,
}

impl ImageCard {
    /// whether an image calls for a build, which the header offers.
    pub(crate) fn calls_for_a_build(&self) -> bool {
        self.calls_for_a_build
    }
}

/// which image a block is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Windows' runner image.
    Image,
    GoldenVm,
    GoldenMacosVm,
}

impl Kind {
    /// the golden macOS VM is the entry that has a version line; the other entry of the Mac is
    /// the Linux golden VM.
    pub(crate) fn of(image: &ImageInfo, words: &HostWords) -> Self {
        if value(&image.lines, VERSION_LINE).is_some() {
            Self::GoldenMacosVm
        } else if words.platform == Platform::Macos {
            Self::GoldenVm
        } else {
            Self::Image
        }
    }

    /// what the check line names.
    pub(crate) const fn subject(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::GoldenVm => "golden VM",
            Self::GoldenMacosVm => "golden macOS VM",
        }
    }

    /// what an item's heading calls the image.
    pub(crate) const fn heading_subject(self) -> &'static str {
        match self {
            Self::Image => "The runner image",
            Self::GoldenVm => "The golden VM",
            Self::GoldenMacosVm => "The golden macOS VM",
        }
    }

    fn label(self, name: &str) -> String {
        match self {
            Self::Image => Some(plain(name))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| UNNAMED_IMAGE.to_string()),
            Self::GoldenVm => "Golden VM".to_string(),
            Self::GoldenMacosVm => "Golden macOS VM".to_string(),
        }
    }

    /// the line the check's verdict is in: a contract, or the golden macOS VM's version.
    pub(crate) const fn verdict_line(self) -> &'static str {
        match self {
            Self::GoldenMacosVm => VERSION_LINE,
            Self::Image | Self::GoldenVm => CONTRACT_LINE,
        }
    }
}

/// the value of the check line called `name`.
pub(crate) fn value<'a>(lines: &'a [ImageLine], name: &str) -> Option<&'a str> {
    lines
        .iter()
        .find(|line| line.name == name)
        .map(|line| line.value.as_str())
}

fn row(term: &'static str, value: impl Into<String>) -> ImageRow {
    ImageRow {
        term,
        value: value.into(),
    }
}

/// what the latest build says of the images, read once for the card.
pub(crate) struct LatestBuild<'a> {
    info: Option<&'a BuildInfo>,
    /// whether a build runs now, by the snapshot or by the app's own Build awaiting the agent.
    running: bool,
    /// the golden VMs an axmc build covers, once the snapshot's build is the running or the
    /// ended one and not the build before the app's own Build.
    named: Option<&'a [GoldenVmBuild]>,
}

impl<'a> LatestBuild<'a> {
    pub(crate) fn of(context: &Context<'a>) -> Self {
        let info = context
            .snapshot
            .and_then(|snapshot| snapshot.agent.build.as_ref());
        let reported = info.is_some_and(|build| build.outcome == "building");
        let running = matches!(context.resident, Resident::Building { .. }) || reported;
        let named = info
            .map(|build| build.golden_vms.as_slice())
            .filter(|golden_vms| !golden_vms.is_empty())
            .filter(|_| !running || reported);
        Self {
            info,
            running,
            named,
        }
    }

    /// whether a build runs now, by the snapshot or by the app's own Build awaiting the agent.
    pub(crate) fn runs(&self) -> bool {
        self.running
    }

    /// whether the build that runs names no golden VM it covers: an older agent's, or the app's
    /// own Build before the agent has answered it. Such a build covers every golden VM that is
    /// missing.
    pub(crate) fn names_no_golden_vm(&self) -> bool {
        self.running && self.named.is_none()
    }

    /// `Building` or `BuildFailed` when the latest build is on the image at `index`. An axmc
    /// build names the golden VMs it covers: an image the snapshot lists is joined by its name,
    /// and one it does not list (`listed` false) is the golden macOS VM by its name and the
    /// Linux golden VM by any other. Any other build, and one from an agent that does not name
    /// the golden VMs, is the first image's.
    pub(crate) fn state_of(
        &self,
        index: usize,
        kind: Kind,
        image: &ImageInfo,
        listed: bool,
    ) -> Option<ImageState> {
        if let Some(golden_vms) = self.named {
            let on_image = |golden_vm: &&GoldenVmBuild| {
                if listed {
                    golden_vm.name == image.name
                } else {
                    (golden_vm.name == IMAGE_NAME) == (kind == Kind::GoldenMacosVm)
                }
            };
            return match golden_vms.iter().find(on_image)?.outcome.as_str() {
                "building" => Some(ImageState::Building),
                "failed" => Some(ImageState::BuildFailed),
                _ => None,
            };
        }
        if index != 0 {
            return None;
        }
        if self.running {
            Some(ImageState::Building)
        } else {
            self.info
                .is_some_and(|build| build.outcome == "failed")
                .then_some(ImageState::BuildFailed)
        }
    }

    /// the rows of an image the latest build failed on.
    fn failed_rows(&self, context: &Context<'_>) -> Vec<ImageRow> {
        let failed = self.info.and_then(|build| {
            let finished = build.finished?;
            Some(format!(
                "{}, after {}",
                context.input.clock.when_with_day(finished),
                elapsed(finished.saturating_sub(build.started))
            ))
        });
        failed
            .map(|failed| row("Failed", failed))
            .into_iter()
            .chain([row(
                "Details",
                format!("In the log in {}", context.input.words.log_folder),
            )])
            .collect()
    }
}

/// what the check found, when no build is on the image.
pub(crate) fn checked_state(kind: Kind, image: &ImageInfo) -> ImageState {
    let verdict = value(&image.lines, kind.verdict_line()).unwrap_or_default();
    if verdict.starts_with("mismatch") {
        ImageState::DoesNotMatch
    } else if verdict == "missing" {
        ImageState::NotBuilt
    } else if verdict.starts_with("not used") {
        ImageState::NotUsed
    } else if verdict.is_empty() || verdict == "not checked" {
        ImageState::NotChecked
    } else if image
        .known_warnings()
        .any(|(warning, _)| matches!(warning, WarningKind::ImageOld | WarningKind::PackagesOld))
    {
        ImageState::OutOfDate
    } else {
        ImageState::Ready
    }
}

/// the build age in days, as the agent's `image-built` line counts them, or none when the
/// agent reports no age.
pub(crate) fn built_days(image: &ImageInfo) -> Option<u64> {
    value(&image.lines, "image-built")
        .and_then(|built| built.strip_suffix(" days ago"))
        .and_then(|days| days.parse::<u64>().ok())
}

/// a build age of `days` as the card words it: "today", "1 day ago", "3 days ago", or
/// "unknown".
pub(crate) fn age_words(days: Option<u64>) -> String {
    match days {
        Some(0) => "today".to_string(),
        Some(1) => "1 day ago".to_string(),
        Some(days) => format!("{days} days ago"),
        None => "unknown".to_string(),
    }
}

fn built(image: &ImageInfo) -> String {
    age_words(built_days(image))
}

/// what an image has and what Marshal needs of one thing a check compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Compared<'a> {
    pub(crate) have: &'a str,
    pub(crate) need: &'a str,
}

impl Compared<'_> {
    /// "<have>, and Marshal needs <need>", when the two differ.
    fn difference(self) -> Option<String> {
        (self.have != self.need).then(|| {
            format!(
                "{}, and Marshal needs {}",
                plain(self.have),
                plain(self.need)
            )
        })
    }
}

/// a check's mismatch taken apart. The agent words it as `mismatch (image 2, CLI 3)` for
/// Windows' image, `mismatch (golden VM version 1 and image contract 2, CLI golden VM version 2
/// and image contract 3)` for the Linux golden VM, and `mismatch (golden VM version 1, CLI 2)`
/// for the golden macOS VM. A part the verdict does not give is none, and so are both for a
/// verdict this reader cannot take apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Mismatch<'a> {
    pub(crate) version: Option<Compared<'a>>,
    pub(crate) contract: Option<Compared<'a>>,
}

impl<'a> Mismatch<'a> {
    pub(crate) fn of(verdict: &'a str) -> Self {
        const VERSION: &str = "golden VM version ";
        const CONTRACT: &str = "image contract ";
        let Some((have, need)) = verdict
            .strip_prefix("mismatch (")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|rest| rest.split_once(", CLI "))
        else {
            return Self::default();
        };
        if have.contains(CONTRACT) {
            let pair = |label| {
                Some(Compared {
                    have: field(have, label)?,
                    need: field(need, label)?,
                })
            };
            Self {
                version: pair(VERSION),
                contract: pair(CONTRACT),
            }
        } else if let Some(version) = have.strip_prefix(VERSION) {
            Self {
                version: Some(Compared {
                    have: version,
                    need,
                }),
                contract: None,
            }
        } else if let Some(contract) = have.strip_prefix("image ") {
            Self {
                version: None,
                contract: Some(Compared {
                    have: contract,
                    need,
                }),
            }
        } else {
            Self::default()
        }
    }
}

/// the text after `label` up to the next " and ".
fn field<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    text.split_once(label)?.1.split(" and ").next()
}

/// the version and contract of a mismatch, each as "<have>, and Marshal needs <need>" when it
/// does not match.
fn mismatch(verdict: &str) -> (Option<String>, Option<String>) {
    let Mismatch { version, contract } = Mismatch::of(verdict);
    (
        version.and_then(Compared::difference),
        contract.and_then(Compared::difference),
    )
}

/// the rows of an image that was built and checked: Ready, Out of date or Does not match.
fn checked_rows(kind: Kind, state: ImageState, image: &ImageInfo) -> Vec<ImageRow> {
    let line = |name: &str| value(&image.lines, name).map(plain);
    let verdict = value(&image.lines, kind.verdict_line()).unwrap_or_default();
    let (version, contract) = if state == ImageState::DoesNotMatch {
        let (version, contract) = mismatch(verdict);
        // a verdict this reader cannot take apart is shown as the agent gave it
        let unread = version.is_none() && contract.is_none();
        (version, contract.or_else(|| unread.then(|| plain(verdict))))
    } else {
        (None, Some(plain(verdict)))
    };
    let rows = match kind {
        Kind::Image => vec![
            ("Built", Some(built(image))),
            ("Contract", contract),
            ("Runner", line("runner")),
        ],
        Kind::GoldenVm => vec![
            ("VM", line("golden-vm")),
            ("Built", Some(built(image))),
            ("Version", version),
            ("Contract", contract),
            ("Runner", line("runner")),
        ],
        Kind::GoldenMacosVm => vec![
            ("VM", line("name")),
            ("Built", Some(built(image))),
            // a golden macOS VM's verdict is its version
            (
                "Version",
                if state == ImageState::DoesNotMatch {
                    version.or(contract)
                } else {
                    contract
                },
            ),
            ("Runner", line("runner-version")),
            (
                "macOS base",
                line("base-published").map(|base| format!("published {base}")),
            ),
        ],
    };
    rows.into_iter()
        .filter_map(|(term, value)| Some(row(term, value?)))
        .collect()
}

fn rows(
    context: &Context<'_>,
    build: &LatestBuild<'_>,
    kind: Kind,
    state: ImageState,
    image: &ImageInfo,
) -> Vec<ImageRow> {
    match state {
        ImageState::Building => {
            let started = build_started(context);
            vec![
                row("Started", context.input.clock.when_with_day(started)),
                row(
                    "So far",
                    elapsed(context.input.clock.now_ms.saturating_sub(started)),
                ),
            ]
        }
        ImageState::BuildFailed => build.failed_rows(context),
        ImageState::NotBuilt => vec![row("Build", "Build Image in the header builds it.")],
        ImageState::NotUsed => match kind {
            Kind::Image => Vec::new(),
            Kind::GoldenVm => vec![row("Use", "No pool runs on Linux.")],
            Kind::GoldenMacosVm => vec![row("Use", "No pool runs on macOS.")],
        },
        ImageState::NotChecked => vec![check_row(kind)],
        ImageState::OutOfDate | ImageState::Ready | ImageState::DoesNotMatch => {
            checked_rows(kind, state, image)
        }
    }
}

fn check_row(kind: Kind) -> ImageRow {
    row(
        "Check",
        format!(
            "Marshal checks the {} when the runners start.",
            kind.subject()
        ),
    )
}

fn block(label: String, state: ImageState, rows: Vec<ImageRow>) -> ImageBlock {
    ImageBlock {
        label,
        state,
        word: state.word(),
        tone: state.tone(),
        rows,
    }
}

/// the images a snapshot that lists none stands for: the image check has not run, or no
/// configuration can be used. Each image the host builds is there, Not checked unless a build
/// is on it.
fn unlisted(words: &HostWords) -> &'static [Kind] {
    match words.platform {
        Platform::Windows => &[Kind::Image],
        Platform::Macos => &[Kind::GoldenVm, Kind::GoldenMacosVm],
    }
}

/// whether a leftover is a VM of a pool no longer configured, which Marshal never deletes. The
/// message of the leftovers and the card's lines tell it from one the next start removes by
/// this alone, so a new kind of leftover is placed once.
pub(crate) fn is_unconfigured_pool_vm(left: &Leftover) -> bool {
    left.kind == "vm_unconfigured_pool"
}

/// the leftovers of a snapshot as lines of the card, in the snapshot's order: a container or a
/// VM that the next start removes, or a VM of a pool no longer configured, which Marshal never
/// deletes and the host's document says how to delete.
fn leftovers(context: &Context<'_>) -> Option<ImageLeftovers> {
    let words = &context.input.words;
    let lines: Vec<String> = context
        .snapshot?
        .leftovers
        .iter()
        .map(|left| {
            let rest = if is_unconfigured_pool_vm(left) {
                format!(
                    "from a pool no longer configured; {} says how to delete it.",
                    words.host_document
                )
            } else {
                REMOVED_AT_THE_NEXT_START.to_string()
            };
            format!("{}: {rest}", plain(&left.name))
        })
        .collect();
    (!lines.is_empty()).then(|| ImageLeftovers {
        heading: format!("Leftover {}", words.workloads),
        lines,
    })
}

/// an image the host builds, with what its check found and how it stands.
pub(crate) struct Tracked<'a> {
    pub(crate) kind: Kind,
    pub(crate) image: &'a ImageInfo,
    /// what the check found, which a build in progress hides from `state`.
    pub(crate) checked: ImageState,
    pub(crate) state: ImageState,
}

/// the images of a snapshot with their states, read once for the image card and for the setup
/// list, so that the two cannot read an image differently.
pub(crate) struct Images<'a> {
    pub(crate) build: LatestBuild<'a>,
    pub(crate) tracked: Vec<Tracked<'a>>,
    /// whether the snapshot lists its images; one that lists none stands for the check not having
    /// run, or no usable configuration.
    pub(crate) listed: bool,
}

/// stands for each image of a snapshot that lists none.
static UNLISTED: LazyLock<ImageInfo> = LazyLock::new(ImageInfo::default);

pub(crate) fn tracked<'a>(context: &Context<'a>) -> Images<'a> {
    let words = &context.input.words;
    let images = context
        .snapshot
        .map(|snapshot| snapshot.images.as_slice())
        .unwrap_or_default();
    let build = LatestBuild::of(context);
    let listed = !images.is_empty();
    let entries: Vec<(Kind, &ImageInfo)> = if listed {
        images
            .iter()
            .map(|image| (Kind::of(image, words), image))
            .collect()
    } else {
        unlisted(words)
            .iter()
            .map(|&kind| (kind, &*UNLISTED))
            .collect()
    };
    let tracked = entries
        .into_iter()
        .enumerate()
        .map(|(index, (kind, image))| {
            let checked = checked_state(kind, image);
            let state = build
                .state_of(index, kind, image, listed)
                .unwrap_or(checked);
            Tracked {
                kind,
                image,
                checked,
                state,
            }
        })
        .collect();
    Images {
        build,
        tracked,
        listed,
    }
}

/// the title of the image card, which the setup list's image step takes for its name.
pub(crate) const fn title(words: &HostWords) -> &'static str {
    match words.platform {
        Platform::Windows => "Runner image",
        Platform::Macos => "Golden VMs",
    }
}

/// the image card of the list.
pub(crate) fn card(context: &Context<'_>) -> ImageCard {
    let words = &context.input.words;
    let Images {
        build,
        tracked,
        listed,
    } = tracked(context);
    let calls_for_a_build = tracked.iter().any(|each| {
        each.state == ImageState::BuildFailed
            || matches!(
                each.checked,
                ImageState::NotBuilt | ImageState::DoesNotMatch | ImageState::OutOfDate
            )
    });
    let blocks = tracked
        .iter()
        .map(|each| {
            // Windows' one unnamed image has no row to say Marshal checks it
            let unnamed = !listed && each.kind == Kind::Image;
            let rows = if unnamed && each.state == ImageState::NotChecked {
                Vec::new()
            } else {
                rows(context, &build, each.kind, each.state, each.image)
            };
            block(each.kind.label(&each.image.name), each.state, rows)
        })
        .collect();
    let no_name_known = !listed
        && matches!(&context.resident, Resident::Stopped(stop) if stop.lacks_configuration());
    let note = match words.platform {
        Platform::Windows => NO_CONFIGURATION_NOTE_WINDOWS,
        Platform::Macos => NO_CONFIGURATION_NOTE_MACOS,
    };
    ImageCard {
        title: title(words),
        key: IMAGE_CARD,
        images: blocks,
        leftovers: leftovers(context),
        note: no_name_known.then_some(note),
        calls_for_a_build,
    }
}
