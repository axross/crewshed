//! the configuration forms use an internal tag and an untagged union. serde buffers
//! both, so check their names before it can discard an unknown one.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{ParamError, Params, check_accept, check_request_key, is_default, within};
use crate::error::ReasonCode;
use crate::limits::{self, Limit};
use crate::loss::Accept;

const MIN_EDITS: usize = 1;
const MAX_EDITS: usize = 100;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(extend("oneOf" = [
    {"required":["create"],"properties":{"create":{"const":true},"revision":{"type":"null"}}},
    {"required":["revision"],"properties":{"revision":{"type":"string"},"create":{"const":false}}}
]))]
pub struct ConfigApplyParams {
    #[schemars(description = "At most 1,048,576 UTF-8 bytes.", extend("x-limit" = limits::CONFIG_TEXT.keywords()))]
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REVISION.keywords()))]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub create: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub preview: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accept: Accept,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REQUEST_KEY.keywords()))]
    pub request_key: Option<String>,
}

impl std::fmt::Debug for ConfigApplyParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigApplyParams").finish_non_exhaustive()
    }
}

impl Params for ConfigApplyParams {
    fn check(&self) -> Result<(), ParamError> {
        check_file(&self.file)?;
        match (self.create, &self.revision) {
            (true, None) => (),
            (false, Some(revision)) => check_revision(revision)?,
            _ => return Err(ParamError::invalid("params.revision")),
        }
        check_accept(&self.accept)?;
        check_request_key(self.request_key.as_ref())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigEditParams {
    #[schemars(extend("x-limit" = limits::REVISION.keywords()))]
    pub revision: String,
    #[schemars(extend("minItems" = MIN_EDITS), extend("maxItems" = MAX_EDITS))]
    pub edits: Vec<Edit>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub preview: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accept: Accept,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REQUEST_KEY.keywords()))]
    pub request_key: Option<String>,
}

impl std::fmt::Debug for ConfigEditParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigEditParams").finish_non_exhaustive()
    }
}

impl Params for ConfigEditParams {
    fn check_names(params: &Value) -> Result<(), ParamError> {
        check_edit_names(params)
    }

    fn check(&self) -> Result<(), ParamError> {
        check_revision(&self.revision)?;
        check_edits(&self.edits)?;
        check_accept(&self.accept)?;
        check_request_key(self.request_key.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigReloadParams {
    #[schemars(extend("x-limit" = limits::REVISION.keywords()))]
    pub revision: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub preview: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accept: Accept,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REQUEST_KEY.keywords()))]
    pub request_key: Option<String>,
}

impl Params for ConfigReloadParams {
    fn check(&self) -> Result<(), ParamError> {
        check_revision(&self.revision)?;
        check_accept(&self.accept)?;
        check_request_key(self.request_key.as_ref())
    }
}

fn check_revision(revision: &str) -> Result<(), ParamError> {
    within(limits::REVISION, revision, || "params.revision".into())
}

fn check_file(file: &str) -> Result<(), ParamError> {
    if file.len() > limits::CONFIG_BYTES {
        return Err(ParamError::invalid("params.file"));
    }
    Ok(())
}

fn check_count(count: usize) -> Result<(), ParamError> {
    if (MIN_EDITS..=MAX_EDITS).contains(&count) {
        Ok(())
    } else {
        Err(ParamError::invalid("params.edits"))
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum ConfigCheckParams {
    Disk {},
    File { file: String },
    Edits { revision: String, edits: Vec<Edit> },
}

impl std::fmt::Debug for ConfigCheckParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigCheckParams").finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("allOf" = set_limits()))]
pub enum Edit {
    Set {
        #[schemars(extend("x-limit" = limits::CONFIG_KEY.keywords()))]
        key: String,
        #[schemars(schema_with = "edit_value")]
        value: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-limit" = limits::POOL.keywords()))]
        pool: Option<String>,
    },
    Unset {
        #[schemars(extend("x-limit" = limits::CONFIG_KEY.keywords()))]
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("x-limit" = limits::POOL.keywords()))]
        pool: Option<String>,
    },
    AddPool {
        #[schemars(schema_with = "pool_values")]
        values: Map<String, Value>,
    },
    RemovePool {
        #[schemars(extend("x-limit" = limits::POOL.keywords()))]
        pool: String,
    },
    AddVolume {
        #[schemars(extend("x-limit" = limits::POOL.keywords()))]
        pool: String,
        #[schemars(schema_with = "volume_values")]
        values: Map<String, Value>,
    },
    RemoveVolume {
        #[schemars(extend("x-limit" = limits::POOL.keywords()))]
        pool: String,
        #[schemars(extend("x-limit" = limits::CONFIG_TEXT.keywords()))]
        suffix: String,
    },
}

