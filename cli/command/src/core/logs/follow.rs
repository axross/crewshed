use std::time::Duration;

use crewshed_client::VERSION;
use crewshed_client::connection::{CallError, MAX_MESSAGE_BYTES};
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::event::{self, Ended};
use crewshed_client::find::{Finder, Reached};
use crewshed_client::logs::{self, Cursor, LogRead, LogUpdate};
use crewshed_client::params::{LogParams, SubscribeParams, Topic};
use crewshed_client::result::Subscribed;
use tokio::time::{Instant, sleep, timeout};

use super::super::{Failure, READ_WITHIN, require, unanswered};
use super::offline;
use crate::output::Output;

fn ended(reason: &str) -> Failure {
    Box::new(match reason {
        "too_large" => RpcError::of(
            ReasonCode::AnswerTooLarge,
            "the log update exceeds 16 MiB",
            logs::READ_DIRECTLY,
        ),
        "unknown_log" => RpcError::of(
            ReasonCode::UnknownLog,
            "no such core log",
            "Choose a name from `crewshed logs list`.",
        ),
        _ => RpcError::of(
            ReasonCode::OperationFailed,
            "the log subscription ended",
            logs::READ_DIRECTLY,
        ),
    })
}

async fn subscribe(
    finder: &Finder,
    params: &LogParams,
    output: &mut Output<'_>,
    reconnect: Option<&mut Cursor>,
) -> Result<Option<(Reached, String)>, Failure> {
    let Ok(Some(reached)) = finder.find().await else {
        return Ok(None);
    };
    let hello = reached.connection.hello();
    if hello.version != VERSION {
        return Ok(None);
    }
    require(&reached, "events.subscribe", output)?;
    if !hello.topics.iter().any(|topic| topic == "logs") {
        return Err(Box::new(RpcError::of(
            ReasonCode::CoreTooOld,
            "the core cannot follow logs",
            "Run `crewshed core stop` and then `crewshed core start` to run the newer core.",
        )));
    }
    let wanted = SubscribeParams {
        topic: Topic::Logs,
        log: params.log.clone(),
    };
    if let Some(cursor) = reconnect {
        // Keep the local cursor intact if the handshake times out during the scan.
        let prior = cursor.clone();
        *cursor = offline(finder, move |folder| prior.reconnect(folder)).await?;
    }
    match reached.connection.call("events.subscribe", &wanted).await {
        Ok(Subscribed { subscription }) => Ok(Some((reached, subscription))),
        Err(CallError::Silent | CallError::Closed | CallError::TooLong) => Ok(None),
        Err(error) => Err(unanswered(error)),
    }
}

async fn next(reached: &mut Reached, id: &str) -> Result<Option<LogUpdate>, Failure> {
    while let Some(notice) = reached.notifications.recv().await {
        match notice.method.as_str() {
            event::UPDATE => {
                let update: LogUpdate = serde_json::from_value(notice.params)
                    .map_err(|_| unanswered(CallError::BadAnswer))?;
                if update.subscription == id && update.topic == "logs" {
                    return Ok(Some(update));
                }
            }
            event::ENDED => {
                let event: Ended = serde_json::from_value(notice.params)
                    .map_err(|_| unanswered(CallError::BadAnswer))?;
                if event.subscription == id {
                    return Err(ended(&event.reason));
                }
            }
            event::CORE_ENDING => break,
            _ => {}
        }
    }
    Ok(None)
}

// a new subscription starts from the beginning. keep only the current
// display so a reconnect or local takeover can discard its common prefix.
#[derive(Default)]
struct Display {
    current: Option<LogRead>,
    mask: logs::StreamMask,
}

