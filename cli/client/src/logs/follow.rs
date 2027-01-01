//! one position per follower. each poll reopens through the private reader,
//! so permissions, links and removal are checked even after subscription.

use std::collections::{BTreeMap, BTreeSet};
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
    runs_before_subscribe: BTreeSet<String>,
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

#[derive(Clone, Copy)]
pub(super) enum Source<'a> {
    Local,
    Service(&'a str),
    BeforeSnapshot(&'a str),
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

    /// Record which processes already had logs before the next subscription.
    pub fn reconnect(mut self, folder: &Path) -> Result<Self, Failure> {
        self.runs_before_subscribe = directory(folder)?
            .names(|_| false)?
            .into_iter()
            .filter_map(|name| name.rsplit_once('-').map(|(_, pid)| pid.to_owned()))
            .collect();
        Ok(self)
    }

    fn prune(&mut self, names: &[String]) {
        if let Some(seen) = &mut self.seen {
            seen.retain(|old| names.binary_search_by(|name| old.cmp(name)).is_ok());
        }
    }

    /// remember the online selection across the next local takeover.
    pub fn snapshot(&mut self, folder: &Path, name: Option<String>) -> Result<(), Failure> {
        self.runs_before_subscribe.clear();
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
        if !self.started || self.name.as_deref() == Some(active) {
            return Ok(None);
        }
        let folder = directory(folder)?;
        let log = self.advance(&folder, Source::BeforeSnapshot(active))?;
        self.update(log, "local")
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
        self.update(log, subscription)
    }

    fn update(
        &mut self,
        log: Option<Log>,
        subscription: &str,
    ) -> Result<Option<LogUpdate>, Failure> {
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

        self.advance(folder, active.map_or(Source::Local, Source::Service))
    }

    fn advance(
        &mut self,
        folder: &Directory<'_>,
        source: Source<'_>,
    ) -> Result<Option<Log>, LogError> {
        // Discover rotations before draining the old tail so the last
        // write cannot fall between the tail read and the directory scan.
        let retained = folder.names(|_| false)?;
        self.after_listing(folder, &retained, source)
    }

    pub(super) fn after_listing(
        &mut self,
        folder: &Directory<'_>,
        retained: &[String],
        source: Source<'_>,
    ) -> Result<Option<Log>, LogError> {
        self.prune(retained);
        let mut incomplete = None;
        if let Some(previous) = self.name.as_deref() {
            match folder.read_from(Some(previous), None, self.position) {
                Ok(Some(log)) if log.position.incomplete => {
                    if !matches!(source, Source::Local) {
                        return Err(LogError::Unreadable);
                    }
                    incomplete = Some(log);
                }
                Err(LogError::UnknownLog) if self.position.is_some_and(|at| at.incomplete) => {
                    return Err(LogError::Unreadable);
                }
                Ok(Some(log)) if log.replace || !log.text.is_empty() => return Ok(Some(log)),
                Ok(Some(log)) => self.position = Some(log.position),
                Err(LogError::UnknownLog) | Ok(None) => {}
                Err(error) => return Err(error),
            }
        }
        // Retention can remove a candidate before it opens. Never restart
        // the scan or substitute the newest file for an empty selection.
        for name in self.successors(retained, source) {
            match folder.read(Some(name), None) {
                Err(LogError::UnknownLog) => continue,
                // Only a real successor finalizes the incomplete old log.
                Ok(Some(_)) if incomplete.is_some() => return Err(LogError::Unreadable),
                result => return result,
            }
        }
        match source {
            Source::Service(active) => folder.read(None, Some(active)),
            Source::Local | Source::BeforeSnapshot(_) => Ok(incomplete),
        }
    }

    fn successors<'a>(&self, retained: &'a [String], source: Source<'_>) -> Vec<&'a str> {
        let previous = self.name.as_deref();
        let oldest_first = retained.iter().rev().map(String::as_str);
        if let Source::Service(active) = source {
            return oldest_first
                .filter(|name| {
                    previous.is_none_or(|old| old < *name) && earlier_in_run(name, active)
                })
                .collect();
        }
        // Finish the previous process first. A restart can put the old
        // timestamp between two files of the new process, so keep each
        // process's unread rotations together in timestamp order.
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        let mut active_rotations = Vec::new();
        for name in oldest_first {
            let Some((_, pid)) = name.rsplit_once('-') else {
                continue;
            };
            if self.seen.as_ref().is_some_and(|seen| seen.contains(name)) {
                continue;
            }
            if let Source::BeforeSnapshot(active) = source {
                if same_process(name, active) {
                    if name < active {
                        active_rotations.push(name);
                    }
                    continue;
                }
                if !self.runs_before_subscribe.contains(pid)
                    && !previous.is_some_and(|old| earlier_in_run(old, name))
                {
                    // A new process may have started after snapshot capture.
                    continue;
                }
            }
            groups.entry(pid).or_default().push(name);
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_unstable_by_key(|group| {
            group
                .iter()
                .copied()
                .map(|name| {
                    let order = match previous {
                        Some(old) if earlier_in_run(old, name) => 0,
                        Some(old) if name <= old => 2,
                        _ => 1,
                    };
                    (order, name)
                })
                .min()
        });
        groups
            .into_iter()
            .flatten()
            .chain(active_rotations)
            .collect()
    }
}
