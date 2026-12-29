//! a pool of one repository: what it runs and how it is made ready;
//! `docs/core/pool-runtime.md` describes the preparation.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::Instant;

use crate::affinity::{affinity_count, affinity_offset, slot_offset};
use crate::instance::marshal::{MarshalLock, MarshalState, Remedy};
use crate::profile::Profile;
use crate::validate::{Entry, Plan, PlannedVolume, PoolTarget, format_cpu_count};

use super::backend::{
    Backend, DiagnosticRecord, HostRequest, JobHost, Mount, PoolContainers, StopRequest,
};
use super::board::{Board, PoolState};
use super::diagnostic::{
    STOP_GRACE, STOP_WITHIN, StopClock, finalize_claimed, gap_text, warn_discarded,
};
use super::log::Log;
use super::name::{cpu_probe_name, slot_of_probe_name};
use super::token::{TokenFiles, TokenSource};

const STALE_REMOVE_BUDGET: Duration = Duration::from_secs(120);

/// one repository's pool, from a valid axpc plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PoolSpec {
    /// where the entry sits in the configuration file, such as `repositories[0]`.
    pub path: String,
    /// the configured logical identity, including volume and host ownership.
    pub name: String,
    pub scale_set: Option<String>,
    pub target: PoolTarget,
    pub slots: u32,
    /// the token file the commands read; the agent reads the token store and gives
    /// none.
    pub token_path: Option<PathBuf>,
    pub labels: Vec<String>,
    /// the CPU quota as text.
    pub cpus: String,
    /// how many CPU IDs each slot takes.
    pub cpu_count: u64,
    /// where the pool's first slot starts among the affinity positions.
    pub cpu_offset: u64,
    pub memory_gb: u32,
    /// the disk of each slot's virtual machine; `None` on a pool that runs
    /// containers.
    pub disk_gb: Option<u32>,
    pub volumes: Vec<PlannedVolume>,
    /// where the pool's evidence goes, when its diagnostics are on.
    pub diagnostic: Option<DiagnosticRecord>,
    pub image: String,
    slot_offsets: Vec<u64>,
}

/// one slot of a pool, counting from 1.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotSpec {
    pub pool: String,
    pub scale_set: Option<String>,
    pub target: PoolTarget,
    pub number: u32,
    pub token_path: Option<PathBuf>,
    pub labels: Vec<String>,
    pub cpus: String,
    pub cpu_count: u64,
    pub cpu_offset: u64,
    pub memory_gb: u32,
    pub disk_gb: Option<u32>,
    pub mounts: Vec<Mount>,
    pub image: String,
    pub diagnostic: Option<DiagnosticRecord>,
}

/// why a plan cannot become pools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanError(&'static str);

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for PlanError {}

/// the image an axmc pool runs when the configuration names none.
pub const DEFAULT_IMAGE_NAME: &str = "actions-runner:local";

/// the image the plan's pools run: the configured name, or on axmc the default.
#[must_use]
pub fn image_name(plan: &Plan) -> &str {
    plan.image_name.as_deref().unwrap_or(DEFAULT_IMAGE_NAME)
}

/// turns a valid plan into pools, in the plan's order: on axmc, a VM pool for each
/// Linux or macOS entry. It fails for an entry without a token file.
pub fn pools_from_plan(plan: &Plan) -> Result<Vec<PoolSpec>, PlanError> {
    match plan.profile {
        Profile::Axpc => {
            let Some(image) = plan.image_name.as_ref() else {
                return Err(PlanError(
                    "the container backend runs the axpc profile only",
                ));
            };
            plan.entries
                .iter()
                .enumerate()
                .map(|(index, entry)| pool_from_entry(plan, index, entry, image))
                .collect()
        }
        Profile::Axmc => plan
            .entries
            .iter()
            .filter(|entry| entry.os.is_some())
            .map(|entry| vm_pool_from_entry(entry, image_name(plan)))
            .collect(),
    }
}

