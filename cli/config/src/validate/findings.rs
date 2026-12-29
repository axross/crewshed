//! a configuration's problems as their parts, for the core service: the same rules
//! as [`validate_toml_with`](super::validate_toml_with) and
//! [`validate_with`](super::validate_with), with each problem's path and line apart
//! from its message. a problem with a key that the schema does not define names the
//! table that holds it, and nothing of the key, so that a token pasted as a key goes
//! nowhere.

use crate::json::{self, Value};
use crate::profile::Profile;

use super::fields::Errors;
use super::json_reader::{JsonReader, path_text as json_path_text};
use super::problem::{Kind, Problem};
use super::reader::Reader;
use super::toml_reader::{TomlReader, path_text as toml_path_text};
use super::{CheckoutRule, Failure, Validation, inspect_tree, toml_document};

/// stands where a problem names a value, in the words for a log.
pub(super) const LEFT_OUT: &str = "(left out)";

/// one problem of a configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// the key path in the file's own names, when the problem names one.
    pub path: Option<String>,
    /// counting from 1, where the file's form has lines.
    pub line: Option<u32>,
    pub message: String,
    /// the message with every value of the file left out.
    pub logged: String,
}

fn checked(
    root: &Value,
    profile: Profile,
    reader: &dyn Reader,
    rule: CheckoutRule<'_>,
    errors: Errors,
    finding: impl Fn(Problem) -> Finding,
) -> (Validation, Vec<Finding>, u32) {
    let (plan, errors, checkout_rule_skipped) = inspect_tree(root, profile, reader, rule, errors);
    let omitted = errors.omitted;
    let findings: Vec<_> = errors.located(reader).map(finding).collect();
    let outcome = plan
        .ok_or_else(|| Failure::Invalid(findings.iter().map(|item| item.logged.clone()).collect()));
    (
        Validation {
            outcome,
            checkout_rule_skipped,
        },
        findings,
        omitted,
    )
}

fn unreadable(finding: Finding) -> (Validation, Vec<Finding>, u32) {
    let validation = Validation {
        outcome: Err(Failure::Unreadable(finding.logged.clone())),
        checkout_rule_skipped: false,
    };
    (validation, vec![finding], 0)
}

pub fn of_toml(bytes: &[u8], profile: Profile, rule: CheckoutRule<'_>) -> Vec<Finding> {
    toml(bytes, profile, rule, Errors::default()).1
}

pub fn check_toml(
    bytes: &[u8],
    profile: Profile,
    rule: CheckoutRule<'_>,
) -> (Validation, Vec<Finding>, u32) {
    toml(bytes, profile, rule, Errors::bounded())
}

fn toml(
    bytes: &[u8],
    profile: Profile,
    rule: CheckoutRule<'_>,
    errors: Errors,
) -> (Validation, Vec<Finding>, u32) {
    let document = match toml_document::read(bytes) {
        Ok(document) => document,
        Err(text) => return unreadable(unread(&text)),
    };
    let reader = TomlReader::new(profile, &document);
    checked(&document.tree, profile, &reader, rule, errors, |problem| {
        let path = toml_path_text(&problem.path);
        Finding {
            path: (!path.is_empty()).then_some(path),
            line: problem.location.and_then(|at| u32::try_from(at.line).ok()),
            message: reader.message(&problem.kind),
            logged: reader.message(&without_values(&problem.kind)),
        }
    })
}

pub fn of_json(bytes: &[u8], profile: Profile, rule: CheckoutRule<'_>) -> Vec<Finding> {
    json_findings(bytes, profile, rule, Errors::default()).1
}

pub fn check_json(
    bytes: &[u8],
    profile: Profile,
    rule: CheckoutRule<'_>,
) -> (Validation, Vec<Finding>, u32) {
    if bytes.len() as u64 > crate::MAX_CONFIG_BYTES {
        return unreadable(unread("the file is larger than 1 MiB"));
    }
    json_findings(bytes, profile, rule, Errors::bounded())
}

