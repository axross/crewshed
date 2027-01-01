//! the check of the golden VM from `tart list` alone: its name records its golden VM
//! version, image contract version, runner version and build time, so nothing boots.

use crate::image::check::{GoldenCheck, ImageCheck, ImageLabels};
use crate::image::contract::CONTRACT_VERSION;
use crate::image::runner::release;

use super::list::VmEntry;
use super::names::{GOLDEN_VM_VERSION, GoldenVmName, newest_golden_vm};

/// what the name of a golden VM tells of its image, as the labels of an image would:
/// the contract and build time it records, and the runner version with its release
/// day when Crewshed's runner record holds that version.
fn labels_of(name: &GoldenVmName) -> ImageLabels {
    let released = release(&name.runner_version).map(|release| release.released);
    ImageLabels {
        contract: Some(name.contract_version.to_string()),
        built: Some(name.built_seconds.to_string()),
        runner_version: Some(name.runner_version.clone()),
        runner_released: released.map(str::to_string),
    }
}

fn runs_here(name: &GoldenVmName) -> bool {
    name.golden_version == GOLDEN_VM_VERSION && name.contract_version == CONTRACT_VERSION
}

/// checks the newest golden VM among `entries`, the one built last whatever its
/// versions: it matches when its golden VM version and image contract version are
/// this CLI's, and is mismatched otherwise; no golden VM at all is missing. A runner
/// version that differs is not a mismatch, as an image built with another runner is
/// not one; the freshness warnings read it.
#[must_use]
pub fn check_golden(entries: &[VmEntry]) -> ImageCheck {
    let Some((entry, name)) = newest_golden_vm(entries) else {
        return ImageCheck::Golden(GoldenCheck::Missing);
    };
    let labels = labels_of(&name);
    let vm = entry.name.clone();
    ImageCheck::Golden(if runs_here(&name) {
        GoldenCheck::Matching { name: vm, labels }
    } else {
        GoldenCheck::Mismatched {
            name: vm,
            golden_version: name.golden_version,
            contract_version: name.contract_version,
            labels,
        }
    })
}

/// the name of the golden VM a job VM is cloned from: the newest, when it runs here.
#[must_use]
pub fn clone_source(entries: &[VmEntry]) -> Option<&str> {
    let (entry, name) = newest_golden_vm(entries)?;
    runs_here(&name).then_some(entry.name.as_str())
}

