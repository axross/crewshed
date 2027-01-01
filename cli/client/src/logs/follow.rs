//! one position per follower. each poll reopens through the private reader,
//! so permissions, links and removal are checked even after subscription.

use std::collections::BTreeSet;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::files::{Directory, Log, LogError, Position};
use super::{Failure, directory};
use crate::connection::MAX_MESSAGE_BYTES;
use crate::envelope::{JsonRpc, Notification};
use crate::event;
use crate::params::LogParams;

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct LogUpdate {
    pub subscription: String,
    pub topic: String,
    pub log: Option<String>,
    pub lines: String,
    pub replace: bool,
}

/// checks a peer's text across the same boundaries as the file reader.
#[derive(Default)]
pub struct StreamMask(&'static str);

impl StreamMask {
    pub fn apply(&mut self, update: &mut LogUpdate) -> Result<(), Failure> {
        let prefix = if update.replace { "" } else { self.0 };
        let (text, _, tail) = super::files::fragment(&update.lines, prefix)?;
        self.0 = tail;
        update.lines = text;
        Ok(())
    }
}

impl LogUpdate {
    fn check_size(&self, encoded: usize) -> Result<(), LogError> {
        let frame = Notification {
            jsonrpc: JsonRpc::V2,
            method: event::UPDATE.into(),
            params: serde_json::to_value(self).map_err(|_| LogError::Unreadable)?,
        };
        let empty = serde_json::to_vec(&frame).map_err(|_| LogError::Unreadable)?;
        if empty.len() + encoded + 1 > MAX_MESSAGE_BYTES {
            return Err(LogError::TooLarge);
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct Cursor {
    started: bool,
    name: Option<String>,
    position: Option<Position>,
    // A clock adjustment can give the next file an earlier name. Keep
    // only the names still present in the bounded directory listing.
    seen: Option<BTreeSet<String>>,
}

fn same_process(left: &str, right: &str) -> bool {
    matches!(
        (left.rsplit_once('-'), right.rsplit_once('-')),
        (Some((_, owner)), Some((_, pid))) if owner == pid
    )
}

// AgentLog orders a single process's rotations by increasing timestamp.
// A restart can produce an earlier stamp under a different process ID.
fn earlier_in_run(name: &str, active: &str) -> bool {
    name < active && same_process(name, active)
}

impl Cursor {
    /// Capture retained names before subscribing, while the first update
    /// is still pending.
    pub fn baseline(folder: &Path) -> Result<Self, Failure> {
        let names = directory(folder)?.names(|_| false)?;
        Ok(Self {
            seen: Some(names.into_iter().collect()),
            ..Self::default()
        })
    }

    fn prune(&mut self, names: &[String]) {
        if let Some(seen) = &mut self.seen {
            seen.retain(|old| names.binary_search_by(|name| old.cmp(name)).is_ok());
        }
    }

    /// remember the online selection across the next local takeover.
    pub fn snapshot(&mut self, folder: &Path, name: Option<String>) -> Result<(), Failure> {
        let retained = directory(folder)?.names(|_| false)?;
        self.prune(&retained);
        let seen = self.seen.get_or_insert_default();
        if !self.started
            && let Some(active) = &name
        {
            // Earlier rotations preceded this snapshot. Files made after
            // the snapshot was captured still need to be delivered.
            seen.extend(
                retained
                    .into_iter()
                    .filter(|old| earlier_in_run(old, active)),
            );
        }
        seen.extend(name.iter().cloned());
        self.name = name;
        self.started = true;
        self.position = None;
        Ok(())
    }

    /// after losing a connection, drain the previous file before moving on.
    pub fn resume(&mut self, pinned: Option<&super::NamedLog>) -> Result<(), Failure> {
        self.position = pinned.map(super::NamedLog::start).transpose()?;
        if pinned.is_some() {
            self.started = false;
        }
        Ok(())
    }

    /// drain retained files created while an unnamed follower was reconnecting.
    pub fn before_snapshot(
        &mut self,
        folder: &Path,
        active: &str,
    ) -> Result<Option<LogUpdate>, Failure> {
        if self.name.as_deref() == Some(active) {
            return Ok(None);
        }
        Ok(self
            .poll(folder, &LogParams::default(), Some(active), "local")?
            .filter(|update| update.log.as_deref().is_some_and(|name| name != active)))
    }

    /// returns the initial value, then only additions and file changes.
    pub fn poll(
        &mut self,
        folder: &Path,
        params: &LogParams,
        active: Option<&str>,
        subscription: &str,
    ) -> Result<Option<LogUpdate>, Failure> {
        let log = self.next(&directory(folder)?, params.log.as_deref(), active)?;
        if !self.started && log.as_ref().is_some_and(|log| log.position.incomplete) {
            return Err(LogError::Unreadable.into());
        }
        if self.started
            && log
                .as_ref()
                .is_none_or(|log| !log.replace && log.text.is_empty())
        {
            if let Some(log) = log {
                self.position = Some(log.position);
            }
            return Ok(None);
        }
        let mut update = LogUpdate {
            subscription: subscription.into(),
            topic: "logs".into(),
            log: log.as_ref().map(|log| log.name.clone()),
            replace: !self.started || log.as_ref().is_none_or(|log| log.replace),
            lines: String::new(),
        };
        if let Some(log) = log {
            update.check_size(log.encoded_content)?;
            update.lines = log.text;
            if let Some(seen) = &mut self.seen {
                seen.insert(log.name.clone());
            }
            self.name = Some(log.name);
            self.position = Some(log.position);
        }
        self.started = true;
        Ok(Some(update))
    }

    fn next(
        &mut self,
        folder: &Directory<'_>,
        requested: Option<&str>,
        active: Option<&str>,
    ) -> Result<Option<Log>, LogError> {
        if requested.is_some() {
            return folder.read_from(requested, None, self.position);
        }
        if !self.started {
            if active.is_some() {
                return folder.read(None, active);
            }
            // Select the latest offline log from the same listing that
            // establishes the baseline. Rotation may remove a candidate.
            let retained = folder.list()?;
            self.seen = Some(retained.iter().cloned().collect());
            for name in retained {
                match folder.read(Some(&name), None) {
                    Err(LogError::UnknownLog) => continue,
                    result => return result,
                }
            }
            return Ok(None);
        }
        if active.is_some() && active == self.name.as_deref() {
            return folder.read_from(None, active, self.position);
        }

        // find the successor first. reading the old tail first could miss
        // a last write between that read and the discovery of a rotation.
        let next = if let Some(seen) = &self.seen {
            let retained = folder.names(|name| !seen.contains(name))?;
            self.prune(&retained);
            self.successor(&retained, active).map(str::to_owned)
        } else {
            // Use the hub's captured name even if the worker runs later.
            let last = active.ok_or(LogError::Unreadable)?;
            let between = |name: &str| {
                self.name.as_deref().is_none_or(|old| old < name) && earlier_in_run(name, last)
            };
            folder
                .names(between)?
                .into_iter()
                .rev()
                .find(|name| between(name))
        };
        let Some(previous) = self.name.as_deref() else {
            if let Some(first) = next {
                return folder.read(Some(&first), None);
            }
            return folder.read(None, active);
        };
        match folder.read_from(Some(previous), None, self.position) {
            Ok(Some(log)) if log.position.incomplete && (next.is_some() || active.is_some()) => {
                return Err(LogError::Unreadable);
            }
            Err(LogError::UnknownLog) if self.position.is_some_and(|at| at.incomplete) => {
                return Err(LogError::Unreadable);
            }
            Ok(Some(log)) if log.replace || !log.text.is_empty() => return Ok(Some(log)),
            Err(LogError::UnknownLog) | Ok(_) => {}
            Err(error) => return Err(error),
        }
        match next {
            Some(name) => folder.read(Some(&name), None),
            None if active.is_some() => folder.read(None, active),
            None => Ok(None),
        }
    }

    fn successor<'a>(&self, retained: &'a [String], active: Option<&str>) -> Option<&'a str> {
        let seen = self.seen.as_ref()?;
        // Finish the previous process first. After a restart, the old
        // timestamp may fall between two rotations of the new process.
        let mut unseen = retained
            .iter()
            .rev()
            .map(String::as_str)
            .filter(|name| !seen.contains(*name));
        let previous = self.name.as_deref();
        let candidate = unseen
            .clone()
            .find(|name| previous.is_some_and(|old| earlier_in_run(old, name)))
            .or_else(|| {
                unseen
                    .clone()
                    .find(|name| previous.is_none_or(|old| *name > old))
            })
            .or_else(|| unseen.clone().next())?;
        // Apply the snapshot boundary only after finding the first
        // unread file of that process, regardless of which stamp led here.
        let first = unseen.find(|name| same_process(name, candidate))?;
        Some(first)
            .filter(|name| active.is_none_or(|last| !same_process(name, last) || *name < last))
    }
}
