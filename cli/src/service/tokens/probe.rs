use crewshed_client::result::AccessCheck;
use crewshed_client::token::Owner;
use serde_json::Value;

use crate::github_status::answer::Cause;
use crate::github_status::http::{Fetch, Get, GitHubReader};
use crate::runtime::secret::Secret;

pub(super) async fn check(
    reader: &GitHubReader,
    owner: &Owner,
    token: &Secret,
) -> (AccessCheck, Option<AccessCheck>) {
    let scope = match owner {
        Owner::Repository(name) => format!("/repos/{name}"),
        Owner::Organization(name) => format!("/orgs/{name}"),
    };
    let runners = read_list(
        reader,
        token,
        &format!("{scope}/actions/runners?per_page=1"),
        "runners",
        "Check registration write access separately.",
    )
    .await;
    let workflows = match owner {
        Owner::Organization(_) => None,
        Owner::Repository(_) if runners.state == "readable" => Some(
            read_list(
                reader,
                token,
                &format!("{scope}/actions/runs?per_page=1"),
                "workflow_runs",
                "Check Actions read permission separately. Public runs can be readable without a token.",
            )
            .await,
        ),
        Owner::Repository(_) => Some(result(
            "not_checked",
            "runner_check_failed",
            "Resolve the runner check and retry.",
        )),
    };
    (runners, workflows)
}

async fn read_list(
    reader: &GitHubReader,
    token: &Secret,
    path: &str,
    field: &str,
    next_step: &'static str,
) -> AccessCheck {
    let request = Get {
        path,
        token,
        etag: None,
    };
    let answer = match reader.get(&request).await {
        Ok(answer) => answer,
        Err(Cause::TokenUnreadable) => {
            return result(
                "failed",
                "token_unreadable",
                "Replace the stored token with tokens set and retry.",
            );
        }
        Err(Cause::Unreachable) => {
            return result(
                "inconclusive",
                "github_unreachable",
                "Check connectivity to GitHub and retry.",
            );
        }
        Err(_) => return invalid_response(),
    };
    match answer.status {
        200 => {
            let valid = serde_json::from_slice::<Value>(&answer.body).is_ok_and(|body| {
                body.get(field)
                    .and_then(Value::as_array)
                    .is_some_and(|items| items.iter().all(Value::is_object))
            });
            if valid {
                result("readable", "readable", next_step)
            } else {
                invalid_response()
            }
        }
        401 => result(
            "failed",
            "token_rejected",
            "Check whether the token expired or was revoked and replace it with tokens set.",
        ),
        403 | 429
            if answer.status == 429
                || answer.rate.remaining == Some(0)
                || answer.retry_after.is_some()
                || answer
                    .message
                    .as_deref()
                    .is_some_and(|message| message.to_ascii_lowercase().contains("rate limit")) =>
        {
            result(
                "inconclusive",
                "rate_limited",
                "Wait for the GitHub rate limit to reset and retry.",
            )
        }
        403 => result(
            "failed",
            "access_denied",
            "Check the token's permissions and the owner's access policies.",
        ),
        404 => result(
            "inconclusive",
            "not_found",
            "Check the target name and whether the token can access it.",
        ),
        _ => invalid_response(),
    }
}

fn invalid_response() -> AccessCheck {
    result(
        "inconclusive",
        "invalid_response",
        "Check GitHub's service status and retry.",
    )
}

fn result(state: &'static str, reason: &'static str, next_step: &'static str) -> AccessCheck {
    AccessCheck {
        state: state.into(),
        reason: reason.into(),
        next_step: next_step.into(),
    }
}

#[cfg(test)]
#[cfg(debug_assertions)]
mod tests;