impl JsonSchema for ConfigCheckParams {
    fn schema_name() -> Cow<'static, str> {
        "ConfigCheckParams".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "file": {
                    "type": "string", "x-limit": limits::CONFIG_TEXT.keywords(),
                    "description": "At most 1,048,576 UTF-8 bytes."
                },
                "revision": text(limits::REVISION),
                "edits": {
                    "type":"array", "items": generator.subschema_for::<Edit>(),
                    "minItems":MIN_EDITS, "maxItems":MAX_EDITS
                }
            },
            "oneOf": [
                {"properties": {"file":false,"revision":false,"edits":false}},
                {"required":["file"],"properties":{"revision":false,"edits":false}},
                {"required":["revision","edits"],"properties":{"file":false}}
            ]
        })
    }
}

const POOL_FIELDS: &[&str] = &[
    "name",
    "repository",
    "organization",
    "runner_group",
    "runners",
    "scale_set",
    "labels",
    "os",
    "cpus",
    "memory_gb",
    "disk_gb",
    "diagnostics",
    "diagnostic_directory",
    "diagnostic_raw_records",
];
const VOLUME_FIELDS: &[&str] = &["suffix", "mount_path"];

fn limit(key: &str) -> Limit {
    match key {
        "name" => limits::POOL,
        "repository" => limits::REPOSITORY,
        "organization" => limits::ORGANIZATION,
        "scale_set" => limits::SCALE_SET,
        _ => limits::CONFIG_TEXT,
    }
}

fn text(limit: Limit) -> Value {
    json!({"type":"string", "x-limit":limit.keywords()})
}

fn labels() -> Value {
    json!({"type":"array","items":text(limits::CONFIG_TEXT)})
}

fn edit_value(_: &mut SchemaGenerator) -> Schema {
    json_schema!({"anyOf":[text(limits::CONFIG_TEXT),labels(),{"type":["boolean","number"]}]})
}

fn field_schema(key: &str) -> Value {
    match key {
        "labels" => labels(),
        "runners" | "cpus" | "memory_gb" | "disk_gb" => json!({"type":"number"}),
        "diagnostics" | "diagnostic_raw_records" => json!({"type":"boolean"}),
        _ => text(limit(key)),
    }
}

fn set_limits() -> Vec<Value> {
    POOL_FIELDS
        .iter()
        .chain(VOLUME_FIELDS)
        .map(|key| {
            json!({
                "if":{"required":["key","value"],"properties":{"key":{"const":key}}},
                "then":{"properties":{"value":field_schema(key)}}
            })
        })
        .collect()
}

fn properties(keys: &[&str]) -> Map<String, Value> {
    keys.iter()
        .map(|key| (key.to_string(), field_schema(key)))
        .collect()
}

fn pool_values(_: &mut SchemaGenerator) -> Schema {
    json_schema!({"type":"object","properties":properties(POOL_FIELDS)})
}

fn volume_values(_: &mut SchemaGenerator) -> Schema {
    json_schema!({"type":"object","properties":properties(VOLUME_FIELDS),"required":VOLUME_FIELDS})
}

fn known_names(value: &Value, fields: &[&str], place: &str) -> Result<(), ParamError> {
    let object = value
        .as_object()
        .ok_or_else(|| ParamError::invalid(place))?;
    if object.keys().any(|key| !fields.contains(&key.as_str())) {
        return Err(ParamError {
            reason: ReasonCode::UnknownParameter,
            place: place.into(),
        });
    }
    Ok(())
}

fn edit_names(edit: &Value, place: &str) -> Result<(), ParamError> {
    let op = edit
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| ParamError::invalid(&format!("{place}.op")))?;
    let fields: &[&str] = match op {
        "set" => &["op", "pool", "key", "value"],
        "unset" => &["op", "pool", "key"],
        "add_pool" => &["op", "values"],
        "remove_pool" => &["op", "pool"],
        "add_volume" => &["op", "pool", "values"],
        "remove_volume" => &["op", "pool", "suffix"],
        _ => {
            return Err(ParamError {
                reason: ReasonCode::UnknownWord,
                place: format!("{place}.op"),
            });
        }
    };
    known_names(edit, fields, place)?;
    if let Some(values) = edit.get("values") {
        let keys = if op == "add_pool" {
            POOL_FIELDS
        } else {
            VOLUME_FIELDS
        };
        known_names(values, keys, &format!("{place}.values"))?;
    }
    Ok(())
}

