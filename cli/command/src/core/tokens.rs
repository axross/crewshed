use std::io::{self, BufRead, IsTerminal, Read};

use crewshed_client::connection::{CallError, MAX_REQUEST_BYTES};
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::loss::{Accept, Loss};
use crewshed_client::params::{
    NoParams, Params, RemoveTokenParams, SetTokenParams, VerifyTokensParams,
};
use crewshed_client::result::{AccessCheck, OrPreview, TokenChanged, TokenVerification, Tokens};
use crewshed_client::token::{Owner, Token};

use super::{
    Failure, core_program, ensure_started, no_core, prompt, require, terminals, unanswered,
};
use crate::args::Invocation;
use crate::output::Output;

fn name(owner: &Owner) -> &str {
    match owner {
        Owner::Repository(name) | Owner::Organization(name) => name,
    }
}

pub(super) async fn list(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
    require(&reached, "tokens.list", output)?;
    let result: Tokens = reached
        .connection
        .call("tokens.list", &NoParams {})
        .await
        .map_err(unanswered)?;
    output.note("only the repositories and organizations in the configuration can be listed; tokens stored for others cannot be shown");
    let words = result
        .tokens
        .iter()
        .map(|entry| {
            let state = if entry.has_token { "stored" } else { "missing" };
            let repair = entry
                .token_error
                .as_ref()
                .map_or_else(String::new, |fault| {
                    format!(", unreadable. {}", fault.next_step)
                });
            format!("{}: {state}{repair}", name(&entry.owner))
        })
        .collect::<Vec<_>>()
        .join("\n");
    output.result(&result, &words);
    Ok(output.done())
}

pub(super) async fn verify(
    finder: &Finder,
    params: &VerifyTokensParams,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
    require(&reached, "tokens.verify", output)?;
    let result: TokenVerification = reached
        .connection
        .call("tokens.verify", params)
        .await
        .map_err(unanswered)?;
    Ok(report(&result, output))
}

fn access(check: &AccessCheck) -> String {
    if check.state == check.reason {
        format!("{}. {}", check.state, check.next_step)
    } else {
        format!("{} ({}). {}", check.state, check.reason, check.next_step)
    }
}

fn verification_words(result: &TokenVerification) -> String {
    if result.tokens.is_empty() {
        return "No targets selected for verification.".into();
    }
    let mut lines = Vec::new();
    for token in &result.tokens {
        let permission = match token.owner {
            Owner::Repository(_) => "Administration",
            Owner::Organization(_) => "Self-hosted runners",
        };
        lines.push(format!(
            "{}  Runners ({permission}: read)  {}",
            name(&token.owner),
            access(&token.runners)
        ));
        if let Some(check) = &token.workflows {
            lines.push(format!(
                "  Workflows (optional Actions: read)  {}",
                access(check)
            ));
        }
        lines.push(format!(
            "  Registration requires {} ({})",
            token.registration_permission, token.registration_write
        ));
    }
    lines.join("\n")
}

fn report(result: &TokenVerification, output: &mut Output<'_>) -> u8 {
    output.result(result, &verification_words(result));
    let mut checks = result.tokens.iter().map(|token| &token.runners);
    let (reason, message) =
        if let Some(check) = checks.clone().find(|check| check.state == "failed") {
            let reason = match check.reason.as_str() {
                "token_missing" => ReasonCode::TokenMissing,
                "token_unreadable" => ReasonCode::TokenUnreadable,
                _ => ReasonCode::TokenRejected,
            };
            (reason, "a required runner access check failed")
        } else if checks.any(|check| check.state != "readable") {
            (
                ReasonCode::GithubUnreachable,
                "a required runner access check was inconclusive",
            )
        } else {
            return output.done();
        };
    output.error(&RpcError::of(
        reason,
        message,
        "Follow the next steps for the affected targets.",
    ))
}

fn changed(error: CallError) -> Failure {
    match error {
        CallError::Closed | CallError::Silent | CallError::BadAnswer => Box::new(RpcError::of(
            ReasonCode::AnswerLost,
            "the core's answer was lost and the token may have changed",
            "Check the token store before trying again.",
        )),
        other => unanswered(other),
    }
}

pub(super) async fn set(
    finder: Finder,
    invocation: &Invocation,
    owner: &Owner,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let mut params = SetTokenParams {
        owner: owner.clone(),
        token: Token::new(input(output).await?),
    };
    params.check().map_err(|err| Box::new(err.into()))?;
    params.token = Token::new(params.token.expose().trim().to_string());
    let reached = ensure_started(finder, core_program(invocation), output).await?;
    require(&reached, "tokens.set", output)?;
    let result: TokenChanged = reached
        .connection
        .call("tokens.set", &params)
        .await
        .map_err(changed)?;
    output.result(&result, &format!("Stored the token for {}.", name(owner)));
    Ok(output.done())
}

