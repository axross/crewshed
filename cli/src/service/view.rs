//! the state of an idle core, built from what it read at its start: the runners are
//! not running and not wanted, and every pool of the configuration in use is stopped.

use std::collections::BTreeMap;
use std::time::SystemTime;

use crewshed_client::error::{Problem, ReasonCode};
use crewshed_client::operation::Operation;
use crewshed_client::settings::{LoginEntry, Preference, Settings};
use crewshed_client::state::{
    Activity, Configuration, Diagnostics, InUse, Migration as MigrationView, OnDemand, Pool,
    Runner, Runners, State, StopReason,
};
use crewshed_client::token::{Owner, TokenEntry, TokenError};

use crate::agent::migration_failure_text;
use crate::host_config::{FileStatus, Migration, Origin};
use crate::lifecycle_settings::{InEffect, Setting};
use crate::runtime::diagnostic::BUNDLE_QUOTA;
use crate::token_store::TokenKey;
use crate::validate::findings::Finding;
use crate::validate::{Entry, PoolTarget};

use super::config::{Configured, TokenFact};
use super::time::rfc3339;

/// what does not change after the start of this run of the core.
pub(super) struct Run {
    pub run_id: String,
    pub core_version: String,
    pub since: SystemTime,
}

/// the state with `revision` and the operations that run.
pub(super) fn state(
    run: &Run,
    configured: &Configured,
    revision: u64,
    operations: Vec<Operation>,
) -> State {
    let entries: &[Entry] = configured
        .loaded
        .in_use
        .as_ref()
        .map_or(&[], |in_use| &in_use.plan.entries);
    let since = rfc3339(run.since);
    let (repositories, organizations) = token_entries(configured, entries);
    let lifecycle = configured
        .loaded
        .in_use
        .as_ref()
        .and_then(|current| current.plan.settings.as_ref())
        .map(|settings| settings.lifecycle)
        .unwrap_or_default();
    let effective = InEffect::new(lifecycle);
    let preference = |key| {
        let value = effective.get(key);
        Preference {
            on: value.on,
            defaulted: value.defaulted,
        }
    };
    State {
        state_revision: revision,
        run_id: run.run_id.clone(),
        core_version: run.core_version.clone(),
        activity: Activity {
            word: "none".to_string(),
            since: since.clone(),
            operation: None,
        },
        runners: Runners {
            running: false,
            wanted: false,
            up: 0,
            slots: entries
                .iter()
                .fold(0, |sum, entry| sum.saturating_add(entry.slots)),
            reason: Some(stop_reason(configured)),
            restart_due: None,
        },
        configuration: configuration(configured),
        settings: Some(Settings {
            start_at_login: preference(Setting::StartAtLogin),
            keep_awake: preference(Setting::KeepAwake),
            stop_on_network_change: preference(Setting::StopOnNetworkChange),
            resume_after_stop: preference(Setting::ResumeAfterStop),
        }),
        login_entry: Some(LoginEntry {
            state: "unverified".into(),
        }),
        repositories,
        organizations,
        pools: entries
            .iter()
            .map(|entry| pool(entry, configured, &since))
            .collect(),
        images: Vec::new(),
        leftovers: Vec::new(),
        removed: None,
        operations,
    }
}

/// why the runners are stopped: no usable configuration, or nobody has started them.
fn stop_reason(configured: &Configured) -> StopReason {
    let loaded = &configured.loaded;
    let (code, message) = if loaded.in_use.is_some() {
        ("by_you", "the runners have not been started".to_string())
    } else if let Migration::Failed(failure) = &loaded.migration {
        ("invalid_configuration", migration_failure_text(failure))
    } else if loaded.file == FileStatus::Missing {
        (
            "no_configuration",
            format!("there is no configuration at {}", configured.path.display()),
        )
    } else {
        (
            "invalid_configuration",
            "config.toml is not valid; the configuration's problems say why".to_string(),
        )
    };
    StopReason {
        code: code.to_string(),
        message,
    }
}

pub(super) fn problem(finding: &Finding) -> Problem {
    Problem {
        path: finding.path.clone(),
        line: finding.line,
        message: finding.message.clone(),
    }
}

pub(super) fn configuration(configured: &Configured) -> Configuration {
    let loaded = &configured.loaded;
    Configuration {
        revision: loaded.in_use.as_ref().and(configured.revision.clone()),
        last_apply: None,
        path: configured.path.display().to_string(),
        status: match loaded.file {
            FileStatus::Valid => "valid",
            FileStatus::Invalid => "invalid",
            FileStatus::Missing => "missing",
            FileStatus::Unreadable => "unreadable",
        }
        .to_string(),
        in_use: loaded.in_use.as_ref().map(|in_use| InUse {
            source: match in_use.origin {
                Origin::File => "file",
                Origin::LastValid => "last_valid",
                Origin::Json => "json",
            }
            .to_string(),
            read_at: rfc3339(in_use.read_at),
        }),
        migration: migration(&loaded.migration),
        problems: configured.problems.iter().map(problem).collect(),
        problems_omitted: configured.problems_omitted,
    }
}

