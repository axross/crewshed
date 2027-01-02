//! the value of the `state` topic and of `state.get`. it never holds a token or a
//! JIT configuration. times are RFC 3339 strings in UTC.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::Problem;
use crate::operation::Operation;
use crate::settings::{LoginEntry, Settings, SettingsView};
use crate::token::TokenEntry;

/// what the core is doing and how this host's runners stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct State {
    /// rises with each change of this run of the core.
    pub state_revision: u64,
    /// the run of the core that the revision belongs to.
    pub run_id: String,
    pub core_version: String,
    pub activity: Activity,
    pub runners: Runners,
    pub configuration: Configuration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_entry: Option<LoginEntry>,
    pub repositories: Vec<TokenEntry>,
    pub organizations: Vec<TokenEntry>,
    pub pools: Vec<Pool>,
    /// the images of the latest check, none before one. earlier development builds
    /// omit the field.
    #[serde(default)]
    pub images: Vec<Image>,
    /// what a stop could not remove.
    pub leftovers: Vec<Leftover>,
    /// what the last start removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<Removed>,
    /// the operations that run.
    pub operations: Vec<Operation>,
}

impl State {
    /// earlier development builds omit both fields from their snapshots.
    #[must_use]
    pub fn settings_view(&self) -> Option<SettingsView> {
        Some(SettingsView {
            settings: self.settings?,
            login_entry: self.login_entry.clone()?,
        })
    }
}

/// what the core is doing besides running runners or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Activity {
    /// `none`, `starting`, `waiting` or `stopping`; more can be added.
    pub word: String,
    pub since: String,
    /// the id of the operation that does it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
}

/// the runners of the host as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Runners {
    pub running: bool,
    pub wanted: bool,
    /// how many runners are up.
    pub up: u32,
    /// how many the configuration asks for.
    pub slots: u32,
    /// why they are stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<StopReason>,
    /// when they start again after a failure of the runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_due: Option<String>,
}

/// why the runners are stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopReason {
    /// `by_you`, `no_configuration`, `invalid_configuration`, `marshal_running`,
    /// `image_unusable`, `no_pool_started`, `restart_limit`, `slept` or
    /// `network_changed`; more can be added.
    pub code: String,
    /// plain text.
    pub message: String,
}

/// the configuration file and the configuration in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Configuration {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_apply: Option<LastApply>,
    /// what the latest read of the file found: `valid`, `invalid`, `missing` or
    /// `unreadable`; empty before the first read.
    pub status: String,
    /// absent when the core holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_use: Option<InUse>,
    /// the migration of `config.json` to the file, absent when none applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migration: Option<Migration>,
    /// the first 100.
    pub problems: Vec<Problem>,
    /// how many the list leaves out.
    pub problems_omitted: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LastApply {
    pub revision: String,
    pub at: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// where the configuration in use came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InUse {
    /// `file`, `last_valid` or `json`.
    pub source: String,
    pub read_at: String,
}

/// how the migration of `config.json` stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Migration {
    /// `migrated`, `failed` or `pending`.
    pub state: String,
    pub at: Option<String>,
    /// why it failed; plain text.
    pub reason: Option<String>,
}

/// one pool and its runners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Pool {
    pub name: String,
    /// `owner/name` in lower case; absent for an organisation pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_group: Option<String>,
    /// `waiting_for_docker`, `preparing`, `running`, `skipped` or `stopped`; more
    /// can be added.
    pub state: String,
    /// why the pool is skipped, also while it is listed stopped.
    pub reason: Option<String>,
    pub has_token: bool,
    pub runners_up: u32,
    /// how many the configuration asks for.
    pub slots: u32,
    pub runners: Vec<Runner>,
    /// what an always-on pool's runners register with; absent for an on-demand pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    /// present for a pool with diagnostics on.
    pub diagnostics: Option<Diagnostics>,
    /// present for an on-demand pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_demand: Option<OnDemand>,
}

/// an image that the configured pools need, as the latest check found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Image {
    pub name: String,
    /// `runner_image`, `golden_linux` or `golden_macos`.
    pub kind: String,
    /// `present`, `missing`, `unusable` or `unknown`.
    pub presence: String,
    pub lines: Vec<ImageLine>,
    pub warnings: Vec<ImageWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImageLine {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImageWarning {
    /// such as `image_old` or `runner_may_be_newer`; more can be added.
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// one runner slot of a pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Runner {
    /// counting from 1.
    pub slot: u32,
    /// `running`, `registering`, `backing_off`, `held`, `waiting_for_vm_limit`,
    /// `waiting_for_vm_deletion` or `stopped`; more can be added, and `reason` says
    /// what a state means.
    pub state: String,
    /// the container or VM that runs the job, or the VM a `waiting_for_vm_deletion`
    /// runner waits for.
    pub workload: Option<String>,
    /// `vm` when the workload is a VM; absent for a container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workload_kind: Option<String>,
    /// the name GitHub lists the runner under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_name: Option<String>,
    /// plain text that says more about the state.
    pub reason: Option<String>,
    pub since: String,
}

/// the evidence of a pool with diagnostics on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Diagnostics {
    /// the bundles the pool's sink may hold.
    pub limit: u32,
    /// bundles admitted during this run of the core.
    pub written: u32,
    /// the pool's bundles in its sink as the latest export counted them.
    pub in_sink: Option<u32>,
    pub containers: Vec<DiagnosticContainer>,
    pub findings: Vec<DiagnosticFinding>,
    /// containers left for manual recovery.
    pub manual_recovery: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosticContainer {
    pub name: String,
    /// `running`, `finalising` or `retained`.
    pub state: String,
    /// a bundle was admitted for the container.
    pub bundle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosticFinding {
    pub container: String,
    /// `complete`, `gap`, `sink_full`, `failed`, `skipped` or `already_exported`.
    pub export: String,
    pub removed: bool,
    /// a forced stop ended it and kept the container.
    pub kept: bool,
}

/// the listener of an on-demand pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OnDemand {
    /// the scale set's name.
    pub name: String,
    /// `listening`, `another_listener`, `rejected`, `store_error`, `backing_off` or
    /// `stopped`; more can be added.
    pub state: String,
    /// the HTTP status, where one applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused_host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_error_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_error_code: Option<i64>,
    /// some session or registration cleanup has not been confirmed.
    pub cleanup_incomplete: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registrations: Vec<PendingRegistration>,
}

/// a registration whose absence has not been confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PendingRegistration {
    pub slot: u32,
    pub runner_id: Option<u64>,
    pub name: String,
}

/// something of the host's runners that was left behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Leftover {
    /// `container` or `vm_unconfigured_pool`; more can be added.
    pub kind: String,
    pub name: String,
}

/// what the last start removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Removed {
    pub at: String,
    pub items: Vec<Leftover>,
}
