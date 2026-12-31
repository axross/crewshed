use crewshed_client::error::{ReasonCode, RpcError, code};
use crewshed_client::params::Edit;
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item};

use crate::agent::config::read_edits;
use crate::edit::{
    document::{self, Refusal},
    frame::Frame,
};
use crate::lifecycle_settings::{Setting, write};
use crate::profile::Profile;

pub(in crate::service) fn render(
    bytes: &[u8],
    edits: Vec<Edit>,
    profile: Profile,
) -> Result<Vec<u8>, Box<RpcError>> {
    render_with(bytes, |document| {
        for (index, edit) in edits.into_iter().enumerate() {
            let operation = resolve(document, edit, index)?;
            let changes =
                read_edits(Value::Array(vec![operation]), profile).map_err(|_| invalid(index))?;
            for change in changes {
                document::change(document, &change).map_err(|why| match why {
                    Refusal::Inapplicable(_) => invalid(index),
                    Refusal::FileForm(_) | Refusal::Syntax => file_form(),
                })?;
            }
        }
        Ok(())
    })
}

pub(super) fn render_setting(
    bytes: &[u8],
    setting: Setting,
    value: Option<bool>,
) -> Result<Vec<u8>, Box<RpcError>> {
    render_with(bytes, |document| {
        let current = document
            .get("lifecycle")
            .and_then(|table| table.get(setting.name()))
            .and_then(Item::as_bool);
        if current == value {
            return Ok(());
        }
        for change in write::edits(setting, value) {
            document::change(document, &change).map_err(|_| file_form())?;
        }
        Ok(())
    })
}

fn render_with(
    bytes: &[u8],
    apply: impl FnOnce(&mut DocumentMut) -> Result<(), Box<RpcError>>,
) -> Result<Vec<u8>, Box<RpcError>> {
    let (frame, text) = Frame::split(bytes).ok_or_else(file_form)?;
    let mut document = document::parse(&text).map_err(|_| file_form())?;
    apply(&mut document)?;
    let edited = document.to_string();
    // the serializer ends the last line even when the original file did not.
    let unchanged = text == edited
        || (!text.ends_with('\n') && edited.strip_suffix('\n') == Some(text.as_str()));
    Ok(if unchanged {
        bytes.to_vec()
    } else {
        frame.join(&edited)
    })
}

fn file_form() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::ConfigFileForm,
        "the file is in a form that the editor cannot change",
        "Edit config.toml in a text editor.",
    ))
}

fn edit_error(index: usize, reason: ReasonCode, message: &str) -> Box<RpcError> {
    let mut error = RpcError::of(
        reason,
        message,
        "Read the configuration and check the edit.",
    );
    error.data.place = Some(format!("params.edits[{index}]"));
    Box::new(error)
}

fn invalid(index: usize) -> Box<RpcError> {
    let mut error = edit_error(
        index,
        ReasonCode::InvalidParameter,
        "the edit does not name a unique entry and an editable key of this host",
    );
    error.code = code::INVALID_PARAMS;
    error
}

fn named(
    array: Option<&Item>,
    key: &str,
    name: &str,
    index: usize,
    missing: impl Fn() -> Box<RpcError>,
) -> Result<usize, Box<RpcError>> {
    let array = array.ok_or_else(&missing)?;
    let count = array
        .as_array_of_tables()
        .map(|tables| tables.len())
        .or_else(|| array.as_array().map(|values| values.len()))
        .ok_or_else(|| invalid(index))?;
    let mut found = None;
    for i in 0..count {
        let candidate = array
            .get(i)
            .and_then(|entry| entry.get(key))
            .and_then(Item::as_str)
            .ok_or_else(|| invalid(index))?;
        if candidate == name && found.replace(i).is_some() {
            return Err(invalid(index));
        }
    }
    found.ok_or_else(missing)
}

// resolve names on the document left by earlier edits, including renames and removals.
fn resolve(document: &DocumentMut, edit: Edit, index: usize) -> Result<Value, Box<RpcError>> {
    let pools = document.get("pool");
    let pool_index = |pool: &str| {
        named(pools, "name", pool, index, || {
            edit_error(index, ReasonCode::UnknownPool, "the pool does not exist")
        })
    };
    let path = |key: &str, pool: Option<String>| -> Result<String, Box<RpcError>> {
        if key.contains(['[', ']']) || matches!(key, "pool" | "volumes" | "budget") {
            return Err(invalid(index));
        }
        if let Some(pool) = pool {
            let i = pool_index(&pool)?;
            return Ok(format!("pool[{i}].{key}"));
        }
        if key == "schema_version" {
            return Err(Box::new(RpcError::of(
                ReasonCode::FixedKey,
                "schema_version is fixed",
                "Use the supported schema version.",
            )));
        }
        if key == "lifecycle" || key.starts_with("lifecycle.") {
            return Err(Box::new(RpcError::of(
                ReasonCode::UseSettings,
                "lifecycle settings are separate from configuration edits",
                "Use the settings commands for core preferences. For GUI preferences, edit the full file and reload it.",
            )));
        }
        Ok(key.to_string())
    };
    Ok(match edit {
        Edit::Set { key, value, pool } => {
            json!({"op":"set","path":path(&key, pool)?,"value":value})
        }
        Edit::Unset { key, pool } => {
            json!({"op":"remove","path":path(&key, pool)?})
        }
        Edit::AddPool { values } => json!({"op":"add_entry","array":"pool","values":values}),
        Edit::RemovePool { pool } => {
            let i = pool_index(&pool)?;
            json!({"op":"remove_entry","path":format!("pool[{i}]")})
        }
        Edit::AddVolume { pool, values } => {
            let i = pool_index(&pool)?;
            json!({"op":"add_entry","array":format!("pool[{i}].volumes"),"values":values})
        }
        Edit::RemoveVolume { pool, suffix } => {
            let i = pool_index(&pool)?;
            let volumes = pools
                .and_then(|array| array.get(i))
                .and_then(|pool| pool.get("volumes"));
            let j = named(volumes, "suffix", &suffix, index, || {
                edit_error(
                    index,
                    ReasonCode::UnknownVolume,
                    "the volume does not exist",
                )
            })?;
            json!({"op":"remove_entry","path":format!("pool[{i}].volumes[{j}]")})
        }
    })
}
