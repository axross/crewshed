//! every method, topic and error of this version with JSON Schema (draft 2020-12)
//! generated from the types: the result of `core.describe`, and what `describe`
//! prints.

use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Category, ErrorData, Reason, ReasonCode, Retry};
use crate::event::Update;
use crate::logs::{LogList, LogPath, LogRead, LogUpdate};
use crate::params::{
    CancelParams, ConfigApplyParams, ConfigCheckParams, ConfigEditParams, ConfigReloadParams,
    HelloParams, NoParams, OperationParams, Params, RemoveTokenParams, SetTokenParams,
    SettingsParams, StartParams, StateWaitParams, StopParams, SubscribeParams, UnsubscribeParams,
    VerifyTokensParams,
};
use crate::params::{CollectParams, LogParams};
use crate::result::{
    ConfigApplied, ConfigCheck, ConfigRead, CoreStarted, CoreStatus, CoreVersions, Empty, Hello,
    OneOperation, Operations, OrPreview, StopWithoutAnswer, Subscribed, TokenChanged,
    TokenVerification, Tokens,
};
use crate::result::{DiagnosticList, DiagnosticPaths, HostCheck, ImageList};
use crate::settings::{SettingsChanged, SettingsView};
use crate::state::State;

/// the document that the command line prints, including the results that
/// have no method, and the error it writes to standard error.
#[derive(Serialize, JsonSchema)]
pub struct CommandLine {
    #[serde(flatten)]
    pub protocol: Description,
    pub commands: std::collections::BTreeMap<String, Value>,
    pub error: Value,
}

#[derive(Serialize, JsonSchema)]
pub struct CommandError<'a> {
    #[serde(flatten)]
    pub data: &'a ErrorData,
    pub message: &'a str,
}

#[derive(JsonSchema, Serialize)]
#[serde(untagged)]
pub enum StopResult<T> {
    Answer(Box<T>),
    NoAnswer(StopWithoutAnswer),
}

#[must_use]
pub fn command_line() -> CommandLine {
    let commands = [
        ("core start", written::<OrPreview<CoreStarted>>()),
        (
            "core stop",
            written::<StopResult<OrPreview<OneOperation>>>(),
        ),
        ("core version", written::<CoreVersions>()),
        ("core status", written::<CoreStatus>()),
        ("runners start", written::<OneOperation>()),
        (
            "runners stop",
            written::<StopResult<OrPreview<OneOperation>>>(),
        ),
        ("runners restart", written::<OrPreview<OneOperation>>()),
        ("runners status", written::<State>()),
        ("runners status --follow", written::<Update>()),
        ("operations list", written::<Operations>()),
        ("operations show", written::<OneOperation>()),
        ("operations follow", written::<StopResult<OneOperation>>()),
        ("operations cancel", written::<OrPreview<OneOperation>>()),
        ("config show", written::<ConfigRead>()),
        ("config check", written::<ConfigCheck>()),
        ("config create", written::<OrPreview<ConfigApplied>>()),
        ("config set", written::<OrPreview<ConfigApplied>>()),
        ("config unset", written::<OrPreview<ConfigApplied>>()),
        ("config add-pool", written::<OrPreview<ConfigApplied>>()),
        ("config remove-pool", written::<OrPreview<ConfigApplied>>()),
        ("config add-volume", written::<OrPreview<ConfigApplied>>()),
        (
            "config remove-volume",
            written::<OrPreview<ConfigApplied>>(),
        ),
        ("config apply", written::<OrPreview<ConfigApplied>>()),
        ("config reload", written::<OrPreview<ConfigApplied>>()),
        ("images list", written::<ImageList>()),
        ("host check", written::<HostCheck>()),
        ("tokens list", written::<Tokens>()),
        ("tokens set", written::<TokenChanged>()),
        ("tokens remove", written::<OrPreview<TokenChanged>>()),
        ("tokens verify", written::<TokenVerification>()),
        ("settings list", written::<SettingsView>()),
        ("settings set", written::<OrPreview<SettingsChanged>>()),
        ("settings unset", written::<OrPreview<SettingsChanged>>()),
        ("logs path", written::<LogPath>()),
        ("logs list", written::<LogList>()),
        ("diagnostics path", written::<DiagnosticPaths>()),
        ("diagnostics list", written::<DiagnosticList>()),
        ("diagnostics collect", written::<OrPreview<OneOperation>>()),
        ("logs show", written::<LogRead>()),
        ("logs show --follow", written::<LogUpdate>()),
        ("describe", written::<CommandLine>()),
    ]
    .into_iter()
    .map(|(name, schema)| (name.to_string(), schema))
    .collect();
    CommandLine {
        protocol: describe(),
        commands,
        error: written::<CommandError<'_>>(),
    }
}

/// the methods of this version, in the order [`describe`] lists them.
pub const METHODS: [&str; 33] = [
    "core.hello",
    "core.ping",
    "core.status",
    "core.describe",
    "core.stop",
    "state.get",
    "state.wait",
    "events.subscribe",
    "events.unsubscribe",
    "operations.list",
    "operations.get",
    "operations.wait",
    "operations.cancel",
    "runners.start",
    "runners.stop",
    "runners.restart",
    "config.read",
    "config.check",
    "config.edit",
    "config.apply",
    "config.reload",
    "tokens.list",
    "tokens.set",
    "tokens.remove",
    "tokens.verify",
    "settings.get",
    "settings.set",
    "logs.list",
    "logs.read",
    "diagnostics.list",
    "diagnostics.collect",
    "images.list",
    "host.check",
];

