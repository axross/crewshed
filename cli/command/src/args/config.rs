use std::collections::BTreeSet;
use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use crewshed_client::params::{Edit, check_edits};
use serde_json::{Map, Value};

use super::{loss, value, waiting};

#[derive(Clone, PartialEq, Eq)]
pub enum ConfigSource {
    File(PathBuf),
    Reload,
    Edits(Vec<Edit>),
}

impl std::fmt::Debug for ConfigSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigSource").finish_non_exhaustive()
    }
}

pub(super) fn command() -> Command {
    let file = || {
        Arg::new("file")
            .value_parser(value_parser!(PathBuf))
            .help("A TOML file or - for standard input")
    };
    let revision = || {
        value(
            "revision",
            "REVISION",
            "Requires this revision of config.toml",
        )
    };
    let write = |name| Command::new(name).args(loss()).args(waiting());
    let edit = |name| write(name).arg(revision());
    let assignments = || {
        Arg::new("assignments")
            .value_name("KEY=VALUE")
            .required(true)
            .num_args(1..)
            .help("Use commas for labels and true or false for flags")
    };
    let target = || value("pool", "NAME", "Changes this pool instead of host settings");
    let pool = || Arg::new("pool").required(true);
    let suffix = || Arg::new("suffix").required(true);
    Command::new("config")
        .about("Inspects or changes the host configuration")
        .subcommand_required(true)
        .subcommand(Command::new("show").about("Shows config.toml and its revision"))
        .subcommand(
            Command::new("check")
                .about("Checks config.toml or a replacement without saving it")
                .arg(file()),
        )
        .subcommand(
            write("create")
                .about("Creates config.toml only if it is absent")
                .arg(file().required(true)),
        )
        .subcommand(
            write("apply")
                .about("Replaces config.toml and applies it to running pools")
                .arg(file().required(true))
                .arg(revision().required(true)),
        )
        .subcommand(
            edit("reload")
                .about("Applies the hand-edited config.toml at the given or current revision"),
        )
        .subcommand(
            edit("set")
                .about("Sets host or pool keys together in one change")
                .arg(assignments())
                .arg(
                    value("unset", "KEY", "Removes a key in the same change")
                        .action(ArgAction::Append),
                )
                .arg(target()),
        )
        .subcommand(
            edit("unset")
                .about("Removes host or pool keys together in one change")
                .arg(
                    Arg::new("keys")
                        .value_name("KEY")
                        .required(true)
                        .num_args(1..),
                )
                .arg(target()),
        )
        .subcommand(
            edit("add-pool")
                .about("Adds a named runner pool")
                .arg(Arg::new("name").required(true))
                .arg(assignments()),
        )
        .subcommand(
            edit("remove-pool")
                .about("Removes a pool by name")
                .arg(pool()),
        )
        .subcommand(
            edit("add-volume")
                .about("Adds a volume to a pool")
                .arg(pool())
                .arg(suffix())
                .arg(Arg::new("mount-path").required(true)),
        )
        .subcommand(
            edit("remove-volume")
                .about("Removes a volume from a pool by suffix")
                .arg(pool())
                .arg(suffix()),
        )
}

fn assignment(text: &str) -> Option<(&str, Value)> {
    let (key, raw) = text.split_once('=')?;
    let value = match key {
        "labels" if raw.is_empty() => Value::Array(Vec::new()),
        "labels" => Value::Array(raw.split(',').map(Value::from).collect()),
        "diagnostics" | "diagnostic_raw_records" => Value::Bool(raw.parse().ok()?),
        "cpus" | "budget.cpus" => Value::Number(raw.parse().ok()?),
        "runners" | "memory_gb" | "disk_gb" | "budget.memory_gb" | "budget.disk_gb" => {
            Value::from(raw.parse::<i64>().ok()?)
        }
        _ => Value::from(raw),
    };
    Some((key, value))
}

pub(super) fn source(name: &str, args: &ArgMatches) -> Option<ConfigSource> {
    let text = |id| args.get_one::<String>(id).cloned();
    let edits = match name {
        "create" | "apply" => {
            return Some(ConfigSource::File(args.get_one::<PathBuf>("file")?.clone()));
        }
        "reload" => return Some(ConfigSource::Reload),
        "set" | "unset" => {
            let pool = text("pool");
            // check the name alone before copying it into every edit of an unchecked batch.
            if let Some(name) = &pool {
                check_edits(&[Edit::RemovePool { pool: name.clone() }]).ok()?;
            }
            let mut seen = BTreeSet::new();
            let mut edits = Vec::new();
            let mut rename = None;
            if name == "set" {
                for text in args.get_many::<String>("assignments")? {
                    let (key, value) = assignment(text)?;
                    if !seen.insert(key) {
                        return None;
                    }
                    let edit = Edit::Set {
                        key: key.into(),
                        value,
                        pool: pool.clone(),
                    };
                    if key == "name" {
                        rename = Some(edit);
                    } else {
                        edits.push(edit);
                    }
                }
            }
            let remove = if name == "set" { "unset" } else { "keys" };
            for key in args.get_many::<String>(remove).into_iter().flatten() {
                if !seen.insert(key.as_str()) {
                    return None;
                }
                edits.push(Edit::Unset {
                    key: key.clone(),
                    pool: pool.clone(),
                });
            }
            // the core looks up the original pool name again for each edit.
            edits.extend(rename);
            edits
        }
        "add-pool" => {
            let mut values = Map::new();
            values.insert("name".into(), Value::String(text("name")?));
            for text in args.get_many::<String>("assignments")? {
                let (key, value) = assignment(text)?;
                if values.insert(key.into(), value).is_some() {
                    return None;
                }
            }
            vec![Edit::AddPool { values }]
        }
        "remove-pool" => vec![Edit::RemovePool {
            pool: text("pool")?,
        }],
        "add-volume" => {
            let mut values = Map::new();
            values.insert("suffix".into(), Value::String(text("suffix")?));
            values.insert("mount_path".into(), Value::String(text("mount-path")?));
            vec![Edit::AddVolume {
                pool: text("pool")?,
                values,
            }]
        }
        "remove-volume" => vec![Edit::RemoveVolume {
            pool: text("pool")?,
            suffix: text("suffix")?,
        }],
        _ => return None,
    };
    check_edits(&edits).ok()?;
    Some(ConfigSource::Edits(edits))
}