fn migration(migration: &Migration) -> Option<MigrationView> {
    let (state, at, reason) = match migration {
        Migration::None => return None,
        Migration::Migrated { at } => ("migrated", Some(rfc3339(*at)), None),
        Migration::Pending => ("pending", None, None),
        Migration::Failed(failure) => ("failed", None, Some(migration_failure_text(failure))),
    };
    Some(MigrationView {
        state: state.to_string(),
        at,
        reason,
    })
}

fn fact(configured: &Configured, key: &TokenKey) -> TokenFact {
    configured
        .tokens
        .get(key)
        .copied()
        .unwrap_or(TokenFact::Missing)
}

pub(super) fn unreadable_token() -> TokenError {
    TokenError {
        reason: ReasonCode::TokenUnreadable.into(),
        next_step: "Store the token again with tokens set.".to_string(),
    }
}

/// the repositories and organizations that the pools name, each with what the store
/// holds for it. a repository and an organization never share a key.
pub(super) fn token_entries(
    configured: &Configured,
    entries: &[Entry],
) -> (Vec<TokenEntry>, Vec<TokenEntry>) {
    let mut by_key: BTreeMap<TokenKey, Vec<String>> = BTreeMap::new();
    for entry in entries {
        by_key
            .entry(TokenKey::for_pool(&entry.target))
            .or_default()
            .push(entry.name.clone());
    }
    let (organizations, repositories): (Vec<_>, Vec<_>) = by_key
        .into_iter()
        .map(|(key, pools)| {
            let fact = fact(configured, &key);
            let owner = if key.is_organization() {
                Owner::Organization(key.to_string())
            } else {
                Owner::Repository(key.to_string())
            };
            TokenEntry {
                owner,
                has_token: fact != TokenFact::Missing,
                token_error: matches!(
                    fact,
                    TokenFact::Unreadable { .. } | TokenFact::StoredButMissing
                )
                .then(unreadable_token),
                pools,
            }
        })
        .partition(|entry| matches!(entry.owner, Owner::Organization(_)));
    (repositories, organizations)
}

/// one pool, stopped, with a stopped runner for each of its slots.
fn pool(entry: &Entry, configured: &Configured, since: &str) -> Pool {
    let key = TokenKey::for_pool(&entry.target);
    let (repository, organization, runner_group) = match &entry.target {
        PoolTarget::Repository { .. } => (Some(key.to_string()), None, None),
        PoolTarget::Organization { runner_group, .. } => {
            (None, Some(key.to_string()), Some(runner_group.clone()))
        }
    };
    let fact = fact(configured, &key);
    let (store_error_kind, store_error_code) = match fact {
        TokenFact::Unreadable { kind, code, .. } => (Some(kind.word().to_string()), code),
        TokenFact::Stored | TokenFact::StoredButMissing | TokenFact::Missing => (None, None),
    };
    Pool {
        name: entry.name.clone(),
        repository,
        organization,
        runner_group,
        state: "stopped".to_string(),
        reason: None,
        has_token: fact != TokenFact::Missing,
        runners_up: 0,
        slots: entry.slots,
        runners: (1..=entry.slots)
            .map(|slot| Runner {
                slot,
                state: "stopped".to_string(),
                workload: None,
                workload_kind: None,
                registered_name: None,
                reason: None,
                since: since.to_string(),
            })
            .collect(),
        // an on-demand pool registers under its scale set's name alone
        labels: entry.scale_set.is_none().then(|| entry.labels.to_vec()),
        diagnostics: entry.diagnostics.then(|| Diagnostics {
            limit: BUNDLE_QUOTA,
            written: 0,
            in_sink: None,
            containers: Vec::new(),
            findings: Vec::new(),
            manual_recovery: Vec::new(),
        }),
        on_demand: entry.scale_set.as_ref().map(|name| OnDemand {
            name: name.clone(),
            state: if store_error_kind.is_some() {
                "store_error"
            } else {
                "stopped"
            }
            .to_string(),
            status: None,
            refused_host: None,
            reason: None,
            store_error_kind,
            store_error_code,
            cleanup_incomplete: false,
            registrations: Vec::new(),
        }),
    }
}

#[cfg(test)]
mod tests;
