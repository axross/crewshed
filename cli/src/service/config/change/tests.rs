use super::*;
use crate::edit::CONFIG_FILE_NAME;
use crate::service::testing::{Folder, TWO_POOLS, configured};
use std::fs;

fn propose(current: &Configured, change: Change) -> Result<Prepared, Rejected> {
    let mut prepared = prepare(
        current.path.clone(),
        Profile::Axpc,
        Arc::clone(&current.loaded),
        change,
    )?;
    prepared.stage()?;
    Ok(prepared)
}

#[test]
fn creation_checks_absence_both_before_and_after_a_preview() {
    let folder = Folder::new();
    let current = configured(&folder);
    let preview = propose(&current, Change::Create(TWO_POOLS.into()))
        .ok()
        .unwrap();
    preview.check_precondition().unwrap();
    assert!(!current.path.exists());
    folder.write(CONFIG_FILE_NAME, "another file");
    let conflict = preview.check_precondition().unwrap_err();
    assert_eq!(conflict.data.reason, ReasonCode::FileExists.into());
    let taken = preview.commit().err().unwrap();
    assert_eq!(taken.data.reason, ReasonCode::FileExists.into());
    let refused = propose(&current, Change::Create(TWO_POOLS.into()))
        .err()
        .unwrap();
    assert_eq!(refused.error, taken);
    assert_eq!(fs::read_to_string(&current.path).unwrap(), "another file");
}

#[test]
fn a_failed_migration_does_not_allow_creating_a_file_over_the_legacy_settings() {
    let folder = Folder::new();
    folder.write("config.json", "{");
    let current = configured(&folder);
    let refused = propose(&current, Change::Create(TWO_POOLS.into()))
        .err()
        .unwrap();
    assert_eq!(refused.error.data.reason, ReasonCode::ConfigUnusable.into());
    assert!(!current.path.exists());
}

#[test]
fn a_replacement_can_repair_unreadable_toml_only_at_its_current_revision() {
    let folder = Folder::new();
    folder.write(CONFIG_FILE_NAME, "[");
    let current = configured(&folder);
    assert_eq!(current.revision, None);
    let stale = propose(
        &current,
        Change::Apply {
            file: TWO_POOLS.into(),
            revision: revision(b""),
        },
    )
    .err()
    .unwrap();
    assert_eq!(stale.error.data.reason, ReasonCode::ConfigChanged.into());
    let refused = propose(&current, Change::Reload(revision(b"[")))
        .err()
        .unwrap();
    assert_eq!(refused.error.data.reason, ReasonCode::ConfigUnusable.into());
    assert_eq!(
        refused.invalid_reload.unwrap().loaded.file,
        FileStatus::Unreadable
    );
    let prepared = propose(
        &current,
        Change::Apply {
            file: TWO_POOLS.into(),
            revision: revision(b"["),
        },
    )
    .ok()
    .unwrap();
    assert_eq!(fs::read_to_string(&current.path).unwrap(), "[");
    let saved = prepared.commit().unwrap();
    assert_eq!(saved.revision, Some(revision(TWO_POOLS.as_bytes())));
    assert_eq!(fs::read_to_string(&saved.path).unwrap(), TWO_POOLS);
    assert_eq!(saved.loaded.file, FileStatus::Valid);
}

#[test]
fn a_competing_save_blocks_even_an_identical_apply_or_a_reload() {
    let folder = Folder::new();
    folder.write(CONFIG_FILE_NAME, TWO_POOLS);
    let current = configured(&folder);
    let revision = revision(TWO_POOLS.as_bytes());
    assert_eq!(current.revision.as_ref(), Some(&revision));
    for change in [
        Change::Apply {
            file: format!("# replacement\n{TWO_POOLS}"),
            revision: revision.clone(),
        },
        Change::Apply {
            file: TWO_POOLS.into(),
            revision: revision.clone(),
        },
        Change::Reload(revision),
    ] {
        folder.write(CONFIG_FILE_NAME, TWO_POOLS);
        let preview = propose(&current, change).ok().unwrap();
        preview.check_precondition().unwrap();
        assert_eq!(fs::read_to_string(&current.path).unwrap(), TWO_POOLS);
        folder.write(CONFIG_FILE_NAME, "another file");
        let conflict = preview.check_precondition().unwrap_err();
        assert_eq!(conflict.data.reason, ReasonCode::ConfigChanged.into());
        let error = preview.commit().err().unwrap();
        assert_eq!(error.data.reason, ReasonCode::ConfigChanged.into());
        assert_eq!(fs::read_to_string(&current.path).unwrap(), "another file");
    }
}

