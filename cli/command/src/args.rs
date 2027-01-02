//! the command line's arguments. a command or an option that a later version adds is
//! `unsupported`, and one that none plans is a usage error. no error repeats an
//! argument, since any of them could be a token.

use std::ffi::OsString;
use std::num::NonZeroU64;
use std::path::PathBuf;

use clap::error::ErrorKind;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::loss::Accept;
use crewshed_client::params::{
    MAX_REQUEST_KEY_CHARS, OperationParams, Params, SettingsParams, StopMode, StopParams,
    VerifyTokensParams,
};
use crewshed_client::token::Owner;

mod config;

pub use config::ConfigSource;

/// the commands of the contract that are wholly unbuilt, each with its verbs.
// TODO(#376): each command and verb leaves these two lists as the epic's issue for it
// builds it.
const LATER: &[(&str, &[&str])] = &[
    ("github", &["status"]),
    ("update", &["check", "install"]),
    ("licenses", &[]),
];

/// the unbuilt verbs of `images`.
const LATER_IMAGE_VERBS: &[&str] = &["build", "cancel"];

/// one command that this version runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    Start {
        preview: bool,
    },
    Stop(Stop),
    Status,
    Version,
    StartRunners {
        request_key: Option<String>,
        no_wait: bool,
    },
    StopRunners(Stop),
    Restart(Stop),
    Cancel(crewshed_client::params::CancelParams),
    RunnerStatus {
        follow: bool,
    },
    ListOperations,
    Operation {
        params: OperationParams,
        follow: bool,
    },
    ShowConfig,
    LogPath,
    ListLogs,
    DiagnosticPath,
    ListDiagnostics,
    CollectDiagnostics {
        params: crewshed_client::params::CollectParams,
        no_wait: bool,
    },
    ListImages,
    CheckHost,
    ShowLog {
        params: crewshed_client::params::LogParams,
        follow: bool,
    },
    CheckConfig(Option<PathBuf>),
    WriteConfig(ConfigWrite),
    ListSettings,
    ChangeSetting(SettingsParams),
    ListTokens,
    VerifyTokens(VerifyTokensParams),
    SetToken(Owner),
    RemoveToken(crewshed_client::params::RemoveTokenParams),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigWrite {
    pub source: ConfigSource,
    pub revision: Option<String>,
    pub preview: bool,
    pub accept: Accept,
    pub no_wait: bool,
    pub request_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub mode: StopMode,
    pub wait_limit_seconds: Option<NonZeroU64>,
    pub preview: bool,
    pub accept: Accept,
    pub no_wait: bool,
    pub request_key: Option<String>,
}

/// a command with what every command takes.
#[derive(Debug)]
pub struct Invocation {
    pub verb: Verb,
    #[cfg(debug_assertions)]
    pub test: crate::core::Test,
}

pub enum Parsed {
    Describe,
    Command(Box<Invocation>),
    Help(String),
    Refused(Box<RpcError>),
}

fn flag(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .action(ArgAction::SetTrue)
        .help(help)
}

fn value(name: &'static str, what: &'static str, help: &'static str) -> Arg {
    Arg::new(name).long(name).value_name(what).help(help)
}

/// the options of a command that could lose something.
fn loss() -> [Arg; 3] {
    [
        flag("preview", "Shows what would be lost and changes nothing"),
        flag("yes", "Accepts any loss"),
        value(
            "max-failed-jobs",
            "NUMBER",
            "Limits how many jobs --yes accepts to fail",
        )
        .value_parser(value_parser!(u32)),
    ]
}

/// the options of a command that waits.
fn waiting() -> [Arg; 2] {
    [
        flag("no-wait", "Prints the operation instead of waiting for it"),
        value(
            "request-key",
            "KEY",
            "Makes a repeat of the request run once",
        ),
    ]
}

/// a number of seconds, minutes or hours, such as `30m`.
fn duration(text: &str) -> Result<NonZeroU64, &'static str> {
    const WRONG: &str = "not a number with s, m or h";
    let unit = match text.chars().next_back() {
        Some('s') => 1,
        Some('m') => 60,
        Some('h') => 3600,
        _ => return Err(WRONG),
    };
    let number = text.get(..text.len() - 1).ok_or(WRONG)?;
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WRONG);
    }
    number
        .parse::<u64>()
        .ok()
        .and_then(|number| number.checked_mul(unit))
        .and_then(NonZeroU64::new)
        .ok_or(WRONG)
}

