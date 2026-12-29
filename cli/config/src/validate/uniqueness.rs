//! the checks across entries: names, token files and routing labels.

use std::collections::HashSet;
use std::sync::Arc;

use crate::fold;
use crate::profile::Profile;

use super::fields::Errors;
use super::findings::LEFT_OUT;
use super::labels::InheritedLabels;
use super::plan::{Entry, PoolTarget};
use super::problem::{Key, KeyPath, Kind};

const MAX_COLLISION_LABEL_BYTES: usize = 1024;

fn names_collide(first: &str, second: &str) -> bool {
    first == second || extends(first, second) || extends(second, first)
}

fn extends(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with('-'))
}

/// an entry with the values the pairwise checks compare, prepared once so that a
/// pair without a collision allocates nothing.
struct Keys<'a> {
    entry: &'a Entry,
    owner: String,
    name: String,
    scale_set: Option<String>,
    token_path: Option<String>,
    /// `None` represents the routing label, including explicit spellings in
    /// a different case, so comparing two inherited labels takes constant time.
    routing_labels: Vec<(&'a str, Option<String>)>,
}

impl<'a> Keys<'a> {
    fn new(
        entry: &'a Entry,
        profile: Profile,
        routing_label: Option<&str>,
        inherited: &InheritedLabels,
    ) -> Self {
        let platform = profile.platform_labels(entry.os);
        let uses_defaults = inherited
            .get(platform)
            .is_some_and(|labels| Arc::ptr_eq(labels, &entry.labels));
        Self {
            entry,
            owner: entry.target.owner().to_ascii_lowercase(),
            name: entry.name.to_ascii_lowercase(),
            scale_set: entry.scale_set.as_deref().map(str::to_ascii_lowercase),
            token_path: entry.token_path.as_deref().map(fold::folded),
            routing_labels: entry
                .labels
                .iter()
                .filter(|label| !platform.iter().any(|known| fold::eq_ascii(known, label)))
                .map(String::as_str)
                .map(|label| {
                    let shared = uses_defaults
                        || routing_label.is_some_and(|routing| fold::eq_ascii(label, routing));
                    (label, (!shared).then(|| label.to_ascii_lowercase()))
                })
                .collect(),
        }
    }
}

fn is_organization(keys: &Keys) -> bool {
    matches!(keys.entry.target, PoolTarget::Organization { .. })
}

