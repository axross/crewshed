//! a pool's registration labels.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::fold;
use crate::json::Value;
use crate::profile::{Os, Profile};

use super::Context;
use super::fields::Field;
use super::patterns;
use super::problem::{Key, KeyPath, Kind};

/// one potentially large routing label per platform in this configuration.
pub(super) type InheritedLabels = HashMap<&'static [&'static str], Arc<[String]>>;

pub(super) fn registration_labels(
    field: &Field,
    entry_path: &KeyPath,
    routing_label: Option<&str>,
    os: Option<Os>,
    cx: &mut Context,
) -> Option<Arc<[String]>> {
    let profile = cx.profile;
    let errors = &mut cx.errors;
    let path = entry_path.key(Key::Labels);
    let platform = profile.platform_labels(os);
    let mut defaults = || {
        Arc::clone(cx.inherited.entry(platform).or_insert_with(|| {
            platform
                .iter()
                .copied()
                .chain(routing_label)
                .map(str::to_string)
                .collect()
        }))
    };
    let Some(value) = field.get() else {
        return Some(defaults());
    };
    let Value::Array(items) = value else {
        errors.add(path, Kind::MustBe("a list of labels"));
        return None;
    };
    if items.is_empty() {
        return Some(defaults());
    }

    let mut valid = true;
    let mut seen = HashSet::new();
    let mut labels = Vec::new();
    for item in items {
        match item {
            Value::String(label) if patterns::is_label(label) => {
                if let Some(problem) = platform_problem(label, profile, os) {
                    errors.add(path.clone(), problem);
                    valid = false;
                } else if seen.contains(&fold::lowercase(label)) {
                    errors.add(path.clone(), Kind::DuplicateLabel(label.clone()));
                    valid = false;
                } else {
                    labels.push(label.clone());
                }
            }
            _ => {
                errors.add(path.clone(), Kind::LabelShape);
                valid = false;
            }
        }
        // a string joins the duplicate check whether or not it was accepted
        if let Value::String(label) = item {
            seen.insert(fold::lowercase(label));
        }
    }
    valid.then(|| {
        platform
            .iter()
            .map(|label| (*label).to_string())
            .chain(labels)
            .collect()
    })
}

/// says why a label that matches the label pattern is a platform label the pool
/// must not list, or `None` when it is an ordinary label.
fn platform_problem(label: &str, profile: Profile, os: Option<Os>) -> Option<Kind> {
    let is = |candidates: &[&str]| {
        candidates
            .iter()
            .any(|candidate| fold::eq_ascii(candidate, label))
    };
    if is(profile.platform_labels(os)) {
        return Some(Kind::PlatformLabel(label.to_string()));
    }
    if !is(profile.foreign_platform_labels()) {
        return None;
    }
    Some(Kind::ForeignPlatformLabel {
        label: label.to_string(),
        os,
    })
}