/// the help of an option of `core start` that is for the replacing of an older core,
/// which this version does not do.
// TODO(#365): replace an older core, and give each of these options its own help.
const NO_EFFECT_YET: &str = "No effect yet: this version replaces no older core";

fn core_command() -> Command {
    let mut start = Command::new("start")
        .about("Starts the core, or says that one runs")
        .arg(flag("after-jobs", NO_EFFECT_YET))
        .args(loss())
        .args(waiting());
    // the contract has `core start` take these already
    for name in ["yes", "max-failed-jobs", "no-wait", "request-key"] {
        start = start.mut_arg(name, |arg| arg.help(NO_EFFECT_YET));
    }
    Command::new("core")
        .about("The core service")
        .subcommand_required(true)
        .subcommand(start)
        .subcommand(stop_command("stop", "Stops the core"))
        .subcommand(Command::new("status").about("Shows what the core does"))
        .subcommand(Command::new("version").about("Shows the versions of both"))
}

/// a command of a later version: it takes anything, and says nothing of it. its help
/// describes nothing either, since there is nothing to use yet.
fn later(name: &'static str, verbs: &'static [&'static str]) -> Command {
    let not_built = |name: &'static str| {
        Command::new(name)
            .about("This version of crewshed does not have this command yet.")
            .help_template("{about-with-newline}")
    };
    let anything = || {
        Arg::new("rest")
            .num_args(0..)
            .action(ArgAction::Append)
            .value_parser(value_parser!(OsString))
            .trailing_var_arg(true)
            .allow_hyphen_values(true)
    };
    let command = not_built(name).hide(true);
    if verbs.is_empty() {
        return command.arg(anything());
    }
    command
        .subcommand_required(true)
        .subcommands(verbs.iter().map(|verb| not_built(verb).arg(anything())))
}

fn stop_command(name: &'static str, about: &'static str) -> Command {
    Command::new(name)
        .about(about)
        .arg(flag(
            "after-jobs",
            "Takes no new job and waits for those that run",
        ))
        .arg(
            value(
                "wait-limit",
                "DURATION",
                "Limits --after-jobs to a duration such as 30m",
            )
            .value_parser(duration)
            .requires("after-jobs")
            // clap waives a requirement that conflicts with what was given
            .conflicts_with("if-idle"),
        )
        .arg(flag("if-idle", "Refuses while a job runs").conflicts_with("after-jobs"))
        .args(loss())
        .args(waiting())
}

fn token_commands() -> Command {
    let target = |verb: &'static str| {
        Command::new(verb)
            .arg(value("repository", "OWNER/NAME", "A repository").group("target"))
            .arg(value("organization", "LOGIN", "An organization").group("target"))
            .group(clap::ArgGroup::new("target").required(verb != "verify"))
    };
    Command::new("tokens")
        .about("Manages GitHub tokens in this user's credential store")
        .subcommand_required(true)
        .subcommand(
            Command::new("list")
                .about("Lists only the repositories and organizations in the configuration"),
        )
        .subcommand(target("set").about("Reads a token from standard input and stores it"))
        .subcommand(target("remove").about("Removes a token").args(loss()))
        .subcommand(target("verify").about("Checks GitHub read access for one target or all configured targets without registering runners"))
}

fn log_commands() -> Command {
    Command::new("logs")
        .about("Reads masked core logs even when the core has stopped")
        .subcommand_required(true)
        .subcommand(Command::new("path").about("Prints the core log folder"))
        .subcommand(Command::new("list").about("Lists core log names, newest first"))
        .subcommand(
            Command::new("show")
                .about("Prints the active log or the latest log when stopped")
                .arg(Arg::new("log").help("A name from `crewshed logs list`"))
                .arg(flag(
                    "follow",
                    "Keeps reading after a stop. Without a name, follows new files too",
                )),
        )
}

