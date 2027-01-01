//! `build --profile axmc`: makes the golden VM in a build VM and commits it by renaming
//! the build VM to the golden name; any failure or stop before the rename deletes the
//! build VM and leaves the previous golden VM as it was; see `docs/core/build-images.md`.

use std::time::{Duration, SystemTime};

use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::golden::key::check_key_listing;
use crate::golden::pins::BASE_REFERENCE;
use crate::golden::steps::{
    GuestCall, build_vm_docker_command, disable_ssh_call, fetch_key_call, flush_disk_call,
    install_docker_call, install_launcher_call, list_key_call, prepare_call,
};
use crate::image::check::{ImageCheck, ImageLabels, checked_reference};
use crate::instance::marshal::MarshalLock;
use crate::macos::softnet::OwnerMode;
use crate::runtime::docker::forward_lines;
use crate::runtime::docker_args::{image_inspect_arguments, info_arguments};
use crate::runtime::log::Log;
use crate::runtime::tart::boot::AgentWait;
use crate::runtime::tart::list::VmSource;
use crate::runtime::tart::names::{GoldenVmName, build_vm_name, golden_vms, leftover_build_vms};
use crate::runtime::tart::{Captured, TartClient, VmLauncher};

use super::account::{Failure, FailureCause, ImageAccount, ImageEnd, Stage, Tracker};
use super::arguments::{build_arguments, image_remove_arguments, tag_arguments, temporary_tag};
use super::build_vm::{Abort, BuildVm, Session, failed_pull, failed_tart, tart_failure, text_of};
use super::steps::unix_seconds;

const PROVISIONING_STEPS: usize = 6;

/// the time bounds of the golden VM build, which tests shorten. The calls that
/// provision the VM carry their own budgets, and the image build has none, as
/// `docker build` has none on axpc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoldenTimings {
    /// the build VM's boot: from `tart run` to the guest agent's first answer.
    pub agent: AgentWait,
    /// how long the VM's Docker Engine gets to answer once the agent does.
    pub engine_wait: Duration,
    pub engine_poll: Duration,
    /// the bound on one question to the Docker Engine while waiting for it.
    pub engine_call: Duration,
    /// the bound on each other `docker` client the image build runs.
    pub docker_call: Duration,
    /// the wait `tart stop` gives `tart run` to end before it kills it, and the bound
    /// on the call.
    pub shutdown_grace: Duration,
    pub shutdown_budget: Duration,
    /// how long `tart run` has to end once the VM has stopped.
    pub run_end: Duration,
    /// the budget to get rid of one leftover build VM.
    pub leftover: Duration,
    /// the budget to delete the build VM after a failure or a stop. With the commit's
    /// two waits it fits inside the stop's 28 s exit deadline.
    pub cleanup: Duration,
    /// how long a rename under way may still finish once a stop is asked for.
    pub commit_grace_after_stop: Duration,
    /// the bound on the listing that judges a rename that did not succeed.
    pub commit_listing: Duration,
}

impl Default for GoldenTimings {
    fn default() -> Self {
        Self {
            agent: AgentWait {
                deadline: Duration::from_secs(120),
                poll: Duration::from_secs(1),
                call: Duration::from_secs(5),
            },
            engine_wait: Duration::from_secs(60),
            engine_poll: Duration::from_secs(2),
            engine_call: Duration::from_secs(10),
            docker_call: Duration::from_secs(120),
            shutdown_grace: Duration::from_secs(60),
            shutdown_budget: Duration::from_secs(90),
            run_end: Duration::from_secs(15),
            leftover: Duration::from_secs(15),
            cleanup: Duration::from_secs(15),
            commit_grace_after_stop: Duration::from_secs(5),
            commit_listing: Duration::from_secs(4),
        }
    }
}