/// the settings of a diagnostics-enabled entry's evidence.
fn diagnostic_record(entry: &Entry) -> Option<DiagnosticRecord> {
    let directory = entry
        .diagnostic_directory
        .as_ref()
        .filter(|_| entry.diagnostics)?;
    Some(DiagnosticRecord {
        pool: entry.name.clone(),
        directory: directory.clone(),
        raw_records: entry.diagnostic_raw_records,
    })
}

/// the evidence settings of every diagnostics-enabled pool of `plan`, in order.
#[must_use]
pub fn diagnostic_records(plan: &Plan) -> Vec<DiagnosticRecord> {
    plan.entries.iter().filter_map(diagnostic_record).collect()
}

fn pool_from_entry(
    plan: &Plan,
    index: usize,
    entry: &Entry,
    image: &str,
) -> Result<PoolSpec, PlanError> {
    Ok(PoolSpec {
        path: entry.path.clone(),
        name: entry.name.clone(),
        scale_set: entry.scale_set.clone(),
        target: entry.target.clone(),
        slots: entry.slots,
        token_path: entry.token_path.as_ref().map(PathBuf::from),
        labels: entry.labels.to_vec(),
        cpus: format_cpu_count(entry.cpus),
        cpu_count: affinity_count(entry),
        cpu_offset: affinity_offset(&plan.entries, index),
        memory_gb: entry.memory_gb,
        disk_gb: None,
        volumes: entry.volumes.clone(),
        diagnostic: diagnostic_record(entry),
        image: image.to_string(),
        slot_offsets: (1..=entry.slots)
            .map(|slot| slot_offset(&plan.entries, index, slot))
            .collect(),
    })
}

/// a Linux pool of virtual machines: each slot's machine has all of the pool's
/// whole vCPUs and memory, so the job container's quota and affinity cover vCPUs 0
/// to `cpus` - 1 and its memory limit is the machine's.
fn vm_pool_from_entry(entry: &Entry, image: &str) -> Result<PoolSpec, PlanError> {
    Ok(PoolSpec {
        path: entry.path.clone(),
        name: entry.name.clone(),
        scale_set: entry.scale_set.clone(),
        target: entry.target.clone(),
        slots: entry.slots,
        token_path: entry.token_path.as_ref().map(PathBuf::from),
        labels: entry.labels.to_vec(),
        cpus: format_cpu_count(entry.cpus),
        cpu_count: affinity_count(entry),
        cpu_offset: 0,
        memory_gb: entry.memory_gb,
        disk_gb: entry.disk_gb,
        volumes: entry.volumes.clone(),
        diagnostic: diagnostic_record(entry),
        image: image.to_string(),
        slot_offsets: (1..=entry.slots).map(|_| 0).collect(),
    })
}

impl PoolSpec {
    /// the pool and its repository as a warning names them.
    #[must_use]
    pub fn describe(&self) -> String {
        format!("{} ({})", self.path, self.target)
    }

    /// the pool's slots, numbered from 1.
    #[must_use]
    pub fn slot_specs(&self) -> Vec<SlotSpec> {
        (1..=self.slots)
            .zip(&self.slot_offsets)
            .map(|(number, offset)| SlotSpec {
                pool: self.name.clone(),
                scale_set: self.scale_set.clone(),
                target: self.target.clone(),
                number,
                token_path: self.token_path.clone(),
                labels: self.labels.clone(),
                cpus: self.cpus.clone(),
                cpu_count: self.cpu_count,
                cpu_offset: *offset,
                memory_gb: self.memory_gb,
                disk_gb: self.disk_gb,
                mounts: self.volumes.iter().map(Mount::from).collect(),
                image: self.image.clone(),
                diagnostic: self.diagnostic.clone(),
            })
            .collect()
    }
}

impl SlotSpec {
    /// the runner and job container namespace; host and volume identity stays logical.
    #[must_use]
    pub fn runner_prefix(&self) -> &str {
        self.scale_set.as_deref().unwrap_or(&self.pool)
    }

