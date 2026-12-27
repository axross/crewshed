//! whether a core of another version is older or newer than the client that found it.

use std::cmp::Ordering;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// how a core's version stands to the client's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Same,
    /// the core is older.
    Older,
    /// the core is newer.
    Newer,
    /// the two differ, and at least one is no version that can be ordered.
    Other,
}

/// how `core` stands to `own`, by the order of semantic versions.
#[must_use]
pub fn relation(core: &str, own: &str) -> Relation {
    if core == own {
        return Relation::Same;
    }
    match (semver::Version::parse(core), semver::Version::parse(own)) {
        (Ok(core), Ok(own)) => match core.cmp_precedence(&own) {
            Ordering::Less => Relation::Older,
            Ordering::Equal => Relation::Same,
            Ordering::Greater => Relation::Newer,
        },
        _ => Relation::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_ordered_as_semantic_versions() {
        let cases = [
            ("1.2.3", "1.2.3", Relation::Same),
            ("1.2.3", "1.10.0", Relation::Older),
            ("2.0.0", "1.9.9", Relation::Newer),
            ("0.0.0-dev", "0.1.0", Relation::Older),
            ("1.0.0", "1.0.0-rc.1", Relation::Newer),
            ("1.0.0+a", "1.0.0+b", Relation::Same),
            ("next", "1.0.0", Relation::Other),
        ];
        for (core, own, expected) in cases {
            assert_eq!(relation(core, own), expected, "{core} to {own}");
        }
    }
}
