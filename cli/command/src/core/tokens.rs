use std::io::{self, BufRead, IsTerminal, Read};
use std::time::Duration;

use crewshed_client::connection::{CallError, MAX_REQUEST_BYTES};
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::find::{Finder, Reached};
use crewshed_client::loss::{Accept, Loss};
use crewshed_client::params::{NoParams, Params, RemoveTokenParams, SetTokenParams};
use crewshed_client::result::{OrPreview, TokenChanged, Tokens};
use crewshed_client::token::{Owner, Token};
use tokio::time::{Instant, timeout_at};

use super::{compare, core_program, ensure_started, no_core, unanswered};
use crate::args::Invocation;
use crate::output::Output;

type Failure = Box<RpcError>;

// reserve time for starting the command and printing the answer within two seconds
pub(super) const READ_WITHIN: Duration = Duration::from_millis(1300);

pub(super) async fn read_by<T>(
    deadline: Instant,
    read: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    timeout_at(deadline, read).await.map_err(|_| {
        Box::new(RpcError::of(
            ReasonCode::CoreSilent,
            "the core did not answer the token query in time",
            "Wait a moment and try the query again.",
        ))
    })?
}

fn name(owner: &Owner) -> &str {
    match owner {
        Owner::Repository(name) | Owner::Organization(name) => name,
    }
}

fn require(reached: &Reached, method: &str, output: &mut Output<'_>) -> Result<(), Failure> {
    compare(reached, output);
    let hello = reached.connection.hello();
    if hello.version != crewshed_client::VERSION {
        return Err(Box::new(RpcError::of(
            ReasonCode::NoCommonVersion,
            "the core and command line have no common protocol version",
            "Use a command line matching the core.",
        )));
    }
    if !hello.methods.iter().any(|word| word == method) {
        return Err(Box::new(RpcError::of(
            ReasonCode::CoreTooOld,
            "the core lacks this token command",
            "Run `crewshed core stop` and then `crewshed core start` to run the newer core.",
        )));
    }
    Ok(())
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

fn terminals() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

fn confirmed(input: impl BufRead) -> bool {
    let mut answer = String::new();
    if input.take(64).read_line(&mut answer).is_err() || !answer.ends_with('\n') {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

async fn confirm(loss: Loss, output: &mut Output<'_>) -> Result<Accept, Failure> {
    if terminals()
        && let [owner] = loss.tokens.as_slice()
    {
        output.note(&format!("Remove the token for {}? [y/N]", name(owner)));
        let answer = tokio::task::spawn_blocking(|| confirmed(io::stdin().lock())).await;
        if matches!(answer, Ok(true)) {
            return Ok(Accept::Loss(loss));
        }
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
    use super::confirmed;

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
