//! the runtime core `start` runs: it prepares the pools, checks their image once
//! Docker answers, and runs every slot's loop until the stop is asked for.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;
use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::image::check::{ImageCheck, freshness_warnings};
use crate::image::macos_base::MACOS_BASE;
use crate::image::macos_golden;
use crate::instance::marshal::{MarshalLock, RETRY_EVERY, Remedy};
use crate::profile::Os;
use crate::runtime::backend::Backend;
use crate::runtime::board::{Board, StartCheck};
use crate::runtime::clock::Clock;
use crate::runtime::image::check_images;
use crate::runtime::log::Log;
use crate::runtime::pool::{
    NoPoolStartable, Outcome, PoolSpec, Preparation, SlotSpec, admit_pools, image_name,
    pools_from_plan, prepare_admitted, prepare_one, skip_again, skip_refused,
};
use crate::runtime::registration::Registrar;
use crate::runtime::select::Runtime;
use crate::runtime::worker::{run_slot, wait_for_stop};
use crate::validate::Plan;

use super::lifecycle::{Core, CoreFailure, Ending};

/// the pools of the plan on one backend, with their state on a board of their own.
pub struct RuntimeCore<'a, B, K, R> {
    backend: &'a B,
    clock: &'a K,
    registrar: &'a R,
    log: &'a dyn Log,
    marshal: MarshalLock,
    board: Board,
    running: Cell<bool>,
}

impl<'a, B: Backend, K: Clock, R: Registrar> RuntimeCore<'a, B, K, R> {
    #[must_use]
    pub fn new(
        backend: &'a B,
        clock: &'a K,
        registrar: &'a R,
        log: &'a dyn Log,
        marshal: MarshalLock,
    ) -> Self {
        Self {
            backend,
            clock,
            registrar,
            log,
            marshal,
            board: Board::default(),
            running: Cell::new(false),
        }
    }

    /// looks at Marshal's lock, admits the pools, waits for Docker, checks the image,
    /// and prepares the pools, in that order, so no pool is prepared for an image that
    /// cannot run. a lock held by the end of the wait is reported ahead of the image,
    /// and a run of which every pool it could start was refused for the lock fails.
    async fn prepare(&self, pools: Vec<PoolSpec>, image: &str) -> Result<Preparation, CoreFailure> {
        refuse_for_marshal(&self.marshal)?;
        let admitted = admit_pools(pools, self.backend.engine_name(), self.log, &self.board);
        if admitted.is_empty() {
            return Err(failure(NoPoolStartable.to_string(), Ending::NothingToRun));
        }
        self.backend.wait_until_available().await;
        if let Err(refused) = self.verify_image(image).await {
            refuse_for_marshal(&self.marshal)?;
            return Err(refused);
        }
        let preparation =
            prepare_admitted(self.backend, admitted, &self.marshal, self.log, &self.board)
                .await
                .map_err(|NoPoolStartable| {
                    failure(NoPoolStartable.to_string(), Ending::NothingToRun)
                })?;
        refuse_when_all_refused(&preparation, self.log, &self.board)?;
        Ok(preparation)
    }

    /// waits for Marshal's lock to be free and for the engine to answer, prepares
    /// `pool`, and runs its slots until the stop. a lock taken again meanwhile, or
    /// containers that cannot be listed, start the wait over, warned of only when the
    /// reason is another one than before.
    async fn run_once_free(&self, pool: PoolSpec, mut stop: watch::Receiver<bool>) {
        loop {
            tokio::select! {
                biased;
                () = wait_for_stop(&mut stop) => return,
                () = self.clock.sleep(RETRY_EVERY) => {}
            }
            if !self.marshal.is_free() {
                continue;
            }
            tokio::select! {
                biased;
                () = wait_for_stop(&mut stop) => return,
                () = self.backend.wait_until_available() => {}
            }
            if !self.marshal.is_free() {
                continue;
            }
            let before = self.board.pool_state(&pool.name);
            let outcome = tokio::select! {
                biased;
                () = wait_for_stop(&mut stop) => return,
                outcome = prepare_one(
                    self.backend,
                    &pool,
                    &self.marshal,
                    self.log,
                    &self.board,
                ) => outcome,
            };
            let waits = match outcome {
                Outcome::Ready => break,
                Outcome::Refused(found) => found.refusal(Remedy::Wait),
                Outcome::Unlisted(reason) => Some(reason),
                // the preparation has said why the pool is skipped
                Outcome::Skipped => return,
            };
            if let Some(reason) = waits {
                skip_again(self.log, &self.board, &pool, before.as_ref(), &reason);
            }
        }
        let slots = pool.slot_specs();
        run_all(self.workers(&slots, &stop)).await;
    }