/// one build of the golden VM, with `image` as the runner image's name inside it.
pub struct GoldenBuild<'a> {
    pub client: TartClient,
    pub launcher: VmLauncher,
    pub image: &'a str,
    /// the archive streamed to `docker build -` in the VM.
    pub context: Vec<u8>,
    pub log: &'a dyn Log,
    /// Marshal's lock, looked at before the build VM takes the golden name.
    pub marshal: &'a MarshalLock,
    pub timings: GoldenTimings,
    /// the base pins to remove from Tart's cache after the commit.
    pub retired: &'a [&'a str],
    /// the owner and mode Softnet's file is judged to have, as a test gives it; the
    /// environment's override applies when it is unset.
    pub softnet_owner_mode: Option<OwnerMode>,
    /// when a stop was asked for; it is set once.
    pub stop: watch::Receiver<Option<Instant>>,
    /// told the golden VM's account, named as `image`, at the start and at each change.
    pub report: &'a dyn Fn(&ImageAccount),
}

impl GoldenBuild<'_> {
    fn vm(&self) -> BuildVm<'_> {
        BuildVm {
            marshal: self.marshal,
            client: &self.client,
            launcher: &self.launcher,
            log: self.log,
            timings: self.timings,
            stop: &self.stop,
            softnet_owner_mode: self.softnet_owner_mode,
        }
    }

    /// runs the build until the golden VM holds the new image. The error says why the
    /// build failed, which for a rename that did not succeed can be with the golden VM
    /// replaced, or unknown; the account tells which. A stop after the commit ends the
    /// clean-up of the old golden VMs, not the build.
    pub async fn run(&self) -> Result<(), String> {
        let account = Tracker::new(self.image, self.report);
        let mut session = Session::default();
        let Err(abort) = self.make(&mut session, &account).await else {
            return Ok(());
        };
        // recorded ahead of the removal, during which a stop must not change it
        let message = account.end(abort.end("the golden VM"));
        self.vm().remove_build_vm(&session).await;
        Err(message)
    }

    async fn make(&self, session: &mut Session, account: &Tracker<'_>) -> Result<(), Abort> {
        account.stage(Stage::Checking);
        self.vm().check(self.check_prerequisites()).await?;
        self.vm()
            .guard(
                self.vm()
                    .delete_leftovers(leftover_build_vms, "the build VM"),
            )
            .await?;
        // Marshal may have started since the build as a whole was let through
        self.vm().check_marshal()?;
        account.stage(Stage::Pulling);
        self.log.info(&format!("Pulling {BASE_REFERENCE}."));
        self.vm()
            .guard(async { self.client.pull(BASE_REFERENCE).await.map_err(failed_pull) })
            .await?;
        let now = SystemTime::now();
        let vm = build_vm_name(now);
        // recorded before the clone, so a clone that fails halfway is still deleted
        session.vm = Some(vm.clone());
        account.stage(Stage::Preparing);
        self.log
            .info(&format!("Cloning the base image to the build VM {vm}."));
        self.vm()
            .guard(async {
                self.client
                    .clone_vm(BASE_REFERENCE, &vm)
                    .await
                    .map_err(failed_tart)
            })
            .await?;
        self.vm().boot(session, &vm).await?;
        self.provision(&vm).await?;
        let built = self.build_runner_image(&vm, account).await?;
        account.stage(Stage::Committing);
        self.vm()
            .shut_down(session, &vm, &flush_disk_call())
            .await?;
        let golden = GoldenVmName::current(built)
            .ok_or_else(|| {
                Abort::from("the image definition declares no runner version".to_string())
            })?
            .to_string();
        self.vm().commit(session, &vm, &golden, account).await?;
        // nothing after the commit can fail the image
        account.end(ImageEnd::Succeeded);
        account.stage(Stage::Cleaning);
        self.log.info(&format!(
            "The golden VM {golden} is built, with {} inside.",
            self.image
        ));
        self.vm()
            .retire_old(
                || self.delete_old(&golden),
                "The stop skipped removing the old golden VMs and retired base images; the next \
                 build removes them.",
            )
            .await;
        Ok(())
    }

    async fn check_prerequisites(&self) -> Result<(), Failure> {
        let (tart, softnet) = self.vm().tart_and_softnet().await?;
        self.log
            .info(&format!("Using Tart {tart} and Softnet {softnet}."));
        Ok(())
    }

    async fn step(
        &self,
        vm: &str,
        number: usize,
        what: &str,
        call: &GuestCall,
    ) -> Result<Captured, Abort> {
        self.log.info(&format!(
            "Provisioning the golden VM, step {number} of {PROVISIONING_STEPS}: {what}."
        ));
        self.vm().guard(self.vm().guest(vm, call, what)).await
    }

    /// the six guest calls of the golden VM's provisioning, in order; the key's
    /// fingerprint must match before anything is installed from Docker's repository.
    async fn provision(&self, vm: &str) -> Result<(), Abort> {
        self.step(vm, 1, "upgrading the Ubuntu packages", &prepare_call())
            .await?;
        self.step(vm, 2, "downloading Docker's signing key", &fetch_key_call())
            .await?;
        let listing = self
            .step(vm, 3, "checking Docker's signing key", &list_key_call())
            .await?;
        let key =
            check_key_listing(&listing.stdout).map_err(|error| Abort::from(error.to_string()))?;
        self.step(
            vm,
            4,
            "installing Docker Engine",
            &install_docker_call(&key),
        )
        .await?;
        self.step(vm, 5, "installing the launcher", &install_launcher_call())
            .await?;
        self.step(vm, 6, "disabling the SSH login", &disable_ssh_call())
            .await?;
        Ok(())
    }

    /// runs `docker` as root in the VM within `budget`.
    async fn docker(
        &self,
        vm: &str,
        arguments: &[String],
        budget: Duration,
        failure: &str,
    ) -> Result<Captured, Failure> {
        self.vm()
            .exec_checked(
                vm,
                &build_vm_docker_command(arguments),
                None,
                budget,
                failure,
            )
            .await
    }

    /// builds the runner image under the temporary tag as axpc does, checks its contract
    /// label, and only then tags it as the configured name. The VM is new, so there are
    /// no earlier temporary tags to remove and no old images to prune. Returns the time
    /// taken just before the build, which the temporary tag and the `built` label carry
    /// and the golden VM's name must carry too, so its freshness counts from the image.
    async fn build_runner_image(
        &self,
        vm: &str,
        account: &Tracker<'_>,
    ) -> Result<SystemTime, Abort> {
        self.vm().guard(self.wait_for_engine(vm)).await?;
        account.stage(Stage::Building);
        let now = SystemTime::now();
        let temporary = temporary_tag(self.image, now);
        self.log.info(&format!(
            "Building {} in the build VM under the temporary tag {temporary}.",
            self.image
        ));
        self.vm()
            .guard(self.docker_build(vm, &temporary, unix_seconds(now)))
            .await?;
        self.vm().guard(self.check_contract(vm, &temporary)).await?;
        let budget = self.timings.docker_call;
        self.vm()
            .guard(async {
                self.docker(
                    vm,
                    &tag_arguments(&temporary, self.image),
                    budget,
                    &format!("tagging the build as {}", self.image),
                )
                .await
            })
            .await?;
        let removed = self
            .vm()
            .guard(async {
                self.docker(
                    vm,
                    &image_remove_arguments(&temporary),
                    budget,
                    "removing the temporary tag",
                )
                .await
            })
            .await;
        match removed {
            Ok(_) => Ok(now),
            Err(Abort::Failed(failure)) => {
                self.log.warn(&format!(
                    "The temporary tag {temporary} could not be removed ({}).",
                    failure.message
                ));
                Ok(now)
            }
            Err(other) => Err(other),
        }
    }

    /// waits until the Docker Engine in the VM answers; the install started it, but
    /// it may still be starting.
    async fn wait_for_engine(&self, vm: &str) -> Result<(), Failure> {
        let timings = self.timings;
        let deadline = Instant::now() + timings.engine_wait;
        loop {
            let answered = self
                .docker(vm, &info_arguments(), timings.engine_call, "docker info")
                .await;
            let Err(failure) = answered else {
                return Ok(());
            };
            if Instant::now() + timings.engine_poll >= deadline {
                let message = format!(
                    "the Docker Engine in the build VM did not answer within {} s ({})",
                    timings.engine_wait.as_secs(),
                    failure.message
                );
                return Err(Failure { message, ..failure });
            }
            tokio::time::sleep(timings.engine_poll).await;
        }
    }

    /// runs the one `docker build` in the VM, streaming the context to its standard
    /// input and its output to the log in bounded, masked lines.
    async fn docker_build(&self, vm: &str, temporary: &str, built: u64) -> Result<(), Failure> {
        let command = build_vm_docker_command(&build_arguments(temporary, built));
        let mut child = self.client.spawn_exec(vm, &command).map_err(|error| {
            let message = format!("the image build could not start: {}", text_of(&error));
            tart_failure(&error, FailureCause::Other, message)
        })?;
        let stdin = child.stdin.take();
        let context = &self.context;
        // a client that ends early closes the pipe; its exit code says why
        let feed = async move {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(context).await;
                let _ = stdin.shutdown().await;
            }
        };
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let (_, _, _, status) = tokio::join!(
            feed,
            forward_lines(stdout, self.log),
            forward_lines(stderr, self.log),
            child.wait()
        );
        let status = status.map_err(|error| format!("the image build failed: {error}"))?;
        if status.success() {
            return Ok(());
        }
        Err(Failure::from(format!(
            "docker build exited with code {}",
            status.code().unwrap_or(-1)
        )))
    }

    /// reads the built image's labels in the VM and requires this CLI's contract.
    async fn check_contract(&self, vm: &str, temporary: &str) -> Result<(), Failure> {
        let answer = self
            .docker(
                vm,
                &image_inspect_arguments(&checked_reference(temporary)),
                self.timings.docker_call,
                "reading the built image's labels",
            )
            .await?;
        let labels = (!answer.stdout_cut)
            .then(|| ImageLabels::from_inspect(answer.stdout.as_bytes()))
            .flatten()
            .ok_or_else(|| {
                "the built image's labels are not in the form the inspect prints".to_string()
            })?;
        match ImageCheck::of_labels(labels) {
            ImageCheck::Matching(_) => Ok(()),
            other => Err(other
                .refusal(self.image)
                .unwrap_or_else(|| "the built image has another image contract".to_string())
                .into()),
        }
    }

    /// after the commit: deletes every other golden VM and the retired base pins from
    /// Tart's cache, best effort.
    async fn delete_old(&self, golden: &str) -> Result<(), String> {
        let entries = self.client.list().await.map_err(|error| {
            format!(
                "the old golden VMs could not be listed ({})",
                text_of(&error)
            )
        })?;
        let budget = self.timings.leftover;
        let others = golden_vms(&entries)
            .into_iter()
            .map(|(entry, _)| entry.name.as_str())
            .filter(|name| *name != golden);
        let retired = entries
            .iter()
            .filter(|entry| entry.source == VmSource::Oci)
            .map(|entry| entry.name.as_str())
            .filter(|name| *name != BASE_REFERENCE && self.retired.contains(name));
        for (name, what) in others
            .map(|name| (name, "the old golden VM"))
            .chain(retired.map(|name| (name, "the retired base image")))
        {
            if !self.vm().may_delete(&format!("{what} {name}")) {
                break;
            }
            self.log.info(&format!("Deleting {what} {name}."));
            if let Err(error) = self.client.delete(name, budget).await {
                self.log.warn(&format!(
                    "{what} {name} could not be deleted ({}); the next build tries again.",
                    text_of(&error)
                ));
            }
        }
        Ok(())
    }
}
