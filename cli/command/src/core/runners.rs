use std::cell::RefCell;

use crewshed_client::connection::{CallError, Connection};
use crewshed_client::envelope::Notification;
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::event::{self, Content, Ended, Update};
use crewshed_client::find::Finder;
use crewshed_client::params::{NoParams, SubscribeParams, Topic};
use crewshed_client::result::Subscribed;
use crewshed_client::state::{Pool, Runners, State};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::Instant;

use super::{Failure, READ_WITHIN, no_core, read_by, require, unanswered};
use crate::output::Output;

fn words(summary: Option<&Runners>, pools: &[Pool]) -> String {
    let mut lines = Vec::new();
    if let Some(summary) = summary {
        lines.push(format!("Runners up: {} of {}.", summary.up, summary.slots));
        if let Some(reason) = &summary.reason {
            lines.push(reason.message.clone());
        }
        if let Some(due) = &summary.restart_due {
            lines.push(format!("Next start: {due}"));
        }
    }
    for pool in pools {
        lines.push(format!(
            "{}: {} ({} of {} up)",
            pool.name, pool.state, pool.runners_up, pool.slots
        ));
        if let Some(reason) = &pool.reason {
            lines.push(format!("  {reason}"));
        }
        for runner in &pool.runners {
            let detail = runner.reason.as_deref().unwrap_or_default();
            lines.push(
                format!("  Slot {}: {} {detail}", runner.slot, runner.state)
                    .trim_end()
                    .to_string(),
            );
        }
    }
    lines.join("\n")
}

async fn subscribe(connection: &Connection) -> Result<Option<Subscribed>, Failure> {
    match connection
        .call(
            "events.subscribe",
            &SubscribeParams {
                topic: Topic::State,
                log: None,
            },
        )
        .await
    {
        Ok(subscription) => Ok(Some(subscription)),
        Err(CallError::Closed | CallError::Silent) => Ok(None),
        Err(error) => Err(unanswered(error)),
    }
}

async fn next(
    notifications: &mut UnboundedReceiver<Notification>,
    subscription: &str,
) -> Result<Option<Update>, Failure> {
    while let Some(notice) = notifications.recv().await {
        match notice.method.as_str() {
            event::UPDATE => {
                let update: Update = serde_json::from_value(notice.params)
                    .map_err(|_| unanswered(CallError::BadAnswer))?;
                if update.subscription == subscription && update.topic == "state" {
                    return Ok(Some(update));
                }
            }
            event::ENDED => {
                let ended: Ended = serde_json::from_value(notice.params)
                    .map_err(|_| unanswered(CallError::BadAnswer))?;
                if ended.subscription == subscription {
                    return Err(Box::new(if ended.reason == "too_large" {
                        RpcError::of(
                            ReasonCode::AnswerTooLarge,
                            "the runner state is too large to follow",
                            "Run `crewshed core status` for a summary.",
                        )
                    } else {
                        RpcError::of(
                            ReasonCode::OperationFailed,
                            "the state subscription ended",
                            "Run `crewshed runners status` again.",
                        )
                    }));
                }
            }
            event::CORE_ENDING => return Err(Box::new(no_core())),
            _ => {}
        }
    }
    Ok(None)
}

pub(super) async fn progress(
    connection: &Connection,
    notifications: &mut UnboundedReceiver<Notification>,
    operation: &str,
    output: &mut Output<'_>,
    waited: &RefCell<Option<String>>,
) {
    let Ok(Some(subscription)) = subscribe(connection).await else {
        return;
    };
    let mut last = String::new();
    while let Ok(Some(update)) = next(notifications, &subscription.subscription).await {
        let operations = match update.content {
            Content::Snapshot { snapshot } => snapshot.operations,
            Content::Changes { changed, .. } => changed.operations,
        };
        let Some(item) = operations.into_iter().find(|item| item.id == operation) else {
            continue;
        };
        // a cancel argument could be a misplaced token. only a core-provided ID
        // may be printed on interruption.
        waited.borrow_mut().get_or_insert(item.id);
        if let Some(progress) = item.progress
            && progress.message != last
        {
            output.note(&progress.message);
            last = progress.message;
        }
    }
}

pub(super) async fn status(
    finder: &Finder,
    follow: bool,
    mut deadline: Instant,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    loop {
        let mut reached = read_by(deadline, finder.find())
            .await?
            .ok_or_else(|| Box::new(no_core()))?;
        if !follow {
            require(&reached, "state.get", output)?;
            let state: State = read_by(deadline, async {
                reached
                    .connection
                    .call("state.get", &NoParams {})
                    .await
                    .map_err(unanswered)
            })
            .await?;
            output.result(&state, &words(Some(&state.runners), &state.pools));
            return Ok(output.done());
        }
        require(&reached, "events.subscribe", output)?;
        let Some(subscription) = read_by(deadline, subscribe(&reached.connection)).await? else {
            continue;
        };
        let mut revision = None;
        loop {
            let pending = next(&mut reached.notifications, &subscription.subscription);
            let update = if revision.is_none() {
                read_by(deadline, pending).await?
            } else {
                pending.await?
            };
            let Some(update) = update else { break };
            let text = match &update.content {
                Content::Snapshot { snapshot } => words(Some(&snapshot.runners), &snapshot.pools),
                Content::Changes {
                    previous_state_revision,
                    changed,
                    removed,
                } => {
                    if revision != Some(*previous_state_revision) {
                        return Err(unanswered(CallError::BadAnswer));
                    }
                    let mut text = words(changed.runners.as_ref(), &changed.pools);
                    for name in &removed.pools {
                        text.push_str(&format!("\nRemoved pool: {name}"));
                    }
                    text
                }
            };
            revision = Some(update.state_revision);
            if !text.is_empty() || output.json() {
                output.result(&update, &text);
                if output.done() != 0 {
                    return Ok(output.done());
                }
            }
        }
        // only a new connection can distinguish a lost connection from a lost core
        if revision.is_some() {
            deadline = Instant::now() + READ_WITHIN;
        }
    }
}