    fn workers<'w>(
        &'w self,
        slots: &'w [SlotSpec],
        stop: &watch::Receiver<bool>,
    ) -> Vec<Worker<'w>> {
        slots
            .iter()
            .map(|slot| {
                Box::pin(run_slot(
                    slot,
                    self.backend,
                    self.clock,
                    self.registrar,
                    self.log,
                    &self.board,
                    stop.clone(),
                )) as Worker<'w>
            })
            .collect()
    }

    /// checks the image until the engine answers the check, then logs its freshness
    /// warnings, or fails when it cannot run jobs.
    async fn verify_image(&self, image: &str) -> Result<(), CoreFailure> {
        verify_image(self.backend, self.clock, self.log, &self.board, image).await
    }
}

/// checks the image until the engine answers the check, then logs its freshness
/// warnings and those of the golden macOS VM, or fails when it cannot run jobs.
pub(crate) async fn verify_image<B: Backend, K: Clock>(
    backend: &B,
    clock: &K,
    log: &dyn Log,
    board: &Board,
    image: &str,
) -> Result<(), CoreFailure> {
    loop {
        let begun = Instant::now();
        let check = check_images(backend, board, image).await;
        board.record_start_check(StartCheck {
            begun,
            image: image.to_string(),
            check: check.clone(),
            golden_macos: backend.golden_macos(),
        });
        if let Some(refusal) = check
            .refusal(image)
            .or_else(|| backend.golden_macos_refusal())
        {
            return Err(failure(refusal, Ending::ImageRefused));
        }
        let ImageCheck::Unavailable(reason) = check else {
            for warning in freshness_warnings(&check, clock.now()) {
                log.warn(&format!("Image freshness: {warning}."));
            }
            if let Some(golden) = backend.golden_macos() {
                let fields =
                    macos_golden::status_fields(golden.as_deref(), &MACOS_BASE, clock.now());
                for (_, warning) in fields.iter().filter(|(field, _)| *field == "warning") {
                    log.warn(&format!("Golden macOS VM freshness: {warning}."));
                }
            }
            return Ok(());
        };
        let interval = backend.engine_poll_interval();
        log.warn(&format!(
            "{reason}, so the image {image} is checked again in {} s.",
            interval.as_secs()
        ));
        clock.sleep(interval).await;
        backend.wait_until_available().await;
    }
}

/// empties the board when a run of the core ends, however it ends.
struct Cleared<'a>(&'a Board, &'a Cell<bool>);

impl Drop for Cleared<'_> {
    fn drop(&mut self) {
        self.0.clear();
        self.1.set(false);
    }
}

pub(crate) fn failure(message: String, ending: Ending) -> CoreFailure {
    CoreFailure {
        message,
        containers: Vec::new(),
        ending,
    }
}

/// fails the run when Marshal's lock is not free.
pub(crate) fn refuse_for_marshal(marshal: &MarshalLock) -> Result<(), CoreFailure> {
    match marshal.refusal(Remedy::Start) {
        Some(refusal) => Err(failure(refusal, Ending::MarshalRefused)),
        None => Ok(()),
    }
}

/// fails the run when every pool it could prepare was refused for Marshal's lock, and
/// marks each skipped; while another pool runs, a refused one waits instead.
pub(crate) fn refuse_when_all_refused(
    preparation: &Preparation,
    log: &dyn Log,
    board: &Board,
) -> Result<(), CoreFailure> {
    if preparation.prepared.is_empty()
        && let Some((_, found)) = preparation.refused.first()
        && let Some(refusal) = found.refusal(Remedy::Start)
    {
        skip_refused(log, board, &preparation.refused, Remedy::Start);
        return Err(failure(refusal, Ending::MarshalRefused));
    }
    Ok(())
}

type Worker<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

