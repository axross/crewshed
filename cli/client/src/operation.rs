//! what goes on after its requester leaves: an operation.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ErrorData;
use crate::loss::RunnerRef;
use crate::params::ClientInfo;
use crate::state::Leftover;

/// how an operation stands; a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationState {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

/// times are RFC 3339 strings in UTC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Operation {
    /// names this operation and this run of the core.
    pub id: String,
    /// the method that was asked.
    pub method: String,
    /// who asked, as it said of itself.
    pub origin: ClientInfo,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    pub state: OperationState,
    /// the `mode` of a stop or a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// when a limit ends the wait of a stop or a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    /// what the operation did, also on a failed or cancelled one that did something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Report>,
    /// why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Box<ErrorData>>,
    /// the request that ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancelled_by: Option<CancelledBy>,
    /// on a finished one, the state revision with its effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_revision: Option<u64>,
}

/// how far an operation is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Progress {
    /// plain text.
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Report {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<bool>,
    /// what a start removed of what an earlier core left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<Vec<Leftover>>,
    /// the runners whose job failed by the operation or by an event during it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_jobs: Option<Vec<RunnerRef>>,
    /// what a stop could not remove.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leftovers: Option<Vec<Leftover>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pools: Option<Vec<CollectionPool>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_failed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CollectionPool {
    pub pool: String,
    pub written: u32,
    pub removed: u32,
    pub outcomes: Vec<CollectionOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CollectionOutcome {
    pub name: String,
    pub export: String,
    pub removed: bool,
}

/// the export words this version produces. readers also accept future words.
pub mod export {
    pub const COMPLETE: &str = "complete";
    pub const GAP: &str = "gap";
    pub const SINK_FULL: &str = "sink_full";
    pub const FAILED: &str = "failed";
    pub const SKIPPED: &str = "skipped";
    pub const ALREADY_EXPORTED: &str = "already_exported";
    pub const MANUAL_RECOVERY: &str = "manual_recovery";
}

/// the request that ended an operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CancelledBy {
    pub method: String,
    pub origin: ClientInfo,
}
