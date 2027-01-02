mod probe;
pub(super) mod verification;

use std::path::Path;

use crewshed_client::error::{ReasonCode, RpcError, StoreFault};
use crewshed_client::loss::{Accept, Loss};
use crewshed_client::params::{RemoveTokenParams, SetTokenParams};
use crewshed_client::result::{TokenVerification, Tokens};
use crewshed_client::token::Owner;

use crate::host_config::{FileStatus, JSON_FILE_NAME, Migration, MigrationFailure};
use crate::profile::Profile;
use crate::runtime::secret::Secret;
use crate::token_store::{REREAD_PAUSE, REREADS, StoreError, TokenKey, TokenStore};

use super::config::{self, TokenFact};
use super::{errors, store, view};

pub(super) enum Request {
    List,
    Verify(Option<Owner>),
    Set(SetTokenParams),
    Remove(RemoveTokenParams),
}

pub(super) enum Answer {
    Verified(Result<TokenVerification, Box<RpcError>>),
    Listed(Result<Tokens, Box<RpcError>>),
    Preview(Loss),
    Changed {
        key: TokenKey,
        owner: Owner,
        fact: TokenFact,
        result: Result<(), Box<RpcError>>,
    },
    Refused(Box<RpcError>),
}

fn key_of(owner: &Owner) -> Option<TokenKey> {
    match owner {
        Owner::Repository(name) => TokenKey::parse(name).ok(),
        Owner::Organization(name) => TokenKey::parse_organization(name).ok(),
    }
}

impl Request {
    pub(super) fn read_only(&self) -> bool {
        matches!(
            self,
            Self::List | Self::Verify(_) | Self::Remove(RemoveTokenParams { preview: true, .. })
        )
    }

    pub(super) fn execute(
        self,
        store: &dyn TokenStore,
        path: &Path,
        profile: Profile,
        destination: verification::Destination,
        connection: &tokio::sync::mpsc::UnboundedSender<crate::service::connection::Delivery>,
    ) -> Answer {
        let (owner, key, result) = match self {
            Self::Verify(owner) => {
                return Answer::Verified(verification::verify(
                    owner,
                    path,
                    profile,
                    store,
                    destination,
                    connection,
                ));
            }
            Self::List => return Answer::Listed(list(store, path, profile)),
            Self::Set(params) => {
                let Some(key) = key_of(&params.owner) else {
                    return Answer::Refused(errors::fault());
                };
                let token = Secret::new(params.token.expose().trim().to_string());
                let result = store
                    .set(&key, &token)
                    .and_then(|()| verify(store, &key, &token))
                    .map(|()| TokenFact::Stored);
                (params.owner, key, result)
            }
            Self::Remove(params) => {
                let Some(key) = key_of(&params.owner) else {
                    return Answer::Refused(errors::fault());
                };
                // a refused read can be an item that only its original build can read
                let present = !matches!(store::read(store, &key, REREAD_PAUSE), Ok(None));
                let preview = Loss {
                    tokens: if present {
                        vec![params.owner.clone()]
                    } else {
                        Vec::new()
                    },
                    ..Loss::default()
                };
                if params.preview {
                    return Answer::Preview(preview);
                }
                let accepted = match &params.accept {
                    Accept::Nothing => false,
                    Accept::Loss(loss) => loss
                        .tokens
                        .iter()
                        .any(|owner| key_of(owner).as_ref() == Some(&key)),
                    Accept::Any | Accept::MaxFailedJobs(_) => true,
                };
                if present && !accepted {
                    let mut error = RpcError::of(
                        ReasonCode::LossNotAccepted,
                        "removing this token needs confirmation",
                        "Preview the removal and accept the loss.",
                    );
                    error.data.preview = Some(Box::new(preview));
                    return Answer::Refused(Box::new(error));
                }
                // never delete on an unconfirmed miss, even if the store's read was stale
                let result = if accepted { store.remove(&key) } else { Ok(()) };
                (params.owner, key, result.map(|()| TokenFact::Missing))
            }
        };
        let (fact, result) = match result {
            Ok(fact) => (fact, Ok(())),
            Err(error) => {
                let fact = match store::read(store, &key, REREAD_PAUSE) {
                    Ok(Some(_)) => TokenFact::Stored,
                    Ok(None) => TokenFact::Missing,
                    Err(unreadable) => TokenFact::Unreadable {
                        stored: false,
                        kind: unreadable.kind(),
                        code: unreadable.code(),
                    },
                };
                let mut failure = RpcError::of(
                    ReasonCode::StoreFailed,
                    error.describe(),
                    "Check the token store and try again.",
                );
                failure.data.store = Some(StoreFault {
                    kind: error.kind().word().to_string(),
                    code: error.code(),
                });
                (fact, Err(Box::new(failure)))
            }
        };
        Answer::Changed {
            owner,
            key,
            fact,
            result,
        }
    }
}