fn json_findings(
    bytes: &[u8],
    profile: Profile,
    rule: CheckoutRule<'_>,
    errors: Errors,
) -> (Validation, Vec<Finding>, u32) {
    let root = match json::parse(bytes) {
        Ok(root) => root,
        Err(error) => {
            // the one message of the parser that quotes the file is about a key
            let message = if error.message.starts_with("keys with different casing") {
                "an object names two keys that differ only in case".to_string()
            } else {
                error.message
            };
            return unreadable(Finding {
                path: None,
                line: u32::try_from(error.line).ok(),
                logged: message.clone(),
                message,
            });
        }
    };
    let reader = JsonReader::new(profile);
    checked(&root, profile, &reader, rule, errors, |mut problem| {
        let path = (!problem.path.segments().is_empty()).then(|| json_path_text(&problem.path));
        let words = |problem: &Problem| {
            if matches!(problem.kind, Kind::UnknownField(_)) {
                return "unknown field".to_string();
            }
            let text = reader.render(problem);
            let prefix = format!("{}: ", json_path_text(&problem.path));
            text.strip_prefix(&prefix).unwrap_or(&text).to_string()
        };
        let message = words(&problem);
        problem.kind = without_values(&problem.kind);
        Finding {
            path,
            line: None,
            logged: words(&problem),
            message,
        }
    })
}

/// a file that is not read at all: `line N: message` or `line N, column C: message`,
/// none of which quotes the file.
fn unread(text: &str) -> Finding {
    let split = text
        .strip_prefix("line ")
        .and_then(|rest| rest.split_once(": "))
        .and_then(|(place, message)| {
            let line = place.split(", ").next()?.parse().ok()?;
            Some((line, message))
        });
    let (line, message) = match split {
        Some((line, message)) => (Some(line), message),
        None => (None, text),
    };
    Finding {
        path: None,
        line,
        message: message.to_string(),
        logged: message.to_string(),
    }
}

/// the kind with every text that came from the file replaced. every variant is named,
/// so that a new one has to say what it holds.
fn without_values(kind: &Kind) -> Kind {
    let left_out = || LEFT_OUT.to_string();
    match kind {
        Kind::PlatformLabel(_) => Kind::PlatformLabel(left_out()),
        Kind::ForeignPlatformLabel { os, .. } => Kind::ForeignPlatformLabel {
            label: left_out(),
            os: *os,
        },
        Kind::DuplicateLabel(_) => Kind::DuplicateLabel(left_out()),
        Kind::DuplicateSuffix(_) => Kind::DuplicateSuffix(left_out()),
        Kind::DuplicateMountPath(_) => Kind::DuplicateMountPath(left_out()),
        Kind::NameCollision { other, .. } => Kind::NameCollision {
            name: left_out(),
            other_name: left_out(),
            other: *other,
        },
        Kind::TokenFileReused { other, .. } => Kind::TokenFileReused {
            token_path: left_out(),
            other: *other,
        },
        Kind::AmbiguousRouting { other, .. } => Kind::AmbiguousRouting {
            labels: left_out(),
            other: *other,
        },
        Kind::OrganizationRoutingOverlap {
            other,
            routing_label_shared,
            ..
        } => Kind::OrganizationRoutingOverlap {
            labels: left_out(),
            other: *other,
            routing_label_shared: *routing_label_shared,
        },
        Kind::UnknownField(_) => Kind::UnknownField(String::new()),
        Kind::Unreadable(_) => Kind::Unreadable(left_out()),
        Kind::Missing
        | Kind::BothTargets
        | Kind::NeitherTarget
        | Kind::RunnerGroupRequired
        | Kind::OnlyWithOrganization
        | Kind::NotAllowedWithOrganization
        | Kind::MustBe(_)
        | Kind::MustBeIntegerUpTo(_)
        | Kind::CpuCountOutOfRange
        | Kind::CpuCountRoundsToZero
        | Kind::NoRepositories
        | Kind::LabelShape
        | Kind::ScaleSetCollision { .. }
        | Kind::VolumesUnsupported
        | Kind::OsUnsupported(_)
        | Kind::NewerSchemaVersion
        | Kind::MountPathHasDotDot
        | Kind::NameTooLong { .. }
        | Kind::RequiresDiagnostics
        | Kind::DotPathComponents
        | Kind::InsideCheckout
        | Kind::TokenFileDiffers { .. }
        | Kind::ScaleSetOrganizationLabel { .. }
        | Kind::MacosVmsOverLimit { .. }
        | Kind::CpuBudgetExceeded { .. }
        | Kind::MemoryBudgetExceeded { .. }
        | Kind::DiskBudgetExceeded { .. }
        | Kind::LinuxDiskTooSmall(_)
        | Kind::MacosBelowMinimum { .. }
        | Kind::MacosDiagnosticsUnsupported => kind.clone(),
    }
}

#[cfg(test)]
mod tests;
