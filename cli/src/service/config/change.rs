use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::params::Edit;
use crewshed_config::inspect::revision;

use super::Configured;
use crate::agent::snapshot::MAX_PROBLEMS;
use crate::checkout;
use crate::diagnostics::sink::{SinkError, checked_sink};
use crate::edit::{ConfigFile, EditError, Staged};
use crate::host_config::{FileStatus, InUse, Loaded, Migration, Origin};
use crate::lifecycle_settings::Setting;
use crate::profile::Profile;
use crate::service::view;
use crate::validate::findings::{self, Finding};
use crate::validate::{CheckoutRule, Failure, Plan, parse_toml_path, toml_key_line};

#[cfg(test)]
mod tests;

pub(in crate::service) enum Change {
    Create(String),
    Apply {
        file: String,
        revision: String,
    },
    Edit {
        edits: Vec<Edit>,
        revision: String,
    },
    Setting {
        setting: Setting,
        value: Option<bool>,
        revision: String,
    },
    Reload(String),
}

pub(in crate::service) struct Prepared {
    pub plan: Plan,
    pub revision: String,
    path: PathBuf,
    original: Option<ConfigFile>,
    contents: Vec<u8>,
    staged: Option<Staged>,
    migration: Migration,
}

pub(in crate::service) struct Rejected {
    pub error: Box<RpcError>,
    pub invalid_reload: Option<Box<Configured>>,
}

impl From<Box<RpcError>> for Rejected {
    fn from(error: Box<RpcError>) -> Self {
        Self {
            error,
            invalid_reload: None,
        }
    }
}

fn taken() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::FileExists,
        "config.toml already exists",
        "Read config.toml and apply changes against its revision.",
    ))
}

fn changed() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::ConfigChanged,
        "config.toml no longer has the requested revision",
        "Read config.toml again and review the changes.",
    ))
}

fn unavailable() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::ConfigUnusable,
        "the core could not access config.toml",
        "Check access to the configuration file and its folder.",
    ))
}