/// records every collision between a later entry and an earlier one, in entry order;
/// token files compare under simple case folding, as Windows file names ignore case,
/// and pools whose OS differs can share a non-platform label, as their platform
/// labels differ.
pub fn check_entries(
    entries: &[Entry],
    profile: Profile,
    routing_label: Option<&str>,
    inherited: &InheritedLabels,
    errors: &mut Errors,
) {
    let keys: Vec<Keys> = entries
        .iter()
        .map(|entry| Keys::new(entry, profile, routing_label, inherited))
        .collect();
    // only earlier pools need a lookup index. keep the later pool's spelling
    // and order for diagnostics, and compare a single label directly.
    let indexes: Vec<_> = keys
        .iter()
        .take(keys.len().saturating_sub(1))
        .map(|key| {
            (key.routing_labels.len() > 1).then(|| {
                key.routing_labels
                    .iter()
                    .map(|(_, label)| label)
                    .collect::<HashSet<_>>()
            })
        })
        .collect();
    let bounded = errors.is_bounded();
    let mut previous_count = None;
    for (later, b) in keys.iter().enumerate().skip(1) {
        let counting = errors.full();
        let before = errors.omitted;
        let mut skip = 0;
        // once only counts matter, consecutive identical pools have the same
        // conflicts with all earlier pools. only their mutual pair is new.
        if let Some(count) = previous_count
            && let Some(a) = keys.get(later - 1)
            && a.entry.name == b.entry.name
            && a.entry.target == b.entry.target
            && a.entry.scale_set == b.entry.scale_set
            && a.entry.os == b.entry.os
            && a.entry.labels == b.entry.labels
            && a.token_path == b.token_path
        {
            errors.omitted += count;
            skip = later - 1;
        }
        let path = KeyPath::root().key(Key::Repositories).index(b.entry.index);
        for (a, index) in keys.iter().zip(&indexes).take(later).skip(skip) {
            let other = a.entry.index;
            let same_repository = a.entry.target.same_repository(&b.entry.target);
            for (own, peer) in [(b, a), (a, b)] {
                if let Some(name) = &own.scale_set {
                    let collision = names_collide(name, &peer.name)
                        || peer
                            .scale_set
                            .as_ref()
                            .is_some_and(|other| names_collide(name, other))
                        || (same_repository
                            && peer
                                .entry
                                .labels
                                .iter()
                                .any(|label| fold::eq_ascii(name, label)));
                    if collision {
                        errors.add_with(|| {
                            (
                                KeyPath::root()
                                    .key(Key::Repositories)
                                    .index(own.entry.index)
                                    .key(Key::ScaleSet),
                                Kind::ScaleSetCollision {
                                    other: peer.entry.index,
                                },
                            )
                        });
                    }
                }
            }
            if names_collide(&a.entry.name, &b.entry.name) {
                errors.add_with(|| {
                    (
                        path.key(Key::Name),
                        Kind::NameCollision {
                            name: b.entry.name.clone(),
                            other_name: a.entry.name.clone(),
                            other,
                        },
                    )
                });
            }
            if same_repository {
                if a.token_path != b.token_path {
                    errors
                        .add_with(|| (path.key(Key::TokenPath), Kind::TokenFileDiffers { other }));
                }
            } else if let Some(token_path) = b
                .entry
                .token_path
                .as_ref()
                .filter(|_| a.token_path == b.token_path)
            {
                errors.add_with(|| {
                    (
                        path.key(Key::TokenPath),
                        Kind::TokenFileReused {
                            token_path: token_path.clone(),
                            other,
                        },
                    )
                });
            }
            let organization_overlap =
                a.owner == b.owner && (is_organization(a) || is_organization(b));
            // the scale-set collision checks above cover a same-repository pair with an
            // on-demand pool, whose only label is its scale-set name.
            let on_demand = a.entry.scale_set.is_some() || b.entry.scale_set.is_some();
            if a.entry.os == b.entry.os && ((same_repository && !on_demand) || organization_overlap)
            {
                let mut overlap = b
                    .routing_labels
                    .iter()
                    .filter(|(_, label)| match index {
                        Some(labels) => labels.contains(label),
                        None => a
                            .routing_labels
                            .first()
                            .is_some_and(|(_, known)| known == label),
                    })
                    .map(|(label, _)| *label)
                    .peekable();
                if overlap.peek().is_some() {
                    errors.add_with(|| {
                        let overlap: Vec<_> = overlap.collect();
                        let separator = ", ";
                        let labels = if bounded
                            && overlap.iter().map(|label| label.len()).sum::<usize>()
                                + separator.len() * overlap.len().saturating_sub(1)
                                > MAX_COLLISION_LABEL_BYTES
                        {
                            LEFT_OUT.to_string()
                        } else {
                            overlap.join(separator)
                        };
                        if !organization_overlap {
                            (
                                path.key(Key::Labels),
                                Kind::AmbiguousRouting { labels, other },
                            )
                        } else if b.entry.scale_set.is_some() {
                            // the later pool cannot carry `labels`, so the name is what to change.
                            (
                                path.key(Key::ScaleSet),
                                Kind::ScaleSetOrganizationLabel { other },
                            )
                        } else {
                            let routing_label_shared = routing_label.is_some_and(|routing_label| {
                                overlap
                                    .iter()
                                    .any(|label| fold::eq_ascii(label, routing_label))
                            });
                            (
                                path.key(Key::Labels),
                                Kind::OrganizationRoutingOverlap {
                                    labels,
                                    other,
                                    routing_label_shared,
                                },
                            )
                        }
                    });
                }
            }
        }
        previous_count = counting.then_some(errors.omitted - before);
    }
}