    /// the name of the container that reads this slot's allowed CPUs.
    #[must_use]
    pub fn probe_name(&self) -> String {
        cpu_probe_name(&self.pool, self.number)
    }

    /// how the slot is named in a log line.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} slot {}", self.pool, self.number)
    }

    /// the host the slot's jobs run on.
    #[must_use]
    pub fn host_request(&self) -> HostRequest {
        HostRequest {
            host: JobHost {
                pool: self.pool.clone(),
                slot: self.number,
            },
            vcpus: self.cpu_count,
            memory_gb: self.memory_gb,
            disk_gb: self.disk_gb,
            diagnostic: self.diagnostic.is_some(),
        }
    }
}

/// no pool could be started, so there is nothing to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoPoolStartable;

impl fmt::Display for NoPoolStartable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("No repository could be started, so there is nothing to run.")
    }
}

impl std::error::Error for NoPoolStartable {}

pub(crate) fn skip(log: &dyn Log, board: &Board, pool: &PoolSpec, reason: &str) {
    log.warn(&format!(
        "{} is not started and gets no slots: {reason}",
        pool.describe()
    ));
    board.set_pool(&pool.name, PoolState::Skipped(reason.to_string()));
}

/// [`skip`] for a pool that is tried again and again: it warns only when `reason` is not
/// the one `before`, the pool's state ahead of this try, already gave.
pub(crate) fn skip_again(
    log: &dyn Log,
    board: &Board,
    pool: &PoolSpec,
    before: Option<&PoolState>,
    reason: &str,
) {
    if matches!(before, Some(PoolState::Skipped(said)) if said == reason) {
        board.set_pool(&pool.name, PoolState::Skipped(reason.to_string()));
    } else {
        skip(log, board, pool, reason);
    }
}

/// [`skip`]s each pool Marshal's lock refused, with what `remedy` says to do.
pub(crate) fn skip_refused(
    log: &dyn Log,
    board: &Board,
    refused: &[(PoolSpec, MarshalState)],
    remedy: Remedy,
) {
    for (pool, found) in refused {
        if let Some(reason) = found.refusal(remedy) {
            skip(log, board, pool, &reason);
        }
    }
}

/// admits one pool: reads its token from `tokens` and masks it in `log`, or skips the
/// pool with a warning that names why, and shows an admitted pool as waiting for
/// `engine`. Returns whether it was admitted.
pub fn admit_pool(
    pool: &PoolSpec,
    engine: &'static str,
    tokens: &dyn TokenSource,
    log: &dyn Log,
    board: &Board,
) -> bool {
    let token = tokens.admission_token(&pool.target, pool.token_path.as_deref(), log);
    admit_with_token(pool, engine, token, log, board)
}

pub(crate) fn admit_with_token(
    pool: &PoolSpec,
    engine: &'static str,
    token: Result<super::secret::Secret, String>,
    log: &dyn Log,
    board: &Board,
) -> bool {
    match token {
        Err(error) => {
            skip(log, board, pool, &format!("{}: {error}.", pool.path));
            false
        }
        Ok(token) => {
            log.mask(&token);
            board.set_pool(&pool.name, PoolState::WaitingForEngine(engine));
            true
        }
    }
}

/// the first step of preparing the pools, needing no engine: returns the pools
/// whose token file reads, skipping the others with a warning, and shows them as
/// waiting for `engine`; every token read is masked in `log`.
#[must_use]
pub fn admit_pools(
    pools: Vec<PoolSpec>,
    engine: &'static str,
    log: &dyn Log,
    board: &Board,
) -> Vec<PoolSpec> {
    pools
        .into_iter()
        .filter(|pool| admit_pool(pool, engine, &TokenFiles, log, board))
        .collect()
}