fn settings_commands() -> Command {
    use crewshed_client::settings::SettingKey;
    let name = Arg::new("name")
        .required(true)
        .value_parser(SettingKey::ALL.map(SettingKey::as_str));
    Command::new("settings")
        .about("Manages lifecycle preferences")
        .subcommand_required(true)
        .subcommand(
            Command::new("list").about("Shows effective preferences and which use defaults"),
        )
        .subcommand(
            Command::new("set")
                .about("Saves a lifecycle preference")
                .arg(name.clone())
                .arg(Arg::new("value").required(true).value_parser(["on", "off"]))
                .args(loss()),
        )
        .subcommand(
            Command::new("unset")
                .about("Restores the default for a lifecycle preference")
                .arg(name)
                .args(loss()),
        )
}

fn command() -> Command {
    let runners = Command::new("runners")
        .about("Controls the runners on this computer")
        .subcommand_required(true)
        .subcommand(
            Command::new("start")
                .about("Starts the runners and the core if needed")
                .args(waiting()),
        )
        .subcommand(stop_command(
            "stop",
            "Stops the runners and leaves the core running",
        ))
        .subcommand(
            Command::new("status")
                .about("Shows the pools and runners")
                .arg(flag("follow", "Prints the current state and each update")),
        )
        .subcommand(stop_command(
            "restart",
            "Checks the configuration and restarts the runners, starting the core if needed",
        ));
    let id = Arg::new("id").required(true);
    let operations = Command::new("operations")
        .about("Inspects work requested from this core")
        .subcommand_required(true)
        .subcommand(Command::new("list").about("Lists running and recent operations"))
        .subcommand(
            Command::new("show")
                .about("Shows an operation")
                .arg(id.clone()),
        )
        .subcommand(
            Command::new("follow")
                .about("Waits for an operation and reports its result")
                .arg(id.clone()),
        )
        .subcommand(
            Command::new("cancel")
                .about("Cancels a start or a wait for jobs and reports the finished operation")
                .arg(id)
                .args(loss()),
        );
    let command = Command::new("crewshed")
        .about("Runs and controls Crewshed's runners on this computer")
        .subcommand_required(true)
        .arg(flag("json", "Prints JSON, one document per update with --follow").global(true))
        .subcommand(
            Command::new("describe")
                .about("Prints JSON schemas for this command line and its protocol"),
        )
        .subcommand(core_command())
        .subcommand(runners)
        .subcommand(operations)
        .subcommand(token_commands())
        .subcommand(settings_commands())
        .subcommand(log_commands())
        .subcommand(
            Command::new("diagnostics")
                .about("Locates and collects private diagnostic evidence")
                .subcommand_required(true)
                .subcommand(Command::new("path").about("Prints each pool's configured export folder from local config.toml"))
                .subcommand(Command::new("list").about("Asks the running core for retained names, export folders, bundle counts and remaining capacity"))
                .subcommand(Command::new("collect")
                    .about("Exports retained evidence and attempts removal even if export fails")
                    .args(loss())
                    .args(waiting())),
        )
        .subcommand(
            Command::new("images")
                .about("Shows the images that the runners start from")
                .subcommand_required(true)
                .subcommand(Command::new("list").about("Asks the running core to check each image that the configured pools need"))
                .subcommands(LATER_IMAGE_VERBS.iter().map(|verb| later(verb, &[]))),
        )
        .subcommand(
            Command::new("host")
                .about("Judges what this computer lacks")
                .subcommand_required(true)
                .subcommand(Command::new("check").about("Asks the running core to check the tools and images that the runners need")),
        )
        .subcommand(config::command())
        .subcommands(LATER.iter().map(|(name, verbs)| later(name, verbs)));
    #[cfg(debug_assertions)]
    let command = command.args(crate::core::test_args());
    command
}

fn accepted(matches: &ArgMatches) -> Accept {
    if !matches.get_flag("yes") {
        return Accept::Nothing;
    }
    matches
        .get_one::<u32>("max-failed-jobs")
        .map_or(Accept::Any, |most| Accept::MaxFailedJobs(*most))
}

