//! `build --profile axmc` with a macOS pool, which makes the golden macOS VM: the
//! library build against the fake `tart` and `softnet`, for its sequence, its
//! refusals and its clean-up.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use std::cell::RefCell;
use std::time::{Duration, UNIX_EPOCH};

use crewshed_core::build::account::{FailureCause, ImageAccount, ImageEnd, ImageOutcome, Stage};
use crewshed_core::build::golden_macos::GoldenMacosBuild;
use crewshed_core::golden::macos::LAUNCHER;
use crewshed_core::image::macos_base::MACOS_BASE;
use crewshed_core::image::macos_golden::IMAGE_NAME;
use crewshed_core::image::runner::DeclaredRunner;
use crewshed_core::macos::count::ConfiguredPool;
use crewshed_core::macos::name::{GOLDEN_MACOS_VM_VERSION, GoldenMacosName};
use crewshed_core::macos::softnet::OwnerMode;
use crewshed_core::profile::Os;
use crewshed_core::runtime::fake::MemoryLog;
use crewshed_core::runtime::tart::{TartClient, VmLauncher};
use support::golden::{describe, quick_timings, stages, summary};
use support::softnet::Host as SoftnetHost;
use support::tart::{Fake, invocations};

const LINUX_GOLDEN: &str = "crewshed-golden-linux-g2-c2-r2.337.0-20261112070106";
const UBUNTU: &str = "ghcr.io/cirruslabs/ubuntu@sha256:fb693c6ba8df94b4d89fa1d66b5eeb53a2bbcd66f8437d0b635099cd8906282d";
const LEFTOVER: &str = "crewshed-build-macos-20240101000000000";
const SHA: &str = "5a2cd92908a93d7276a194e1de6008099f3e7946f3f8e14aa7a1a7b4a31fdec2";

fn old_golden() -> String {
    GoldenMacosName::at(
        1,
        "2.336.0",
        UNIX_EPOCH + Duration::from_secs(1_704_067_200),
    )
    .unwrap()
    .to_string()
}

struct Rig {
    fake: Fake,
    _softnet: SoftnetHost,
    log: MemoryLog,
    host_macos: String,
    /// Marshal starts when a log line holds this.
    marshal_starts_at: Option<&'static str>,
    /// every account a build told, the latest last.
    reports: RefCell<Vec<ImageAccount>>,
}

impl Rig {
    fn new() -> Self {
        let softnet = SoftnetHost::new();
        softnet.link("bin");
        let path = softnet.path_with_system(&["bin"]);
        let fake = Fake::with_config(|config| config.path = Some(path.clone()));
        fake.seed(&[
            (&old_golden(), "stopped", "local"),
            (LINUX_GOLDEN, "stopped", "local"),
            (UBUNTU, "stopped", "OCI"),
        ]);
        Self {
            fake,
            _softnet: softnet,
            log: MemoryLog::default(),
            host_macos: "27.0".to_string(),
            marshal_starts_at: None,
            reports: RefCell::new(Vec::new()),
        }
    }

    async fn run(&self) -> Result<(), String> {
        let (_stop, stop) = tokio::sync::watch::channel(None);
        self.run_until(stop).await
    }

    async fn run_until(
        &self,
        stop: tokio::sync::watch::Receiver<Option<tokio::time::Instant>>,
    ) -> Result<(), String> {
        let log = support::marshal::StartsAt::new(
            &self.log,
            self.fake.dir.path(),
            self.marshal_starts_at,
        );
        Box::pin(
            GoldenMacosBuild {
                client: self.fake.client.clone(),
                launcher: VmLauncher::Direct,
                base: MACOS_BASE,
                runner: DeclaredRunner {
                    version: "2.337.0".to_string(),
                    osx_arm64_sha256: SHA.to_string(),
                },
                pools: vec![ConfiguredPool {
                    name: "mac".to_string(),
                    os: Os::Macos,
                }],
                host_macos: self.host_macos.clone(),
                log: &log,
                marshal: &support::marshal::lock(self.fake.dir.path()),
                timings: quick_timings(),
                softnet_owner_mode: Some(OwnerMode {
                    uid: 0,
                    mode: 0o4755,
                }),
                stop,
                report: &|account| self.reports.borrow_mut().push(account.clone()),
            }
            .run(),
        )
        .await
    }