// A token split across writes can leave an already printed word prefix
// before the mask. Prefer an exact match so literal markers stay intact.
fn replayed(mut previous: &str, snapshot: &str) -> Option<usize> {
    if snapshot.starts_with(previous) {
        return Some(previous.len());
    }
    let mut remaining = snapshot;
    while let Some((before, after)) = remaining.split_once("<masked>") {
        if before.starts_with(previous) {
            break;
        }
        let word = previous.strip_prefix(before)?;
        if "<masked>".starts_with(word) {
            return Some(snapshot.len() - remaining.len() + before.len() + word.len());
        }
        let marker = word.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if marker.is_empty() {
            return Some(snapshot.len() - remaining.len() + before.len());
        }
        previous = marker.strip_prefix("<masked>")?;
        remaining = after;
    }
    remaining
        .starts_with(previous)
        .then_some(snapshot.len() - remaining.len() + previous.len())
}

impl Display {
    fn show(
        &mut self,
        mut update: LogUpdate,
        requested: &LogParams,
        output: &mut Output<'_>,
    ) -> Result<(), Failure> {
        if update
            .log
            .as_deref()
            .is_some_and(|name| !logs::is_log_name(name))
            || (requested.log.is_some() && requested.log != update.log)
            || (update.log.is_none() && !update.lines.is_empty())
        {
            return Err(unanswered(CallError::BadAnswer));
        }
        self.mask.apply(&mut update)?;
        update.subscription = logs::display(&update.subscription)?;
        if update.replace {
            if let Some(previous) = &mut self.current
                && previous.log == update.log
                && let Some(prefix) = replayed(&previous.lines, &update.lines)
            {
                if prefix != previous.lines.len() {
                    previous.lines = update.lines.drain(..prefix).collect();
                } else {
                    update.lines.drain(..prefix);
                }
                if update.lines.is_empty() {
                    return Ok(());
                }
                update.replace = false;
            } else {
                self.current = Some(LogRead {
                    log: update.log.clone(),
                    lines: String::new(),
                });
            }
        }
        let current = self
            .current
            .as_mut()
            .filter(|seen| seen.log == update.log)
            .ok_or_else(|| unanswered(CallError::BadAnswer))?;
        // a larger display could never be a prefix of a single snapshot.
        if current.lines.len() + update.lines.len() <= MAX_MESSAGE_BYTES {
            current.lines.push_str(&update.lines);
        } else {
            current.lines.clear();
        }
        output.verbatim(&update, &update.lines);
        Ok(())
    }
}

async fn local_update(
    finder: &Finder,
    cursor: &mut Cursor,
    params: &LogParams,
    before: Option<&str>,
) -> Result<Option<LogUpdate>, Failure> {
    let mut position = std::mem::take(cursor);
    let requested = params.clone();
    let before = before.map(str::to_owned);
    let (after, update) = offline(finder, move |folder| {
        let update = match before {
            Some(active) => position.before_snapshot(folder, &active)?,
            None => position.poll(folder, &requested, None, "local")?,
        };
        Ok((position, update))
    })
    .await?;
    *cursor = after;
    Ok(update)
}

async fn named_log(finder: &Finder, name: &str) -> Result<logs::NamedLog, Failure> {
    let name = name.to_owned();
    offline(finder, move |folder| logs::NamedLog::open(folder, &name)).await
}

