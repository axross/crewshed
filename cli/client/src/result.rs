//! the results of the methods, as a client reads them. it ignores a field it does not
//! know.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::loss::Loss;
use crate::operation::Operation;
use crate::state::{Activity, Leftover, Runners};
use crate::token::{Owner, TokenEntry};

/// a result with no field: `core.ping` and `events.unsubscribe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Empty {}

/// the result of `core.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Hello {
    /// the protocol version of the core.
    pub version: u32,
    pub core_version: String,
    /// identifies this run of the core.
    pub run_id: String,
    pub methods: Vec<String>,
    pub topics: Vec<String>,
}

/// the result of `core.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoreStatus {
    pub state_revision: u64,
    pub core_version: String,
    pub run_id: String,
    pub activity: Activity,
    pub runners: Runners,
    pub build_running: bool,
    /// how many pieces of evidence are held.
    pub held_evidence: u32,
    /// what a stop could not remove.
    pub leftovers: Vec<Leftover>,
    /// the operations that run.
    pub operations: Vec<Operation>,
}

/// the answer of a destructive method: with `preview`, what would be lost and nothing
/// changed, and otherwise what the method does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OrPreview<T> {
    Preview { preview: Loss },
    Done(T),
}

/// the operation a request started, or was asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OneOperation {
    pub operation: Operation,
}

/// the result of `operations.list`: those that run, and the last finished ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Operations {
    pub operations: Vec<Operation>,
}

/// the result of `events.subscribe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Subscribed {
    pub subscription: String,
}

/// the result of `tokens.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tokens {
    pub tokens: Vec<TokenEntry>,
}

/// the result of `tokens.set` and `tokens.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenChanged {
    #[serde(flatten)]
    pub owner: Owner,
    /// the state revision with the change.
    pub state_revision: u64,
}