/// runs every worker to its end, polling each that has not ended whenever one wakes.
async fn run_all(mut workers: Vec<Worker<'_>>) {
    std::future::poll_fn(|context| {
        workers.retain_mut(|worker| worker.as_mut().poll(context).is_pending());
        if workers.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

impl<B: Backend, K: Clock, R: Registrar> Core for RuntimeCore<'_, B, K, R> {
    async fn run(&self, plan: &Plan, mut stop: watch::Receiver<bool>) -> Result<(), CoreFailure> {
        self.backend.use_plan(plan);
        self.board.clear();
        if !plan.entries.iter().any(|entry| entry.os == Some(Os::Macos)) {
            self.board.forget_macos();
        }
        self.running.set(true);
        let _cleared = Cleared(&self.board, &self.running);
        let pools =
            pools_from_plan(plan).map_err(|error| failure(error.to_string(), Ending::Ordinary))?;
        let image = image_name(plan);
        self.board.expect_image(image);
        let Preparation { prepared, refused } = tokio::select! {
            prepared = self.prepare(pools, image) => prepared?,
            () = wait_for_stop(&mut stop) => return Ok(()),
        };
        skip_refused(self.log, &self.board, &refused, Remedy::Wait);
        let slots: Vec<_> = prepared.iter().flat_map(|pool| pool.slot_specs()).collect();
        let mut workers = self.workers(&slots, &stop);
        for (pool, _) in refused {
            workers.push(Box::pin(self.run_once_free(pool, stop.clone())));
        }
        run_all(workers).await;
        Ok(())
    }

    async fn check_image(&self, plan: &Plan) -> Result<(), String> {
        let image = image_name(plan);
        let check = check_images(self.backend, &self.board, image).await;
        if let ImageCheck::Unavailable(reason) = &check {
            self.log.warn(&format!(
                "{reason}, so the image {image} is checked once Docker answers."
            ));
        }
        check
            .refusal(image)
            .or_else(|| self.backend.golden_macos_refusal())
            .map_or(Ok(()), Err)
    }

    fn check_marshal(&self) -> Result<(), String> {
        self.marshal.refusal(Remedy::Start).map_or(Ok(()), Err)
    }

    async fn check_prerequisites(&self, plan: &Plan, each_read: Duration) -> Result<(), String> {
        self.backend.use_plan(plan);
        let runs_vms = plan
            .entries
            .iter()
            .any(|entry| Runtime::of_pool(plan.profile, entry.os) == Some(Runtime::TartVm));
        if runs_vms {
            self.backend.check_prerequisites(each_read).await
        } else {
            Ok(())
        }
    }

    fn report(&self) -> Vec<(&'static str, String)> {
        let mut fields = if self.running.get() {
            self.board.fields()
        } else {
            Vec::new()
        };
        fields.extend(self.board.image_fields(self.clock.now()));
        fields.extend(
            self.backend
                .prerequisite_warnings()
                .into_iter()
                .map(|warning| ("warning", warning)),
        );
        fields
    }
}

#[cfg(test)]
mod tests {
    use crate::runtime::fake::{FakeBackend, FakeClock, MemoryLog};

    use super::*;

    #[tokio::test]
    async fn a_refused_check_has_recorded_the_golden_macos_vm_it_found_missing() {
        let backend = FakeBackend::default();
        backend.state.borrow_mut().golden_macos = Some(None);
        backend
            .state
            .borrow_mut()
            .image_answers
            .push_back(ImageCheck::Missing);
        let board = Board::default();
        let clock = FakeClock::at(0);
        let log = MemoryLog::default();
        let refused = verify_image(&backend, &clock, &log, &board, "image").await;
        assert!(refused.is_err());
        assert_eq!(board.macos_golden(), Some(None));
    }

    #[tokio::test]
    async fn a_start_check_carries_the_newest_golden_macos_vm() {
        let backend = FakeBackend::default();
        let newest = Some(Some("newest".to_string()));
        backend.state.borrow_mut().golden_macos = newest.clone();
        backend
            .state
            .borrow_mut()
            .image_answers
            .push_back(ImageCheck::NoLinuxPool);
        let board = Board::default();
        let clock = FakeClock::at(0);
        let log = MemoryLog::default();
        let checked = verify_image(&backend, &clock, &log, &board, "image").await;
        assert!(checked.is_ok());
        let found = board.take_start_check().expect("a recorded check");
        assert_eq!(
            (found.image.as_str(), found.check, found.golden_macos),
            ("image", ImageCheck::NoLinuxPool, newest)
        );
    }
}
