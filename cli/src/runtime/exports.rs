//! the exporter child as a backend runs it: this CLI run again as `crewshed export`,
//! with a liveness pipe as its standard input, closing which ends it, so it can kill
//! its own clients first; both backends share it, and only the client and the
//! environment the command gets differ; `docs/core/diagnostics.md` describes it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::time::Instant;

use crate::diagnostics::{ADMITTED, BUNDLES, ExportRequest, outcome_of_exit};

use super::backend::{BundleCount, DiagnosticRecord, ExportOutcome, Exported};
use super::docker_args::JIT_VARIABLE;

/// how long an exporter gets to end after its liveness pipe closes at the export
/// deadline, before it is killed.
pub const EXPORTER_TERMINATION: Duration = Duration::from_secs(1);

const MAX_EXPORTER_LINE_BYTES: u64 = 64;

type Destination = (String, (u64, u64));
type Admission = tokio::sync::Mutex<()>;

/// a backend's exporter children and the admission locks of the sinks they write.
pub(crate) struct Exports {
    /// the program run as the exporter child: this CLI; without one, every export
    /// fails, and its container is still removed.
    program: Option<PathBuf>,
    /// the checkout every sink must lie outside, when one was found.
    checkout: Option<PathBuf>,
    admissions: RefCell<BTreeMap<Destination, Weak<Admission>>>,
}

impl Exports {
    pub fn new(program: Option<PathBuf>, checkout: Option<PathBuf>) -> Self {
        Self {
            program,
            checkout,
            admissions: RefCell::new(BTreeMap::new()),
        }
    }

    // the worker checks the folder before sending its identity. unrelated folders
    // do not wait on each other, even when one of them never answers.
    fn admission(&self, pool: &str, id: (u64, u64)) -> Arc<Admission> {
        let mut locks = self.admissions.borrow_mut();
        locks.retain(|_, lock| lock.strong_count() > 0);
        let entry = locks.entry((pool.to_string(), id)).or_default();
        entry.upgrade().unwrap_or_else(|| {
            let lock = Arc::new(Admission::new(()));
            *entry = Arc::downgrade(&lock);
            lock
        })
    }

    /// the exporter request for `record`'s sink; no `container` only counts its
    /// bundles, and a `vm` reads the container's evidence through that VM's guest
    /// agent.
    pub fn request(
        &self,
        record: &DiagnosticRecord,
        container: Option<String>,
        vm: Option<String>,
        deadline: Instant,
    ) -> ExportRequest {
        ExportRequest {
            pool: record.pool.clone(),
            container,
            vm,
            directory: record.directory.clone(),
            raw_records: record.raw_records,
            checkout: self.checkout.clone(),
            deadline: deadline.saturating_duration_since(Instant::now()),
        }
    }

    /// the command that runs the exporter child for `request` with `client`, without
    /// the JIT variable and with a liveness pipe as its standard input; its standard
    /// error is this process's, and it writes only a panic's location there; on
    /// Windows it has a process group and no console window of its own. `None` when
    /// the backend has no program to run.
    pub fn command(&self, request: &ExportRequest, client: &OsStr) -> Option<Command> {
        let mut command = Command::new(self.program.as_ref()?);
        let mut arguments = request.arguments(client);
        if request.container.is_some() {
            arguments.insert(1, "--wait-for-admission".into());
        }
        command
            .args(arguments)
            .env_remove(JIT_VARIABLE)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(false);
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(any(windows, test))]
        super::docker::apply_creation_flags(&mut command);
        Some(command)
    }

    /// runs the exporter child `command` starts until it ends or `deadline` passes;
    /// the lock is released once the child has created the bundle or ended.
    pub async fn run(&self, command: Option<Command>, deadline: Instant, pool: &str) -> Exported {
        self.observe(command, deadline, Some(pool), &mut None).await
    }

    pub async fn count(&self, command: Option<Command>, deadline: Instant) -> Option<BundleCount> {
        let mut sink = None;
        let result = self.observe(command, deadline, None, &mut sink).await;
        result
            .bundles
            .filter(|_| result.outcome == ExportOutcome::Complete)
            .map(|bundles| BundleCount { bundles, sink })
    }

    async fn observe(
        &self,
        command: Option<Command>,
        deadline: Instant,
        pool: Option<&str>,
        sink: &mut Option<(u64, u64)>,
    ) -> Exported {
        let Some(mut child) = command.and_then(|mut command| command.spawn().ok()) else {
            return Exported::FAILED;
        };
        let mut liveness = child.stdin.take();
        let mut admission = None;
        let stdout = child.stdout.take();
        let (admitted, bundles) = (Cell::new(false), Cell::new(None));
        let reading = async {
            if let Some(stdout) = stdout {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut line = Vec::new();
                    let read = (&mut reader)
                        .take(MAX_EXPORTER_LINE_BYTES)
                        .read_until(b'\n', &mut line)
                        .await
                        .unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim_end();
                    if text == ADMITTED {
                        admitted.set(true);
                        admission.take();
                    } else if let Some(count) = text.strip_prefix(BUNDLES) {
                        bundles.set(count.parse().ok());
                    } else if let Some(id) = text.strip_prefix(crate::diagnostics::SINK_ID) {
                        *sink = id.split_once(' ').and_then(|(volume, directory)| {
                            Some((volume.parse().ok()?, directory.parse().ok()?))
                        });
                        if let Some(pool) = pool {
                            let id = (*sink)?;
                            admission = Some(self.admission(pool, id).lock_owned().await);
                            liveness
                                .as_mut()?
                                .write_all(&[crate::diagnostics::PERMIT])
                                .await
                                .ok()?;
                        }
                    }
                }
            }
            child.wait().await.ok()
        };
        let outcome = match tokio::time::timeout_at(deadline, reading).await {
            Ok(Some(status)) => outcome_of_exit(status.code()),
            Ok(None) | Err(_) => {
                drop(liveness);
                if tokio::time::timeout(EXPORTER_TERMINATION, child.wait())
                    .await
                    .is_err()
                {
                    let _ = child.kill().await;
                }
                ExportOutcome::Failed
            }
        };
        Exported {
            outcome,
            admitted: admitted.get(),
            bundles: bundles.get(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::runtime::docker::applied;

    #[test]
    fn the_exporter_builder_applies_create_new_process_group_and_create_no_window() {
        let exports = Exports::new(Some(PathBuf::from("crewshed")), None);
        let request = ExportRequest {
            pool: "pool".to_string(),
            container: None,
            vm: None,
            directory: "sink".to_string(),
            raw_records: false,
            checkout: None,
            deadline: Duration::from_secs(1),
        };
        applied::take();
        assert!(exports.command(&request, OsStr::new("docker")).is_some());
        assert_eq!(
            applied::take(),
            Some(0x0000_0200 | 0x0800_0000),
            "CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW"
        );
    }
}
