//! at most one log read per connection is in flight. the hub admits it
//! alongside other inspections, and the writer bounds outstanding output.

use std::collections::BTreeMap;
use std::future::pending;
use std::path::Path;

use crewshed_client::error::ReasonCode;
use crewshed_client::event::{self, Ended};
use crewshed_client::logs::Cursor;
use crewshed_client::params::LogParams;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until};

use super::{Frame, Shared, ToHub, notification};

enum Read {
    Deferred,
    Polled(Cursor, Option<Vec<u8>>),
}

type ResultLine = Result<Read, &'static str>;

pub(in crate::service) struct LogPoll {
    id: String,
    cursor: Cursor,
    params: LogParams,
    limit: usize,
    reply: oneshot::Sender<ResultLine>,
}

impl LogPoll {
    pub(in crate::service) fn defer(self) {
        let _ = self.reply.send(Ok(Read::Deferred));
    }

    pub(in crate::service) fn run(self, active: Option<&Path>) {
        if self.reply.is_closed() {
            return;
        }
        let mut cursor = self.cursor;
        let read = || {
            let path = active.ok_or("operation_failed")?;
            let folder = path.parent().ok_or("operation_failed")?;
            let name = path.file_name().and_then(|name| name.to_str());
            let update = cursor
                .poll(folder, &self.params, name, &self.id)
                .map_err(|error| {
                    if error.data.reason == ReasonCode::AnswerTooLarge.into() {
                        "too_large"
                    } else if error.data.reason == ReasonCode::UnknownLog.into() {
                        "unknown_log"
                    } else {
                        "operation_failed"
                    }
                })?;
            let Some(update) = update else {
                // A pending UTF-8 suffix can change the cursor without output.
                return Ok(Read::Polled(cursor, None));
            };
            let line = notification(event::UPDATE, &update).ok_or("operation_failed")?;
            if line.len() > self.limit {
                return Err("too_large");
            }
            Ok(Read::Polled(cursor, Some(line)))
        };
        let _ = self.reply.send(read());
    }
}

struct Follow {
    params: LogParams,
    cursor: Cursor,
    due: Instant,
}

#[derive(Default)]
pub(super) struct Followers {
    active: BTreeMap<String, Follow>,
    reading: Option<(String, oneshot::Receiver<ResultLine>)>,
}

impl Followers {
    pub(super) fn len(&self) -> usize {
        self.active.len()
    }

    pub(super) fn insert(&mut self, id: String, log: Option<String>) {
        self.active.insert(
            id,
            Follow {
                params: LogParams { log },
                cursor: Cursor::default(),
                due: Instant::now(),
            },
        );
    }

    pub(super) fn remove(&mut self, id: &str) -> bool {
        if self
            .reading
            .as_ref()
            .is_some_and(|(current, _)| current == id)
        {
            self.reading = None;
        }
        self.active.remove(id).is_some()
    }

    pub(super) async fn next(&mut self, shared: &Shared) -> Frame {
        loop {
            if self.reading.is_none() {
                let Some((id, follow)) = self.active.iter().min_by_key(|(_, follow)| follow.due)
                else {
                    return pending().await;
                };
                sleep_until(follow.due).await;
                let (reply, receive) = oneshot::channel();
                let poll = LogPoll {
                    id: id.clone(),
                    params: follow.params.clone(),
                    cursor: follow.cursor.clone(),
                    limit: shared.limits.message_out,
                    reply,
                };
                if shared.calls.send(ToHub::Follow(poll)).is_err() {
                    return pending().await;
                }
                self.reading = Some((id.clone(), receive));
            }
            // keep the receiver when a ping or state change wins the session's select.
            let Some((id, receive)) = &mut self.reading else {
                continue;
            };
            let result = match receive.await {
                Ok(result) => result,
                Err(_) if shared.calls.is_closed() => return pending().await,
                Err(_) => Err("operation_failed"),
            };
            let id = id.clone();
            self.reading = None;
            let Some(follow) = self.active.get_mut(&id) else {
                continue;
            };
            follow.due = Instant::now() + shared.limits.coalesce;
            let line = match result {
                Ok(Read::Deferred) => continue,
                Ok(Read::Polled(cursor, line)) => {
                    follow.cursor = cursor;
                    let Some(line) = line else { continue };
                    line
                }
                Err(reason) => {
                    self.active.remove(&id);
                    let ended = Ended {
                        subscription: id,
                        reason: reason.into(),
                    };
                    let Some(line) = notification(event::ENDED, &ended) else {
                        continue;
                    };
                    line
                }
            };
            return Frame::Line { line, last: false };
        }
    }
}
