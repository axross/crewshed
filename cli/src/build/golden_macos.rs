//! `build --profile axmc` for a configuration with a macOS pool: makes the golden
//! macOS VM from the pinned base in a macOS build VM and commits it by renaming the
//! build VM to the golden name; any failure or stop before the rename deletes the
//! build VM and leaves the previous golden macOS VM as it was; see
//! `docs/core/macos-pools.md#the-golden-macos-vm-build`.

use std::time::{Duration, SystemTime};

use tokio::sync::watch;
use tokio::time::Instant;

use crate::golden::macos::{
    disable_remote_access_call, disable_updates_call, flush_disk_call, install_launcher_call,
    install_runner_call, remove_runner_call,
};
use crate::golden::steps::GuestCall;
use crate::image::macos_base::{BASE_REPOSITORY, MacosBase, host_refusal};
use crate::image::macos_golden::IMAGE_NAME;
use crate::image::runner::DeclaredRunner;
use crate::instance::marshal::MarshalLock;
use crate::macos::count::{ConfiguredPool, count_macos_vms, listed_vms};
use crate::macos::name::{GOLDEN_MACOS_VM_VERSION, GoldenMacosName, build_name, is_build_name};
use crate::macos::softnet::OwnerMode;
use crate::runtime::log::Log;
use crate::runtime::tart::list::{VmEntry, VmSource};
use crate::runtime::tart::{TartClient, VmLauncher};
use crate::validate::MAX_MACOS_VMS;

use super::account::{Failure, FailureCause, ImageAccount, ImageEnd, Stage, Tracker};
use super::build_vm::{Abort, BuildVm, Session, failed_pull, failed_tart, listing_failed, text_of};
use super::golden::GoldenTimings;

const PROVISIONING_STEPS: usize = 5;

/// how long a macOS build VM's guest agent has to answer after `tart run`, longer
/// than a Linux VM's because macOS boots more slowly.
pub const MACOS_AGENT_DEADLINE: Duration = Duration::from_secs(180);

/// the bound on pulling the macOS base, a download of about 26 GB.
pub const MACOS_PULL_BUDGET: Duration = Duration::from_secs(2 * 60 * 60);

pub struct GoldenMacosBuild<'a> {
    pub client: TartClient,
    pub launcher: VmLauncher,
    pub base: MacosBase,
    pub runner: DeclaredRunner,
    /// the configured pools, which tell the count which job VMs are macOS ones.
    pub pools: Vec<ConfiguredPool>,
    /// this Mac's macOS version, as `sw_vers -productVersion` prints it.
    pub host_macos: String,
    pub log: &'a dyn Log,
    /// Marshal's lock, looked at before the build VM takes the golden name.
    pub marshal: &'a MarshalLock,
    pub timings: GoldenTimings,
    /// the owner and mode Softnet's file is judged to have, as a test gives it.
    pub softnet_owner_mode: Option<OwnerMode>,
    pub stop: watch::Receiver<Option<Instant>>,
    /// told the golden macOS VM's account at the start and at each change.
    pub report: &'a dyn Fn(&ImageAccount),
}