    fn calls(&self) -> Vec<String> {
        invocations(self.fake.dir.path())
            .iter()
            .map(|call| describe(&call.arguments))
            .collect()
    }

    fn local_vms(&self) -> Vec<String> {
        self.fake
            .vms()
            .into_iter()
            .filter(|fields| fields[2] == "local")
            .map(|fields| fields[0].clone())
            .collect()
    }
}

/// runs the build to its end on a current-thread runtime and returns its outcome.
fn build(rig: &Rig) -> Result<(), String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(rig.run())
}

#[test]
fn the_build_provisions_the_base_and_commits_the_golden_macos_vm() {
    let rig = Rig::new();
    assert_eq!(build(&rig), Ok(()), "{:?}", rig.log.lines());
    let calls = rig.calls();
    let base = MACOS_BASE.reference();
    let order = [
        format!("pull {base}"),
        format!("clone {base} crewshed-build-macos-"),
        "run ".to_string(),
        "exec crewshed-remove-runner".to_string(),
        "exec crewshed-install-runner".to_string(),
        "exec crewshed-install-launcher".to_string(),
        "exec crewshed-disable-remote-access".to_string(),
        "exec crewshed-disable-updates".to_string(),
        "exec crewshed-flush-disk".to_string(),
        "stop crewshed-build-macos-".to_string(),
        "rename crewshed-build-macos-".to_string(),
    ];
    let mut at = 0;
    for prefix in &order {
        let found = calls[at..]
            .iter()
            .position(|call| call.starts_with(prefix.as_str()))
            .unwrap_or_else(|| panic!("no {prefix:?} after call {at}: {calls:?}"));
        at += found + 1;
    }
    let goldens: Vec<String> = rig
        .local_vms()
        .into_iter()
        .filter(|name| GoldenMacosName::parse(name).is_some())
        .collect();
    assert_eq!(goldens.len(), 1, "{goldens:?}");
    let golden = GoldenMacosName::parse(&goldens[0]).unwrap();
    assert_eq!(golden.version(), GOLDEN_MACOS_VM_VERSION);
    assert_eq!(golden.runner_version(), "2.337.0");
    assert!(
        !rig.local_vms()
            .iter()
            .any(|name| name.starts_with("crewshed-build-macos-"))
    );
    assert!(rig.local_vms().contains(&LINUX_GOLDEN.to_string()));
    assert!(rig.fake.vm_names().contains(&UBUNTU.to_string()));
    let launcher_call = rig
        .fake
        .invocations()
        .into_iter()
        .find(|call| describe(&call.arguments) == "exec crewshed-install-launcher")
        .unwrap();
    assert_eq!(launcher_call.stdin.as_deref(), Some(LAUNCHER.as_bytes()));
}

#[test]
fn marshal_starting_before_the_commit_deletes_the_build_vm_and_keeps_the_old_golden_vm() {
    let mut rig = Rig::new();
    rig.marshal_starts_at = Some("Provisioning the golden macOS VM");
    let error = build(&rig).unwrap_err();
    assert!(
        error.ends_with(&support::marshal::held(support::marshal::BUILD_AGAIN)),
        "{error}"
    );
    let calls = rig.calls();
    assert!(
        calls
            .iter()
            .any(|call| call.starts_with("exec crewshed-install-runner")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.starts_with("rename ")),
        "{calls:?}"
    );
    let locals = rig.local_vms();
    assert!(locals.contains(&old_golden()), "{locals:?}");
    assert!(
        !locals
            .iter()
            .any(|name| name.starts_with("crewshed-build-macos-")),
        "{locals:?}"
    );
}

