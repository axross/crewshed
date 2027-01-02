//! what the core sends unasked: the notifications of a subscription, and the notice
//! that it ends.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::operation::Operation;
use crate::settings::{LoginEntry, Settings};
use crate::state::{Activity, Configuration, Image, Leftover, Pool, Removed, Runners, State};
use crate::token::TokenEntry;

/// the method of a subscription's update, whose params are [`Update`].
pub const UPDATE: &str = "events.update";

/// the method that says a subscription ended, whose params are [`Ended`].
pub const ENDED: &str = "events.ended";

/// the method that every connection gets before the core ends, whose params are
/// [`CoreEnding`].
pub const CORE_ENDING: &str = "core.ending";

/// the params of `events.update` for the `state` topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Update {
    pub subscription: String,
    pub topic: String,
    pub state_revision: u64,
    #[serde(flatten)]
    pub content: Content,
}

/// a full snapshot, which a subscription begins with and a client that fell behind
/// gets again, or what changed since the revision before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Content {
    Snapshot {
        snapshot: Box<State>,
    },
    Changes {
        previous_state_revision: u64,
        changed: Box<Changes>,
        removed: Removals,
    },
}

/// the fields of the state that changed. in `pools`, `images`, `operations`,
/// `repositories` and `organizations` only the entries that changed, each whole;
/// every other field is whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Changes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runners: Option<Runners>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<Configuration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_entry: Option<LoginEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<TokenEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organizations: Vec<TokenEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pools: Vec<Pool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Image>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leftovers: Option<Vec<Leftover>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<Removed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<Operation>,
}

/// the keys of the entries that are gone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Removals {
    /// by `name`.
    pub pools: Vec<String>,
    /// by `name`.
    pub images: Vec<String>,
    /// by `id`.
    pub operations: Vec<String>,
    /// by `repository`.
    pub repositories: Vec<String>,
    /// by `organization`.
    pub organizations: Vec<String>,
}

/// the params of `events.ended`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub subscription: String,
    /// such as `too_large`; more can be added.
    pub reason: String,
}

/// the params of `core.ending`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreEnding {
    /// such as `stopped`; more can be added.
    pub reason: String,
}