/// the command of `matches`, absent for an invalid edit or an unimplemented command.
fn verb(matches: &ArgMatches) -> Option<Verb> {
    if let Some(("tokens", tokens)) = matches.subcommand() {
        let (name, args) = tokens.subcommand()?;
        if name == "list" {
            return Some(Verb::ListTokens);
        }
        let owner = args
            .get_one::<String>("repository")
            .cloned()
            .map(Owner::Repository)
            .or_else(|| {
                args.get_one::<String>("organization")
                    .cloned()
                    .map(Owner::Organization)
            });
        if name == "verify" {
            return Some(Verb::VerifyTokens(VerifyTokensParams { owner }));
        }
        let owner = owner?;
        return Some(if name == "set" {
            Verb::SetToken(owner)
        } else {
            Verb::RemoveToken(crewshed_client::params::RemoveTokenParams {
                owner,
                preview: args.get_flag("preview"),
                accept: accepted(args),
            })
        });
    }
    let (subject, group) = matches.subcommand()?;
    let (name, args) = group.subcommand()?;
    Some(match (subject, name) {
        ("logs", "path") => Verb::LogPath,
        ("logs", "list") => Verb::ListLogs,
        ("diagnostics", "path") => Verb::DiagnosticPath,
        ("diagnostics", "list") => Verb::ListDiagnostics,
        ("diagnostics", "collect") => Verb::CollectDiagnostics {
            params: crewshed_client::params::CollectParams {
                preview: args.get_flag("preview"),
                accept: accepted(args),
                request_key: args.get_one::<String>("request-key").cloned(),
            },
            no_wait: args.get_flag("no-wait"),
        },
        ("images", "list") => Verb::ListImages,
        ("host", "check") => Verb::CheckHost,
        ("logs", "show") => Verb::ShowLog {
            params: crewshed_client::params::LogParams {
                log: args.get_one::<String>("log").cloned(),
            },
            follow: args.get_flag("follow"),
        },
        ("settings", "list") => Verb::ListSettings,
        ("settings", "set" | "unset") => Verb::ChangeSetting(SettingsParams {
            key: args.get_one::<String>("name")?.parse().ok()?,
            value: if name == "set" {
                Some(args.get_one::<String>("value")? == "on")
            } else {
                None
            },
            preview: args.get_flag("preview"),
            accept: accepted(args),
        }),
        ("config", "show") => Verb::ShowConfig,
        ("config", "check") => Verb::CheckConfig(args.get_one::<PathBuf>("file").cloned()),
        ("config", _) => Verb::WriteConfig(ConfigWrite {
            source: config::source(name, args)?,
            revision: if name == "create" {
                None
            } else {
                args.get_one::<String>("revision").cloned()
            },
            preview: args.get_flag("preview"),
            accept: accepted(args),
            no_wait: args.get_flag("no-wait"),
            request_key: args.get_one::<String>("request-key").cloned(),
        }),
        ("operations", "cancel") => Verb::Cancel(crewshed_client::params::CancelParams {
            operation: args.get_one::<String>("id")?.clone(),
            preview: args.get_flag("preview"),
            accept: accepted(args),
        }),
        ("operations", "list") => Verb::ListOperations,
        ("operations", "show" | "follow") => Verb::Operation {
            params: OperationParams {
                operation: args.get_one::<String>("id")?.clone(),
            },
            follow: name == "follow",
        },
        ("runners", "status") => Verb::RunnerStatus {
            follow: args.get_flag("follow"),
        },
        ("runners", "start") => Verb::StartRunners {
            request_key: args.get_one::<String>("request-key").cloned(),
            no_wait: args.get_flag("no-wait"),
        },
        ("core", "start") => Verb::Start {
            preview: args.get_flag("preview"),
        },
        ("core" | "runners", "stop") | ("runners", "restart") => {
            let stop = args;
            let request = Stop {
                mode: if stop.get_flag("after-jobs") {
                    StopMode::AfterJobs
                } else if stop.get_flag("if-idle") {
                    StopMode::IfIdle
                } else {
                    StopMode::Now
                },
                wait_limit_seconds: stop.get_one::<NonZeroU64>("wait-limit").copied(),
                preview: stop.get_flag("preview"),
                accept: accepted(stop),
                no_wait: stop.get_flag("no-wait"),
                request_key: stop.get_one::<String>("request-key").cloned(),
            };
            if subject == "core" {
                Verb::Stop(request)
            } else if name == "restart" {
                Verb::Restart(request)
            } else {
                Verb::StopRunners(request)
            }
        }
        ("core", "status") => Verb::Status,
        ("core", "version") => Verb::Version,
        _ => return None,
    })
}

