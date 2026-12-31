use crewshed_client::error::{ReasonCode, RpcError, code};
use crewshed_client::params::Edit;
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item};

use crate::agent::config::read_edits;
use crate::edit::{
    document::{self, Refusal},
    frame::Frame,
};
use crate::profile::Profile;

pub(in crate::service) fn render(
    bytes: &[u8],
    edits: Vec<Edit>,
    profile: Profile,
) -> Result<Vec<u8>, Box<RpcError>> {
    let (frame, text) = Frame::split(bytes).ok_or_else(file_form)?;
    let mut document = document::parse(&text).map_err(|_| file_form())?;
    for (index, edit) in edits.into_iter().enumerate() {
        let invalid = || {
            let mut error = RpcError::of(
                ReasonCode::InvalidParameter,
                "the edit does not name a unique entry and an editable key of this host",
                "Read the configuration and check the edit.",
            );
            error.code = code::INVALID_PARAMS;
            error.data.place = Some(format!("params.edits[{index}]"));
            Box::new(error)
        };
        let operation = resolve(&document, edit)?.ok_or_else(invalid)?;
        let changes = read_edits(Value::Array(vec![operation]), profile).map_err(|_| invalid())?;
        for change in changes {
            document::change(&mut document, &change).map_err(|why| match why {
                Refusal::Inapplicable(_) => invalid(),
                Refusal::FileForm(_) | Refusal::Syntax => file_form(),
            })?;
        }
    }
    let edited = document.to_string();
    Ok(if text == edited {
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

fn named(array: Option<&Item>, key: &str, name: &str) -> Option<usize> {
    let array = array?;
    let count = array
        .as_array_of_tables()
        .map(|tables| tables.len())
        .or_else(|| array.as_array().map(|values| values.len()))?;
    let mut matches = (0..count).filter(|&i| {
        array
            .get(i)
            .and_then(|entry| entry.get(key))
            .and_then(Item::as_str)
            == Some(name)
    });
    let found = matches.next()?;
    matches.next().is_none().then_some(found)
}

// resolve names on the document left by earlier edits, including renames and removals.
fn resolve(document: &DocumentMut, edit: Edit) -> Result<Option<Value>, Box<RpcError>> {
    let pools = document.get("pool");
    let pool_index = |pool: &str| named(pools, "name", pool);
    let path = |key: &str, pool: Option<String>| -> Result<Option<String>, Box<RpcError>> {
        if key.contains(['[', ']']) || matches!(key, "pool" | "volumes" | "budget") {
            return Ok(None);
        }
        if let Some(pool) = pool {
            return Ok(pool_index(&pool).map(|index| format!("pool[{index}].{key}")));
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
                "Check a complete file to include lifecycle settings.",
            )));
        }
        Ok(Some(key.to_string()))
    };
    Ok(match edit {
        Edit::Set { key, value, pool } => {
            path(&key, pool)?.map(|path| json!({"op":"set","path":path,"value":value}))
        }
        Edit::Unset { key, pool } => {
            path(&key, pool)?.map(|path| json!({"op":"remove","path":path}))
        }
        Edit::AddPool { values } => Some(json!({"op":"add_entry","array":"pool","values":values})),
        Edit::RemovePool { pool } => {
            pool_index(&pool).map(|i| json!({"op":"remove_entry","path":format!("pool[{i}]")}))
        }
        Edit::AddVolume { pool, values } => pool_index(&pool).map(
            |i| json!({"op":"add_entry","array":format!("pool[{i}].volumes"),"values":values}),
        ),
        Edit::RemoveVolume { pool, suffix } => pool_index(&pool).and_then(|i| {
            let volumes = pools?.get(i)?.get("volumes");
            let j = named(volumes, "suffix", &suffix)?;
            Some(json!({"op":"remove_entry","path":format!("pool[{i}].volumes[{j}]")}))
        }),
    })
}
