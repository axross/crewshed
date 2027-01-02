//! verification runs on the token worker so a concurrent save cannot replace a token mid-check.

use std::path::Path;
use std::time::Duration;

use crewshed_client::error::RpcError;
use crewshed_client::result::{AccessCheck, TokenVerification, VerifiedToken};
use crewshed_client::token::Owner;

use super::{config, configuration_error, errors, key_of, probe, store, view};
use crate::github_status::http::GitHubReader;
use crate::host_config::Migration;
use crate::profile::Profile;
use crate::runtime::registration::HttpLimits;
use crate::token_store::TokenStore;

#[derive(Clone, Default)]
pub(crate) enum Destination {
    #[default]
    Offline,
    Github,
    #[cfg(all(test, debug_assertions))]
    Loopback(String),
}

impl Destination {
    pub(in crate::service) fn reader(&self) -> Option<GitHubReader> {
        let base = match self {
            Self::Offline => return None,
            Self::Github => None,
            #[cfg(all(test, debug_assertions))]
            Self::Loopback(base) => Some(base.as_str()),
        };
        GitHubReader::new(base, HttpLimits::default()).ok()
    }
}

fn targets(path: &Path, profile: Profile) -> Result<Vec<Owner>, Box<RpcError>> {
    let folder = path.parent().ok_or_else(errors::fault)?;
    let configured = config::load(folder, profile, config::Read::Again(Migration::None));
    let Some(current) = &configured.loaded.in_use else {
        return Err(configuration_error(&configured));
    };
    let (repositories, organizations) = view::token_entries(&configured, &current.plan.entries);
    Ok(repositories
        .into_iter()
        .chain(organizations)
        .map(|entry| entry.owner)
        .collect())
}

fn skipped(
    owner: &Owner,
    state: &str,
    reason: &str,
    next: &str,
) -> (AccessCheck, Option<AccessCheck>) {
    let runners = AccessCheck {
        state: state.into(),
        reason: reason.into(),
        next_step: next.into(),
    };
    let workflows = matches!(owner, Owner::Repository(_)).then(|| AccessCheck {
        state: "not_checked".into(),
        reason: "runner_check_failed".into(),
        next_step: "Complete the runner check first.".into(),
    });
    (runners, workflows)
}

pub(super) fn verify(
    owner: Option<Owner>,
    path: &Path,
    profile: Profile,
    store: &dyn TokenStore,
    destination: Destination,
    connection: &tokio::sync::mpsc::UnboundedSender<crate::service::connection::Delivery>,
) -> Result<TokenVerification, Box<RpcError>> {
    let owners = match owner {
        Some(owner) => vec![owner],
        None => targets(path, profile)?,
    };
    let mut tokens = Vec::with_capacity(owners.len());
    let mut reader = None;
    for owner in owners {
        if connection.is_closed() {
            break;
        }
        let key = key_of(&owner).ok_or_else(errors::fault)?;
        let token = store::read(store, &key, Duration::ZERO);
        let (runners, workflows) = match token {
            Err(_) => skipped(
                &owner,
                "failed",
                "token_unreadable",
                &view::unreadable_token().next_step,
            ),
            Ok(None) => skipped(
                &owner,
                "failed",
                "token_missing",
                "Store a token with tokens set.",
            ),
            Ok(Some(secret)) => {
                let client = reader.get_or_insert_with(|| destination.reader());
                if let Some(client) = client {
                    let result = tokio::runtime::Handle::current().block_on(async {
                        tokio::select! {
                            biased;
                            () = connection.closed() => None,
                            result = probe::check(client, &owner, &secret) => Some(result),
                        }
                    });
                    let Some(result) = result else { break };
                    result
                } else {
                    skipped(
                        &owner,
                        "inconclusive",
                        "github_unreachable",
                        "Check the GitHub connection and try again.",
                    )
                }
            }
        };
        let registration_permission = match owner {
            Owner::Repository(_) => "Administration: write",
            Owner::Organization(_) => "Self-hosted runners: write",
        };
        tokens.push(VerifiedToken {
            owner,
            runners,
            workflows,
            registration_permission: registration_permission.into(),
            registration_write: "unverified".into(),
        });
    }
    Ok(TokenVerification { tokens })
}
