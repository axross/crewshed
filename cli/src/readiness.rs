//! the judgment of what a runner host lacks. it only reads, runs its independent reads
//! together and bounds every client; see `docs/core/tart-backend.md` and
//! `docs/core/runner-images.md`.

use std::ffi::OsStr;
use std::time::{Duration, SystemTime};

use crate::image::check::{
    Freshness, GoldenCheck, IMAGE_CHECK_BUDGET, ImageCheck, every_finding, status_fields,
};
use crate::image::macos_base::{MacosBase, host_refusal};
use crate::image::macos_golden::{self, IMAGE_NAME, MacosFreshness};
use crate::image::runner::DECLARED_RUNNER_VERSION;
use crate::macos::name::GoldenMacosName;
use crate::macos::prerequisites::{
    Cause, Check as VersionCheck, Refusal, SOFTNET, SOFTNET_SECTION, TART, VERSION_BUDGET,
    check_softnet_file, check_softnet_version, check_tart_within, host_macos_version,
    section_of_document,
};
use crate::macos::softnet::{OwnerMode, owner_mode_override_from_environment};
use crate::macos::version::Version;
use crate::profile::{Os, Profile};
use crate::runtime::backend::Backend;
use crate::runtime::clock::{Clock, SystemClock};
use crate::runtime::docker::DockerBackend;
use crate::runtime::pool::image_name;
use crate::runtime::scrub::scrub_error_text;
use crate::runtime::tart::macos::{clone_source_of, newest_local_golden};
use crate::runtime::tart::{Captured, TartClient, TartError, VmEntry, golden_check::check_golden};
use crate::validate::Plan;

pub enum Host<'a, C = SystemClock> {
    Windows {
        docker: &'a DockerBackend<C>,
    },
    Mac {
        /// its `PATH` is also the one Softnet is found on.
        tart: &'a TartClient,
        /// the owner and mode Softnet's file is judged to have, as a test gives it;
        /// else the file's, or what a debug build's variable names.
        softnet_owner_mode: Option<OwnerMode>,
        /// `sw_vers`, but in a test; [`check`] reads this Mac's macOS version with it.
        sw_vers: &'a OsStr,
        /// the base a build of the golden macOS VM starts from, [`MACOS_BASE`] but in
        /// a test.
        ///
        /// [`MACOS_BASE`]: crate::image::macos_base::MACOS_BASE
        base: &'a MacosBase,
    },
}

/// the Docker image check is bounded by the backend's own limits, not by these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budgets {
    /// the bound on each of `tart --version`, `softnet --version` and
    /// `sw_vers -productVersion`.
    pub version: Duration,
    /// the bound on `tart list`.
    pub listing: Duration,
    /// the bound on `docker info`.
    pub info: Duration,
}

impl Default for Budgets {
    fn default() -> Self {
        Self {
            version: VERSION_BUDGET,
            listing: IMAGE_CHECK_BUDGET,
            info: VERSION_BUDGET,
        }
    }
}

/// which check, under the name `host.check` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    Docker,
    Tart,
    Softnet,
    Permissions,
    Image,
}

impl CheckKind {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Tart => "tart",
            Self::Softnet => "softnet",
            Self::Permissions => "permissions",
            Self::Image => "image",
        }
    }
}

/// declared with the worst last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Passed,
    Warned,
    Failed,
}

impl Outcome {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Warned => "warning",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Program {
    Docker,
    Tart,
    Softnet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextStep {
    Install(Program),
    StartDocker,
    AskTart,
    SetUpSoftnet,
    CorrectConfiguration,
    InspectImage { image: String },
    TagImageName,
    UpdateMacos,
    BuildImages,
    UpdateCrewshed,
}

impl NextStep {
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Install(Program::Docker) => {
                "Install Docker Desktop, which brings Docker's client.".to_string()
            }
            Self::Install(Program::Tart) => TART.install_advice(),
            Self::Install(Program::Softnet) => SOFTNET.install_advice(),
            Self::StartDocker => "Start Docker Desktop, then check again.".to_string(),
            Self::AskTart => {
                "Run `tart list` to see why Tart does not answer, then check again.".to_string()
            }
            Self::SetUpSoftnet => format!(
                "Set up Softnet as {} describes.",
                section_of_document(SOFTNET_SECTION)
            ),
            Self::CorrectConfiguration => "Correct the configuration with the `crewshed config` \
                 commands, or edit the file and run `crewshed config reload`."
                .to_string(),
            Self::InspectImage { image } => {
                format!("Run `docker image inspect {image}` to see why, then check again.")
            }
            Self::TagImageName => {
                "Give the image name a tag instead of the digest, then check again.".to_string()
            }
            Self::UpdateMacos => "Update macOS, then check again.".to_string(),
            Self::BuildImages => "Run `crewshed images build`.".to_string(),
            Self::UpdateCrewshed => {
                "Update Crewshed, then run `crewshed images build`.".to_string()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub kind: CheckKind,
    /// the image's name, for the check of one image.
    pub name: Option<String>,
    pub outcome: Outcome,
    /// every finding, or what was found in order.
    pub message: String,
    /// present exactly when the check did not pass.
    pub next_step: Option<NextStep>,
}

/// what an image is, under the name `images.list` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    RunnerImage,
    GoldenLinux,
    GoldenMacos,
}

impl ImageKind {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::RunnerImage => "runner_image",
            Self::GoldenLinux => "golden_linux",
            Self::GoldenMacos => "golden_macos",
        }
    }