/// what preparing the admitted pools came to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preparation {
    /// the pools that can run.
    pub prepared: Vec<PoolSpec>,
    /// the pools left as they were because Marshal's lock was not free, with what the
    /// look at it found. none is marked skipped yet, since what there is to do differs
    /// between a start that is refused and a pool that waits.
    pub refused: Vec<(PoolSpec, MarshalState)>,
}

/// why a pool's stale containers were not cleared.
enum NotCleared {
    Marshal(MarshalState),
    /// the pool's containers could not be listed.
    Listing(String),
    Pool(String),
}

/// what preparing one pool came to.
pub(crate) enum Outcome {
    /// it can run.
    Ready,
    /// Marshal's lock was not free, so nothing more of it was removed or created, and it
    /// is not marked skipped yet.
    Refused(MarshalState),
    /// its containers could not be listed, for the reason given, so nothing was done
    /// and a later try may succeed; it is not marked skipped yet.
    Unlisted(String),
    /// it cannot run, and is marked skipped with a warning.
    Skipped,
}

/// removes `pool`'s stale containers and prepares its volumes.
pub(crate) async fn prepare_one<B: Backend>(
    backend: &B,
    pool: &PoolSpec,
    marshal: &MarshalLock,
    log: &dyn Log,
    board: &Board,
) -> Outcome {
    board.set_pool(&pool.name, PoolState::Preparing);
    let outcome = match clear_stale_containers(backend, pool, marshal, log, board).await {
        Ok(()) => backend
            .prepare_volumes(&pool.image, &pool.volumes)
            .await
            .map_err(|error| error.to_string()),
        Err(NotCleared::Marshal(found)) => return Outcome::Refused(found),
        Err(NotCleared::Listing(reason)) => return Outcome::Unlisted(reason),
        Err(NotCleared::Pool(reason)) => Err(reason),
    };
    match outcome {
        Ok(()) => {
            board.set_pool(&pool.name, PoolState::Running);
            Outcome::Ready
        }
        Err(reason) => {
            skip(log, board, pool, &reason);
            Outcome::Skipped
        }
    }
}

/// the second step, once the engine answers: removes each admitted pool's stale
/// containers, prepares its volumes, and returns the pools that can run and those
/// Marshal's lock refused, of which nothing was removed or created; a pool whose
/// stale containers cannot be listed, whose labelled one remains, or whose volumes
/// cannot be prepared is skipped with a warning, and it fails when no pool is left
/// either way.
pub async fn prepare_admitted<B: Backend>(
    backend: &B,
    admitted: Vec<PoolSpec>,
    marshal: &MarshalLock,
    log: &dyn Log,
    board: &Board,
) -> Result<Preparation, NoPoolStartable> {
    let mut preparation = Preparation::default();
    for pool in admitted {
        match prepare_one(backend, &pool, marshal, log, board).await {
            Outcome::Ready => preparation.prepared.push(pool),
            Outcome::Refused(found) => preparation.refused.push((pool, found)),
            Outcome::Unlisted(reason) => skip(log, board, &pool, &reason),
            Outcome::Skipped => {}
        }
    }
    if preparation.prepared.is_empty() && preparation.refused.is_empty() {
        return Err(NoPoolStartable);
    }
    Ok(preparation)
}

/// the containers of the pool's namespaces, its logical name's and its scale set's.
async fn list_leftovers<B: Backend>(
    backend: &B,
    pool: &PoolSpec,
) -> Result<PoolContainers, String> {
    let mut listing = backend
        .list_pool_containers(&pool.name)
        .await
        .map_err(|error| error.to_string())?;
    if let Some(alias) = pool
        .scale_set
        .as_deref()
        .filter(|alias| *alias != pool.name)
    {
        let aliased = backend
            .list_pool_containers(alias)
            .await
            .map_err(|error| error.to_string())?;
        listing.names.extend(aliased.names);
        listing.names.sort();
        listing.names.dedup();
        listing.diagnostic.extend(aliased.diagnostic);
        listing
            .marshal_diagnostic
            .extend(aliased.marshal_diagnostic);
    }
    Ok(listing)
}

