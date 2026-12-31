use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SettingKey {
    StartAtLogin,
    KeepAwake,
    StopOnNetworkChange,
    ResumeAfterStop,
}

impl SettingKey {
    pub const ALL: [Self; 4] = [
        Self::StartAtLogin,
        Self::KeepAwake,
        Self::StopOnNetworkChange,
        Self::ResumeAfterStop,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StartAtLogin => "start_at_login",
            Self::KeepAwake => "keep_awake",
            Self::StopOnNetworkChange => "stop_on_network_change",
            Self::ResumeAfterStop => "resume_after_stop",
        }
    }
}

impl FromStr for SettingKey {
    type Err = ();

    fn from_str(word: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|key| key.as_str() == word)
            .ok_or(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Preference {
    pub on: bool,
    pub defaulted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Settings {
    pub start_at_login: Preference,
    pub keep_awake: Preference,
    pub stop_on_network_change: Preference,
    pub resume_after_stop: Preference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoginEntry {
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsView {
    pub settings: Settings,
    pub login_entry: LoginEntry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsChanged {
    pub settings: Settings,
    pub login_entry: LoginEntry,
    pub state_revision: u64,
}