/// a usage error in words of our own, since clap's repeat what was typed.
fn usage(kind: ErrorKind) -> Box<RpcError> {
    let what = match kind {
        ErrorKind::UnknownArgument => "an argument is not one that this command takes",
        ErrorKind::InvalidSubcommand => "there is no such command",
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => "an option has a wrong value",
        ErrorKind::ArgumentConflict => "two options cannot be given together",
        ErrorKind::MissingRequiredArgument => "an option is missing that another needs",
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            "a command is missing"
        }
        _ => "the arguments cannot be used",
    };
    Box::new(RpcError::of(
        ReasonCode::InvalidArguments,
        what,
        "Run `crewshed --help` for the commands and their options.",
    ))
}

/// the key that a command was given with `--request-key`.
fn given_key(matches: &ArgMatches) -> Option<&String> {
    let (_, group) = matches.subcommand()?;
    let (_, command) = group.subcommand()?;
    command.try_get_one::<String>("request-key").ok()?
}

/// refuses a key that no core takes, here, so that the answer is the same whether or
/// not a core runs. the rule is the client library's, one for every method that takes
/// a key.
fn key_taken(key: &str) -> Result<(), Box<RpcError>> {
    let params = StopParams {
        request_key: Some(key.to_string()),
        ..StopParams::default()
    };
    params.check().map_err(|_| {
        Box::new(RpcError::of(
            ReasonCode::InvalidArguments,
            format!(
                "the key of --request-key is empty or has more than {MAX_REQUEST_KEY_CHARS} \
                 characters"
            ),
            &format!("Give --request-key a key of 1 to {MAX_REQUEST_KEY_CHARS} characters."),
        ))
    })
}

