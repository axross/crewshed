//! inspection uses one snapshot for the revision, validation and editable values.
//! it never converts a legacy file or consults the credential store.

use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read};
use std::path::Path;

use serde_json::{Map, Value};

use crate::profile::Profile;
use crate::validate::findings::{Finding, check_toml};
use crate::validate::{CheckoutRule, Failure, Plan};
use crate::{MAX_CONFIG_BYTES, checkout, view};

pub struct Inspection {
    pub revision: Option<String>,
    pub status: String,
    profile: Profile,
    pub problems: Vec<Finding>,
    pub problems_omitted: u32,
    pub plan: Option<Plan>,
    /// the complete source for an edit preview, never a truncated prefix.
    pub bytes: Option<Vec<u8>>,
}

impl Inspection {
    /// build the editable view only for callers displaying the file.
    #[must_use]
    pub fn editable(&self) -> (Map<String, Value>, Vec<Value>) {
        self.bytes
            .as_deref()
            .filter(|_| self.status != "unreadable")
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| {
                view::editable(text.strip_prefix('\u{feff}').unwrap_or(text), self.profile)
            })
            .unwrap_or_default()
    }
}

/// compared for equality only, using the same representation as the app.
#[must_use]
pub fn revision(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    format!("{:016x}{:08x}", hasher.finish(), bytes.len())
}

#[must_use]
pub fn read(path: &Path, profile: Profile) -> Inspection {
    let mut bytes = Vec::new();
    let result =
        File::open(path).and_then(|file| file.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut bytes));
    match result {
        Ok(_) => inspect(bytes, path, profile),
        Err(error) => {
            let missing = error.kind() == io::ErrorKind::NotFound;
            let message = "config.toml could not be read";
            Inspection {
                revision: None,
                status: if missing { "missing" } else { "unreadable" }.into(),
                profile,
                problems: if missing {
                    Vec::new()
                } else {
                    vec![Finding {
                        path: None,
                        line: None,
                        message: message.into(),
                        logged: message.into(),
                    }]
                },
                problems_omitted: 0,
                plan: None,
                bytes: None,
            }
        }
    }
}

/// a proposal is checked where it would be installed, even for standard input.
#[must_use]
pub fn check(bytes: &[u8], path: &Path, profile: Profile) -> Inspection {
    let prefix = bytes.get(..MAX_CONFIG_BYTES as usize + 1).unwrap_or(bytes);
    inspect(prefix.to_vec(), path, profile)
}

fn inspect(bytes: Vec<u8>, path: &Path, profile: Profile) -> Inspection {
    let above = checkout::find(path);
    let rule = CheckoutRule::AboveAndAtSink(above.as_deref());
    let (validation, problems, problems_omitted) = check_toml(&bytes, profile, rule);
    let status = match &validation.outcome {
        Ok(_) => "valid",
        Err(Failure::Invalid(_)) => "invalid",
        Err(Failure::Unreadable(_)) => "unreadable",
    };
    let bytes = (bytes.len() as u64 <= MAX_CONFIG_BYTES).then_some(bytes);
    Inspection {
        revision: bytes.as_deref().map(revision),
        status: status.into(),
        profile,
        problems,
        problems_omitted,
        plan: validation.outcome.ok(),
        bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_byte_order_mark_changes_the_revision_but_not_the_display() {
        for (profile, text) in [
            (
                Profile::Axpc,
                include_str!(
                    "../../../tests/host-configuration/toml/accepted/windows-minimal.toml"
                ),
            ),
            (
                Profile::Axmc,
                include_str!("../../../tests/host-configuration/toml/accepted/macos-minimal.toml"),
            ),
        ] {
            let path = Path::new("config.toml");
            let plain = check(text.as_bytes(), path, profile);
            let marked = check(format!("\u{feff}{text}").as_bytes(), path, profile);
            assert_eq!(plain.status, "valid");
            let editable = plain.editable();
            assert!(!editable.1.is_empty());
            assert_ne!(plain.revision, marked.revision);
            assert_eq!(editable, marked.editable());
            assert_eq!(plain.plan, marked.plan);
        }
    }

    #[test]
    fn only_a_complete_file_can_supply_a_revision() {
        let path = Path::new("config.toml");
        let invalid = check(b"\xff", path, Profile::Axpc);
        assert_eq!(invalid.status, "unreadable");
        assert_eq!(invalid.revision, Some(revision(b"\xff")));
        let mut bytes = vec![b' '; MAX_CONFIG_BYTES as usize];
        assert!(check(&bytes, path, Profile::Axpc).revision.is_some());
        bytes.push(b' ');
        let over = check(&bytes, path, Profile::Axpc);
        assert!(over.revision.is_none());
        assert!(over.bytes.is_none());
        assert_eq!(over.problems.len(), 1);
    }
}
