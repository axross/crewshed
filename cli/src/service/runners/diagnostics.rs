use std::collections::BTreeMap;

use crewshed_client::result::{DiagnosticList, DiagnosticPool, diagnostic_label};
use tokio::time::{Duration, Instant};

use crate::runtime::backend::{Backend, DiagnosticRecord};
use crate::runtime::diagnostic::{BUNDLE_QUOTA, join_all};
use crate::service::hub::Reply;

pub(super) const COUNT_WITHIN: Duration = Duration::from_secs(8);
pub(super) const PARALLEL_COUNTS: usize = 4;

#[derive(Default)]
struct Destination {
    record: Option<DiagnosticRecord>,
    retained: Vec<String>,
}

pub(super) async fn list(backend: &impl Backend, configured: Vec<DiagnosticRecord>, reply: Reply) {
    let retained = backend.retained();
    let mut destinations = BTreeMap::<_, Destination>::new();
    let records = retained
        .views()
        .into_iter()
        .filter(|view| !view.running)
        .filter_map(|view| {
            retained
                .record(&view.name)
                .map(|record| (record, Some(view.name)))
        });
    for (record, name) in configured
        .into_iter()
        .map(|record| (record, None))
        .chain(records)
    {
        let key = (record.pool.clone(), Some(record.directory.clone()));
        let destination = destinations.entry(key).or_default();
        destination.record = Some(record);
        destination.retained.extend(name);
    }
    for (pool, name) in retained.unmanaged() {
        destinations
            .entry((pool, None))
            .or_default()
            .retained
            .push(name);
    }

    let deadline = Instant::now() + COUNT_WITHIN;
    let mut pools = Vec::with_capacity(destinations.len());
    let mut pending = destinations.into_iter();
    while pending.len() > 0 {
        if reply.to.is_closed() {
            return;
        }
        let batch = pending.by_ref().take(PARALLEL_COUNTS).map(
            |((pool, directory), destination)| async move {
                let safe_record = destination.record.filter(|record| {
                    [&record.pool, &record.directory]
                        .into_iter()
                        .all(|text| diagnostic_label(text).is_ok_and(|label| label == *text))
                });
                let bundles = match safe_record {
                    Some(record) if Instant::now() < deadline => {
                        backend.count_bundles(&record, deadline).await
                    }
                    _ => None,
                };
                DiagnosticPool {
                    pool,
                    directory,
                    retained: destination.retained,
                    bundles,
                    remaining: bundles.map(|count| BUNDLE_QUOTA.saturating_sub(count)),
                }
            },
        );
        pools.extend(join_all(batch.collect()).await);
    }
    reply.send(DiagnosticList { pools }.for_display());
}