async fn confirm(loss: Loss, output: &mut Output<'_>) -> Result<Accept, Failure> {
    if terminals()
        && let [owner] = loss.tokens.as_slice()
        && prompt(
            output,
            &format!("Remove the token for {}? [y/N]", name(owner)),
        )
        .await
    {
        return Ok(Accept::Loss(loss));
    }
    let mut error = RpcError::of(
        ReasonCode::NotConfirmed,
        "token removal was not confirmed",
        "Confirm on a terminal or use --yes to accept the removal.",
    );
    error.data.preview = Some(Box::new(loss));
    Err(Box::new(error))
}

pub(super) async fn remove(
    finder: Finder,
    invocation: &Invocation,
    mut params: RemoveTokenParams,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    params.check().map_err(|error| Box::new(error.into()))?;
    let reached = if params.preview || params.accept == Accept::Nothing {
        match finder.find().await? {
            Some(reached) => reached,
            None if params.preview => return Err(Box::new(no_core())),
            None => {
                params.accept = confirm(
                    Loss {
                        tokens: vec![params.owner.clone()],
                        ..Loss::default()
                    },
                    output,
                )
                .await?;
                ensure_started(finder, core_program(invocation), output).await?
            }
        }
    } else {
        ensure_started(finder, core_program(invocation), output).await?
    };
    require(&reached, "tokens.remove", output)?;
    if params.preview || params.accept == Accept::Nothing {
        let request = RemoveTokenParams {
            preview: true,
            ..params.clone()
        };
        let result: OrPreview<TokenChanged> = reached
            .connection
            .call("tokens.remove", &request)
            .await
            .map_err(unanswered)?;
        let OrPreview::Preview { preview } = result else {
            return Err(unanswered(CallError::BadAnswer));
        };
        if params.preview {
            let words = if preview.tokens.is_empty() {
                "Nothing would be lost.".to_string()
            } else {
                format!("The token for {} would be removed.", name(&params.owner))
            };
            output.result(&OrPreview::<TokenChanged>::Preview { preview }, &words);
            return Ok(output.done());
        }
        if !preview.tokens.is_empty() {
            params.accept = confirm(preview, output).await?;
        }
    }
    let result: TokenChanged = reached
        .connection
        .call("tokens.remove", &params)
        .await
        .map_err(changed)?;
    output.result(
        &result,
        &format!("No token remains for {}.", name(&params.owner)),
    );
    Ok(output.done())
}

fn input_failed() -> Failure {
    Box::new(RpcError::of(
        ReasonCode::NotATerminal,
        "cannot read a token privately",
        "Use a terminal for both standard input and standard error, or pipe the token on standard input.",
    ))
}

async fn input(output: &mut Output<'_>) -> Result<String, Failure> {
    let terminal = io::stdin().is_terminal();
    let hidden = if terminal {
        if !terminals() {
            return Err(input_failed());
        }
        let hidden = Hidden::new()?;
        output.note("Token (input hidden):");
        Some(hidden)
    } else {
        None
    };
    let read = tokio::task::spawn_blocking(move || {
        let mut text = String::new();
        let mut stdin = io::stdin().lock().take(MAX_REQUEST_BYTES as u64 + 1);
        if terminal {
            stdin.read_line(&mut text)?;
        } else {
            stdin.read_to_string(&mut text)?;
        }
        Ok::<_, io::Error>(text)
    })
    .await;
    drop(hidden);
    match read {
        Ok(Ok(text)) if text.len() <= MAX_REQUEST_BYTES => Ok(text),
        _ => Err(Box::new(RpcError::of(
            ReasonCode::TokenInvalid,
            "standard input does not hold a readable token",
            "Supply a UTF-8 token on standard input.",
        ))),
    }
}

// the guard stays with the command's future, since an interrupted read may never return
#[cfg(unix)]
struct Hidden(rustix::termios::Termios);
#[cfg(unix)]
impl Hidden {
    fn new() -> Result<Self, Failure> {
        use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
        let saved = tcgetattr(io::stdin()).map_err(|_| input_failed())?;
        let mut hidden = saved.clone();
        hidden
            .local_modes
            .remove(LocalModes::ECHO | LocalModes::ECHONL);
        tcsetattr(io::stdin(), OptionalActions::Now, &hidden).map_err(|_| input_failed())?;
        Ok(Self(saved))
    }
}
#[cfg(unix)]
impl Drop for Hidden {
    fn drop(&mut self) {
        use rustix::termios::{OptionalActions, tcsetattr};
        let _ = tcsetattr(io::stdin(), OptionalActions::Flush, &self.0);
    }
}