/// the result of `core.describe`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Description {
    pub methods: Vec<Method>,
    pub topics: Vec<TopicDescription>,
    pub errors: Errors,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Method {
    pub name: String,
    /// the JSON Schema of the parameters.
    pub params: Value,
    /// the JSON Schema of the result.
    pub result: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TopicDescription {
    pub name: String,
    /// the JSON Schema of the params of the topic's `events.update`.
    pub update: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Errors {
    /// the JSON Schema of the data that every error carries.
    pub data: Value,
    pub reasons: Vec<ReasonDescription>,
}

/// one reason code, with the category and retry it always has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReasonDescription {
    pub reason: Reason,
    pub category: Category,
    pub retry: Retry,
}

/// what this version's messages are.
#[must_use]
pub fn describe() -> Description {
    Description {
        methods: vec![
            method::<HelloParams, Hello>("core.hello"),
            method::<NoParams, Empty>("core.ping"),
            method::<NoParams, CoreStatus>("core.status"),
            method::<NoParams, Description>("core.describe"),
            method::<StopParams, OrPreview<OneOperation>>("core.stop"),
            method::<NoParams, State>("state.get"),
            method::<StateWaitParams, State>("state.wait"),
            method::<SubscribeParams, Subscribed>("events.subscribe"),
            method::<UnsubscribeParams, Empty>("events.unsubscribe"),
            method::<NoParams, Operations>("operations.list"),
            method::<OperationParams, OneOperation>("operations.get"),
            method::<OperationParams, OneOperation>("operations.wait"),
            method::<CancelParams, OrPreview<OneOperation>>("operations.cancel"),
            method::<StartParams, OneOperation>("runners.start"),
            method::<StopParams, OrPreview<OneOperation>>("runners.stop"),
            method::<StopParams, OrPreview<OneOperation>>("runners.restart"),
            method::<NoParams, ConfigRead>("config.read"),
            method::<ConfigCheckParams, ConfigCheck>("config.check"),
            method::<ConfigEditParams, OrPreview<ConfigApplied>>("config.edit"),
            method::<ConfigApplyParams, OrPreview<ConfigApplied>>("config.apply"),
            method::<ConfigReloadParams, OrPreview<ConfigApplied>>("config.reload"),
            method::<NoParams, Tokens>("tokens.list"),
            method::<SetTokenParams, TokenChanged>("tokens.set"),
            method::<RemoveTokenParams, OrPreview<TokenChanged>>("tokens.remove"),
            method::<VerifyTokensParams, TokenVerification>("tokens.verify"),
            method::<NoParams, SettingsView>("settings.get"),
            method::<SettingsParams, OrPreview<SettingsChanged>>("settings.set"),
            method::<NoParams, LogList>("logs.list"),
            method::<LogParams, LogRead>("logs.read"),
            method::<NoParams, DiagnosticList>("diagnostics.list"),
            method::<CollectParams, OrPreview<OneOperation>>("diagnostics.collect"),
            method::<NoParams, ImageList>("images.list"),
            method::<NoParams, HostCheck>("host.check"),
        ],
        topics: vec![
            TopicDescription {
                name: "state".to_string(),
                update: written::<Update>(),
            },
            TopicDescription {
                name: "logs".to_string(),
                update: written::<LogUpdate>(),
            },
        ],
        errors: Errors {
            data: written::<ErrorData>(),
            reasons: ReasonCode::ALL
                .iter()
                .map(|&code| ReasonDescription {
                    reason: code.into(),
                    category: code.category(),
                    retry: code.retry(),
                })
                .collect(),
        },
    }
}

fn method<P: Params, R: JsonSchema>(name: &str) -> Method {
    Method {
        name: name.to_string(),
        params: read::<P>(),
        result: written::<R>(),
    }
}

/// the schema of what the core reads, where no object takes a name it does not list.
fn read<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .for_deserialize()
        .with_transform(RecursiveTransform(close))
        .with_transform(RecursiveTransform(bound))
        .with_transform(RecursiveTransform(limit))
        .into_generator()
        .into_root_schema_for::<T>()
        .into()
}

/// the schema of what the core writes, which can gain fields within the version.
fn written<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .for_serialize()
        .with_transform(RecursiveTransform(unlimit))
        .into_generator()
        .into_root_schema_for::<T>()
        .into()
}

/// closes an object, unless its schema says what other names hold, as a map's does.
fn close(schema: &mut Schema) {
    if schema.get("type").and_then(Value::as_str) == Some("object")
        && schema.get("additionalProperties").is_none()
    {
        schema.insert("additionalProperties".to_string(), Value::Bool(false));
    }
}

/// an integer is at most what its type holds, which `format` names and no other
/// keyword says.
fn bound(schema: &mut Schema) {
    let most = match schema.get("format").and_then(Value::as_str) {
        Some("uint32") => u64::from(u32::MAX),
        Some("uint64") => u64::MAX,
        _ => return,
    };
    schema.insert("maximum".to_string(), Value::from(most));
}

/// states the text limit that a field declares, which holds for what the core reads.
fn limit(schema: &mut Schema) {
    if let Some(Value::Object(keywords)) = schema.remove("x-limit") {
        for (keyword, rule) in keywords {
            schema.insert(keyword, rule);
        }
    }
}

/// states no text limit, so that a client that checks what the core writes still
/// takes it from a core whose limits were raised.
fn unlimit(schema: &mut Schema) {
    schema.remove("x-limit");
}