fn verify(store: &dyn TokenStore, key: &TokenKey, token: &Secret) -> Result<(), StoreError> {
    // the macOS store already verifies the value as part of the replacement
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    for attempt in 0..=REREADS {
        if attempt != 0 {
            std::thread::sleep(REREAD_PAUSE)
        }
        if store
            .get(key)?
            .is_some_and(|stored| stored.expose() == token.expose())
        {
            return Ok(());
        }
    }
    Err(StoreError::new(
        "the new token could not be read back. Run tokens set again",
    ))
}

fn list(store: &dyn TokenStore, path: &Path, profile: Profile) -> Result<Tokens, Box<RpcError>> {
    let folder = path.parent().ok_or_else(errors::fault)?;
    let configured = config::for_list(folder, profile, store);
    let Some(current) = &configured.loaded.in_use else {
        return Err(configuration_error(&configured));
    };
    let (mut tokens, organizations) = view::token_entries(&configured, &current.plan.entries);
    tokens.extend(organizations);
    Ok(Tokens { tokens })
}

/// a repeated miss alone cannot establish that a token known stored was removed.
fn known_stored(owner: &Owner, configured: &config::Configured) -> bool {
    key_of(owner)
        .and_then(|key| configured.tokens.get(&key))
        .is_some_and(|fact| fact.known_stored())
}

pub(super) fn reconcile(list: &mut Tokens, configured: &config::Configured) {
    for entry in &mut list.tokens {
        if !entry.has_token && known_stored(&entry.owner, configured) {
            entry.has_token = true;
            entry.token_error = Some(view::unreadable_token());
        }
    }
}

pub(super) fn reconcile_verification(
    result: &mut TokenVerification,
    configured: &config::Configured,
) {
    for entry in &mut result.tokens {
        if entry.runners.reason == "token_missing" && known_stored(&entry.owner, configured) {
            entry.runners.reason = "token_unreadable".into();
            entry.runners.next_step = view::unreadable_token().next_step;
        }
    }
}

pub(super) fn configuration_error(configured: &config::Configured) -> Box<RpcError> {
    let configuration = view::configuration(configured);
    let mut error = if matches!(
        configured.loaded.migration,
        Migration::Failed(MigrationFailure::JsonRejected(_))
    ) {
        RpcError::of(
            ReasonCode::ConfigInvalid,
            format!(
                "the configuration is invalid at {}",
                configured.path.with_file_name(JSON_FILE_NAME).display()
            ),
            "Fix config.json and restart the core, or provide a valid config.toml.",
        )
    } else {
        let (reason, why) = match configured.loaded.file {
            FileStatus::Missing => (ReasonCode::NoConfiguration, "there is no configuration"),
            FileStatus::Unreadable => (
                ReasonCode::ConfigUnusable,
                "the configuration cannot be read",
            ),
            _ => (ReasonCode::ConfigInvalid, "the configuration is invalid"),
        };
        RpcError::of(
            reason,
            format!("{why} at {}", configuration.path),
            "Check config.toml and try again.",
        )
    };
    if error.data.reason != ReasonCode::NoConfiguration.into() {
        error.data.problems = Some(configuration.problems);
        error.data.problems_omitted = Some(configuration.problems_omitted);
    }
    Box::new(error)
}