#[test]
fn marshal_running_before_the_build_begins_pulls_clones_and_boots_nothing() {
    let rig = Rig::new();
    // the leftover and the running macOS VM fill the limit, and Marshal is the reason
    // all the same
    rig.fake.seed(&[
        (&old_golden(), "stopped", "local"),
        (LEFTOVER, "stopped", "local"),
        ("someone-elses-mac", "running", "local"),
    ]);
    let _running = support::marshal::run(rig.fake.dir.path());
    assert_eq!(
        build(&rig),
        Err(support::marshal::held(support::marshal::BUILD_AGAIN))
    );
    let calls = rig.calls();
    for prefix in ["delete ", "pull ", "clone ", "run ", "rename "] {
        assert!(
            !calls.iter().any(|call| call.starts_with(prefix)),
            "{prefix}: {calls:?}"
        );
    }
    assert!(rig.local_vms().contains(&old_golden()));
    assert!(rig.local_vms().contains(&LEFTOVER.to_string()));
}

#[test]
fn marshal_starting_during_the_clean_up_after_the_commit_leaves_the_rest() {
    let mut rig = Rig::new();
    let older = old_golden().replace("2.336.0", "2.335.0");
    rig.fake.seed(&[
        (&old_golden(), "stopped", "local"),
        (&older, "stopped", "local"),
        (LINUX_GOLDEN, "stopped", "local"),
        (UBUNTU, "stopped", "OCI"),
    ]);
    rig.marshal_starts_at = Some("Deleting the old golden macOS VM ");
    assert_eq!(build(&rig), Ok(()), "{:?}", rig.log.lines());
    let calls = rig.calls();
    let deletions = calls
        .iter()
        .filter(|call| call.starts_with("delete "))
        .count();
    assert_eq!(deletions, 1, "{calls:?}");
}

#[test]
fn a_leftover_macos_build_vm_is_deleted_first_and_the_linux_vms_are_not() {
    let rig = Rig::new();
    // the leftover and the running macOS VM would fill the limit, but the count
    // follows the leftover's deletion
    rig.fake.seed(&[
        (&old_golden(), "stopped", "local"),
        (LINUX_GOLDEN, "stopped", "local"),
        (LEFTOVER, "stopped", "local"),
        ("someone-elses-mac", "running", "local"),
    ]);
    assert_eq!(build(&rig), Ok(()), "{:?}", rig.log.lines());
    let calls = rig.calls();
    let deleted = calls
        .iter()
        .position(|c| c == &format!("delete {LEFTOVER}"))
        .unwrap();
    let pulled = calls.iter().position(|c| c.starts_with("pull ")).unwrap();
    assert!(deleted < pulled, "{calls:?}");
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with("delete crewshed-golden-linux-"))
    );
}

#[test]
fn a_runner_archive_that_fails_its_check_deletes_the_build_vm_and_keeps_the_old_golden_vm() {
    let rig = Rig::new();
    rig.fake.script(
        "fail-exec-crewshed-install-runner",
        "error: the runner archive's SHA-256 is 00, not the recorded 5a",
    );
    let outcome = build(&rig).unwrap_err();
    assert!(
        outcome.starts_with("the golden macOS VM build failed (installing runner 2.337.0 failed"),
        "{outcome}"
    );
    assert!(
        outcome.ends_with("so the golden macOS VM is unchanged"),
        "{outcome}"
    );
    assert!(rig.local_vms().contains(&old_golden()));
    assert!(
        !rig.local_vms()
            .iter()
            .any(|name| name.starts_with("crewshed-build-macos-"))
    );
    assert!(
        !rig.calls()
            .iter()
            .any(|c| c.starts_with("exec crewshed-install-launcher"))
    );
}

