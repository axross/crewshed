#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use std::ffi::OsString;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crewshed_core::image::check::{Freshness, ImageCheck};
use crewshed_core::image::contract::{
    BUILT_LABEL, CONTRACT_LABEL, CONTRACT_VERSION, RUNNER_RELEASED_LABEL, RUNNER_VERSION_LABEL,
};
use crewshed_core::image::runner::{DECLARED_RUNNER_VERSION, release};
use crewshed_core::macos::name::GoldenMacosName;
use crewshed_core::profile::Profile;
use crewshed_core::readiness::{
    Budgets, Check, CheckKind, Host, Image, ImageKind, NextStep, Outcome, Presence, Program,
    Report, Warning, check, images,
};
use crewshed_core::runtime::backend::Backend;
use crewshed_core::runtime::docker::{DockerBackend, DockerConfig, DockerLimits};
use crewshed_core::runtime::fake::FakeClock;
use crewshed_core::validate::{Plan, validate};
use support::docker::Fake as Docker;

const DAY: u64 = 86_400;
const OLDER: &str = "2.337.0";
const IMAGE: &str = "actions-runner:local";

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn release_date(version: &str) -> &'static str {
    release(version).unwrap().released
}

fn day_start(date: &str) -> u64 {
    let stamp = date.replace('-', "");
    (0..)
        .map(|day| day * DAY)
        .find(|seconds| {
            let name = GoldenMacosName::at(1, OLDER, at(*seconds)).unwrap();
            name.built().starts_with(&stamp)
        })
        .unwrap()
}

fn declared_released() -> u64 {
    day_start(release_date(DECLARED_RUNNER_VERSION))
}

fn newer() -> String {
    let (head, patch) = DECLARED_RUNNER_VERSION.rsplit_once('.').unwrap();
    format!("{head}.{}", patch.parse::<u64>().unwrap() + 1)
}

/// budgets long enough for a loaded machine, where a test is not about them.
fn patient() -> Budgets {
    Budgets {
        version: Duration::from_secs(20),
        listing: Duration::from_secs(20),
        info: Duration::from_secs(20),
    }
}

fn axpc_plan(image: &str) -> Plan {
    let config = format!(
        r#"{{"imageName":"{image}","repositories":[{{"owner":"o","repository":"r",
        "name":"r","slots":1,"tokenPath":"C:\\r.token","volumes":[]}}]}}"#
    );
    validate(config.as_bytes(), Profile::Axpc, None)
        .outcome
        .unwrap()
}

fn only(report: &Report, kind: CheckKind) -> &Check {
    let found: Vec<&Check> = report
        .checks
        .iter()
        .filter(|check| check.kind == kind)
        .collect();
    assert_eq!(found.len(), 1, "{kind:?} of {:?}", report.checks);
    found[0]
}

fn image_check<'a>(report: &'a Report, name: &str) -> &'a Check {
    report
        .checks
        .iter()
        .find(|check| check.kind == CheckKind::Image && check.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no check of {name:?} in {:?}", report.checks))
}

fn image<'a>(report: &'a Report, name: &str) -> &'a Image {
    report
        .images
        .iter()
        .find(|image| image.name == name)
        .unwrap_or_else(|| panic!("no image {name:?} in {:?}", report.images))
}

fn assert_steps(report: &Report) {
    for check in &report.checks {
        assert_eq!(
            check.next_step.is_none(),
            check.outcome == Outcome::Passed,
            "{check:?}"
        );
        assert!(!check.message.is_empty(), "{check:?}");
    }
}

type Ending = (Outcome, Option<NextStep>);

fn ended(check: &Check) -> Ending {
    (check.outcome, check.next_step.clone())
}

const PASSED: Ending = (Outcome::Passed, None);

fn failing(step: NextStep) -> Ending {
    (Outcome::Failed, Some(step))
}

fn warning_of(step: NextStep) -> Ending {
    (Outcome::Warned, Some(step))
}

fn give_image(
    docker: &Docker,
    reference: &str,
    contract: u32,
    built: Option<u64>,
    runner: Option<(&str, &str)>,
) {
    let mut line = format!("{reference}\tsha256:1\t{CONTRACT_LABEL}={contract}");
    if let Some(built) = built {
        line.push_str(&format!("\t{BUILT_LABEL}={built}"));
    }
    if let Some((version, date)) = runner {
        line.push_str(&format!(
            "\t{RUNNER_VERSION_LABEL}={version}\t{RUNNER_RELEASED_LABEL}={date}"
        ));
    }
    docker.script("images", &line);
}

async fn judge_windows(docker: &Docker, plan: Option<&Plan>, now: u64) -> Report {
    let host = Host::Windows {
        docker: &docker.backend,
    };
    let report = check(&host, plan, patient(), at(now)).await;
    assert_steps(&report);
    report
}