#[test]
fn reload_and_identical_apply_preserve_the_file_and_adopt_the_exact_bytes() {
    let folder = Folder::new();
    let current = configured(&folder);
    let file = TWO_POOLS.replace('\n', "\r\n");
    let created = propose(&current, Change::Create(file.clone()))
        .ok()
        .unwrap()
        .commit()
        .unwrap();
    assert_eq!(created.revision, configured(&folder).revision);
    let edited = format!("\u{feff}# edited\r\n{file}");
    folder.write(CONFIG_FILE_NAME, &edited);
    let expected = revision(edited.as_bytes());
    assert_ne!(created.revision.as_ref(), Some(&expected));
    let link = folder.path().join("linked");
    fs::hard_link(&created.path, &link).unwrap();
    for change in [
        Change::Reload(expected.clone()),
        Change::Apply {
            file: edited.clone(),
            revision: expected.clone(),
        },
    ] {
        let adopted = propose(&created, change).ok().unwrap().commit().unwrap();
        assert_eq!(adopted.revision.as_ref(), Some(&expected));
        assert_eq!(fs::read(&adopted.path).unwrap(), edited.as_bytes());
    }
    fs::write(link, "linked").unwrap();
    assert_eq!(fs::read_to_string(&created.path).unwrap(), "linked");
}

#[test]
fn a_broken_reload_retains_the_plan_and_only_the_first_hundred_problems() {
    let folder = Folder::new();
    folder.write(CONFIG_FILE_NAME, TWO_POOLS);
    let current = configured(&folder);
    let held = current.loaded.in_use.as_ref().unwrap();
    let count = 500;
    let header = TWO_POOLS.split_once("[[pool]]").unwrap().0;
    let invalid = format!(
        "{header}{}",
        "[[pool]]\nname='r'\nrepository='o/r'\nrunners=1\n".repeat(count)
    );
    folder.write(CONFIG_FILE_NAME, &invalid);
    let refused = propose(&current, Change::Reload(revision(invalid.as_bytes())))
        .err()
        .unwrap();
    let failed = refused.invalid_reload.unwrap();
    let previous = failed.loaded.in_use.as_ref().unwrap();
    assert_eq!(previous.origin, Origin::LastValid);
    assert_eq!(previous.plan, held.plan);
    assert_eq!(previous.read_at, held.read_at);
    assert_eq!(held.origin, Origin::File);
    assert_eq!(failed.loaded.file, FileStatus::Invalid);
    assert_eq!(failed.problems.len(), 100);
    assert_eq!(failed.loaded.problems.len(), 100);
    assert_eq!(failed.problems_omitted as usize, count * (count - 1) - 100);
    let error = refused.error.data;
    assert_eq!(error.reason, ReasonCode::ConfigInvalid.into());
    assert_eq!(error.problems_omitted, Some(failed.problems_omitted));
    let problems = error.problems.unwrap();
    assert_eq!(
        problems,
        failed
            .problems
            .iter()
            .map(view::problem)
            .collect::<Vec<_>>()
    );
    assert_eq!(problems[0].path.as_deref(), Some("pool[1].name"));
    assert_eq!(problems[1].path.as_deref(), Some("pool[1].labels"));
}

#[test]
fn an_invalid_replacement_is_neither_saved_nor_recorded_as_a_reload() {
    let folder = Folder::new();
    folder.write(CONFIG_FILE_NAME, TWO_POOLS);
    let current = configured(&folder);
    let rejected = propose(
        &current,
        Change::Apply {
            file: format!("sensitive_key = true\n{TWO_POOLS}"),
            revision: revision(TWO_POOLS.as_bytes()),
        },
    )
    .err()
    .unwrap();
    assert!(rejected.invalid_reload.is_none());
    assert!(
        !serde_json::to_string(&rejected.error)
            .unwrap()
            .contains("sensitive_key")
    );
    assert_eq!(fs::read_to_string(&current.path).unwrap(), TWO_POOLS);
}

#[test]
fn only_a_new_or_changed_diagnostic_directory_must_pass_the_exporters_checks() {
    let folder = Folder::new();
    let path = folder.path().join(CONFIG_FILE_NAME);
    let profile = if cfg!(windows) {
        Profile::Axpc
    } else {
        Profile::Axmc
    };
    let base = if cfg!(windows) {
        include_str!("../../../../../tests/host-configuration/toml/accepted/windows-minimal.toml")
    } else {
        include_str!("../../../../../tests/host-configuration/toml/accepted/macos-minimal.toml")
    };
    let missing = folder.path().join("missing");
    let directory = serde_json::to_string(&missing).unwrap();
    let text = format!("{base}\ndiagnostics = true\ndiagnostic_directory = {directory}\n");
    let empty = configured(&folder);
    let rejected = prepare(
        path.clone(),
        profile,
        empty.loaded,
        Change::Create(text.clone()),
    )
    .err()
    .unwrap();
    assert_eq!(rejected.error.data.reason, ReasonCode::ConfigInvalid.into());
    assert_eq!(
        rejected.error.data.problems.unwrap()[0].path.as_deref(),
        Some("pool[0].diagnostic_directory")
    );
    assert!(!missing.exists());
    folder.write(CONFIG_FILE_NAME, &text);
    let current =
        crate::service::config::load(folder.path(), profile, crate::service::config::Read::Launch);
    assert!(
        prepare(
            path,
            profile,
            current.loaded,
            Change::Reload(revision(text.as_bytes()))
        )
        .is_ok()
    );
}