#[test]
fn a_failure_at_each_step_deletes_the_build_vm_and_keeps_both_golden_vms() {
    for (script, step) in [
        ("fail-pull", "pull "),
        ("fail-clone", "clone "),
        (
            "fail-exec-crewshed-remove-runner",
            "exec crewshed-remove-runner",
        ),
        (
            "fail-exec-crewshed-install-launcher",
            "exec crewshed-install-launcher",
        ),
        (
            "fail-exec-crewshed-disable-remote-access",
            "exec crewshed-disable-remote-access",
        ),
        (
            "fail-exec-crewshed-disable-updates",
            "exec crewshed-disable-updates",
        ),
        ("fail-rename", "rename "),
    ] {
        let rig = Rig::new();
        rig.fake.script(script, "it went wrong");
        let outcome = build(&rig).unwrap_err();
        assert!(
            outcome.contains("the golden macOS VM"),
            "{script}: {outcome}"
        );
        assert!(
            rig.calls().iter().any(|call| call.starts_with(step)),
            "{script}: {:?}",
            rig.calls()
        );
        let local = rig.local_vms();
        assert!(local.contains(&old_golden()), "{script}: {local:?}");
        assert!(
            local.iter().any(|name| name == LINUX_GOLDEN),
            "{script}: {local:?}"
        );
        assert!(
            !local
                .iter()
                .any(|name| name.starts_with("crewshed-build-macos-")),
            "{script}: {local:?}"
        );
    }
}

#[test]
fn a_stop_during_provisioning_deletes_the_build_vm_and_keeps_the_old_golden_vm() {
    let rig = Rig::new();
    rig.fake.script("hang-exec-crewshed-install-launcher", "");
    let outcome = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let (stop, receiver) = tokio::sync::watch::channel(None);
            let stopper = async {
                let started = std::time::Instant::now();
                while !rig
                    .calls()
                    .iter()
                    .any(|call| call.starts_with("exec crewshed-install-launcher"))
                {
                    assert!(
                        started.elapsed() < Duration::from_secs(10),
                        "{:?}",
                        rig.calls()
                    );
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                stop.send_replace(Some(tokio::time::Instant::now()));
            };
            let (outcome, ()) = tokio::join!(rig.run_until(receiver), stopper);
            outcome
        });
    let error = outcome.unwrap_err();
    assert!(error.contains("the build was stopped"), "{error}");
    let local = rig.local_vms();
    assert!(local.contains(&old_golden()), "{local:?}");
    assert!(
        !local
            .iter()
            .any(|name| name.starts_with("crewshed-build-macos-")),
        "{local:?}"
    );
}

#[test]
fn two_counting_macos_vms_refuse_the_build_before_anything_is_pulled() {
    let rig = Rig::new();
    rig.fake.seed(&[
        (&old_golden(), "stopped", "local"),
        ("someone-elses-mac", "running", "local"),
        ("crewshed-job-mac-1-20260101000000000", "stopped", "local"),
        ("someone-elses-linux", "running", "local"),
    ]);
    rig.fake.script("os-someone-elses-linux", "linux");
    assert_eq!(
        build(&rig),
        Err("2 macOS VMs already count against the limit of 2 \
             (crewshed-job-mac-1-20260101000000000, someone-elses-mac), so no macOS build VM was \
             created; stop or delete one of them and build again"
            .to_string())
    );
    assert!(
        !rig.calls()
            .iter()
            .any(|c| c.starts_with("pull ") || c.starts_with("clone "))
    );
}

#[test]
fn a_running_linux_vm_does_not_count_and_the_build_goes_on() {
    let rig = Rig::new();
    rig.fake.seed(&[
        ("someone-elses-mac", "running", "local"),
        ("someone-elses-linux", "running", "local"),
    ]);
    rig.fake.script("os-someone-elses-linux", "linux");
    assert_eq!(build(&rig), Ok(()), "{:?}", rig.log.lines());
}

#[test]
fn a_mac_older_than_the_base_refuses_the_build_before_anything_is_pulled() {
    let mut rig = Rig::new();
    rig.host_macos = "26.5".to_string();
    assert_eq!(
        build(&rig),
        Err(
            "the pinned macOS base is macOS 26.6.2, newer than this Mac's macOS 26.5; update the \
         Mac first"
                .to_string()
        )
    );
    assert!(!rig.calls().iter().any(|c| c.starts_with("pull ")));
}

fn failed_for(rig: &Rig) -> (ImageOutcome, FailureCause) {
    match summary(rig.reports.borrow().last().unwrap()) {
        (outcome, ImageEnd::Failed(failure)) => (outcome, failure.cause),
        other => panic!("the image did not fail: {other:?}"),
    }
}

