//! one position per follower. each poll reopens through the private reader,
//! so permissions, links and removal are checked even after subscription.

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
}

impl Cursor {
    /// after losing a connection, drain the previous file before moving on.
    pub fn resume(name: Option<String>, pinned: Option<&super::NamedLog>) -> Result<Self, Failure> {
        Ok(Self {
            name,
            position: pinned.map(super::NamedLog::start).transpose()?,
            ..Self::default()
        })
    }

    /// drain retained files created while an unnamed follower was reconnecting.
    pub fn before_snapshot(
        &mut self,
        folder: &Path,
        active: &str,
    ) -> Result<Option<LogUpdate>, Failure> {
        if self.name.as_deref().is_some_and(|name| name >= active) {
            return Ok(None);
        }
        Ok(self
            .poll(folder, &LogParams::default(), None, "local")?
            .filter(|update| update.log.as_deref().is_some_and(|name| name < active)))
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
            self.name = Some(log.name);
            self.position = Some(log.position);
        }
        self.started = true;
        Ok(Some(update))
    }

    fn next(
        &self,
        folder: &Directory<'_>,
        requested: Option<&str>,
        active: Option<&str>,
    ) -> Result<Option<Log>, LogError> {
        if requested.is_some() {
            return folder.read_from(requested, None, self.position);
        }
        let Some(previous) = self.name.as_deref() else {
            if self.started
                && active.is_none()
                && let Some(first) = folder.list()?.last()
            {
                return folder.read(Some(first), None);
            }
            return folder.read(None, active);
        };
        if active == Some(previous) {
            return folder.read_from(None, active, self.position);
        }

        // find the successor first. reading the old tail first could miss
        // a last write between that read and the discovery of a rotation.
        let next = folder.list()?.into_iter().rev().find(|name| {
            name.as_str() > previous && active.is_none_or(|last| name.as_str() <= last)
        });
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
}
