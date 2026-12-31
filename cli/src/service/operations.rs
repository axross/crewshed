//! the operations of one run of the core: their ids, which name the run, the request
//! keys that make a repeat return the first one, and the finished ones that are kept.

use crewshed_client::result::ConfigApplied;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::time::SystemTime;

use crewshed_client::error::ReasonCode;
use crewshed_client::operation::{CancelledBy, Operation, OperationState, Progress, Report};
use crewshed_client::params::ClientInfo;

use super::time::rfc3339;

/// how many finished operations are kept.
pub(super) const KEPT_FINISHED: usize = 100;

/// how many request keys are kept.
pub(super) const KEPT_KEYS: usize = 10_000;

const MAX_COMPARISON_CHARS: usize = 256;

/// what a request key was first used for.
struct Keyed {
    method: &'static str,
    params: Comparison,
    operation: String,
}

#[derive(PartialEq)]
enum Comparison {
    Text(String),
    Digest(u64, u64),
}

/// how an operation ended.
pub(super) struct Outcome {
    pub state: OperationState,
    pub error: Option<Box<crewshed_client::error::ErrorData>>,
    pub result: Option<Report>,
    pub cancelled_by: Option<CancelledBy>,
    /// the state revision with its effect.
    pub state_revision: u64,
}

pub(super) struct Operations {
    run_id: String,
    started: u64,
    /// by the order they started in.
    running: BTreeMap<u64, Operation>,
    finished: VecDeque<(u64, Operation)>,
    keys: HashMap<String, Keyed>,
    key_order: VecDeque<String>,
    hashes: [RandomState; 2],
    pub(super) configurations: HashMap<String, ConfigApplied>,
}

impl Operations {
    pub(super) fn new(run_id: &str) -> Self {
        Self {
            run_id: run_id.to_string(),
            started: 0,
            running: BTreeMap::new(),
            finished: VecDeque::new(),
            keys: HashMap::new(),
            key_order: VecDeque::new(),
            hashes: [RandomState::new(), RandomState::new()],
            configurations: HashMap::new(),
        }
    }

    fn comparison(&self, params: &str) -> Comparison {
        if params.chars().nth(MAX_COMPARISON_CHARS).is_none() {
            Comparison::Text(params.into())
        } else {
            Comparison::Digest(
                self.hashes[0].hash_one(params),
                self.hashes[1].hash_one(params),
            )
        }
    }

    /// the operation that an earlier request with `key` started, if the key is kept.
    ///
    /// # Errors
    ///
    /// `request_key_reused` for another method or other parameters, and why an
    /// operation that is no longer kept is not found.
    pub(super) fn repeated(
        &self,
        key: &str,
        method: &'static str,
        params: &str,
    ) -> Result<Option<Operation>, ReasonCode> {
        match self.keys.get(key) {
            None => Ok(None),
            Some(keyed) if keyed.method != method || keyed.params != self.comparison(params) => {
                Err(ReasonCode::RequestKeyReused)
            }
            Some(keyed) => self.find(&keyed.operation).map(Some),
        }
    }

    /// remembers that `key` started `operation`, forgetting the oldest key when there
    /// are too many.
    pub(super) fn remember(
        &mut self,
        key: String,
        method: &'static str,
        params: String,
        operation: String,
    ) {
        let keyed = Keyed {
            method,
            params: self.comparison(&params),
            operation,
        };
        if self.keys.insert(key.clone(), keyed).is_none() {
            self.key_order.push_back(key);
        }
        while self.keys.len() > KEPT_KEYS {
            let Some(oldest) = self.key_order.pop_front() else {
                break;
            };
            self.keys.remove(&oldest);
        }
    }