/// reads `args`, the first being the program's name.
pub fn parse(args: Vec<OsString>) -> Parsed {
    let matches = match command().try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(help) if help.kind() == ErrorKind::DisplayHelp => {
            return Parsed::Help(help.render().to_string());
        }
        Err(error) => return Parsed::Refused(usage(error.kind())),
    };
    if matches.subcommand_name() == Some("describe") {
        return Parsed::Describe;
    }
    let Some(verb) = verb(&matches) else {
        if matches!(matches.subcommand_name(), Some("config" | "settings")) {
            return Parsed::Refused(usage(ErrorKind::InvalidValue));
        }
        return Parsed::Refused(Box::new(RpcError::of(
            ReasonCode::UnknownMethod,
            "this version of crewshed does not have that command yet",
            "Run `crewshed --help` for the commands that it has.",
        )));
    };
    if let Verb::ShowLog { params, .. } = &verb
        && let Err(error) = params.check()
    {
        return Parsed::Refused(Box::new(error.into()));
    }
    if let Verb::SetToken(owner)
    | Verb::VerifyTokens(VerifyTokensParams { owner: Some(owner) })
    | Verb::RemoveToken(crewshed_client::params::RemoveTokenParams { owner, .. }) = &verb
    {
        let target = VerifyTokensParams {
            owner: Some(owner.clone()),
        };
        if target.check().is_err() {
            return Parsed::Refused(Box::new(RpcError::of(
                ReasonCode::InvalidArguments,
                "invalid token target",
                "Give --repository owner/name or --organization login.",
            )));
        }
    }
    if matches!(&verb, Verb::Operation { params, .. } if params.check().is_err())
        || matches!(&verb, Verb::Cancel(params) if params.check().is_err())
    {
        return Parsed::Refused(usage(ErrorKind::InvalidValue));
    }
    if let Some(Err(refused)) = given_key(&matches).map(|key| key_taken(key)) {
        return Parsed::Refused(refused);
    }
    Parsed::Command(Box::new(Invocation {
        verb,
        #[cfg(debug_assertions)]
        test: crate::core::Test::read(&matches),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &str) -> Parsed {
        parse(
            std::iter::once("crewshed")
                .chain(args.split_whitespace())
                .map(OsString::from)
                .collect(),
        )
    }

    fn verb_of(args: &str) -> Verb {
        match parsed(args) {
            Parsed::Describe => panic!("expected a command that uses the core"),
            Parsed::Command(invocation) => invocation.verb,
            Parsed::Help(help) => panic!("{args}: {help}"),
            Parsed::Refused(error) => panic!("{args}: {}", error.message),
        }
    }

    fn reason_of(args: &str) -> ReasonCode {
        match parsed(args) {
            Parsed::Refused(error) => match error.data.reason {
                crewshed_client::error::Reason::Known(code) => code,
                other => panic!("{other:?}"),
            },
            _ => panic!("{args} is taken"),
        }
    }

    #[test]
    fn config_edits_use_the_types_of_their_fields_and_rename_last() {
        use serde_json::json;
        let edits = |args| {
            let Verb::WriteConfig(ConfigWrite {
                source: ConfigSource::Edits(edits),
                ..
            }) = verb_of(args)
            else {
                panic!("no edit");
            };
            serde_json::to_value(edits).unwrap()
        };
        assert_eq!(
            edits(
                "config set routing_label=fast image_name=local:1 budget.cpus=8 budget.memory_gb=32 budget.disk_gb=300"
            ),
            json!([
                {"op":"set","key":"routing_label","value":"fast"},
                {"op":"set","key":"image_name","value":"local:1"},
                {"op":"set","key":"budget.cpus","value":8},
                {"op":"set","key":"budget.memory_gb","value":32},
                {"op":"set","key":"budget.disk_gb","value":300}
            ])
        );
        assert_eq!(
            edits(
                "config set --pool old name=new organization=org runner_group=123 --unset repository --unset scale_set"
            ),
            json!([
                {"op":"set","pool":"old","key":"organization","value":"org"},
                {"op":"set","pool":"old","key":"runner_group","value":"123"},
                {"op":"unset","pool":"old","key":"repository"},
                {"op":"unset","pool":"old","key":"scale_set"},
                {"op":"set","pool":"old","key":"name","value":"new"}
            ])
        );
        assert_eq!(
            edits(
                "config add-pool one repository=o/r labels=x,y os=linux cpus=1.5 runners=2 memory_gb=4 disk_gb=40 diagnostics=true diagnostic_directory=/data=x diagnostic_raw_records=false"
            ),
            json!([{"op":"add_pool","values":{
                "name":"one","repository":"o/r","labels":["x","y"],"os":"linux","cpus":1.5,
                "runners":2,"memory_gb":4,"disk_gb":40,"diagnostics":true,
                "diagnostic_directory":"/data=x","diagnostic_raw_records":false
            }}])
        );
        assert_eq!(
            edits("config set scale_set=demand labels= --pool one"),
            json!([{"op":"set","pool":"one","key":"scale_set","value":"demand"},
                   {"op":"set","pool":"one","key":"labels","value":[]}])
        );
        assert_eq!(
            edits("config add-volume one cache /cache"),
            json!([{"op":"add_volume","pool":"one","values":{"suffix":"cache","mount_path":"/cache"}}])
        );
        assert_eq!(
            edits("config remove-volume one cache"),
            json!([{"op":"remove_volume","pool":"one","suffix":"cache"}])
        );
    }

    #[test]
    fn config_edit_limits_cover_set_and_unset_together() {
        let keys = (0..99)
            .map(|i| format!("key{i}=value"))
            .collect::<Vec<_>>()
            .join(" ");
        let batch = format!("config set {keys} --unset last");
        assert!(matches!(parsed(&batch), Parsed::Command(_)));
        assert_eq!(
            reason_of(&format!("{batch} --unset extra")),
            ReasonCode::InvalidArguments
        );
        let pool = "a".repeat(64);
        assert!(matches!(
            parsed(&format!("config unset --pool {pool} labels")),
            Parsed::Command(_)
        ));
        assert_eq!(
            reason_of(&format!("config set runners=1 --pool {pool}a")),
            ReasonCode::InvalidArguments
        );
    }

    #[test]
    fn a_stop_takes_the_mode_the_limit_and_the_accepted_loss() {
        let Verb::Stop(plain) = verb_of("core stop") else {
            panic!("no stop");
        };
        assert_eq!(
            (plain.mode, plain.accept, plain.preview, plain.no_wait),
            (StopMode::Now, Accept::Nothing, false, false)
        );
        let Verb::Stop(all) = verb_of(
            "core stop --after-jobs --wait-limit 30m --yes --max-failed-jobs 2 --no-wait \
             --request-key k --preview --json",
        ) else {
            panic!("no stop");
        };
        assert_eq!(all.mode, StopMode::AfterJobs);
        assert_eq!(all.wait_limit_seconds, NonZeroU64::new(1800));
        assert_eq!(all.accept, Accept::MaxFailedJobs(2));
        assert_eq!(all.request_key.as_deref(), Some("k"));
        assert!(all.preview && all.no_wait);
        let Verb::Stop(any) = verb_of("core stop --if-idle --yes") else {
            panic!("no stop");
        };
        assert_eq!((any.mode, any.accept), (StopMode::IfIdle, Accept::Any));
    }

    #[test]
    fn a_start_takes_the_options_of_the_contract() {
        assert_eq!(
            verb_of("core start --after-jobs --yes --max-failed-jobs 1 --no-wait --request-key k"),
            Verb::Start { preview: false }
        );
        assert_eq!(
            verb_of("--json core start --preview"),
            Verb::Start { preview: true }
        );
        assert_eq!(verb_of("core status --json"), Verb::Status);
        assert_eq!(verb_of("core version"), Verb::Version);
    }

    #[test]
    fn changing_a_preference_takes_loss_options_and_no_wait_options() {
        use crewshed_client::settings::SettingKey;
        assert_eq!(
            verb_of("settings set keep_awake off --yes --max-failed-jobs 0"),
            Verb::ChangeSetting(SettingsParams {
                key: SettingKey::KeepAwake,
                value: Some(false),
                preview: false,
                accept: Accept::MaxFailedJobs(0),
            })
        );
        assert_eq!(
            verb_of("settings unset start_at_login --preview"),
            Verb::ChangeSetting(SettingsParams {
                key: SettingKey::StartAtLogin,
                value: None,
                preview: true,
                accept: Accept::Nothing,
            })
        );
        for args in [
            "settings set keep_awake on --no-wait",
            "settings unset keep_awake --request-key key",
            "settings list --preview",
            "settings set start_runners_on_launch on",
            "settings unset keep_awake off",
        ] {
            assert_eq!(reason_of(args), ReasonCode::InvalidArguments, "{args}");
        }
    }

    #[test]
    fn a_request_key_has_as_many_characters_as_a_core_takes() {
        // two bytes each, so bytes would count twice as many
        let longest = "é".repeat(MAX_REQUEST_KEY_CHARS);
        for verb in ["start", "stop"] {
            verb_of(&format!("core {verb} --request-key {longest}"));
            for args in [
                format!("core {verb} --request-key {longest}é"),
                format!("core {verb} --request-key="),
                format!("core {verb} --preview --request-key="),
            ] {
                assert_eq!(reason_of(&args), ReasonCode::InvalidArguments, "{args}");
            }
        }
    }

    #[test]
    fn a_duration_is_a_number_of_seconds_minutes_or_hours() {
        for (text, seconds) in [("1s", 1), ("2m", 120), ("6h", 21_600)] {
            assert_eq!(duration(text), Ok(NonZeroU64::new(seconds).unwrap()));
        }
        for wrong in ["", "s", "0s", "1", "1d", "-1s", "+1s", "1.5h", "1 s", "é"] {
            assert!(duration(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_command_of_a_later_version_is_unsupported() {
        for (name, verbs) in LATER.iter().copied().chain([("images", LATER_IMAGE_VERBS)]) {
            let verbs: Vec<&str> = if verbs.is_empty() {
                vec![""]
            } else {
                verbs.to_vec()
            };
            for verb in verbs {
                for rest in ["", "one two", "--anything value", "--json"] {
                    let args = format!("{name} {verb} {rest}");
                    assert_eq!(reason_of(&args), ReasonCode::UnknownMethod, "{args}");
                }
            }
        }
    }

    #[test]
    fn what_no_version_plans_is_a_usage_error() {
        for args in [
            "",
            "core",
            "nothing",
            "core nothing",
            "core status --nothing",
            "core stop extra",
            "core stop --wait-limit 1s",
            "core stop --if-idle --wait-limit 1s",
            "core stop --after-jobs --if-idle",
            "core stop --wait-limit",
            "core stop --after-jobs --wait-limit soon",
            "core stop --max-failed-jobs many",
            "core start --wait-limit 1s",
            "runners",
            "runners nothing",
            "runners start --yes",
            "runners stop --wait-limit 1s",
            "runners restart --wait-limit 1s",
            "runners restart --after-jobs --if-idle",
            "operations cancel",
            "operations cancel id --no-wait",
            "operations cancel id --request-key key",
            "runners start --request-key=",
            "operations show",
            "operations follow",
            "operations list --follow",
            "config set",
            "config set key",
            "config set =value",
            "config set runners=1.5 --pool p",
            "config set cpus=NaN --pool p",
            "config set diagnostics=maybe --pool p",
            "config set routing_label=x --unset routing_label",
            "config set --pool p labels=x labels=y",
            "config unset --pool p",
            "config add-pool one",
            "config add-pool one name=two",
            "config add-pool one runners=1 runners=2",
            "config remove-pool",
            "config add-volume p suffix",
            "config remove-volume p",
            "--version",
        ] {
            assert_eq!(reason_of(args), ReasonCode::InvalidArguments, "{args}");
        }
    }

    #[test]
    fn no_refusal_repeats_what_was_typed() {
        const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";
        for args in [
            PLANTED.to_string(),
            format!("--{PLANTED}"),
            format!("core {PLANTED}"),
            format!("core stop --{PLANTED}"),
            format!("core stop --wait-limit {PLANTED} --after-jobs"),
            format!("core stop --max-failed-jobs={PLANTED}"),
            format!("core status --json={PLANTED}"),
            format!("core stop --request-key={}", PLANTED.repeat(10)),
            format!("tokens set {PLANTED}"),
            format!("tokens set --token={PLANTED}"),
            format!("tokens set --repository {PLANTED}"),
            format!("tokens verify --organization {PLANTED}"),
            format!("tokens remove --organization {PLANTED}"),
            format!("config set {PLANTED}"),
            format!("config add-pool pool cpus={PLANTED}"),
        ] {
            let Parsed::Refused(error) = parsed(&args) else {
                panic!("{args} is taken");
            };
            let said = serde_json::to_string(&error).unwrap();
            assert!(!said.contains(PLANTED), "{args}: {said}");
        }
    }

    #[test]
    fn verification_help_lists_both_target_options_and_the_default() {
        let Parsed::Help(help) = parsed("tokens verify -h") else {
            panic!("tokens verify gives no help");
        };
        for text in ["--repository", "--organization", "all configured targets"] {
            assert!(help.contains(text), "{help}");
        }
    }

    #[test]
    fn the_help_of_a_later_command_says_that_it_is_not_built() {
        for args in ["images build -h", "licenses --help"] {
            let Parsed::Help(help) = parsed(args) else {
                panic!("{args} gives no help");
            };
            assert_eq!(
                help.trim(),
                "This version of crewshed does not have this command yet.",
                "{args}"
            );
        }
    }

    #[test]
    fn the_help_of_core_start_alone_says_which_options_have_no_effect_yet() {
        let help = |args| match parsed(args) {
            Parsed::Help(help) => help,
            _ => panic!("{args} gives no help"),
        };
        let start = help("core start --help");
        for option in [
            "--after-jobs",
            "--yes",
            "--max-failed-jobs",
            "--no-wait",
            "--request-key",
        ] {
            let line = start.lines().find(|line| line.contains(option));
            assert!(
                line.is_some_and(|line| line.contains("No effect yet")),
                "{option}: {start}"
            );
        }
        assert_eq!(start.matches("No effect yet").count(), 5, "{start}");
        assert!(start.contains("changes nothing"), "{start}");

        let stop = help("core stop --help");
        assert!(!stop.contains("No effect"), "{stop}");
        for meaning in ["waits for those that run", "Accepts any loss"] {
            assert!(stop.contains(meaning), "{meaning}: {stop}");
        }
    }

    #[test]
    fn stop_and_restart_help_explain_each_mode() {
        for args in [
            "core stop --help",
            "runners stop --help",
            "runners restart --help",
        ] {
            let Parsed::Help(help) = parsed(args) else {
                panic!("{args} gives no help");
            };
            for (flag, meaning) in [
                ("--after-jobs", "waits for those that run"),
                ("--if-idle", "Refuses while a job runs"),
            ] {
                let line = help
                    .lines()
                    .find(|line| line.trim_start().starts_with(flag));
                assert!(
                    line.is_some_and(|line| line.contains(meaning)),
                    "{flag}: {help}"
                );
            }
        }
    }

    #[test]
    fn help_is_not_an_error() {
        for args in ["--help", "core --help", "core stop --help"] {
            let Parsed::Help(help) = parsed(args) else {
                panic!("{args} gives no help");
            };
            assert!(help.contains("Usage"), "{help}");
            assert_eq!(help.contains("operations"), args == "--help", "{help}");
        }
    }
}