    /// a golden Linux VM has another name and holds the image of this one, and the golden
    /// macOS VM's name says what it is.
    fn subject(self, name: &str) -> String {
        match self {
            Self::RunnerImage => format!("the image {name}"),
            Self::GoldenLinux => format!("the golden VM for the image {name}"),
            Self::GoldenMacos => format!("the {name}"),
        }
    }

    const fn noun(self) -> &'static str {
        match self {
            Self::RunnerImage => "the image",
            Self::GoldenLinux => "the golden VM",
            Self::GoldenMacos => "the golden macOS VM",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Present,
    Missing,
    /// there, with a contract or golden VM version this release cannot run.
    Unusable,
    Unknown,
}

impl Presence {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Missing => "missing",
            Self::Unusable => "unusable",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// about the runner image or the golden Linux VM.
    Linux(Freshness),
    GoldenMacos(MacosFreshness),
}

impl Warning {
    /// the code, days and version that the snapshot and the protocol give it as.
    #[must_use]
    pub fn parts(&self) -> (&'static str, Option<u64>, Option<&str>) {
        match self {
            Self::Linux(Freshness::NotBuiltByCrewshed) => ("not_built_by_crewshed", None, None),
            Self::Linux(Freshness::PackagesOld { days }) => ("packages_old", Some(*days), None),
            Self::Linux(Freshness::ImageOld { days })
            | Self::GoldenMacos(MacosFreshness::ImageOld { days }) => {
                ("image_old", Some(*days), None)
            }
            Self::Linux(Freshness::RunnerOld { version, days })
            | Self::GoldenMacos(MacosFreshness::RunnerOld { version, days }) => {
                ("runner_old", Some(*days), Some(version))
            }
            Self::Linux(Freshness::RunnerMayBeNewer { version, days })
            | Self::GoldenMacos(MacosFreshness::RunnerMayBeNewer { version, days }) => {
                ("runner_may_be_newer", Some(*days), Some(version))
            }
            Self::Linux(Freshness::RunnerAgeUnknown)
            | Self::GoldenMacos(MacosFreshness::RunnerAgeUnknown) => {
                ("runner_age_unknown", None, None)
            }
            Self::GoldenMacos(MacosFreshness::BaseOld { days }) => ("base_old", Some(*days), None),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub name: String,
    pub kind: ImageKind,
    pub presence: Presence,
    /// the lines of its latest check, by name, as the snapshot carries them.
    pub details: Vec<(&'static str, String)>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub checks: Vec<Check>,
    pub images: Vec<Image>,
}

impl Report {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.checks
            .iter()
            .all(|check| check.outcome != Outcome::Failed)
    }
}

pub async fn check<C: Clock>(
    host: &Host<'_, C>,
    plan: Option<&Plan>,
    budgets: Budgets,
    now: SystemTime,
) -> Report {
    match host {
        Host::Windows { docker } => check_windows(docker, plan, budgets, now).await,
        Host::Mac {
            tart,
            softnet_owner_mode,
            sw_vers,
            base,
        } => {
            let path = tart.config().path.as_deref();
            let (version, listing, (softnet, permissions), macos_version) = tokio::join!(
                check_tart_within(tart, budgets.version),
                tart.list_within(budgets.listing),
                softnet_checks(path, *softnet_owner_mode, budgets.version),
                host_macos_version(sw_vers, budgets.version),
            );
            let (found, version) = version_finding(Program::Tart, "Tart", version);
            let listed = listing.as_deref();
            let findings = tart_findings(found, listed.err());
            let mut checks = vec![
                verdict(
                    CheckKind::Tart,
                    None,
                    &findings,
                    &[],
                    format!(
                        "Tart {} runs and lists its VMs.",
                        version.unwrap_or_default()
                    ),
                ),
                softnet,
                permissions,
            ];
            let Some(plan) = plan else {
                checks.push(no_configuration());
                return Report {
                    checks,
                    images: Vec::new(),
                };
            };
            let unread = findings
                .iter()
                .filter(|finding| finding.outcome == Outcome::Failed)
                .map(|finding| finding.row.clone())
                .min()
                .unwrap_or(Row::Silent(Program::Tart));
            let old_mac = macos_version
                .ok()
                .and_then(|version| host_refusal(base, &version))
                .map(|refusal| (Row::OldMac, refusal));
            let digest = digest_condition(image_name(plan));
            let mut images = Vec::new();
            for judged in mac_images(plan, listed.ok(), &unread, base, now) {
                let mut conditions: Vec<_> = digest.iter().cloned().collect();
                if judged.image.kind == ImageKind::GoldenMacos {
                    conditions.extend(old_mac.clone());
                }
                checks.push(judged.check(&conditions));
                images.push(judged.image);
            }
            Report { checks, images }
        }
    }
}

/// [`images`] as a runner start's check found them, without asking the host again.
/// `golden_macos` is the newest golden macOS VM, `Some(None)` when there is none and
/// none when no listing said.
#[must_use]
pub fn images_found(
    profile: Profile,
    plan: &Plan,
    checked: &ImageCheck,
    golden_macos: Option<Option<&str>>,
    base: &MacosBase,
    now: SystemTime,
) -> Vec<Image> {
    let judged = match profile {
        Profile::Axpc => vec![runner_image(image_name(plan), checked, None, now)],
        Profile::Axmc => {
            let silent = Row::Silent(Program::Tart);
            golden_vms(plan, checked, golden_macos, &silent, base, now)
        }
    };
    judged.into_iter().map(|judged| judged.image).collect()
}

pub async fn images<C: Clock>(
    host: &Host<'_, C>,
    plan: Option<&Plan>,
    budgets: Budgets,
    now: SystemTime,
) -> Vec<Image> {
    let Some(plan) = plan else {
        return Vec::new();
    };
    let judged = match host {
        Host::Windows { docker } => {
            let name = image_name(plan);
            let checked = docker.check_image(name).await;
            vec![runner_image(name, &checked, None, now)]
        }
        Host::Mac { tart, base, .. } => {
            let listing = tart.list_within(budgets.listing).await;
            mac_images(
                plan,
                listing.as_deref().ok(),
                &Row::Silent(Program::Tart),
                base,
                now,
            )
        }
    };
    judged.into_iter().map(|judged| judged.image).collect()
}

/// the rows of the next-step table, in its order: of the findings that count, the
/// first row that matches gives the next step.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Row {
    Missing(Program),
    /// a version of Tart or Softnet that does not run, or a newer patch.
    Unfit(Program),
    /// Docker or Tart does not answer, or Tart cannot list its VMs.
    Silent(Program),
    /// Softnet does not answer, was not run, or its file has the wrong permissions.
    SoftnetSetup,
    NoConfiguration,
    /// Docker answers, but the image of this name could not be read.
    Unread(String),
    /// any image finding while the configured image name contains a digest.
    DigestName,
    /// any golden macOS VM finding while the Mac is older than its base requires.
    OldMac,
    /// the image is missing or unusable.
    Absent,
    /// a runner warning on an older runner than this release installs.
    OlderRunner,
    /// any other runner warning, an unknown runner age, or an old macOS base.
    Release,
    /// the image is old, or Crewshed did not build it.
    OldImage,
}

impl Row {
    fn next_step(self) -> NextStep {
        match self {
            Self::Missing(program) | Self::Unfit(program) => NextStep::Install(program),
            Self::Silent(Program::Tart) => NextStep::AskTart,
            Self::Silent(Program::Docker) => NextStep::StartDocker,
            Self::Silent(Program::Softnet) | Self::SoftnetSetup => NextStep::SetUpSoftnet,
            Self::NoConfiguration => NextStep::CorrectConfiguration,
            Self::Unread(image) => NextStep::InspectImage { image },
            Self::DigestName => NextStep::TagImageName,
            Self::OldMac => NextStep::UpdateMacos,
            Self::Absent | Self::OlderRunner | Self::OldImage => NextStep::BuildImages,
            Self::Release => NextStep::UpdateCrewshed,
        }
    }
}

#[derive(Debug, Clone)]
struct Finding {
    row: Row,
    outcome: Outcome,
    text: String,
}

fn failed(row: Row, text: impl Into<String>) -> Finding {
    Finding {
        row,
        outcome: Outcome::Failed,
        text: text.into(),
    }
}

/// a row of the table that applies to any finding about an image, and what it says.
type Condition = (Row, String);

/// the next step comes from the failed findings if there are any, and else from the
/// warnings; `conditions` are rows that apply to whatever was found, and alone find
/// nothing.
fn verdict(
    kind: CheckKind,
    name: Option<String>,
    findings: &[Finding],
    conditions: &[Condition],
    passed: String,
) -> Check {
    let outcome = findings
        .iter()
        .map(|finding| finding.outcome)
        .max()
        .unwrap_or(Outcome::Passed);
    let first = findings
        .iter()
        .filter(|finding| finding.outcome == outcome)
        .map(|finding| &finding.row)
        .min();
    let Some(first) = first else {
        return Check {
            kind,
            name,
            outcome,
            message: passed,
            next_step: None,
        };
    };
    let row = conditions
        .iter()
        .map(|(row, _)| row)
        .fold(first, Ord::min)
        .clone();
    let message = findings
        .iter()
        .map(|finding| &finding.text)
        .chain(conditions.iter().map(|(_, text)| text))
        .map(|text| sentence(text))
        .collect::<Vec<_>>()
        .join(" ");
    Check {
        kind,
        name,
        outcome,
        message,
        next_step: Some(row.next_step()),
    }
}

fn sentence(text: &str) -> String {
    let mut characters = text.chars();
    let mut sentence: String = characters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(characters)
        .collect();
    if !sentence.ends_with(['.', '?', '!']) {
        sentence.push('.');
    }
    sentence
}

fn refused(program: Program, name: &str, refusal: Refusal) -> Finding {
    let row = match (refusal.cause, program) {
        (Cause::Missing, _) => Row::Missing(program),
        (Cause::Version, _) => Row::Unfit(program),
        (Cause::Setup, _) | (Cause::NotAnswering | Cause::Unwaited, Program::Softnet) => {
            Row::SoftnetSetup
        }
        (Cause::NotAnswering | Cause::Unwaited, _) => Row::Silent(program),
    };
    // the refusal of a program that started sends to an installation, which is not
    // what an operator whose program is there needs
    if refusal.cause == Cause::Unwaited {
        return failed(
            row,
            format!("{name} started, but waiting for it failed, so its version is not known"),
        );
    }
    failed(row, refusal.message)
}

fn version_finding(
    program: Program,
    name: &str,
    check: VersionCheck,
) -> (Option<Finding>, Option<String>) {
    match check.into_result() {
        Ok((version, warning)) => {
            let warning = warning.map(|text| Finding {
                row: Row::Unfit(program),
                outcome: Outcome::Warned,
                text,
            });
            (warning, Some(version))
        }
        Err(refusal) => (Some(refused(program, name, refusal)), None),
    }
}

async fn check_windows<C: Clock>(
    docker: &DockerBackend<C>,
    plan: Option<&Plan>,
    budgets: Budgets,
    now: SystemTime,
) -> Report {
    let name = plan.map(image_name);
    let (info, checked) = tokio::join!(docker.info(budgets.info), async {
        match name {
            Some(name) => Some((name, docker.read_image(name).await)),
            None => None,
        }
    });
    let found = info_finding(info);
    let mut checks = vec![verdict(
        CheckKind::Docker,
        None,
        found.as_slice(),
        &[],
        "Docker answers.".to_string(),
    )];
    let mut images = Vec::new();
    match checked {
        Some((name, read)) => {
            let checked = read.unwrap_or_else(|| {
                let reason = match &found {
                    Some(docker) if docker.row == Row::Missing(Program::Docker) => {
                        "Docker is missing"
                    }
                    Some(_) => "Docker does not answer",
                    None => "Docker gave no result for the image check",
                };
                ImageCheck::Unavailable(reason.to_string())
            });
            let docker_row = found.map(|docker| docker.row);
            let judged = runner_image(name, &checked, docker_row, now);
            let digest = digest_condition(name);
            checks.push(judged.check(digest.as_slice()));
            images.push(judged.image);
        }
        None => checks.push(no_configuration()),
    }
    Report { checks, images }
}

fn info_finding(info: Result<Captured, TartError>) -> Option<Finding> {
    let silent = |text: String| Some(failed(Row::Silent(Program::Docker), text));
    match info {
        Ok(answer) if answer.succeeded() => None,
        Ok(answer) => {
            // a real client also prints its own section on standard output
            let mut cause = scrub_error_text(&answer.stderr, "");
            if cause.is_empty() {
                cause = answer.error_text();
            }
            silent(format!("`docker info` failed: {cause}"))
        }
        Err(TartError::Unavailable(error)) => Some(failed(
            Row::Missing(Program::Docker),
            format!(
                "Docker's client could not be started ({})",
                scrub_error_text(&error.to_string(), "")
            ),
        )),
        Err(TartError::TimedOut(budget)) => silent(format!(
            "`docker info` did not answer within {} s",
            budget.as_secs()
        )),
        Err(_) => silent("Docker gave no answer to `docker info`".to_string()),
    }
}

fn tart_findings(found: Option<Finding>, listing: Option<&TartError>) -> Vec<Finding> {
    let missing = Row::Missing(Program::Tart);
    let is_missing = found.as_ref().is_some_and(|finding| finding.row == missing);
    // a missing Tart already says that it could not list its VMs
    let unlisted = listing.filter(|_| !is_missing).map(|error| {
        let cause = scrub_error_text(&error.to_string(), "");
        match error {
            TartError::Unavailable(_) => failed(missing, cause),
            _ => failed(
                Row::Silent(Program::Tart),
                format!("Tart did not list its VMs ({cause})"),
            ),
        }
    });
    found.into_iter().chain(unlisted).collect()
}

fn no_configuration() -> Check {
    verdict(
        CheckKind::Image,
        None,
        &[failed(
            Row::NoConfiguration,
            "There is no usable configuration, so no image was checked",
        )],
        &[],
        String::new(),
    )
}

/// the file is judged first, and a file that fails is never run.
async fn softnet_checks(
    path: Option<&OsStr>,
    owner_mode: Option<OwnerMode>,
    budget: Duration,
) -> (Check, Check) {
    let judged = owner_mode
        .map_or_else(owner_mode_override_from_environment, |mode| Ok(Some(mode)))
        .map_err(|message| Refusal {
            cause: Cause::Setup,
            message,
        })
        .and_then(|owner_mode| check_softnet_file(path, owner_mode));
    let (permissions, softnet, set_up, version) = match judged {
        Ok(found) => {
            let read = check_softnet_version(&found, path, budget).await;
            let (softnet, version) = version_finding(Program::Softnet, "Softnet", read);
            let set_up = format!("Softnet at {} is set up.", found.display());
            (None, softnet, set_up, version)
        }
        Err(refusal) => {
            let softnet = if refusal.cause == Cause::Missing {
                failed(Row::Missing(Program::Softnet), refusal.message.clone())
            } else {
                failed(
                    Row::SoftnetSetup,
                    "Softnet was not run, because its file does not pass the permissions check",
                )
            };
            let permissions = refused(Program::Softnet, "Softnet", refusal);
            (Some(permissions), Some(softnet), String::new(), None)
        }
    };
    (
        verdict(
            CheckKind::Softnet,
            None,
            softnet.as_slice(),
            &[],
            format!("Softnet {} runs.", version.unwrap_or_default()),
        ),
        verdict(
            CheckKind::Permissions,
            None,
            permissions.as_slice(),
            &[],
            set_up,
        ),
    )
}

fn digest_condition(configured: &str) -> Option<Condition> {
    configured.contains('@').then(|| {
        let text =
            format!("the configured image name {configured} names a digest, which a build refuses");
        (Row::DigestName, text)
    })
}

#[derive(Debug, Clone)]
struct Judged {
    image: Image,
    findings: Vec<Finding>,
}

impl Judged {
    fn new(image: Image, mut findings: Vec<Finding>) -> Self {
        findings.extend(
            image
                .warnings
                .iter()
                .map(|warning| warning_finding(image.kind, warning)),
        );
        Self { image, findings }
    }