    /// starts an operation and gives its id.
    pub(super) fn start(
        &mut self,
        method: &'static str,
        origin: ClientInfo,
        mode: Option<String>,
        now: SystemTime,
    ) -> String {
        self.started += 1;
        let id = format!("{}-{}", self.run_id, self.started);
        self.running.insert(
            self.started,
            Operation {
                id: id.clone(),
                method: method.to_string(),
                origin,
                started_at: rfc3339(now),
                finished_at: None,
                state: OperationState::Running,
                mode,
                deadline: None,
                progress: None,
                result: None,
                error: None,
                cancelled_by: None,
                state_revision: None,
            },
        );
        id
    }

    pub(super) fn deadline(&mut self, id: &str, at: SystemTime) {
        if let Some(number) = self.number(id)
            && let Some(operation) = self.running.get_mut(&number)
        {
            operation.deadline = Some(rfc3339(at));
        }
    }

    pub(super) fn progress(&mut self, id: &str, message: &str) {
        if let Some(number) = self.number(id)
            && let Some(operation) = self.running.get_mut(&number)
        {
            operation.progress = Some(Progress {
                message: message.into(),
            });
        }
    }

    /// ends the running operation `id`, forgetting the oldest finished one when there
    /// are too many; none when no operation of that id runs.
    pub(super) fn finish(
        &mut self,
        id: &str,
        outcome: Outcome,
        now: SystemTime,
    ) -> Option<Operation> {
        let number = self.number(id)?;
        let mut operation = self.running.remove(&number)?;
        operation.progress = None;
        operation.state = outcome.state;
        operation.error = outcome.error;
        operation.finished_at = Some(rfc3339(now));
        operation.result = outcome.result;
        operation.cancelled_by = outcome.cancelled_by;
        operation.state_revision = Some(outcome.state_revision);
        self.finished.push_back((number, operation.clone()));
        while self.finished.len() > KEPT_FINISHED {
            if let Some((_, forgotten)) = self.finished.pop_front() {
                self.configurations.remove(&forgotten.id);
            }
        }
        Some(operation)
    }

    /// the number of an id of this run.
    fn number(&self, id: &str) -> Option<u64> {
        id.strip_prefix(&self.run_id)?
            .strip_prefix('-')?
            .parse()
            .ok()
    }

    /// the operation `id`.
    ///
    /// # Errors
    ///
    /// `earlier_run` for an id of another run, and `unknown_operation` for one that
    /// never was or is no longer kept.
    pub(super) fn find(&self, id: &str) -> Result<Operation, ReasonCode> {
        let found = self.number(id).and_then(|number| {
            self.running.get(&number).or_else(|| {
                self.finished
                    .iter()
                    .find(|(kept, _)| *kept == number)
                    .map(|(_, operation)| operation)
            })
        });
        match found {
            Some(operation) if operation.id == id => Ok(operation.clone()),
            Some(_) => Err(ReasonCode::UnknownOperation),
            None if of_another_run(id, &self.run_id) => Err(ReasonCode::EarlierRun),
            None => Err(ReasonCode::UnknownOperation),
        }
    }

    /// the operations that run, in the order they started.
    pub(super) fn running(&self) -> Vec<Operation> {
        self.running.values().cloned().collect()
    }

    /// those that run and those finished ones that are kept, in the order they
    /// started.
    pub(super) fn listed(&self) -> Vec<Operation> {
        let mut all: BTreeMap<u64, &Operation> = self
            .finished
            .iter()
            .map(|(number, operation)| (*number, operation))
            .collect();
        all.extend(
            self.running
                .iter()
                .map(|(number, operation)| (*number, operation)),
        );
        all.into_values().cloned().collect()
    }
}

/// the digits of a run's id.
pub(super) const RUN_ID_DIGITS: usize = 16;

/// whether `id` has the form of an operation's id and names another run.
fn of_another_run(id: &str, run_id: &str) -> bool {
    id.split_once('-').is_some_and(|(run, number)| {
        run != run_id
            && run.len() == RUN_ID_DIGITS
            && run.bytes().all(|byte| byte.is_ascii_hexdigit())
            && !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests;