/// removes the pool's own leftover containers; a labelled one the backend already
/// retains keeps its record and is left alone, and any other is never removed
/// without its export, so it is finalised, or with diagnostics off stopped and the
/// pool refused. a diagnostics container Marshal left is not touched and refuses
/// the pool, and a CPU probe it left is removed. Marshal's lock is looked at directly
/// before each removal and stop, and once it is not free nothing more is removed or
/// stopped, since a container that looks left over may then be one Marshal runs.
async fn clear_stale_containers<B: Backend>(
    backend: &B,
    pool: &PoolSpec,
    marshal: &MarshalLock,
    log: &dyn Log,
    board: &Board,
) -> Result<(), NotCleared> {
    let listing = list_leftovers(backend, pool).await;
    let look = || match marshal.state() {
        MarshalState::Free => Ok(()),
        found => Err(NotCleared::Marshal(found)),
    };
    // looked at after the listing and ahead of a listing that failed, so the pool
    // waits for Marshal rather than for a Start all
    look()?;
    let listing = listing.map_err(NotCleared::Listing)?;
    // a list of leftover hosts says nothing about the containers inside them.
    if !backend.deletes_leftovers_unexported() {
        board.reconcile_containers(&pool.name, pool.scale_set.as_deref(), &listing.names);
    }
    // the per-job probe path looks for this CLI's label only, so a probe Marshal
    // left would keep holding its slot's name
    for name in listing
        .marshal_probes
        .iter()
        .filter(|name| slot_of_probe_name(name).is_some_and(|(of, _)| of == pool.name))
    {
        look()?;
        remove_leftover(backend, name, log, board).await;
    }
    let mut left = Vec::new();
    let mut marshals = Vec::new();
    let mut undeleted = Vec::new();
    for name in listing.names.iter().filter(|name| {
        backend.is_own_name(&pool.name, name)
            || pool
                .scale_set
                .as_deref()
                .is_some_and(|alias| super::name::is_own_container_name(alias, name))
    }) {
        // checked first, so that no path below can stop, remove or adopt it
        if listing.marshal_diagnostic.contains(name) {
            marshals.push(name.clone());
            continue;
        }
        if backend.deletes_leftovers_unexported() {
            look()?;
            if !delete_leftover_host(backend, pool, name, log).await {
                undeleted.push(name.clone());
            } else {
                board.removed("vm", name);
            }
            continue;
        }
        if listing.diagnostic.contains(name) {
            if !backend.retained().contains(name) {
                left.push(name.clone());
            }
            continue;
        }
        look()?;
        remove_leftover(backend, name, log, board).await;
    }
    if !undeleted.is_empty() {
        return Err(NotCleared::Pool(format!(
            "Job VMs that an earlier run left could not be deleted ({}); entry startup refused. \
             Delete each with tart delete, then start again.",
            undeleted.join(", ")
        )));
    }
    // the export and removal of the labelled containers, or their stop
    if !left.is_empty() {
        look()?;
    }
    let own = match &pool.diagnostic {
        Some(record) => {
            finalize_left(backend, log, record, &left, board).await;
            backend.retained().set_unmanaged(&pool.name, Vec::new());
            Ok(())
        }
        None => refuse_left(backend, log, pool, left).await,
    };
    if marshals.is_empty() {
        own.map_err(NotCleared::Pool)
    } else {
        Err(NotCleared::Pool(refuse_marshal(log, &marshals)))
    }
}

/// removes a leftover container that holds no evidence; a failure is only warned.
async fn remove_leftover<B: Backend>(backend: &B, name: &str, log: &dyn Log, board: &Board) {
    log.warn(&format!(
        "Removing stale container '{name}' left over from an earlier run."
    ));
    if let Err(error) = backend
        .remove_containers(&[name.to_string()], STALE_REMOVE_BUDGET)
        .await
    {
        log.warn(&format!(
            "Failed to remove stale container '{name}': {error}"
        ));
    } else {
        board.removed("container", name);
    }
}

