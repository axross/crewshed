//! what the core reads at its start: the host configuration, converting a
//! `config.json` as the app does, and what the token store holds for each
//! repository and organization that it names.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::checkout;
use crate::convert::ConversionFailure;
use crate::edit::CONFIG_FILE_NAME;
use crate::host_config::{
    Checks, FileStatus, Loaded, Migration, MigrationFailure, StandardChecks, load_at_start,
    load_at_start_all,
};
use crate::profile::Profile;
use crate::runtime::clock::{Clock, SystemClock};
use crate::runtime::log::Log;
use crate::token_store::{TokenKey, TokenStore};
use crate::validate::findings::{self, Finding};
use crate::validate::{CheckoutRule, Validation};

use super::store;

pub(super) use crate::agent::tokens::TokenFact;

/// the configuration as the core holds it.
pub(super) struct Configured {
    /// where `config.toml` is, or would be.
    pub path: PathBuf,
    pub loaded: Loaded,
    /// what is wrong with `config.toml`, or with the `config.json` that was not
    /// converted.
    pub problems: Vec<Finding>,
    pub tokens: BTreeMap<TokenKey, TokenFact>,
}

/// the library's checks, which also keep the parts of each problem of a file that
/// they refuse.
struct Keeping<'a> {
    inner: StandardChecks<'a>,
    found: RefCell<Vec<Finding>>,
}

impl Checks for Keeping<'_> {
    fn check_toml(&self, bytes: &[u8], profile: Profile) -> Validation {
        let validation = self.inner.check_toml(bytes, profile);
        if validation.outcome.is_err() {
            self.found
                .replace(findings::of_toml(bytes, profile, self.inner.rule));
        }
        validation
    }

    fn check_json(&self, bytes: &[u8], profile: Profile) -> Validation {
        let validation = self.inner.check_json(bytes, profile);
        if validation.outcome.is_err() {
            self.found
                .replace(findings::of_json(bytes, profile, self.inner.rule));
        }
        validation
    }

    fn convert<C: Clock>(
        &self,
        json: &[u8],
        profile: Profile,
        source: &Path,
        clock: &C,
    ) -> Result<String, ConversionFailure> {
        self.inner.convert(json, profile, source, clock)
    }
}

/// reads the configuration of `folder` and the token of each target it names.
pub(super) fn read(
    folder: &Path,
    profile: Profile,
    tokens: &dyn TokenStore,
    reread_pause: Duration,
    log: &dyn Log,
) -> Configured {
    let mut configured = load(folder, profile, Read::Launch);
    report(
        &configured.loaded,
        &configured.problems,
        &configured.path,
        log,
    );
    configured.read_tokens(tokens, reread_pause, Some(log));
    configured
}

pub(super) fn for_list(folder: &Path, profile: Profile, tokens: &dyn TokenStore) -> Configured {
    let mut configured = load(folder, profile, Read::Again(Migration::None));
    configured.read_tokens(tokens, Duration::ZERO, None);
    configured
}

pub(super) enum Read {
    Launch,
    Again(Migration),
}

pub(super) fn load(folder: &Path, profile: Profile, read: Read) -> Configured {
    let path = folder.join(CONFIG_FILE_NAME);
    // the configuration lives outside any checkout, so the rule is applied from each
    // diagnostic directory's own place too
    let above = checkout::find(&path);
    let checks = Keeping {
        inner: StandardChecks {
            rule: CheckoutRule::AboveAndAtSink(above.as_deref()),
        },
        found: RefCell::default(),
    };
    let loaded = match read {
        Read::Launch => load_at_start(folder, profile, &SystemClock, &checks),
        Read::Again(migration) => {
            // only launch migrates JSON. a runner start remembers the outcome
            // but never uses an old TOML plan in place of a broken or missing file.
            let previous = Loaded {
                file: FileStatus::Missing,
                in_use: None,
                migration,
                problems: Vec::new(),
            };
            load_at_start_all(folder, profile, &SystemClock, &checks, &previous)
        }
    };
    let mut problems = checks.found.into_inner();
    if problems.is_empty() {
        // a file that the system could not read, or that is too large to check, was
        // never given to the rules; these words are the loader's own
        let unchecked = match &loaded.migration {
            Migration::Failed(MigrationFailure::JsonRejected(problems)) => problems,
            _ => &loaded.problems,
        };
        problems = unchecked
            .iter()
            .map(|message| Finding {
                path: None,
                line: None,
                message: message.clone(),
                logged: message.clone(),
            })
            .collect();
    }
    Configured {
        path,
        loaded,
        problems,
        tokens: BTreeMap::new(),
    }
}
impl Configured {
    pub(super) fn runner_read(&self) -> Read {
        // the hub keeps the checked findings. never recreate them from the
        // validator's raw wording, which can include an unknown key.
        Read::Again(match &self.loaded.migration {
            Migration::Failed(MigrationFailure::JsonRejected(_)) => {
                Migration::Failed(MigrationFailure::JsonRejected(Vec::new()))
            }
            migration => migration.clone(),
        })
    }

    fn read_tokens(
        &mut self,
        tokens: &dyn TokenStore,
        reread_pause: Duration,
        log: Option<&dyn Log>,
    ) {
        self.tokens = self
            .loaded
            .in_use
            .iter()
            .flat_map(|in_use| &in_use.plan.entries)
            .map(|entry| TokenKey::for_pool(&entry.target))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|key| {
                let fact = match store::read(tokens, &key, reread_pause) {
                    Ok(Some(_)) => TokenFact::Stored,
                    Ok(None) => TokenFact::Missing,
                    Err(error) => {
                        if let Some(log) = log {
                            log.warn(&format!(
                                "The token of {key} cannot be read: {}. Store it again with tokens set.",
                                error.describe()
                            ));
                        }
                        TokenFact::Unreadable {
                            kind: error.kind(),
                            code: error.code(),
                        }
                    }
                };
                (key, fact)
            })
            .collect();
    }
}

/// logs a migration and why a configuration is not usable. a problem that names a
/// value of the file is logged without it.
fn report(loaded: &Loaded, problems: &[Finding], path: &Path, log: &dyn Log) {
    match &loaded.migration {
        Migration::Migrated { .. } => {
            log.info("Migrated config.json to config.toml; config.json is no longer read.");
        }
        Migration::Failed(MigrationFailure::JsonRejected(_)) => {
            log.warn("config.json is not valid, so it was not migrated.");
        }
        // why the converted file failed its check can name values of the file
        Migration::Failed(MigrationFailure::CheckFailed(_)) => log.warn(
            "config.toml was not written, because the converted file failed its check; the \
             configuration of config.json is used.",
        ),
        Migration::Failed(MigrationFailure::WriteFailed(why)) => log.warn(&format!(
            "config.toml was not written: {why}; the configuration of config.json is used."
        )),
        Migration::None | Migration::Pending => {}
    }
    if loaded.in_use.is_none() && problems.is_empty() && loaded.file == FileStatus::Missing {
        log.warn(&format!("There is no configuration at {}.", path.display()));
    }
    for problem in problems {
        let line = problem.line.map(|line| format!("line {line}: "));
        let at = problem.path.as_ref().map(|path| format!("{path}: "));
        log.warn(&format!(
            "Configuration problem: {}{}{}",
            line.unwrap_or_default(),
            at.unwrap_or_default(),
            problem.logged
        ));
    }
}