/// a candidate uses only its own operating systems, even when the host currently runs others.
#[cfg(feature = "service")]
pub(super) fn candidate_images(
    entries: &[VmEntry],
    systems: impl Iterator<Item = crate::profile::Os>,
) -> (ImageCheck, Vec<crate::profile::Os>) {
    use crate::profile::Os;
    let mut linux = false;
    let mut macos = false;
    for system in systems {
        match system {
            Os::Linux => linux = true,
            Os::Macos => macos = true,
        }
    }
    let mut ready = Vec::new();
    let image = if linux {
        if clone_source(entries).is_some() {
            ready.push(Os::Linux);
        }
        check_golden(entries)
    } else {
        ImageCheck::NoLinuxPool
    };
    if macos && super::macos::macos_clone_source(entries).is_ok() {
        ready.push(Os::Macos);
    }
    (image, ready)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use crate::image::check::{date_seconds, freshness_warnings, status_fields};
    use crate::runtime::tart::list::{VmSource, VmState};

    use super::*;

    fn entry(name: &str) -> VmEntry {
        VmEntry {
            name: name.to_string(),
            source: VmSource::Local,
            state: VmState::Stopped,
        }
    }

    fn golden(golden: u32, contract: u32, built: u64) -> String {
        GoldenVmName {
            golden_version: golden,
            contract_version: contract,
            runner_version: "2.337.0".to_string(),
            built_seconds: built,
        }
        .to_string()
    }

    #[test]
    fn no_golden_vm_is_missing() {
        assert_eq!(
            check_golden(&[entry("crewshed-job-a-1-20240305060708009")]),
            ImageCheck::Golden(GoldenCheck::Missing)
        );
        assert_eq!(clone_source(&[]), None);
    }

    #[cfg(feature = "service")]
    #[test]
    fn a_restart_needs_only_the_golden_vms_of_its_new_pools() {
        use crate::macos::name::{GOLDEN_MACOS_VM_VERSION, GoldenMacosName};
        use crate::profile::Os::{Linux, Macos};
        let name = GoldenMacosName::at(GOLDEN_MACOS_VM_VERSION, "2.337.0", UNIX_EPOCH).unwrap();
        let entries = [
            entry(&name.to_string()),
            entry(&golden(GOLDEN_VM_VERSION, CONTRACT_VERSION, 1_000)),
        ];
        let both = [Linux, Macos];
        assert_eq!(candidate_images(&entries[..1], both.into_iter()).1, [Macos]);
        assert_eq!(candidate_images(&entries[1..], both.into_iter()).1, [Linux]);
        assert_eq!(
            candidate_images(&entries[1..], [Linux].into_iter()).1,
            [Linux]
        );
        let mac_only = &entries[..1];
        let (image, ready) = candidate_images(mac_only, [Linux].into_iter());
        assert!(matches!(image, ImageCheck::Golden(GoldenCheck::Missing)));
        assert!(ready.is_empty());
        let (image, ready) = candidate_images(mac_only, [Macos].into_iter());
        assert_eq!(image, ImageCheck::NoLinuxPool);
        assert_eq!(ready, [Macos]);
        let (_, ready) = candidate_images(&entries, both.into_iter());
        assert_eq!(ready, both);
    }

    #[test]
    fn the_newest_golden_vm_decides_and_is_the_clone_source() {
        let old = golden(GOLDEN_VM_VERSION + 1, CONTRACT_VERSION, 1_000);
        let new = golden(GOLDEN_VM_VERSION, CONTRACT_VERSION, 2_000);
        let entries = [entry(&old), entry(&new)];
        assert!(matches!(
            check_golden(&entries),
            ImageCheck::Golden(GoldenCheck::Matching { .. })
        ));
        assert_eq!(clone_source(&entries), Some(new.as_str()));
        let entries = [entry(&new), entry(&golden(GOLDEN_VM_VERSION + 1, 1, 3_000))];
        assert!(matches!(
            check_golden(&entries),
            ImageCheck::Golden(GoldenCheck::Mismatched { .. })
        ));
        assert_eq!(clone_source(&entries), None);
    }

    #[test]
    fn another_golden_vm_version_or_image_contract_is_mismatched_and_says_so() {
        for (version, contract) in [
            (GOLDEN_VM_VERSION + 1, CONTRACT_VERSION),
            (GOLDEN_VM_VERSION, CONTRACT_VERSION + 1),
        ] {
            let name = golden(version, contract, 1_000);
            let check = check_golden(&[entry(&name)]);
            assert_eq!(
                check.refusal("actions-runner:local").unwrap(),
                format!(
                    "the golden VM {name} has golden VM version {version} and image contract {contract}, \
                     but this CLI needs golden VM version {GOLDEN_VM_VERSION} and image contract {CONTRACT_VERSION}"
                )
            );
        }
    }

    #[test]
    fn a_missing_golden_vm_is_refused_like_a_missing_image() {
        assert_eq!(
            check_golden(&[]).refusal("x").unwrap(),
            format!(
                "the golden VM is missing; this CLI needs one with golden VM version {GOLDEN_VM_VERSION} and image contract {CONTRACT_VERSION}"
            )
        );
    }

    /// the runner lines of a golden VM's check, whose facts come from its name alone.
    fn runner_of(runner_version: &str, now: SystemTime) -> (String, Vec<String>) {
        let name = GoldenVmName {
            golden_version: GOLDEN_VM_VERSION,
            contract_version: CONTRACT_VERSION,
            runner_version: runner_version.to_string(),
            built_seconds: 1_790_000_000,
        }
        .to_string();
        let check = check_golden(&[entry(&name)]);
        let fields = status_fields("x", Some(&check), now);
        let runner = fields.iter().find(|(field, _)| *field == "runner");
        let warnings = freshness_warnings(&check, now);
        (
            runner.map(|(_, value)| value.clone()).unwrap_or_default(),
            warnings
                .into_iter()
                .filter(|warning| warning.contains("runner"))
                .collect(),
        )
    }

    #[test]
    fn a_golden_vm_runner_is_as_old_as_the_runner_record_says_whatever_its_version() {
        // an older runner than the declared one, 61 days after its release
        let released = date_seconds("2026-08-26").unwrap();
        let (runner, warnings) = runner_of(
            "2.337.0",
            UNIX_EPOCH + Duration::from_secs(released + 61 * 86_400),
        );
        assert_eq!(runner, "2.337.0, released 61 days ago");
        assert_eq!(
            warnings,
            [
                "runner 2.337.0 was released 61 days ago and never updates itself; update Crewshed \
              to get a newer runner, then build the golden VM again before GitHub stops sending \
              jobs to this version"
            ]
        );
        let (runner, warnings) = runner_of("9.9.9", UNIX_EPOCH);
        assert_eq!(runner, "unknown");
        assert_eq!(
            warnings,
            ["the golden VM's runner has no release date in this CLI, so its age is unknown"]
        );
    }

    #[test]
    fn a_matching_golden_vm_is_old_by_its_build_time_and_the_warning_names_it() {
        let built = 1_700_000_000;
        let name = golden(GOLDEN_VM_VERSION, CONTRACT_VERSION, built);
        let check = check_golden(&[entry(&name)]);
        assert_eq!(check.refusal("x"), None);
        let now = UNIX_EPOCH + Duration::from_secs(built + 8 * 86_400);
        let warnings = crate::image::check::freshness_warnings(&check, now);
        assert!(
            warnings.contains(&"the golden VM is 8 days old and should be rebuilt".to_string()),
            "{warnings:?}"
        );
        let now = UNIX_EPOCH + Duration::from_secs(built + 22 * 86_400);
        let warnings = crate::image::check::freshness_warnings(&check, now);
        assert!(
            warnings.contains(
                &"the golden VM's operating-system packages are 22 days old; build it again"
                    .to_string()
            ),
            "{warnings:?}"
        );
    }
}
