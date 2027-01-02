//! the results of the methods, as a client reads them, and the documents of the
//! commands that no method answers. a client ignores a field it does not know.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{ErrorData, Problem};
use crate::loss::Loss;
use crate::operation::Operation;
use crate::state::{Activity, Image, Leftover, Runners};
use crate::token::{Owner, TokenEntry};
use crate::version::Relation;

/// a result with no field: `core.ping` and `events.unsubscribe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Empty {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosticPaths {
    pub pools: Vec<DiagnosticPath>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosticPath {
    pub pool: String,
    pub directory: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosticList {
    pub pools: Vec<DiagnosticPool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosticPool {
    pub pool: String,
    pub directory: Option<String>,
    pub retained: Vec<String>,
    pub bundles: Option<u32>,
    pub remaining: Option<u32>,
}

pub fn diagnostic_label(text: &str) -> Result<String, Box<crate::error::RpcError>> {
    Ok(crate::logs::display_path(text)?.replace('\n', "�"))
}

impl DiagnosticList {
    pub fn for_display(mut self) -> Result<Self, Box<crate::error::RpcError>> {
        for row in &mut self.pools {
            row.pool = diagnostic_label(&row.pool)?;
            row.directory = row.directory.as_deref().map(diagnostic_label).transpose()?;
            for name in &mut row.retained {
                if !crate::limits::EVIDENCE_NAME.takes(name) {
                    return Err(Box::new(crate::error::RpcError::of(
                        crate::error::ReasonCode::OperationFailed,
                        "a retained name is outside the protocol limits",
                        "Check the retained containers or VMs on the host.",
                    )));
                }
                *name = diagnostic_label(name)?;
            }
        }
        Ok(self)
    }
}

/// the result of `images.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImageList {
    pub images: Vec<Image>,
}

/// the result of `host.check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HostCheck {
    /// whether no check failed.
    pub passed: bool,
    pub checks: Vec<HostCheckEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HostCheckEntry {
    /// `docker`, `tart`, `softnet`, `permissions` or `image`.
    pub check: String,
    /// the image's name, for the check of one image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `passed`, `warning` or `failed`.
    pub outcome: String,
    pub message: String,
    /// present exactly when the check did not pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_step: Option<String>,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigRead {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    pub status: String,
    pub settings: Map<String, Value>,
    pub pools: Vec<Value>,
    pub problems: Vec<Problem>,
    pub problems_omitted: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PoolEffect {
    pub pool: String,
    pub change: String,
    pub runners_before: u32,
    pub runners_after: u32,
    pub stops_runners: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigCheck {
    pub valid: bool,
    pub problems: Vec<Problem>,
    pub problems_omitted: u32,
    /// null when the command checked the file offline.
    pub effects: Option<Vec<PoolEffect>>,
    /// null when the command checked the file offline.
    pub repositories_released: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigApplied {
    pub revision: String,
    pub effects: Vec<PoolEffect>,
    pub repositories_released: Vec<String>,
    pub operation: Operation,
}

/// the document of `core start`, which has no method of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoreStarted {
    /// whether this command started the core.
    pub started: bool,
    pub core_version: String,
    pub run_id: String,
    /// how the core's version stands to the command line's.
    pub relation: Relation,
}

/// the document of `core version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoreVersions {
    pub command_line: String,
    /// `None` when it is not known.
    pub core: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
    /// why the core's version is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown: Option<Box<ErrorData>>,
}

/// the document of a stop that no method answers: none ran, or the one that ran ended
/// without its answer arriving.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopWithoutAnswer {
    /// true when another run answered while the client waited for the first to end.
    pub core_running: bool,
}

/// the result of `tokens.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tokens {
    pub tokens: Vec<TokenEntry>,
}

/// the result of `tokens.verify`, including unsuccessful checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenVerification {
    pub tokens: Vec<VerifiedToken>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VerifiedToken {
    #[serde(flatten)]
    pub owner: Owner,
    pub runners: AccessCheck,
    /// only repositories have a workflow check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflows: Option<AccessCheck>,
    pub registration_permission: String,
    pub registration_write: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccessCheck {
    pub state: String,
    pub reason: String,
    pub next_step: String,
}

/// the result of `tokens.set` and `tokens.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenChanged {
    #[serde(flatten)]
    pub owner: Owner,
    /// the state revision with the change.
    pub state_revision: u64,
}