impl GoldenMacosBuild<'_> {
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

    /// runs the build until the golden macOS VM is committed. The error says why the
    /// build failed, which for a rename that did not succeed can be with the VM
    /// replaced, or unknown; the account tells which.
    pub async fn run(&self) -> Result<(), String> {
        let account = Tracker::new(IMAGE_NAME, self.report);
        let mut session = Session::default();
        let Err(abort) = self.make(&mut session, &account).await else {
            return Ok(());
        };
        // recorded ahead of the removal, during which a stop must not change it
        let message = account.end(abort.end("the golden macOS VM"));
        self.vm().remove_build_vm(&session).await;
        Err(message)
    }

    async fn make(&self, session: &mut Session, account: &Tracker<'_>) -> Result<(), Abort> {
        account.stage(Stage::Checking);
        self.vm().check(self.check_prerequisites()).await?;
        self.vm()
            .guard(
                self.vm()
                    .delete_leftovers(leftover_macos_build_vms, "the macOS build VM"),
            )
            .await?;
        // ahead of the count, which a leftover the clean-up left for Marshal is part of
        self.vm().check_marshal()?;
        // counted after the clean-up, so a leftover build VM this build deleted
        // never refuses it
        self.vm().check(self.check_limit()).await?;
        // looked at again after the count, directly before the pull
        self.vm().check_marshal()?;
        let base = self.base.reference();
        account.stage(Stage::Pulling);
        self.log.info(&format!("Pulling {base}."));
        self.vm()
            .guard(async { self.client.pull(&base).await.map_err(failed_pull) })
            .await?;
        let vm = build_name(SystemTime::now());
        session.vm = Some(vm.clone());
        account.stage(Stage::Preparing);
        self.log
            .info(&format!("Cloning the macOS base to the build VM {vm}."));
        self.vm()
            .guard(async { self.client.clone_vm(&base, &vm).await.map_err(failed_tart) })
            .await?;
        self.vm().boot(session, &vm).await?;
        self.provision(&vm).await?;
        let built = SystemTime::now();
        account.stage(Stage::Committing);
        self.vm()
            .shut_down(session, &vm, &flush_disk_call())
            .await?;
        let golden = GoldenMacosName::at(GOLDEN_MACOS_VM_VERSION, &self.runner.version, built)
            .ok_or_else(|| {
                Abort::from(format!(
                    "the declared runner version {} is not three numbers",
                    self.runner.version
                ))
            })?
            .to_string();
        self.vm().commit(session, &vm, &golden, account).await?;
        // nothing after the commit can fail the image
        account.end(ImageEnd::Succeeded);
        account.stage(Stage::Cleaning);
        self.log.info(&format!(
            "The golden macOS VM {golden} is built, with runner {} inside.",
            self.runner.version
        ));
        self.vm()
            .retire_old(
                || self.delete_old(&golden),
                "The stop skipped removing the old golden macOS VMs and retired macOS bases; \
                 the next build removes them.",
            )
            .await;
        Ok(())
    }

    /// Tart and Softnet, and the host's macOS against the base's.
    async fn check_prerequisites(&self) -> Result<(), Failure> {
        let (tart, softnet) = self.vm().tart_and_softnet().await?;
        if let Some(refusal) = host_refusal(&self.base, &self.host_macos) {
            return Err(Failure {
                cause: FailureCause::HostUnsupported,
                message: refusal,
            });
        }
        self.log
            .info(&format!("Using Tart {tart} and Softnet {softnet}."));
        Ok(())
    }

    /// refuses the build while two macOS VMs count against the limit.
    async fn check_limit(&self) -> Result<(), Failure> {
        let entries = self
            .client
            .list()
            .await
            .map_err(|error| listing_failed(&error))?;
        let count = count_macos_vms(&listed_vms(&entries), &self.pools, &self.client).await;
        if !count.has_free_place() {
            let names: Vec<&str> = count.counted().iter().map(|vm| vm.name.as_str()).collect();
            return Err(format!(
                "{} macOS VMs already count against the limit of {MAX_MACOS_VMS} ({}), so no \
                 macOS build VM was created; stop or delete one of them and build again",
                count.total(),
                names.join(", ")
            )
            .into());
        }
        Ok(())
    }

    async fn step(
        &self,
        vm: &str,
        number: usize,
        what: &str,
        call: &GuestCall,
    ) -> Result<(), Abort> {
        self.log.info(&format!(
            "Provisioning the golden macOS VM, step {number} of {PROVISIONING_STEPS}: {what}."
        ));
        self.vm()
            .guard(self.vm().guest(vm, call, what))
            .await
            .map(drop)
    }

    async fn provision(&self, vm: &str) -> Result<(), Abort> {
        self.step(vm, 1, "removing the base's runner", &remove_runner_call())
            .await?;
        self.step(
            vm,
            2,
            &format!("installing runner {}", self.runner.version),
            &install_runner_call(&self.runner),
        )
        .await?;
        self.step(vm, 3, "installing the launcher", &install_launcher_call())
            .await?;
        self.step(
            vm,
            4,
            "turning off Remote Login and Screen Sharing",
            &disable_remote_access_call(),
        )
        .await?;
        self.step(
            vm,
            5,
            "turning off the automatic download and installation of updates",
            &disable_updates_call(),
        )
        .await
    }

    /// after the commit: deletes every other golden macOS VM and the retired macOS
    /// bases from Tart's cache, best effort.
    async fn delete_old(&self, golden: &str) -> Result<(), String> {
        let entries = self.client.list().await.map_err(|error| {
            format!(
                "the old golden macOS VMs could not be listed ({})",
                text_of(&error)
            )
        })?;
        let retired: Vec<String> = self
            .base
            .retired
            .iter()
            .map(|digest| format!("{BASE_REPOSITORY}@{digest}"))
            .collect();
        let current = self.base.reference();
        let doomed = entries.iter().filter_map(|entry| match entry.source {
            VmSource::Local
                if entry.name != golden && GoldenMacosName::parse(&entry.name).is_some() =>
            {
                Some((entry.name.as_str(), "the old golden macOS VM"))
            }
            VmSource::Oci if entry.name != current && retired.contains(&entry.name) => {
                Some((entry.name.as_str(), "the retired macOS base"))
            }
            _ => None,
        });
        for (name, what) in doomed {
            if !self.vm().may_delete(&format!("{what} {name}")) {
                break;
            }
            self.log.info(&format!("Deleting {what} {name}."));
            if let Err(error) = self.client.delete(name, self.timings.leftover).await {
                self.log.warn(&format!(
                    "{what} {name} could not be deleted ({}); the next build tries again.",
                    text_of(&error)
                ));
            }
        }
        Ok(())
    }
}

fn leftover_macos_build_vms(entries: &[VmEntry]) -> Vec<&VmEntry> {
    entries
        .iter()
        .filter(|entry| entry.source == VmSource::Local && is_build_name(&entry.name))
        .collect()
}