pub(in crate::core) async fn follow(
    finder: &Finder,
    params: &LogParams,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let pinned = match &params.log {
        Some(name) => Some(named_log(finder, name).await?),
        None => None,
    };
    let mut display = Display::default();
    let mut cursor = if pinned.is_none() {
        offline(finder, Cursor::baseline).await?
    } else {
        Cursor::default()
    };
    let mut local = false;
    let mut retry = Instant::now();
    while output.done() == 0 {
        if Instant::now() >= retry {
            let reconnect = (local && pinned.is_none()).then_some(&mut cursor);
            let connected = timeout(READ_WITHIN, subscribe(finder, params, output, reconnect))
                .await
                .unwrap_or(Ok(None))?;
            if let Some((mut reached, id)) = connected {
                let mut first = true;
                while output.done() == 0 {
                    let pending = next(&mut reached, &id);
                    let update = if first {
                        timeout(READ_WITHIN, pending).await.unwrap_or(Ok(None))?
                    } else {
                        pending.await?
                    };
                    let Some(update) = update else { break };
                    if let (Some(original), Some(name)) = (&pinned, &params.log) {
                        original.check(&named_log(finder, name).await?)?;
                    }
                    if first && !update.replace {
                        return Err(unanswered(CallError::BadAnswer));
                    }
                    if first
                        && local
                        && params.log.is_none()
                        && let Some(active) =
                            update.log.as_deref().filter(|name| logs::is_log_name(name))
                    {
                        while let Some(tail) =
                            local_update(finder, &mut cursor, params, Some(active)).await?
                        {
                            display.show(tail, params, output)?;
                        }
                    }
                    if update.replace && params.log.is_none() {
                        let mut position = std::mem::take(&mut cursor);
                        let name = update.log.clone();
                        cursor = offline(finder, move |folder| {
                            position.snapshot(folder, name)?;
                            Ok(position)
                        })
                        .await?;
                    }
                    display.show(update, params, output)?;
                    first = false;
                }
                if !first {
                    local = false;
                }
            }
            retry = Instant::now() + Duration::from_secs(2);
        }
        if output.done() != 0 {
            break;
        }
        if !local {
            output.note("the core could not be used. Following the logs offline.");
            cursor.resume(pinned.as_ref())?;
            local = true;
        }
        if let Some(update) = local_update(finder, &mut cursor, params, None).await? {
            display.show(update, params, output)?;
        }
        sleep(Duration::from_millis(250)).await;
    }
    Ok(output.done())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_after_a_split_token_does_not_replay_completed_lines() {
        let mut display = Display::default();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut output = Output::new(false, &mut out, &mut err);
        for (replace, lines) in [
            (true, "first\nlabel_gh"),
            (false, "p_planted"),
            (false, "plantedplanted\n"),
            (true, "first\n<masked>\nlast\n"),
        ] {
            let update = LogUpdate {
                subscription: "s1".into(),
                topic: "logs".into(),
                log: Some("crewshed-20261227000000000-1.log".into()),
                lines: lines.into(),
                replace,
            };
            assert!(
                display
                    .show(update, &LogParams::default(), &mut output)
                    .is_ok()
            );
        }
        assert_eq!(out, b"first\nlabel_gh<masked>\nlast\n");
    }

    #[test]
    fn a_partial_literal_after_a_split_token_is_only_completed_once() {
        let mut display = Display::default();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut output = Output::new(false, &mut out, &mut err);
        for (replace, lines) in [
            (true, "first\nlabel_gh"),
            (false, "p_x\nliteral<ma"),
            (true, "first\n<masked>\nliteral<masked>\nlast\n"),
        ] {
            let update = LogUpdate {
                subscription: "s1".into(),
                topic: "logs".into(),
                log: Some("crewshed-20261227000000000-1.log".into()),
                lines: lines.into(),
                replace,
            };
            assert!(
                display
                    .show(update, &LogParams::default(), &mut output)
                    .is_ok()
            );
        }
        assert_eq!(out, b"first\nlabel_gh<masked>\nliteral<masked>\nlast\n");
    }

    #[test]
    fn a_short_token_and_a_literal_marker_survive_reconnection_without_replay() {
        let mut display = Display::default();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut output = Output::new(false, &mut out, &mut err);
        for (replace, lines) in [
            (true, "first\nghp_label"),
            (false, "\nliteral"),
            (false, "<masked>\n"),
            (true, "first\nghp_label\nliteral<masked>\nlast\n"),
        ] {
            let update = LogUpdate {
                subscription: "s1".into(),
                topic: "logs".into(),
                log: Some("crewshed-20261227000000000-1.log".into()),
                lines: lines.into(),
                replace,
            };
            assert!(
                display
                    .show(update, &LogParams::default(), &mut output)
                    .is_ok()
            );
        }
        assert_eq!(out, b"first\n<masked>\nliteral<masked>\nlast\n");
    }
}