#[cfg(windows)]
struct Hidden(winsafe::HSTD, winsafe::co::CONSOLE);
#[cfg(windows)]
impl Hidden {
    fn new() -> Result<Self, Failure> {
        use winsafe::{HSTD, co};
        // the process owns standard input and must keep it open
        let input = HSTD::GetStdHandle(co::STD_HANDLE::INPUT)
            .map_err(|_| input_failed())?
            .leak();
        let mode = input.GetConsoleMode().map_err(|_| input_failed())?;
        input
            .SetConsoleMode(mode & !co::CONSOLE::ENABLE_ECHO_INPUT)
            .map_err(|_| input_failed())?;
        Ok(Self(input, mode))
    }
}
#[cfg(windows)]
impl Drop for Hidden {
    fn drop(&mut self) {
        let _ = self.0.FlushConsoleInputBuffer();
        let _ = self.0.SetConsoleMode(self.1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::confirmed;
    use super::*;
    use crewshed_client::result::VerifiedToken;

    #[test]
    fn an_empty_selection_is_explicit() {
        let empty = TokenVerification { tokens: vec![] };
        let mut out = Vec::new();
        assert_eq!(
            report(&empty, &mut Output::new(false, &mut out, &mut Vec::new())),
            0
        );
        assert_eq!(out, b"No targets selected for verification.\n");
    }

    #[test]
    fn only_required_checks_affect_the_exit_and_all_rows_survive_a_failure() {
        let check = |state: &str, reason: &str| AccessCheck {
            state: state.into(),
            reason: reason.into(),
            next_step: "Check permissions.".into(),
        };
        let repo = VerifiedToken {
            owner: Owner::Repository("o/r".into()),
            runners: check("readable", "readable"),
            workflows: Some(check("failed", "access_denied")),
            registration_permission: "Administration: write".into(),
            registration_write: "unverified".into(),
        };
        let org = |name: &str, runners| VerifiedToken {
            owner: Owner::Organization(name.into()),
            runners,
            workflows: None,
            registration_permission: "Self-hosted runners: write".into(),
            registration_write: "unverified".into(),
        };
        let mut result = TokenVerification { tokens: vec![repo] };
        let mut words = Vec::new();
        let mut errors = Vec::new();
        assert_eq!(
            report(&result, &mut Output::new(false, &mut words, &mut errors)),
            0
        );
        assert!(errors.is_empty());
        let words = String::from_utf8_lossy(&words);
        for expected in [
            "o/r",
            "Administration: read",
            "Actions: read",
            "access_denied",
            "Check permissions.",
            "Administration: write (unverified)",
        ] {
            assert!(words.contains(expected), "{words}");
        }
        for (row, code, reason) in [
            (
                org("a", check("inconclusive", "rate_limited")),
                11,
                "github_unreachable",
            ),
            (
                org("b", check("failed", "access_denied")),
                12,
                "token_rejected",
            ),
        ] {
            result.tokens.push(row);
            let (mut out, mut err) = (Vec::new(), Vec::new());
            assert_eq!(
                report(&result, &mut Output::new(true, &mut out, &mut err)),
                code
            );
            assert_eq!(
                serde_json::from_slice::<TokenVerification>(&out)
                    .ok()
                    .as_ref(),
                Some(&result)
            );
            let error = serde_json::from_slice::<serde_json::Value>(&err).ok();
            assert_eq!(
                error
                    .as_ref()
                    .and_then(|value| value.get("reason"))
                    .and_then(serde_json::Value::as_str),
                Some(reason)
            );
        }
    }

    #[test]
    fn only_a_complete_line_can_confirm_removal() {
        for answer in ["yes\n", "Y\r\n", "  Yes  \n"] {
            assert!(confirmed(answer.as_bytes()));
        }
        for answer in ["", "yes", "y\r", "no\n", "\n", "yes no\n"] {
            assert!(!confirmed(answer.as_bytes()));
        }
        let prefix = format!("yes{}", " ".repeat(61));
        for suffix in ["", "\n", "no\n"] {
            assert!(!confirmed(format!("{prefix}{suffix}").as_bytes()));
        }
        assert!(confirmed(format!("yes{}\n", " ".repeat(60)).as_bytes()));
    }
}