#[test]
fn the_account_of_a_macos_build_passes_its_stages_and_ends_replaced() {
    let rig = Rig::new();
    assert_eq!(build(&rig), Ok(()), "{:?}", rig.log.lines());
    let reports = rig.reports.borrow();
    assert_eq!(
        stages(&reports, IMAGE_NAME),
        [
            Stage::Checking,
            Stage::Pulling,
            Stage::Preparing,
            Stage::Committing,
            Stage::Cleaning
        ]
    );
    assert_eq!(
        summary(reports.last().unwrap()),
        (ImageOutcome::Replaced, ImageEnd::Succeeded)
    );
}

#[test]
fn a_macos_build_tells_apart_why_it_failed() {
    let mut rig = Rig::new();
    rig.host_macos = "1.0".to_string();
    build(&rig).unwrap_err();
    assert_eq!(
        failed_for(&rig),
        (ImageOutcome::Unchanged, FailureCause::HostUnsupported)
    );

    let rig = Rig::new();
    rig.fake.script("fail-list", "listing went wrong");
    build(&rig).unwrap_err();
    assert_eq!(
        failed_for(&rig),
        (ImageOutcome::Unchanged, FailureCause::TartUnreachable)
    );

    let mut rig = Rig::new();
    rig.marshal_starts_at = Some("Cloning the macOS base");
    build(&rig).unwrap_err();
    assert_eq!(
        failed_for(&rig),
        (ImageOutcome::Unchanged, FailureCause::Marshal)
    );
}

#[test]
fn the_end_of_a_macos_build_is_recorded_before_its_build_vm_is_removed() {
    let rig = Rig::new();
    rig.fake
        .script("fail-exec-crewshed-install-runner", "it went wrong");
    rig.fake.script("hang-delete", "");
    let removing = async {
        while !rig
            .calls()
            .iter()
            .any(|call| call.starts_with("delete crewshed-build-macos-"))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            tokio::select! {
                result = rig.run() => panic!("the build ended: {result:?}"),
                done = tokio::time::timeout(Duration::from_secs(20), removing) => done.unwrap(),
            }
        });
    assert_eq!(
        failed_for(&rig),
        (ImageOutcome::Unchanged, FailureCause::Other)
    );
}

#[test]
fn a_macos_rename_that_fails_after_taking_effect_is_a_failed_image_that_was_replaced() {
    let rig = Rig::new();
    rig.fake.script("rename_mode", "fail_after");
    let error = build(&rig).unwrap_err();
    assert!(
        error.starts_with("the golden macOS VM was replaced: ")
            && error.contains(" exists, though the build failed ("),
        "{error}"
    );
    assert_eq!(
        failed_for(&rig),
        (ImageOutcome::Replaced, FailureCause::Other)
    );
    assert!(
        rig.local_vms().contains(&old_golden()),
        "nothing is retired"
    );
}

#[test]
fn a_stalled_macos_build_tells_apart_tart_from_the_network_and_the_guest() {
    // the pull, the local clone, and the agent that never answers
    for (script, stage, cause) in [
        ("hang-pull", Stage::Pulling, FailureCause::Other),
        (
            "hang-clone",
            Stage::Preparing,
            FailureCause::TartUnreachable,
        ),
        ("hang-exec", Stage::Preparing, FailureCause::Other),
    ] {
        let mut rig = Rig::new();
        // only the bound of the call that hangs is short; the agent's is already
        let mut config = rig.fake.client.config().clone();
        match script {
            "hang-pull" => config.limits.pull_budget = Duration::from_secs(5),
            "hang-clone" => config.limits.command_budget = Duration::from_secs(5),
            _ => {}
        }
        rig.fake.client = TartClient::new(config);
        rig.fake.script(script, "");
        build(&rig).unwrap_err();
        assert_eq!(
            failed_for(&rig),
            (ImageOutcome::Unchanged, cause),
            "{script}"
        );
        assert_eq!(
            rig.reports.borrow().last().unwrap().stage,
            Some(stage),
            "{script}"
        );
    }
}