fn check_edit_names(params: &Value) -> Result<(), ParamError> {
    if let Some(edits) = params.get("edits").and_then(Value::as_array) {
        for (index, edit) in edits.iter().enumerate() {
            edit_names(edit, &format!("params.edits[{index}]"))?;
        }
    }
    Ok(())
}

/// checks a batch before the client needs the file revision from the core.
///
/// # Errors
///
/// a batch outside the size limit or an edit with invalid parameters.
pub fn check_edits(edits: &[Edit]) -> Result<(), ParamError> {
    check_count(edits.len())?;
    for (index, edit) in edits.iter().enumerate() {
        edit.check(&format!("params.edits[{index}]"))?;
    }
    Ok(())
}

impl Params for ConfigCheckParams {
    fn check_names(params: &Value) -> Result<(), ParamError> {
        known_names(params, &["file", "revision", "edits"], "params")?;
        check_edit_names(params)?;
        if let Some(edits) = params.get("edits").and_then(Value::as_array) {
            check_count(edits.len())?;
        }
        Ok(())
    }

    fn check(&self) -> Result<(), ParamError> {
        match self {
            Self::Disk {} => Ok(()),
            Self::File { file } => check_file(file),
            Self::Edits { revision, edits } => {
                check_revision(revision)?;
                check_edits(edits)
            }
        }
    }
}

impl Edit {
    fn check(&self, place: &str) -> Result<(), ParamError> {
        let check_pool = |name: &str| within(limits::POOL, name, || format!("{place}.pool"));
        match self {
            Self::Set { key, pool, .. } | Self::Unset { key, pool } => {
                if let Some(pool) = pool {
                    check_pool(pool)?;
                }
                within(limits::CONFIG_KEY, key, || format!("{place}.key"))?;
                if let Self::Set { value, .. } = self {
                    check_value(key, value, &format!("{place}.value"))?;
                }
            }
            Self::AddPool { values } | Self::AddVolume { values, .. } => {
                if let Self::AddVolume { pool, .. } = self {
                    check_pool(pool)?;
                    if !VOLUME_FIELDS.iter().all(|key| values.contains_key(*key)) {
                        return Err(ParamError::invalid(&format!("{place}.values")));
                    }
                }
                let fields = if matches!(self, Self::AddPool { .. }) {
                    POOL_FIELDS
                } else {
                    VOLUME_FIELDS
                };
                for (key, value) in values {
                    if !fields.contains(&key.as_str()) {
                        return Err(ParamError {
                            reason: ReasonCode::UnknownParameter,
                            place: format!("{place}.values"),
                        });
                    }
                    check_value(key, value, &format!("{place}.values.{key}"))?;
                }
            }
            Self::RemovePool { pool } => check_pool(pool)?,
            Self::RemoveVolume { pool, suffix } => {
                check_pool(pool)?;
                within(limits::CONFIG_TEXT, suffix, || format!("{place}.suffix"))?;
            }
        }
        Ok(())
    }
}

fn check_value(key: &str, value: &Value, place: &str) -> Result<(), ParamError> {
    let generic = !POOL_FIELDS.contains(&key) && !VOLUME_FIELDS.contains(&key);
    let right_type = match key {
        "labels" => value.is_array(),
        "runners" | "cpus" | "memory_gb" | "disk_gb" => value.is_number(),
        "diagnostics" | "diagnostic_raw_records" => value.is_boolean(),
        _ => generic || value.is_string(),
    };
    if !right_type {
        return Err(ParamError::invalid(place));
    }
    match value {
        Value::String(s) => within(limit(key), s, || place.into()),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                if !item.as_str().is_some_and(|s| limits::CONFIG_TEXT.takes(s)) {
                    return Err(ParamError::invalid(&format!("{place}[{index}]")));
                }
            }
            Ok(())
        }
        Value::Bool(_) | Value::Number(_) => Ok(()),
        _ => Err(ParamError::invalid(place)),
    }
}