fn absent(path: &Path) -> Result<(), Box<RpcError>> {
    match path.symlink_metadata() {
        Ok(_) => Err(taken()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(unavailable()),
    }
}

fn edit_error(error: EditError) -> Box<RpcError> {
    match error {
        EditError::Changed => changed(),
        _ => unavailable(),
    }
}

fn existing(path: &Path, expected: &str) -> Result<ConfigFile, Box<RpcError>> {
    let file = ConfigFile::read(path).map_err(|error| match error {
        EditError::Io {
            kind: ErrorKind::NotFound,
            ..
        } => changed(),
        _ => unavailable(),
    })?;
    if file.bytes().len() as u64 > crewshed_config::MAX_CONFIG_BYTES
        || revision(file.bytes()) != expected
    {
        return Err(changed());
    }
    Ok(file)
}

pub(in crate::service) fn prepare(
    path: PathBuf,
    profile: Profile,
    current: Arc<Loaded>,
    change: Change,
) -> Result<Prepared, Rejected> {
    if matches!(current.migration, Migration::Pending | Migration::Failed(_)) {
        return Err(Box::new(RpcError::of(
            ReasonCode::ConfigUnusable,
            "migration of config.json has not succeeded",
            "Resolve the migration problem and restart the core.",
        ))
        .into());
    }
    let reload = matches!(change, Change::Reload(_));
    let (original, contents) = match change {
        Change::Create(file) => {
            absent(&path)?;
            (None, file.into_bytes())
        }
        Change::Apply { file, revision } => (Some(existing(&path, &revision)?), file.into_bytes()),
        Change::Edit { edits, revision } => {
            let file = existing(&path, &revision)?;
            let contents = super::edits::render(file.bytes(), edits, profile)?;
            (Some(file), contents)
        }
        Change::Setting {
            setting,
            value,
            revision,
        } => {
            let file = existing(&path, &revision)?;
            if current.in_use.is_none() {
                return Err(Box::new(RpcError::of(
                    ReasonCode::ConfigUnusable,
                    "the core has no configuration in use",
                    "Reload config.toml before changing a preference.",
                ))
                .into());
            }
            let contents = super::edits::render_setting(file.bytes(), setting, value)?;
            (Some(file), contents)
        }
        Change::Reload(revision) => {
            let file = existing(&path, &revision)?;
            let contents = file.bytes().to_vec();
            (Some(file), contents)
        }
    };
    let above = checkout::find(&path);
    let (validation, mut problems, mut omitted) = findings::check_toml(
        &contents,
        profile,
        CheckoutRule::AboveAndAtSink(above.as_deref()),
    );
    let status = match validation.outcome {
        Ok(plan) => {
            let held: BTreeMap<_, _> = current
                .in_use
                .iter()
                .flat_map(|held| &held.plan.entries)
                .filter_map(|entry| Some((&entry.name, entry.diagnostic_directory.as_deref()?)))
                .collect();
            for entry in &plan.entries {
                let Some(directory) = entry.diagnostic_directory.as_deref() else {
                    continue;
                };
                if held.get(&entry.name) == Some(&directory) {
                    continue;
                }
                if let Err(error) = checked_sink(directory, above.as_deref()) {
                    if problems.len() == MAX_PROBLEMS {
                        omitted += 1;
                        continue;
                    }
                    let key = format!("pool[{}].diagnostic_directory", entry.index);
                    let line = parse_toml_path(&key, profile)
                        .and_then(|path| toml_key_line(&contents, &path))
                        .and_then(|line| u32::try_from(line).ok());
                    let why = match error {
                        SinkError::Missing(_) => "does not exist",
                        SinkError::NotADirectory(_) => "is not a directory",
                        SinkError::Link(_) => "is, or lies under, a link or a reparse point",
                        SinkError::InsideCheckout(_) => "is inside the checkout",
                        SinkError::Unreadable(..) => "cannot be read",
                        #[cfg(unix)]
                        SinkError::NotPrivate(_) => "is not private to this user",
                    };
                    let message = format!("the diagnostic directory {why}");
                    problems.push(Finding {
                        path: Some(key),
                        line,
                        logged: message.clone(),
                        message,
                    });
                }
            }
            if problems.is_empty() {
                return Ok(Prepared {
                    plan,
                    revision: revision(&contents),
                    path,
                    original,
                    contents,
                    staged: None,
                    migration: current.migration.clone(),
                });
            }
            FileStatus::Invalid
        }
        Err(Failure::Invalid(_)) => FileStatus::Invalid,
        Err(Failure::Unreadable(_)) => FileStatus::Unreadable,
    };
    let mut error = RpcError::of(
        if status == FileStatus::Invalid {
            ReasonCode::ConfigInvalid
        } else {
            ReasonCode::ConfigUnusable
        },
        "the core cannot use this configuration",
        "Correct the reported problems and try again.",
    );
    error.data.problems = Some(problems.iter().map(view::problem).collect());
    error.data.problems_omitted = Some(omitted);
    let invalid_reload = reload.then(|| {
        let mut loaded = current;
        let next = Arc::make_mut(&mut loaded);
        if let Some(held) = &mut next.in_use
            && held.origin == Origin::File
        {
            held.origin = Origin::LastValid;
        }
        next.file = status;
        next.problems = problems
            .iter()
            .map(|problem| problem.logged.clone())
            .collect();
        Box::new(Configured {
            path,
            loaded,
            revision: None,
            problems,
            problems_omitted: omitted,
            tokens: BTreeMap::new(),
        })
    });
    Err(Rejected {
        error: Box::new(error),
        invalid_reload,
    })
}

impl Prepared {
    pub(in crate::service) fn check_precondition(&self) -> Result<(), Box<RpcError>> {
        match &self.original {
            Some(file) => file.check_unchanged().map_err(edit_error),
            None => absent(&self.path),
        }
    }

    pub(in crate::service) fn stage(&mut self) -> Result<(), Box<RpcError>> {
        if self
            .original
            .as_ref()
            .is_none_or(|file| file.bytes() != self.contents)
        {
            self.staged = Some(
                Staged::stage(&self.path, &self.contents, self.original.as_ref())
                    .map_err(|_| unavailable())?,
            );
        }
        Ok(())
    }

    #[cfg(test)]
    fn pause(&self, hold: &str, entered: &str) {
        let latch = self.path.with_file_name(hold);
        if latch.exists() {
            std::fs::write(self.path.with_file_name(entered), []).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while latch.exists() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }

    #[cfg(test)]
    pub(in crate::service) fn commit(self) -> Result<Configured, Box<RpcError>> {
        self.commit_if(|| Ok(()))
    }

    pub(in crate::service) fn commit_if(
        mut self,
        confirm: impl FnOnce() -> Result<(), Box<RpcError>>,
    ) -> Result<Configured, Box<RpcError>> {
        #[cfg(test)]
        self.pause("hold-commit", "committing");
        confirm()?;
        self.check_precondition()?;
        let replace = self.original.is_some();
        if let Some(staged) = self.staged.take() {
            staged.publish(&self.path, replace).map_err(|error| {
                if !replace && error.kind() == ErrorKind::AlreadyExists {
                    taken()
                } else {
                    unavailable()
                }
            })?;
        } else if self
            .original
            .as_ref()
            .is_none_or(|file| file.bytes() != self.contents)
        {
            return Err(unavailable());
        }
        #[cfg(test)]
        self.pause("hold-published", "published");
        Ok(Configured {
            path: self.path,
            revision: Some(self.revision),
            loaded: Arc::new(Loaded {
                file: FileStatus::Valid,
                in_use: Some(InUse {
                    origin: Origin::File,
                    plan: self.plan,
                    read_at: SystemTime::now(),
                }),
                migration: self.migration,
                problems: Vec::new(),
            }),
            problems: Vec::new(),
            problems_omitted: 0,
            tokens: BTreeMap::new(),
        })
    }
}