    fn check(&self, conditions: &[Condition]) -> Check {
        let Image { name, kind, .. } = &self.image;
        let passed = sentence(&format!("{} is ready", kind.subject(name)));
        verdict(
            CheckKind::Image,
            Some(name.clone()),
            &self.findings,
            conditions,
            passed,
        )
    }
}

fn mac_images(
    plan: &Plan,
    entries: Option<&[VmEntry]>,
    unread: &Row,
    base: &MacosBase,
    now: SystemTime,
) -> Vec<Judged> {
    let linux = entries.map_or_else(
        || ImageCheck::Unavailable("Tart did not list its VMs".to_string()),
        check_golden,
    );
    let macos = entries.map(|entries| newest_local_golden(entries).map(|(name, _)| name));
    let macos = macos.as_ref().map(Option::as_deref);
    golden_vms(plan, &linux, macos, unread, base, now)
}

/// the golden VMs that the pools need. `linux` is the check of the golden Linux VM,
/// and `golden_macos` is as [`images_found`] takes it.
fn golden_vms(
    plan: &Plan,
    linux: &ImageCheck,
    golden_macos: Option<Option<&str>>,
    unread: &Row,
    base: &MacosBase,
    now: SystemTime,
) -> Vec<Judged> {
    let mut judged = Vec::new();
    if has_pool(plan, Os::Linux) {
        let name = image_name(plan);
        let kind = ImageKind::GoldenLinux;
        judged.push(linux_image(name, kind, linux, unread.clone(), now));
    }
    if has_pool(plan, Os::Macos) {
        judged.push(macos_image(golden_macos, unread.clone(), base, now));
    }
    judged
}

/// the image of a Windows host. one that could not be read takes `docker`, the row
/// of what `docker info` found, when it found something.
fn runner_image(name: &str, checked: &ImageCheck, docker: Option<Row>, now: SystemTime) -> Judged {
    let unread = docker.unwrap_or_else(|| Row::Unread(name.to_string()));
    linux_image(name, ImageKind::RunnerImage, checked, unread, now)
}

fn has_pool(plan: &Plan, os: Os) -> bool {
    plan.entries
        .iter()
        .any(|pool| pool.os.unwrap_or(Os::Linux) == os)
}

fn linux_image(
    name: &str,
    kind: ImageKind,
    checked: &ImageCheck,
    unread: Row,
    now: SystemTime,
) -> Judged {
    let refusal = checked.refusal(name);
    let presence = match checked {
        ImageCheck::Unavailable(_) | ImageCheck::NoLinuxPool => Presence::Unknown,
        ImageCheck::Missing | ImageCheck::Golden(GoldenCheck::Missing) => Presence::Missing,
        _ if refusal.is_some() => Presence::Unusable,
        _ => Presence::Present,
    };
    let finding = match checked {
        ImageCheck::Unavailable(reason) => Some(failed(
            unread,
            format!("{} could not be checked: {reason}", kind.subject(name)),
        )),
        _ => refusal.map(|refusal| failed(Row::Absent, refusal)),
    };
    let details = status_fields(name, Some(checked), now)
        .into_iter()
        .filter(|(field, _)| *field != "warning")
        .collect();
    let warnings = every_finding(checked, now)
        .into_iter()
        .map(Warning::Linux)
        .collect();
    let image = Image {
        name: name.to_string(),
        kind,
        presence,
        details,
        warnings,
    };
    Judged::new(image, finding.into_iter().collect())
}

fn macos_image(
    golden: Option<Option<&str>>,
    unread: Row,
    base: &MacosBase,
    now: SystemTime,
) -> Judged {
    let mut image = Image {
        name: IMAGE_NAME.to_string(),
        kind: ImageKind::GoldenMacos,
        presence: Presence::Unknown,
        details: Vec::new(),
        warnings: Vec::new(),
    };
    let Some(golden) = golden else {
        let text = "the golden macOS VM could not be checked: Tart did not list its VMs";
        return Judged::new(image, vec![failed(unread, text)]);
    };
    let named = golden.and_then(|name| Some((name.to_string(), GoldenMacosName::parse(name)?)));
    let refusal = clone_source_of(named).err();
    image.presence = match (golden, &refusal) {
        (None, _) => Presence::Missing,
        (Some(_), Some(_)) => Presence::Unusable,
        (Some(_), None) => Presence::Present,
    };
    image.details = macos_golden::lines(golden, base, now);
    image.warnings = macos_golden::findings(golden, base, now)
        .into_iter()
        .map(Warning::GoldenMacos)
        .collect();
    let finding = refusal.map(|refusal| failed(Row::Absent, refusal));
    Judged::new(image, finding.into_iter().collect())
}

/// the text states only what is so: the next step says what to do about it.
fn warning_finding(kind: ImageKind, warning: &Warning) -> Finding {
    let noun = kind.noun();
    let runner = |version: &str, days: u64| {
        let row = if is_older_than_installed(version) {
            Row::OlderRunner
        } else {
            Row::Release
        };
        let text = format!("{noun}'s runner {version} was released {days} days ago");
        (row, text)
    };
    let (row, text) = match warning {
        Warning::Linux(Freshness::NotBuiltByCrewshed) => (
            Row::OldImage,
            format!("{noun} was not built by Crewshed, so its build age is unknown"),
        ),
        Warning::Linux(Freshness::PackagesOld { days }) => (
            Row::OldImage,
            format!("{noun}'s operating-system packages are {days} days old"),
        ),
        Warning::Linux(Freshness::ImageOld { days })
        | Warning::GoldenMacos(MacosFreshness::ImageOld { days }) => {
            (Row::OldImage, format!("{noun} is {days} days old"))
        }
        Warning::Linux(Freshness::RunnerOld { version, days })
        | Warning::GoldenMacos(MacosFreshness::RunnerOld { version, days }) => {
            let (row, text) = runner(version, *days);
            (row, format!("{text} and never updates itself"))
        }
        Warning::Linux(Freshness::RunnerMayBeNewer { version, days })
        | Warning::GoldenMacos(MacosFreshness::RunnerMayBeNewer { version, days }) => {
            let (row, text) = runner(version, *days);
            (row, format!("{text}, and a newer runner may exist"))
        }
        Warning::Linux(Freshness::RunnerAgeUnknown)
        | Warning::GoldenMacos(MacosFreshness::RunnerAgeUnknown) => (
            Row::Release,
            format!("{noun}'s runner has no known release date, so its age is unknown"),
        ),
        Warning::GoldenMacos(MacosFreshness::BaseOld { days }) => (
            Row::Release,
            format!("the pinned macOS base is {days} days old"),
        ),
    };
    Finding {
        row,
        outcome: Outcome::Warned,
        text,
    }
}

fn is_older_than_installed(version: &str) -> bool {
    match (
        Version::parse(version),
        Version::parse(DECLARED_RUNNER_VERSION),
    ) {
        (Some(found), Some(installed)) => found < installed,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_of_the_table_gives_its_next_step_in_the_tables_order() {
        let tart = TART.install_advice();
        let softnet = SOFTNET.install_advice();
        let set_up = NextStep::SetUpSoftnet.text();
        let build = "Run `crewshed images build`.";
        let rows = [
            (
                Row::Missing(Program::Docker),
                "Install Docker Desktop, which brings Docker's client.",
            ),
            (Row::Missing(Program::Tart), &tart),
            (Row::Missing(Program::Softnet), &softnet),
            (Row::Unfit(Program::Tart), &tart),
            (Row::Unfit(Program::Softnet), &softnet),
            (
                Row::Silent(Program::Docker),
                "Start Docker Desktop, then check again.",
            ),
            (
                Row::Silent(Program::Tart),
                "Run `tart list` to see why Tart does not answer, then check again.",
            ),
            (Row::SoftnetSetup, &set_up),
            (
                Row::NoConfiguration,
                "Correct the configuration with the `crewshed config` commands, or edit the \
                 file and run `crewshed config reload`.",
            ),
            (
                Row::Unread("a:b".to_string()),
                "Run `docker image inspect a:b` to see why, then check again.",
            ),
            (
                Row::DigestName,
                "Give the image name a tag instead of the digest, then check again.",
            ),
            (Row::OldMac, "Update macOS, then check again."),
            (Row::Absent, build),
            (Row::OlderRunner, build),
            (
                Row::Release,
                "Update Crewshed, then run `crewshed images build`.",
            ),
            (Row::OldImage, build),
        ];
        assert!(rows.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (row, step) in rows {
            assert_eq!(row.clone().next_step().text(), step, "{row:?}");
        }
        assert_eq!(
            set_up,
            "Set up Softnet as the \"Setting Up Softnet\" section of the macOS Runner Host \
             document describes."
        );
    }

    fn warned(row: Row, text: &str) -> Finding {
        Finding {
            row,
            outcome: Outcome::Warned,
            text: text.to_string(),
        }
    }

    fn judged(findings: &[Finding], conditions: &[Condition]) -> Check {
        verdict(
            CheckKind::Image,
            None,
            findings,
            conditions,
            "Fine.".to_string(),
        )
    }

    #[test]
    fn the_failed_findings_decide_before_the_warnings_and_every_finding_is_named() {
        let check = judged(
            &[
                warned(Row::Unfit(Program::Tart), "a newer patch"),
                failed(Row::Absent, "the image is missing."),
            ],
            &[],
        );
        assert_eq!(check.outcome, Outcome::Failed);
        assert_eq!(check.next_step, Some(NextStep::BuildImages));
        assert_eq!(check.message, "A newer patch. The image is missing.");
        let check = judged(
            &[
                warned(Row::OldImage, "old"),
                warned(Row::Release, "unknown age"),
                warned(Row::OlderRunner, "older runner"),
            ],
            &[],
        );
        assert_eq!(check.outcome, Outcome::Warned);
        assert_eq!(check.next_step, Some(NextStep::BuildImages));
        let check = judged(
            &[
                warned(Row::OldImage, "old"),
                warned(Row::Release, "unknown age"),
            ],
            &[],
        );
        assert_eq!(check.next_step, Some(NextStep::UpdateCrewshed));
    }

    #[test]
    fn a_condition_takes_over_from_later_rows_and_finds_nothing_alone() {
        let old_mac = [(Row::OldMac, "update the Mac first".to_string())];
        let passed = judged(&[], &old_mac);
        assert_eq!(
            (passed.outcome, passed.next_step, passed.message.as_str()),
            (Outcome::Passed, None, "Fine.")
        );
        let check = judged(&[warned(Row::OldImage, "old")], &old_mac);
        assert_eq!(check.outcome, Outcome::Warned);
        assert_eq!(check.next_step, Some(NextStep::UpdateMacos));
        assert_eq!(check.message, "Old. Update the Mac first.");
        let check = judged(&[failed(Row::Missing(Program::Tart), "no tart")], &old_mac);
        assert_eq!(check.next_step, Some(NextStep::Install(Program::Tart)));
    }

    #[test]
    fn a_program_that_could_not_be_waited_for_is_not_sent_to_an_installation() {
        let refusal = || Refusal {
            cause: Cause::Unwaited,
            message: "Tart could not be started (x). Install Tart.".to_string(),
        };
        let tart = refused(Program::Tart, "Tart", refusal());
        assert_eq!(tart.row, Row::Silent(Program::Tart));
        assert_eq!(
            tart.text,
            "Tart started, but waiting for it failed, so its version is not known"
        );
        let softnet = refused(Program::Softnet, "Softnet", refusal());
        assert_eq!(softnet.row, Row::SoftnetSetup);
        let error = TartError::WaitFailed(std::io::Error::other("no child process"));
        let findings = tart_findings(None, Some(&error));
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].row, Row::Silent(Program::Tart));
    }

    #[test]
    fn a_tart_gone_between_its_version_read_and_the_listing_asks_for_its_installation() {
        let error = TartError::Unavailable(std::io::Error::other("no such file"));
        let findings = tart_findings(None, Some(&error));
        let check = verdict(CheckKind::Tart, None, &findings, &[], String::new());
        assert_eq!(check.next_step, Some(NextStep::Install(Program::Tart)));
        assert_eq!(
            check.message,
            "The tart client could not start: no such file."
        );
    }

    #[test]
    fn a_docker_client_that_could_not_be_waited_for_is_a_docker_that_does_not_answer() {
        let error = TartError::WaitFailed(std::io::Error::other("no child process"));
        let found = info_finding(Err(error)).map(|finding| finding.row);
        assert_eq!(found, Some(Row::Silent(Program::Docker)));
    }

    #[test]
    fn a_docker_info_that_says_nothing_on_standard_error_is_quoted_from_standard_output() {
        let answer = Captured {
            code: Some(1),
            stdout: "the daemon is starting".to_string(),
            stderr: "\n".to_string(),
            stdout_cut: false,
            stderr_cut: false,
        };
        let found = info_finding(Ok(answer)).map(|finding| finding.text);
        assert_eq!(
            found.as_deref(),
            Some("`docker info` failed: the daemon is starting")
        );
    }

    #[test]
    fn a_message_that_already_ends_its_sentence_gets_no_period() {
        for (text, expected) in [
            ("done", "Done."),
            ("done.", "Done."),
            ("running?", "Running?"),
            ("stopped!", "Stopped!"),
        ] {
            assert_eq!(sentence(text), expected);
        }
    }
}