fn docker_calls(docker: &Docker) -> Vec<Vec<String>> {
    (0..)
        .map_while(|number| {
            let argv = docker.dir.path().join(format!("inv-{number:06}.argv"));
            std::fs::read_to_string(argv).ok()
        })
        .map(|argv| argv.split('\0').map(str::to_string).collect())
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn a_windows_host_gets_the_docker_and_image_checks_and_a_ready_one_passes_both() {
    let docker = Docker::new();
    let now = declared_released() + 6 * DAY;
    give_image(
        &docker,
        IMAGE,
        CONTRACT_VERSION,
        Some(now - 6 * DAY),
        Some((
            DECLARED_RUNNER_VERSION,
            release_date(DECLARED_RUNNER_VERSION),
        )),
    );
    let report = judge_windows(&docker, Some(&axpc_plan(IMAGE)), now).await;
    assert!(report.passed());
    let kinds: Vec<_> = report
        .checks
        .iter()
        .map(|check| (check.kind.word(), check.name.as_deref()))
        .collect();
    assert_eq!(kinds, [("docker", None), ("image", Some(IMAGE))]);
    assert!(report.checks.iter().all(|check| ended(check) == PASSED));
    assert_eq!(
        image_check(&report, IMAGE).message,
        "The image actions-runner:local is ready."
    );
    let found = image(&report, IMAGE);
    assert_eq!(
        (found.kind, found.presence, found.warnings.as_slice()),
        (ImageKind::RunnerImage, Presence::Present, &[][..])
    );
    assert!(
        found.details.contains(&(
            "runner",
            format!("{DECLARED_RUNNER_VERSION}, released 6 days ago")
        )),
        "{:?}",
        found.details
    );
    let mut calls: Vec<String> = docker_calls(&docker)
        .iter()
        .map(|call| call[..call.len().min(2)].join(" "))
        .collect();
    calls.sort();
    assert_eq!(calls, ["image inspect", "info"]);
}

#[tokio::test(flavor = "current_thread")]
async fn an_image_warning_gives_the_step_of_the_first_row_it_matches() {
    let docker = Docker::new();
    let plan = axpc_plan(IMAGE);
    let now = declared_released() + 30 * DAY;
    let fresh = Some(now - DAY);
    let old = Some(now - 22 * DAY);
    let date = release_date(DECLARED_RUNNER_VERSION);
    let after = newer();
    let (older, same, newer) = (
        Some((OLDER, date)),
        Some((DECLARED_RUNNER_VERSION, date)),
        Some((after.as_str(), date)),
    );
    let (build, update) = (NextStep::BuildImages, NextStep::UpdateCrewshed);
    let cases = [
        ("an older runner", fresh, older, &build),
        ("the same runner", fresh, same, &update),
        ("a newer runner", fresh, newer, &update),
        (
            "a runner version that cannot be compared",
            fresh,
            Some(("2.337", date)),
            &update,
        ),
        ("an unknown runner age", fresh, None, &update),
        ("an old image, an older runner", old, older, &build),
        ("an old image, the same runner", old, same, &update),
        ("an old image, a newer runner", old, newer, &update),
        ("an old image, an unknown runner age", old, None, &update),
        (
            "not built by Crewshed, an older runner",
            None,
            older,
            &build,
        ),
        (
            "not built by Crewshed, the same runner",
            None,
            same,
            &update,
        ),
        (
            "not built by Crewshed, a newer runner",
            None,
            newer,
            &update,
        ),
    ];
    for (case, built, runner, step) in cases {
        give_image(&docker, IMAGE, CONTRACT_VERSION, built, runner);
        let report = judge_windows(&docker, Some(&plan), now).await;
        assert_eq!(
            ended(image_check(&report, IMAGE)),
            warning_of(step.clone()),
            "{case}"
        );
        assert!(report.passed(), "{case}");
    }
    give_image(
        &docker,
        IMAGE,
        CONTRACT_VERSION,
        Some(declared_released() - 7 * DAY),
        same,
    );
    let report = judge_windows(&docker, Some(&plan), declared_released()).await;
    let check = image_check(&report, IMAGE);
    assert_eq!(ended(check), warning_of(NextStep::BuildImages));
    assert_eq!(check.message, "The image is 7 days old.");
    give_image(&docker, IMAGE, CONTRACT_VERSION, None, same);
    let report = judge_windows(&docker, Some(&plan), declared_released()).await;
    assert_eq!(
        ended(image_check(&report, IMAGE)),
        warning_of(NextStep::BuildImages),
        "not built by Crewshed"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn an_image_whose_only_finding_is_old_packages_asks_for_a_build() {
    let docker = Docker::new();
    let now = declared_released() + 6 * DAY;
    give_image(
        &docker,
        IMAGE,
        CONTRACT_VERSION,
        Some(now - 21 * DAY),
        Some((
            DECLARED_RUNNER_VERSION,
            release_date(DECLARED_RUNNER_VERSION),
        )),
    );
    let report = judge_windows(&docker, Some(&axpc_plan(IMAGE)), now).await;
    let check = image_check(&report, IMAGE);
    assert_eq!(ended(check), warning_of(NextStep::BuildImages));
    assert_eq!(
        check.message,
        "The image's operating-system packages are 21 days old."
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_runner_warns_from_7_days_after_its_release() {
    let docker = Docker::new();
    let plan = axpc_plan(IMAGE);
    let runner = Some((OLDER, release_date(OLDER)));
    let released = day_start(release_date(OLDER));
    for (days, expected, word) in [
        (6, PASSED, "passed"),
        (7, warning_of(NextStep::BuildImages), "warning"),
    ] {
        let now = released + days * DAY;
        give_image(&docker, IMAGE, CONTRACT_VERSION, Some(now), runner);
        let report = judge_windows(&docker, Some(&plan), now).await;
        let check = image_check(&report, IMAGE);
        assert_eq!(ended(check), expected, "{days} days");
        assert_eq!(check.outcome.word(), word, "{days} days");
    }
    let report = judge_windows(&docker, Some(&plan), released + 7 * DAY).await;
    assert_eq!(
        image_check(&report, IMAGE).message,
        "The image's runner 2.337.0 was released 7 days ago, and a newer runner may exist."
    );
    let details = &image(&report, IMAGE).details;
    assert!(
        details.iter().all(|(field, _)| *field != "warning"),
        "{details:?}"
    );
    assert_eq!(
        image(&report, IMAGE).warnings,
        [Warning::Linux(Freshness::RunnerMayBeNewer {
            version: "2.337.0".to_string(),
            days: 7
        })]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_missing_or_unusable_image_fails_and_asks_for_a_build_whatever_it_warns_of() {
    let docker = Docker::new();
    let plan = axpc_plan(IMAGE);
    let now = declared_released() + 30 * DAY;
    give_image(&docker, "another:tag", CONTRACT_VERSION, Some(now), None);
    let report = judge_windows(&docker, Some(&plan), now).await;
    assert!(!report.passed());
    let check = image_check(&report, IMAGE);
    assert_eq!(ended(check), failing(NextStep::BuildImages));
    assert_eq!(check.outcome.word(), "failed");
    assert_eq!(image(&report, IMAGE).presence, Presence::Missing);

    give_image(
        &docker,
        IMAGE,
        CONTRACT_VERSION + 1,
        Some(now),
        Some((
            DECLARED_RUNNER_VERSION,
            release_date(DECLARED_RUNNER_VERSION),
        )),
    );
    let report = judge_windows(&docker, Some(&plan), now).await;
    let check = image_check(&report, IMAGE);
    assert_eq!(ended(check), failing(NextStep::BuildImages));
    assert!(
        check.message.contains(&format!(
            "has image contract {}, but this CLI needs image contract {CONTRACT_VERSION}. \
             The image's runner {DECLARED_RUNNER_VERSION} was released 30 days ago and never \
             updates itself.",
            CONTRACT_VERSION + 1
        )),
        "{}",
        check.message
    );
    assert_eq!(image(&report, IMAGE).presence, Presence::Unusable);
}

fn impatient_docker(image_check_budget: Duration) -> Docker {
    Docker::with_limits(DockerLimits {
        image_check_budget,
        ..DockerLimits::default()
    })
}

#[tokio::test(flavor = "current_thread")]
async fn an_image_a_docker_that_answers_cannot_read_asks_for_an_inspect() {
    let plan = axpc_plan(IMAGE);
    let no_result = "Docker gave no result for the image check";
    let exists = "docker image inspect failed for an image that exists";
    // a tight budget for the call that hangs only, so a loaded machine cannot turn
    // the answers of the other two into timeouts
    let tight = Duration::from_secs(3);
    let normal = DockerLimits::default().image_check_budget;
    let cases: [(&[&str], Duration, &str); 3] = [
        (&["inspect_hangs"], tight, no_result),
        (&["inspect_fails", "image_ls_fails"], normal, no_result),
        (&["inspect_fails"], normal, exists),
    ];
    for (flags, budget, reason) in cases {
        let docker = impatient_docker(budget);
        for flag in flags {
            docker.script(flag, "");
        }
        let report = judge_windows(&docker, Some(&plan), declared_released()).await;
        assert_eq!(ended(only(&report, CheckKind::Docker)), PASSED);
        let check = image_check(&report, IMAGE);
        assert_eq!(
            ended(check),
            failing(NextStep::InspectImage {
                image: IMAGE.to_string()
            })
        );
        assert_eq!(
            check.message,
            format!("The image actions-runner:local could not be checked: {reason}."),
            "{flags:?}"
        );
        let found = image(&report, IMAGE);
        assert_eq!(
            (found.presence, found.warnings.len()),
            (Presence::Unknown, 0)
        );
        let told = match reason == exists {
            true => exists.to_string(),
            false => format!(
                "Docker did not answer the image check within {} s",
                budget.as_secs()
            ),
        };
        assert_eq!(
            docker.backend.check_image(IMAGE).await,
            ImageCheck::Unavailable(told),
            "{flags:?}"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_docker_that_is_missing_or_does_not_answer_gives_its_step_to_both_checks() {
    let plan = axpc_plan(IMAGE);
    let docker = DockerBackend::new(
        DockerConfig {
            program: OsString::from("/no/such/docker"),
            ..DockerConfig::default()
        },
        FakeClock::at(0),
        std::rc::Rc::new(crewshed_core::runtime::fake::MemoryLog::default()),
    );
    let host = Host::Windows { docker: &docker };
    let report = check(&host, Some(&plan), patient(), at(declared_released())).await;
    assert_steps(&report);
    let install = failing(NextStep::Install(Program::Docker));
    assert_eq!(ended(only(&report, CheckKind::Docker)), install);
    assert_eq!(ended(image_check(&report, IMAGE)), install);
    assert_eq!(
        image_check(&report, IMAGE).message,
        "The image actions-runner:local could not be checked: Docker is missing."
    );
    assert_eq!(image(&report, IMAGE).presence, Presence::Unknown);

    let docker = Docker::new();
    let report = judge_windows(&docker, Some(&plan), declared_released()).await;
    assert_eq!(ended(only(&report, CheckKind::Docker)), PASSED);
    docker.script("info_failures", "1");
    docker.script("info_client_section", "");
    let report = judge_windows(&docker, Some(&plan), declared_released()).await;
    let daemon = only(&report, CheckKind::Docker);
    assert_eq!(ended(daemon), failing(NextStep::StartDocker));
    assert_eq!(
        daemon.message,
        "`docker info` failed: Cannot connect to the Docker daemon. Is the docker daemon \
         running?"
    );
    assert_eq!(image(&report, IMAGE).presence, Presence::Present);

    docker.script("daemon_down", "");
    let report = judge_windows(&docker, Some(&plan), declared_released()).await;
    let silent = failing(NextStep::StartDocker);
    assert_eq!(ended(only(&report, CheckKind::Docker)), silent);
    assert_eq!(ended(image_check(&report, IMAGE)), silent);
    assert_eq!(
        image_check(&report, IMAGE).message,
        "The image actions-runner:local could not be checked: Docker does not answer."
    );

    let docker = impatient_docker(Duration::from_secs(2));
    docker.script("info_hangs", "");
    docker.script("inspect_hangs", "");
    let budgets = Budgets {
        info: Duration::from_secs(1),
        ..patient()
    };
    let host = Host::Windows {
        docker: &docker.backend,
    };
    let report = check(&host, Some(&plan), budgets, at(declared_released())).await;
    let silent = failing(NextStep::StartDocker);
    assert_eq!(ended(only(&report, CheckKind::Docker)), silent);
    assert_eq!(ended(image_check(&report, IMAGE)), silent);
}

#[tokio::test(flavor = "current_thread")]
async fn a_digest_in_the_image_name_asks_for_a_tag_for_any_image_finding() {
    let name = "actions-runner@sha256:0000";
    let plan = axpc_plan(name);
    let docker = Docker::new();
    let now = declared_released();
    give_image(&docker, "another:tag", CONTRACT_VERSION, Some(now), None);
    let report = judge_windows(&docker, Some(&plan), now).await;
    let check = image_check(&report, name);
    assert_eq!(ended(check), failing(NextStep::TagImageName));
    assert!(check.message.contains("names a digest"), "{check:?}");

    give_image(
        &docker,
        name,
        CONTRACT_VERSION,
        Some(now),
        Some((
            DECLARED_RUNNER_VERSION,
            release_date(DECLARED_RUNNER_VERSION),
        )),
    );
    let report = judge_windows(&docker, Some(&plan), now).await;
    assert_eq!(ended(image_check(&report, name)), PASSED, "no finding");
}

#[tokio::test(flavor = "current_thread")]
async fn without_a_configuration_a_windows_host_has_its_docker_checked_and_no_image() {
    let docker = Docker::new();
    let report = judge_windows(&docker, None, declared_released()).await;
    assert_eq!(ended(only(&report, CheckKind::Docker)), PASSED);
    let check = only(&report, CheckKind::Image);
    assert_eq!(check.name, None);
    assert_eq!(ended(check), failing(NextStep::CorrectConfiguration));
    assert!(report.images.is_empty() && !report.passed());
    assert_eq!(docker_calls(&docker), [["info"]]);
    let host = Host::Windows {
        docker: &docker.backend,
    };
    assert!(images(&host, None, patient(), at(0)).await.is_empty());
    assert_eq!(docker_calls(&docker).len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn the_images_alone_are_the_checks_images_and_ask_docker_for_nothing_else() {
    let docker = Docker::new();
    let plan = axpc_plan(IMAGE);
    let now = declared_released() + 30 * DAY;
    give_image(&docker, IMAGE, CONTRACT_VERSION, Some(now), None);
    let host = Host::Windows {
        docker: &docker.backend,
    };
    let alone = images(&host, Some(&plan), patient(), at(now)).await;
    assert_eq!(docker_calls(&docker).len(), 1);
    let report = judge_windows(&docker, Some(&plan), now).await;
    assert_eq!(alone, report.images);
    assert_eq!(
        alone[0].warnings,
        [Warning::Linux(Freshness::RunnerAgeUnknown)]
    );
}

/// 15 seconds is the limit on the answers of `host.check` and `images.list`.
#[test]
fn the_real_bounds_stay_within_15_seconds() {
    let budgets = Budgets::default();
    let docker = DockerLimits::default().image_check_budget;
    let limit = Duration::from_secs(15);
    assert!(budgets.info + docker <= limit);
    assert!(budgets.version + budgets.listing <= limit);
}

#[tokio::test(flavor = "current_thread")]
async fn a_docker_that_never_answers_ends_at_its_bounds_and_runs_once() {
    let docker = impatient_docker(Duration::from_secs(7));
    docker.script("info_hangs", "");
    docker.script("inspect_hangs", "");
    let budgets = Budgets {
        info: Duration::from_secs(6),
        ..patient()
    };
    let host = Host::Windows {
        docker: &docker.backend,
    };
    let started = Instant::now();
    let report = check(&host, Some(&axpc_plan(IMAGE)), budgets, at(0)).await;
    // each read is cut at 6 s, the image's at its budget less the second kept to end
    // the client; one after another they would take 12 s
    assert!(
        started.elapsed() < Duration::from_secs(9),
        "{:?}",
        started.elapsed()
    );
    assert!(!report.passed());
    assert_eq!(docker_calls(&docker).len(), 2);
    for call in 0..2 {
        let within = Duration::from_secs(5);
        assert!(support::tart::ended_within(docker.dir.path(), call, within));
    }
}

#[cfg(unix)]
mod mac {
    use crewshed_core::image::check::{GoldenCheck, ImageLabels};
    use crewshed_core::image::macos_base::MacosBase;
    use crewshed_core::image::macos_golden::MacosFreshness;
    use crewshed_core::macos::name::GOLDEN_MACOS_VM_VERSION;
    use crewshed_core::macos::softnet::OwnerMode;
    use crewshed_core::readiness::images_found;
    use crewshed_core::runtime::clock::SystemClock;
    use crewshed_core::runtime::tart::GOLDEN_VM_VERSION;
    use crewshed_core::runtime::tart::golden_check::check_golden;
    use crewshed_core::runtime::tart::macos::newest_local_golden;
    use crewshed_core::runtime::tart::names::GoldenVmName;
    use std::os::unix::fs::PermissionsExt as _;

    use super::support::settle_executable;
    use super::support::softnet::Host as Softnet;
    use super::support::tart::Fake as Tart;
    use super::*;

    const LINUX_AND_MACOS: [&str; 2] = ["linux", "macos"];
    const MACOS_VM: &str = "golden macOS VM";

    fn base() -> MacosBase {
        MacosBase {
            digest: "sha256:0",
            macos_version: "26.6.2",
            published: release_date(DECLARED_RUNNER_VERSION),
            retired: &[],
        }
    }

    fn plan_of(image: &str, systems: &[&str]) -> Plan {
        let repositories: Vec<String> = systems
            .iter()
            .map(|os| {
                format!(
                    r#"{{"owner":"o","repository":"{os}","name":"{os}","os":"{os}","slots":1,
                    "tokenPath":"/{os}.token","cpus":2,"memoryGb":4,"diskGb":50}}"#
                )
            })
            .collect();
        let config = format!(
            r#"{{"imageName":"{image}","budget":{{"cpus":32,"memoryGb":64,"diskGb":400}},
            "repositories":[{}]}}"#,
            repositories.join(",")
        );
        validate(config.as_bytes(), Profile::Axmc, None)
            .outcome
            .unwrap()
    }

    fn plan() -> Plan {
        plan_of(IMAGE, &LINUX_AND_MACOS)
    }

    fn linux_vm(runner: &str, built: u64) -> String {
        GoldenVmName {
            golden_version: GOLDEN_VM_VERSION,
            contract_version: CONTRACT_VERSION,
            runner_version: runner.to_string(),
            built_seconds: built,
        }
        .to_string()
    }

    fn macos_vm(version: u32, runner: &str, built: u64) -> String {
        GoldenMacosName::at(version, runner, at(built))
            .unwrap()
            .to_string()
    }

    const SET_UP: OwnerMode = OwnerMode {
        uid: 0,
        mode: 0o4755,
    };

    struct Mac {
        tart: Tart,
        softnet: Softnet,
        owner_mode: OwnerMode,
        /// prints the version in the file beside it, and fails without one.
        sw_vers: OsString,
        base: MacosBase,
    }

    impl Mac {
        fn new() -> Self {
            let softnet = Softnet::new();
            softnet.link("bin");
            let path = softnet.path_with_system(&["bin"]);
            let sw_vers = softnet.directory("host").join("sw_vers");
            std::fs::write(&sw_vers, "#!/bin/sh\nexec cat \"$0.version\"\n").unwrap();
            std::fs::set_permissions(&sw_vers, std::fs::Permissions::from_mode(0o755)).unwrap();
            settle_executable(&sw_vers, |_| {});
            let mac = Self {
                tart: Tart::with_config(|config| config.path = Some(path)),
                softnet,
                owner_mode: SET_UP,
                sw_vers: sw_vers.into_os_string(),
                base: base(),
            };
            mac.macos_version(Some("26.6.2"));
            mac
        }

        fn macos_version(&self, version: Option<&str>) {
            let file = self.softnet.directory("host").join("sw_vers.version");
            match version {
                Some(version) => std::fs::write(file, format!("{version}\n")).unwrap(),
                None => std::fs::remove_file(file).unwrap(),
            }
        }

        fn lose_tart(&mut self) {
            // the same `PATH`, so Softnet stays the stand-in and is never one installed
            // on this machine
            let path = self.softnet.path_with_system(&["bin"]);
            self.tart = Tart::with_config(|config| {
                config.program = OsString::from("/no/such/tart");
                config.path = Some(path);
            });
        }

        fn golden(&self, runner: &str, built: u64) {
            self.vms(&[
                &linux_vm(runner, built),
                &macos_vm(GOLDEN_MACOS_VM_VERSION, runner, built),
            ]);
        }

        fn vms(&self, names: &[&str]) {
            let vms: Vec<_> = names
                .iter()
                .map(|name| (*name, "stopped", "local"))
                .collect();
            self.tart.seed(&vms);
        }

        fn host(&self) -> Host<'_, SystemClock> {
            Host::Mac {
                tart: &self.tart.client,
                softnet_owner_mode: Some(self.owner_mode),
                sw_vers: &self.sw_vers,
                base: &self.base,
            }
        }

        async fn judge(&self, plan: &Plan, now: u64) -> Report {
            let report = check(&self.host(), Some(plan), patient(), at(now)).await;
            assert_steps(&report);
            report
        }
    }

    /// neither the runner nor the base is old enough to warn at this time.
    fn now() -> u64 {
        declared_released() + DAY
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_mac_gets_the_tool_checks_and_one_image_check_for_each_golden_vm_its_pools_need() {
        let mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        let report = mac.judge(&plan(), now()).await;
        assert!(report.passed());
        let kinds: Vec<_> = report
            .checks
            .iter()
            .map(|check| (check.kind.word(), check.name.as_deref()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("tart", None),
                ("softnet", None),
                ("permissions", None),
                ("image", Some(IMAGE)),
                ("image", Some(MACOS_VM)),
            ]
        );
        assert!(report.checks.iter().all(|check| ended(check) == PASSED));
        assert_eq!(
            image_check(&report, IMAGE).message,
            "The golden VM for the image actions-runner:local is ready."
        );
        assert_eq!(
            image_check(&report, MACOS_VM).message,
            "The golden macOS VM is ready."
        );
        let found: Vec<_> = report
            .images
            .iter()
            .map(|image| (image.kind.word(), image.presence.word()))
            .collect();
        assert_eq!(
            found,
            [("golden_linux", "present"), ("golden_macos", "present")]
        );
        assert!(image(&report, IMAGE).details.contains(&(
            "runner",
            format!("{DECLARED_RUNNER_VERSION}, released 1 days ago")
        )));
        assert!(image(&report, MACOS_VM).details.contains(&(
            "base-published",
            format!("{}, 1 days ago", release_date(DECLARED_RUNNER_VERSION))
        )));
        let calls: Vec<_> = mac.tart.invocations();
        assert_eq!(calls.len(), 2, "{calls:?}");

        for (system, name, kind) in [
            ("linux", IMAGE, ImageKind::GoldenLinux),
            ("macos", MACOS_VM, ImageKind::GoldenMacos),
        ] {
            let report = mac.judge(&plan_of(IMAGE, &[system]), now()).await;
            assert_eq!(report.images.len(), 1, "{system}");
            assert_eq!(image(&report, name).kind, kind);
            assert_eq!(report.checks.len(), 4, "{system}");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_images_alone_come_from_one_listing_and_run_no_softnet() {
        let mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        let alone = images(&mac.host(), Some(&plan()), patient(), at(now())).await;
        assert_eq!(mac.tart.invocations().len(), 1);
        assert!(mac.softnet.invocations("bin").is_empty());
        assert_eq!(alone, mac.judge(&plan(), now()).await.images);
        assert!(
            images(&mac.host(), None, patient(), at(now()))
                .await
                .is_empty()
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_missing_tart_fails_its_check_and_leaves_the_images_unknown() {
        let mut mac = Mac::new();
        mac.lose_tart();
        let report = mac.judge(&plan(), now()).await;
        let install = failing(NextStep::Install(Program::Tart));
        assert_eq!(mac.softnet.invocations("bin").len(), 1);
        let tart = only(&report, CheckKind::Tart);
        assert_eq!(ended(tart), install);
        let said = tart.message.matches("could not start:").count();
        assert_eq!(said, 1, "{tart:?}");
        assert_eq!(
            image_check(&report, IMAGE).message,
            "The golden VM for the image actions-runner:local could not be checked: Tart did \
             not list its VMs."
        );
        for name in [IMAGE, MACOS_VM] {
            assert_eq!(ended(image_check(&report, name)), install, "{name}");
            assert_eq!(image(&report, name).presence, Presence::Unknown);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn each_unfit_tart_gives_its_step_and_the_images_stay_judged() {
        let mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        let install = NextStep::Install(Program::Tart);
        for (version, expected) in [
            ("2.41.2\n", warning_of(install.clone())),
            ("2.41.0\n", failing(install.clone())),
            ("2.42.0\n", failing(install.clone())),
        ] {
            mac.tart.script("version_output", version);
            let report = mac.judge(&plan(), now()).await;
            assert_eq!(
                ended(only(&report, CheckKind::Tart)),
                expected,
                "{version:?}"
            );
            assert_eq!(ended(image_check(&report, IMAGE)), PASSED, "{version:?}");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_tart_that_cannot_list_fails_its_check_and_gives_the_images_its_step() {
        let mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        mac.tart.script("fail-list", "the store is locked");
        let report = mac.judge(&plan(), now()).await;
        let ask = failing(NextStep::AskTart);
        let tart = only(&report, CheckKind::Tart);
        assert_eq!(ended(tart), ask);
        assert!(tart.message.contains("the store is locked"), "{tart:?}");
        for name in [IMAGE, MACOS_VM] {
            assert_eq!(ended(image_check(&report, name)), ask, "{name}");
            assert_eq!(image(&report, name).presence, Presence::Unknown);
        }

        mac.tart.script("version_output", "2.41.2\n");
        let report = mac.judge(&plan(), now()).await;
        let tart = only(&report, CheckKind::Tart);
        assert_eq!(ended(tart), ask);
        assert!(tart.message.contains("newer patch"), "{tart:?}");
        for name in [IMAGE, MACOS_VM] {
            assert_eq!(ended(image_check(&report, name)), ask, "{name}");
        }

        mac.tart.script("version_output", "2.40.0\n");
        let report = mac.judge(&plan(), now()).await;
        let install = failing(NextStep::Install(Program::Tart));
        let tart = only(&report, CheckKind::Tart);
        assert_eq!(ended(tart), install);
        assert!(tart.message.contains("the store is locked"), "{tart:?}");
        assert_eq!(ended(image_check(&report, IMAGE)), install);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn each_softnet_finding_gives_its_step() {
        let mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        let install = NextStep::Install(Program::Softnet);
        for (version, expected) in [
            ("softnet 0.25.1-0f1e2d3\n", warning_of(install.clone())),
            ("softnet 0.24.0-0f1e2d3\n", failing(install.clone())),
            ("softnet unknown-unknown\n", failing(install.clone())),
        ] {
            mac.softnet.script("bin", "version_output", version);
            let report = mac.judge(&plan(), now()).await;
            assert_eq!(
                ended(only(&report, CheckKind::Softnet)),
                expected,
                "{version:?}"
            );
            assert_eq!(ended(only(&report, CheckKind::Permissions)), PASSED);
        }
        mac.softnet.script("bin", "hang-version", "");
        let budgets = Budgets {
            version: Duration::from_secs(2),
            ..patient()
        };
        let report = check(&mac.host(), Some(&plan()), budgets, at(now())).await;
        assert_eq!(
            ended(only(&report, CheckKind::Softnet)),
            failing(NextStep::SetUpSoftnet)
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_softnet_file_with_the_wrong_owner_or_mode_is_never_started() {
        let mut mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        for (uid, mode) in [(501, 0o4755), (0, 0o755), (0, 0o4775), (0, 0o4757)] {
            mac.owner_mode = OwnerMode { uid, mode };
            let report = mac.judge(&plan(), now()).await;
            let set_up = failing(NextStep::SetUpSoftnet);
            assert_eq!(ended(only(&report, CheckKind::Permissions)), set_up);
            let softnet = only(&report, CheckKind::Softnet);
            assert_eq!(ended(softnet), set_up, "{uid} {mode:o}");
            assert!(softnet.message.contains("was not run"), "{softnet:?}");
            assert_eq!(ended(image_check(&report, IMAGE)), PASSED);
        }
        assert!(mac.softnet.invocations("bin").is_empty());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn without_a_softnet_file_both_its_checks_point_to_the_installation() {
        let mut mac = Mac::new();
        mac.golden(DECLARED_RUNNER_VERSION, now());
        assert!(mac.judge(&plan(), now()).await.passed());
        std::fs::remove_file(mac.softnet.directory("bin").join("softnet")).unwrap();
        let report = mac.judge(&plan(), now()).await;
        let install = failing(NextStep::Install(Program::Softnet));
        assert_eq!(ended(only(&report, CheckKind::Permissions)), install);
        assert_eq!(ended(only(&report, CheckKind::Softnet)), install);
        mac.owner_mode = OwnerMode { uid: 501, mode: 0 };
        let report = mac.judge(&plan(), now()).await;
        assert_eq!(ended(only(&report, CheckKind::Permissions)), install);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_missing_golden_vm_asks_for_a_build_whatever_the_base_or_the_other_warns_of() {
        let mac = Mac::new();
        let old_base = declared_released() + 30 * DAY;
        let report = mac.judge(&plan(), old_base).await;
        for name in [IMAGE, MACOS_VM] {
            assert_eq!(
                ended(image_check(&report, name)),
                failing(NextStep::BuildImages),
                "{name}"
            );
            assert_eq!(image(&report, name).presence, Presence::Missing);
        }
        assert_eq!(
            image(&report, MACOS_VM).warnings,
            [Warning::GoldenMacos(MacosFreshness::BaseOld { days: 30 })]
        );

        mac.vms(&[&macos_vm(
            GOLDEN_MACOS_VM_VERSION + 1,
            DECLARED_RUNNER_VERSION,
            old_base,
        )]);
        let report = mac.judge(&plan_of(IMAGE, &["macos"]), old_base).await;
        assert_eq!(
            ended(image_check(&report, MACOS_VM)),
            failing(NextStep::BuildImages)
        );
        assert_eq!(image(&report, MACOS_VM).presence, Presence::Unusable);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_golden_linux_vm_of_another_golden_vm_version_is_unusable_and_asks_for_a_build() {
        let mac = Mac::new();
        let other = GoldenVmName {
            golden_version: GOLDEN_VM_VERSION + 1,
            contract_version: CONTRACT_VERSION,
            runner_version: DECLARED_RUNNER_VERSION.to_string(),
            built_seconds: now(),
        }
        .to_string();
        mac.vms(&[&other]);
        let report = mac.judge(&plan_of(IMAGE, &["linux"]), now()).await;
        let check = image_check(&report, IMAGE);
        assert_eq!(ended(check), failing(NextStep::BuildImages));
        assert_eq!(
            check.message,
            format!(
                "The golden VM {other} has golden VM version {} and image contract \
                 {CONTRACT_VERSION}, but this CLI needs golden VM version {GOLDEN_VM_VERSION} \
                 and image contract {CONTRACT_VERSION}.",
                GOLDEN_VM_VERSION + 1
            )
        );
        assert_eq!(image(&report, IMAGE).presence, Presence::Unusable);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_golden_vm_whose_only_warning_is_the_old_base_gives_the_crewshed_update() {
        let mut mac = Mac::new();
        mac.base = MacosBase {
            published: "2026-01-01",
            ..base()
        };
        mac.golden(DECLARED_RUNNER_VERSION, now());
        let report = mac.judge(&plan(), now()).await;
        assert_eq!(ended(image_check(&report, IMAGE)), PASSED);
        let macos = image_check(&report, MACOS_VM);
        assert_eq!(ended(macos), warning_of(NextStep::UpdateCrewshed));
        let days = (now() - day_start("2026-01-01")) / DAY;
        assert_eq!(
            macos.message,
            format!("The pinned macOS base is {days} days old.")
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_golden_vm_whose_only_finding_is_its_build_age_asks_for_a_build() {
        let mac = Mac::new();
        let now = declared_released() + 6 * DAY;
        mac.golden(DECLARED_RUNNER_VERSION, now - 7 * DAY);
        let report = mac.judge(&plan(), now).await;
        for (name, message) in [
            (IMAGE, "The golden VM is 7 days old."),
            (MACOS_VM, "The golden macOS VM is 7 days old."),
        ] {
            let check = image_check(&report, name);
            assert_eq!(ended(check), warning_of(NextStep::BuildImages), "{name}");
            assert_eq!(check.message, message);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_golden_vm_runner_gives_the_build_when_this_release_installs_a_newer_one() {
        let mac = Mac::new();
        let now = declared_released() + 8 * DAY;
        let after = newer();
        for (built, case) in [(now, "fresh"), (now - 22 * DAY, "an old golden VM")] {
            for (runner, step) in [
                (OLDER, NextStep::BuildImages),
                (DECLARED_RUNNER_VERSION, NextStep::UpdateCrewshed),
                (after.as_str(), NextStep::UpdateCrewshed),
                ("2.336.0", NextStep::UpdateCrewshed),
            ] {
                mac.golden(runner, built);
                let report = mac.judge(&plan(), now).await;
                for name in [IMAGE, MACOS_VM] {
                    assert_eq!(
                        ended(image_check(&report, name)),
                        warning_of(step.clone()),
                        "{case}, {runner}, {name}"
                    );
                }
            }
        }
        mac.golden(&after, now);
        let report = mac.judge(&plan(), now).await;
        assert_eq!(
            image(&report, IMAGE).warnings,
            [Warning::Linux(Freshness::RunnerAgeUnknown)]
        );
        assert_eq!(
            image_check(&report, IMAGE).message,
            "The golden VM's runner has no known release date, so its age is unknown."
        );
        assert_eq!(
            image(&report, MACOS_VM).warnings,
            [Warning::GoldenMacos(MacosFreshness::RunnerAgeUnknown)]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_mac_older_than_the_base_asks_for_a_macos_update_for_any_golden_macos_finding() {
        let mut mac = Mac::new();
        mac.macos_version(Some("26.5"));
        let report = mac.judge(&plan(), now()).await;
        let macos = image_check(&report, MACOS_VM);
        assert_eq!(ended(macos), failing(NextStep::UpdateMacos));
        assert!(macos.message.contains("update the Mac first"), "{macos:?}");
        assert_eq!(
            ended(image_check(&report, IMAGE)),
            failing(NextStep::BuildImages),
            "the golden Linux VM has no such requirement"
        );

        mac.golden(DECLARED_RUNNER_VERSION, now());
        let report = mac.judge(&plan(), now()).await;
        assert_eq!(ended(image_check(&report, MACOS_VM)), PASSED, "no finding");

        mac.vms(&[]);
        let plan = plan_of("runner@sha256:0", &LINUX_AND_MACOS);
        let report = mac.judge(&plan, now()).await;
        for name in ["runner@sha256:0", MACOS_VM] {
            assert_eq!(
                ended(image_check(&report, name)),
                failing(NextStep::TagImageName),
                "{name}"
            );
        }
        mac.lose_tart();
        let before = mac.softnet.invocations("bin").len();
        let report = mac.judge(&plan, now()).await;
        assert_eq!(mac.softnet.invocations("bin").len(), before + 1);
        assert_eq!(
            ended(image_check(&report, MACOS_VM)),
            failing(NextStep::Install(Program::Tart))
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_mac_whose_macos_version_could_not_be_read_is_not_sent_to_update_it() {
        let mac = Mac::new();
        mac.macos_version(None);
        let report = mac.judge(&plan(), now()).await;
        assert_eq!(
            ended(image_check(&report, MACOS_VM)),
            failing(NextStep::BuildImages)
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn without_a_configuration_a_mac_has_its_tools_checked_and_one_unnamed_image() {
        let mac = Mac::new();
        let report = check(&mac.host(), None, patient(), at(now())).await;
        assert_steps(&report);
        let kinds: Vec<_> = report
            .checks
            .iter()
            .map(|check| (check.kind.word(), check.name.is_some(), check.outcome))
            .collect();
        assert_eq!(
            kinds,
            [
                ("tart", false, Outcome::Passed),
                ("softnet", false, Outcome::Passed),
                ("permissions", false, Outcome::Passed),
                ("image", false, Outcome::Failed),
            ]
        );
        assert_eq!(
            ended(only(&report, CheckKind::Image)),
            failing(NextStep::CorrectConfiguration)
        );
        assert!(report.images.is_empty());
    }

    fn facts(image: &Image) -> (&str, ImageKind, Presence) {
        (&image.name, image.kind, image.presence)
    }

    #[test]
    fn a_start_check_gives_each_golden_vm_that_the_pools_need() {
        let base = base();
        let vm = macos_vm(GOLDEN_MACOS_VM_VERSION, DECLARED_RUNNER_VERSION, now());
        let linux_vm = linux_vm(DECLARED_RUNNER_VERSION, now());
        let matching = ImageCheck::Golden(GoldenCheck::Matching {
            name: linux_vm,
            labels: ImageLabels::default(),
        });
        for (checked, golden_macos, presence) in [
            (
                ImageCheck::Unavailable("no listing".into()),
                None,
                Presence::Unknown,
            ),
            (
                ImageCheck::Golden(GoldenCheck::Missing),
                Some(None),
                Presence::Missing,
            ),
            (matching, Some(Some(vm.as_str())), Presence::Present),
        ] {
            let linux = (IMAGE, ImageKind::GoldenLinux, presence);
            let macos = (MACOS_VM, ImageKind::GoldenMacos, presence);
            for (systems, expected) in [
                (&LINUX_AND_MACOS[..], vec![linux, macos]),
                (&["linux"][..], vec![linux]),
                (&["macos"][..], vec![macos]),
            ] {
                let found = images_found(
                    Profile::Axmc,
                    &plan_of(IMAGE, systems),
                    &checked,
                    golden_macos,
                    &base,
                    at(now()),
                );
                let found: Vec<_> = found.iter().map(facts).collect();
                assert_eq!(found, expected, "{systems:?} {checked:?}");
            }
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_start_check_gives_the_images_that_asking_the_mac_gives() {
        let mac = Mac::new();
        mac.golden(OLDER, now() - 30 * DAY);
        let entries = mac.tart.client.list().await.unwrap();
        let (golden_macos, _) = newest_local_golden(&entries).unwrap();
        let found = images_found(
            Profile::Axmc,
            &plan(),
            &check_golden(&entries),
            Some(Some(&golden_macos)),
            &mac.base,
            at(now()),
        );
        let asked = images(&mac.host(), Some(&plan()), patient(), at(now())).await;
        assert_eq!(found, asked);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn with_tools_that_never_answer_every_read_ends_at_its_bound_and_runs_once() {
        let mac = Mac::new();
        mac.tart.script("hang-version", "");
        mac.tart.script("hang-list", "");
        mac.softnet.script("bin", "hang-version", "");
        let budgets = Budgets {
            version: Duration::from_secs(3),
            listing: Duration::from_secs(3),
            info: Duration::from_secs(3),
        };
        // three reads of 3 s each: one after another they would take 9 s
        let together = Duration::from_secs(8);
        let started = Instant::now();
        let report = check(&mac.host(), Some(&plan()), budgets, at(now())).await;
        assert!(started.elapsed() < together, "{:?}", started.elapsed());
        assert_steps(&report);
        assert_eq!(
            ended(only(&report, CheckKind::Tart)),
            failing(NextStep::AskTart)
        );
        assert_eq!(
            ended(only(&report, CheckKind::Softnet)),
            failing(NextStep::SetUpSoftnet)
        );
        assert_eq!(ended(only(&report, CheckKind::Permissions)), PASSED);
        for name in [IMAGE, MACOS_VM] {
            assert_eq!(
                ended(image_check(&report, name)),
                failing(NextStep::AskTart)
            );
        }
        assert_eq!(mac.tart.invocations().len(), 2);
        assert_eq!(mac.softnet.invocations("bin").len(), 1);

        let started = Instant::now();
        let alone = images(&mac.host(), Some(&plan()), budgets, at(now())).await;
        assert!(started.elapsed() < together, "{:?}", started.elapsed());
        assert!(
            alone
                .iter()
                .all(|image| image.presence == Presence::Unknown)
        );
        assert_eq!(mac.tart.invocations().len(), 3);
        let within = Duration::from_secs(5);
        for call in 0..3 {
            assert!(mac.tart.ended_within(call, within), "tart call {call}");
        }
        assert!(mac.softnet.ended_within("bin", 0, within));
    }
}