/// names each diagnostics container Marshal left, and returns why its pool is
/// refused. this CLI cannot export their evidence, so it leaves them as they are.
fn refuse_marshal(log: &dyn Log, names: &[String]) -> String {
    for name in names {
        log.warn(&format!(
            "Diagnostic container '{name}' that Marshal left is kept; it is not stopped or \
             removed."
        ));
    }
    "Marshal left diagnostic containers; entry startup refused, and they are kept. Recover \
     them by hand as \"Recover a diagnostic container that Marshal left\" in the Windows \
     Runner Host document describes."
        .to_string()
}

/// deletes a job host an earlier process left, without an export, because a host
/// that outlived its process is not trusted with a pool's evidence; a diagnostics-
/// enabled pool reports the gap that leaves; returns whether the host is gone, because
/// a pool whose leftover remains is not started, as with a labelled container.
async fn delete_leftover_host<B: Backend>(
    backend: &B,
    pool: &PoolSpec,
    name: &str,
    log: &dyn Log,
) -> bool {
    log.warn(&format!(
        "Deleting job VM '{name}' left over from an earlier run."
    ));
    if let Some(record) = &pool.diagnostic {
        warn_discarded(log, record, name);
    }
    match backend
        .remove_containers(&[name.to_string()], STALE_REMOVE_BUDGET)
        .await
    {
        Ok(()) => true,
        Err(error) => {
            log.warn(&format!("Failed to delete job VM '{name}': {error}"));
            false
        }
    }
}

/// retains the labelled containers an earlier process left with the pool's current
/// settings, and finalises them on one clock, reporting each one.
async fn finalize_left<B: Backend>(
    backend: &B,
    log: &dyn Log,
    record: &DiagnosticRecord,
    left: &[String],
    board: &Board,
) {
    if left.is_empty() {
        return;
    }
    let retained = backend.retained();
    for name in left {
        retained.adopt(name, record);
    }
    let claims = left
        .iter()
        .filter_map(|name| retained.claim(name))
        .collect();
    for acted in finalize_claimed(backend, log, claims, StopClock::at(Instant::now())).await {
        let removed = if acted.finalized.removed {
            board.removed("container", &acted.name);
            "removed"
        } else {
            "not removed"
        };
        // the gap itself is already warned by the finalisation
        let export = if gap_text(acted.finalized.export).is_none() {
            "exported"
        } else {
            "export gap"
        };
        log.info(&format!(
            "Diagnostic container {} that an earlier run left: {export}, {removed}.",
            acted.name
        ));
    }
}

/// gives the labelled containers of a pool with diagnostics off a bounded stop and
/// refuses the pool, leaving them to the manual recovery.
async fn refuse_left<B: Backend>(
    backend: &B,
    log: &dyn Log,
    pool: &PoolSpec,
    left: Vec<String>,
) -> Result<(), String> {
    backend.retained().set_unmanaged(&pool.name, left.clone());
    if left.is_empty() {
        return Ok(());
    }
    let stop = StopRequest {
        names: left.clone(),
        grace: STOP_GRACE,
        budget: STOP_WITHIN,
    };
    if let Err(error) = backend.stop_containers(&stop).await {
        log.warn(&format!(
            "Stopping the labelled containers of {} failed: {error}",
            pool.describe()
        ));
    }
    for name in &left {
        log.warn(&format!(
            "Diagnostic evidence retained after disabling; deletion refused for '{name}'. \
             Explicit private recovery and cleanup are required before this entry can start."
        ));
    }
    Err(
        "Marked diagnostic containers remain after disabling; entry startup refused. \
         Recover them by hand as \"Recover before disabling diagnostics\" in the Windows \
         Runner Host document describes."
            .to_string(),
    )
}
