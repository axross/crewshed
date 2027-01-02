use std::collections::BTreeMap;

use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::loss::{Evidence, ExportRoom, Loss};
use crewshed_client::operation::{CollectionOutcome, CollectionPool, export};
use crewshed_client::result::diagnostic_label;
use tokio::time::Instant;

use super::diagnostics::{COUNT_WITHIN, PARALLEL_COUNTS};
use super::{Event, Task};
use crate::runtime::backend::{Backend, DiagnosticRecord, ExportOutcome};
use crate::runtime::diagnostic::{BUNDLE_QUOTA, StopClock, finalize_claimed, join_all};
use crate::runtime::log::Log;

type Destination = (String, String);

#[derive(Default)]
struct Candidates {
    evidence: Vec<Evidence>,
    exports: BTreeMap<Destination, (DiagnosticRecord, u32)>,
}

fn unsafe_label() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::OperationFailed,
        "a diagnostic target cannot be identified safely",
        "Check the retained evidence and its recorded settings on the host.",
    ))
}

fn checked(pool: String, name: String) -> Result<Evidence, Box<RpcError>> {
    let item = Evidence { pool, name };
    if !item.within_limits()
        || diagnostic_label(&item.pool)? != item.pool
        || diagnostic_label(&item.name)? != item.name
    {
        return Err(unsafe_label());
    }
    Ok(item)
}

fn candidates(backend: &impl Backend) -> Result<Candidates, Box<RpcError>> {
    let retained = backend.retained();
    let mut work = Candidates::default();
    for view in retained
        .views()
        .into_iter()
        .filter(|view| !view.running && !view.finalising)
    {
        let record = retained.record(&view.name).ok_or_else(unsafe_label)?;
        work.evidence.push(checked(view.pool, view.name)?);
        if !view.bundle_admitted {
            if diagnostic_label(&record.directory)? != record.directory {
                return Err(unsafe_label());
            }
            let key = (record.pool.clone(), record.directory.clone());
            let (_, need) = work.exports.entry(key).or_insert((record, 0));
            *need = need.saturating_add(1);
        }
    }
    for (pool, name) in retained.unmanaged() {
        checked(pool, name)?;
    }
    Ok(work)
}

pub(super) async fn preview(backend: &impl Backend) -> Result<Box<Loss>, Box<RpcError>> {
    let deadline = Instant::now() + COUNT_WITHIN;
    let mut destinations = candidates(backend)?.exports.into_iter();
    let mut counts = BTreeMap::new();
    while destinations.len() > 0 && Instant::now() < deadline {
        let batch =
            destinations
                .by_ref()
                .take(PARALLEL_COUNTS)
                .map(|(key, (record, _))| async move {
                    (key, backend.inspect_bundles(&record, deadline).await)
                });
        counts.extend(join_all(batch.collect()).await);
    }

    // jobs can finish while counts run. recompute demand at admission and
    // leave any new destination unknown until a count covers it.
    let work = candidates(backend)?;
    let mut folders = BTreeMap::new();
    let mut rooms = BTreeMap::new();
    for (key, (_, need)) in work.exports {
        let Some(count) = counts.remove(&key).flatten() else {
            rooms.entry(key.0).or_insert(None);
            continue;
        };
        let occupied = count.bundles;
        let Some(sink) = count.sink else {
            let room = rooms.entry(key.0).or_insert(None);
            if BUNDLE_QUOTA.saturating_sub(occupied) < need {
                *room = Some(false);
            }
            continue;
        };
        let (used, required) = folders.entry((key.0, sink)).or_insert((0u32, 0u32));
        *used = (*used).max(occupied);
        *required = required.saturating_add(need);
    }
    for ((pool, _), (used, required)) in folders {
        let room = rooms.entry(pool).or_insert(Some(true));
        if BUNDLE_QUOTA.saturating_sub(used) < required {
            *room = Some(false);
        }
    }
    Ok(Box::new(Loss {
        evidence: work.evidence,
        export_room: rooms
            .into_iter()
            .map(|(pool, room)| ExportRoom { pool, room })
            .collect(),
        ..Loss::default()
    }))
}

// take the claims synchronously in the hub turn that accepted this loss.
pub(super) fn collect<'a>(backend: &'a impl Backend, log: &'a dyn Log) -> Task<'a, Event> {
    let retained = backend.retained();
    let claims = retained.claim_ended();
    let manual = retained.unmanaged();
    let clock = StopClock::at(Instant::now());
    Box::pin(async move {
        let mut pools = BTreeMap::<String, Vec<CollectionOutcome>>::new();
        for (pool, name) in manual {
            pools.entry(pool).or_default().push(CollectionOutcome {
                name,
                export: export::MANUAL_RECOVERY.into(),
                removed: false,
                stop_failed: false,
            });
        }
        for item in finalize_claimed(backend, log, claims, clock).await {
            let export = match item.finalized.export {
                ExportOutcome::Complete => export::COMPLETE,
                ExportOutcome::Gap => export::GAP,
                ExportOutcome::SinkFull => export::SINK_FULL,
                ExportOutcome::Failed => export::FAILED,
                ExportOutcome::Skipped => export::SKIPPED,
                ExportOutcome::AlreadyExported => export::ALREADY_EXPORTED,
            };
            pools
                .entry(item.record.pool)
                .or_default()
                .push(CollectionOutcome {
                    name: item.name,
                    export: export.into(),
                    removed: item.finalized.removed,
                    stop_failed: item.stop_failed,
                });
        }
        Event::Collected(
            pools
                .into_iter()
                .map(|(pool, outcomes)| {
                    let written = outcomes
                        .iter()
                        .filter(|item| {
                            matches!(item.export.as_str(), export::COMPLETE | export::GAP)
                        })
                        .count();
                    let removed = outcomes.iter().filter(|item| item.removed).count();
                    CollectionPool {
                        pool,
                        written: u32::try_from(written).unwrap_or(u32::MAX),
                        removed: u32::try_from(removed).unwrap_or(u32::MAX),
                        outcomes,
                    }
                })
                .collect(),
        )
    })
}
