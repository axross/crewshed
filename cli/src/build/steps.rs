//! the `docker` steps of `build`, and what a stop does at each of them; the configured
//! name changes only at the commit, the final retag, so a stop before it keeps the
//! previous image; see `docs/core/build-images.md`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::future::Future;
use std::pin::pin;
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::image::check::{ImageLabels, checked_reference};
use crate::instance::marshal::{MarshalLock, Remedy};
use crate::runtime::docker::client_command;
use crate::runtime::docker_args::{image_inspect_arguments, image_list_arguments, info_arguments};
use crate::runtime::log::Log;
use crate::runtime::scrub::scrub_error_text;

use super::account::{
    Failure, FailureCause, ImageAccount, ImageEnd, ImageOutcome, Stage, Tracker, cut_tool_text,
};
use super::arguments::{
    build_arguments, image_remove_arguments, is_temporary_tag, leftover_list_arguments,
    prune_arguments, tag_arguments, temporary_tag,
};

/// the time bounds of `build`, none for the build itself, which takes minutes and
/// ends on a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildLimits {
    /// Docker must answer `docker info` within this, or nothing is built.
    pub docker_answer: Duration,
    /// a bound on every other client, a stop aside.
    pub command_budget: Duration,
    /// how long a retag under way may still finish.
    pub tag_grace_after_stop: Duration,
    /// how long reading back the configured name, after a retag that did not
    /// succeed, may take, both of its calls together.
    pub commit_inspect: Duration,
    /// how long `info` has to answer after a failed build, to tell whether Docker
    /// still does.
    pub answer_after_failure: Duration,
    /// the temporary tag is removed within this.
    pub removal_by_after_stop: Duration,
}

impl Default for BuildLimits {
    fn default() -> Self {
        Self {
            docker_answer: Duration::from_secs(30),
            command_budget: Duration::from_secs(120),
            tag_grace_after_stop: Duration::from_secs(5),
            commit_inspect: Duration::from_secs(4),
            answer_after_failure: Duration::from_secs(5),
            removal_by_after_stop: Duration::from_secs(26),
        }
    }
}

/// writes each line `reader` yields to the log as a build line, and keeps the last
/// few, with the log's masks applied, for the error of a failed build; a line longer
/// than [`BUILD_LINE_BYTES`] is cut before any masked value the cut would split,
/// marked with `...`, and the rest of it dropped, so it is logged once and no part of
/// a masked value is kept.
async fn forward_lines<R: AsyncRead + Unpin>(
    reader: R,
    log: &dyn Log,
    tail: &RefCell<VecDeque<String>>,
) {
    let mut reader = BufReader::new(reader);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        let mut limited = (&mut reader).take(BUILD_LINE_BYTES);
        match limited.read_until(b'\n', &mut bytes).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let reached_limit = bytes.last() != Some(&b'\n') && bytes.len() as u64 == BUILD_LINE_BYTES;
        let dropped = reached_limit && drop_rest_of_line(&mut reader).await.unwrap_or(false);
        if dropped {
            bytes.truncate(bytes.len() - log.held_back(&bytes));
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut line = text.trim_end_matches(['\r', '\n']).to_string();
        if dropped {
            line.push_str("...");
        } else if line.trim().is_empty() {
            continue;
        }
        log.info(&format!("docker build: {line}"));
        let mut tail = tail.borrow_mut();
        if tail.len() == BUILD_TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(cut_line(&log.masks().apply(line.trim())));
    }
}

/// reads and discards the rest of the current line, up to and including its newline or
/// the end of the output, in the reader's own buffer; true when any of it came before
/// the newline.
async fn drop_rest_of_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> std::io::Result<bool> {
    let mut dropped = false;
    loop {
        let buffered = reader.fill_buf().await?;
        if buffered.is_empty() {
            return Ok(dropped);
        }
        if let Some(newline) = buffered.iter().position(|byte| *byte == b'\n') {
            reader.consume(newline + 1);
            return Ok(dropped || newline > 0);
        }
        dropped = true;
        let all = buffered.len();
        reader.consume(all);
    }
}

/// cuts a line kept for the error to [`BUILD_TAIL_LINE_CHARS`] characters, after its
/// masks were applied, so no part of a masked value survives the cut.
fn cut_line(line: &str) -> String {
    let mut chars = line.chars();
    let mut kept: String = chars.by_ref().take(BUILD_TAIL_LINE_CHARS).collect();
    if chars.next().is_some() {
        kept.push_str("...");
    }
    kept
}

/// where the output of `docker build` goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildOutput {
    /// the program's own standard output and error, which is what `build` shows.
    Inherit,
    /// each line goes through the log, so its masks apply, and the last few lines go
    /// into the error of a failed build.
    Log,
}

/// the longest line of a build's output the log keeps; a longer line is cut here, or
/// before a masked value the cut would split, and marked with `...`, and the rest of
/// it is dropped.
const BUILD_LINE_BYTES: u64 = 8 * 1024;

/// the last lines of a failed build's output the error carries.
const BUILD_TAIL_LINES: usize = 5;

/// the longest each of those lines is kept, so the five of them and the message
/// before them fit the error's 500 characters, and the newest line is not the one cut.
const BUILD_TAIL_LINE_CHARS: usize = 70;

struct Output {
    succeeded: bool,
    stdout: String,
    stderr: String,
}

impl Output {
    fn text(&self) -> String {
        scrub_error_text(&format!("{} {}", self.stdout, self.stderr), "")
    }
}

enum Stoppable<T> {
    Done(T),
    Stopped,
}

/// how much of the client's error a failed tag's verdict carries.
const TAG_ERROR_CHARS: usize = 160;

/// what the configured name holds after a commit.
enum Held {
    /// the image this build built.
    Built,
    /// another image.
    Previous,
    /// no image at all.
    Nothing,
}

/// the cause of a client that gave no answer where Docker has to: one that cannot
/// start is a host without Docker, and any other failure is Docker not answering.
fn unanswered(failure: &Failure) -> FailureCause {
    match failure.cause {
        FailureCause::HostUnsupported => FailureCause::HostUnsupported,
        _ => FailureCause::DockerUnreachable,
    }
}

/// `reference` in the short form Docker's listing matches: without the Docker Hub
/// domain and its `library/` namespace. Before Engine 29.5 the filter of
/// `docker image ls` matches no longer form, and a listing by one finds nothing.
fn familiar_reference(reference: &str) -> &str {
    let path = ["docker.io/", "index.docker.io/"]
        .iter()
        .find_map(|domain| reference.strip_prefix(domain))
        .unwrap_or(reference);
    path.strip_prefix("library/")
        .filter(|name| !name.contains('/'))
        .unwrap_or(path)
}

/// one build of `image` from `context`.
pub struct Steps<'a> {
    pub program: OsString,
    /// variables added to every client's environment.
    pub environment: Vec<(OsString, OsString)>,
    pub image: &'a str,
    /// the archive streamed to `docker build -`.
    pub context: Vec<u8>,
    pub log: &'a dyn Log,
    pub limits: BuildLimits,
    pub output: BuildOutput,
    /// Marshal's lock, looked at before each leftover tag is removed and before the
    /// image tag moves.
    pub marshal: &'a MarshalLock,
    /// when a stop was asked for; it is set once.
    pub stop: watch::Receiver<Option<Instant>>,
    /// told the image's account at the start and at each change.
    pub report: &'a dyn Fn(&ImageAccount),
}

pub(super) fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Steps<'_> {
    /// runs the build until the configured name holds the new image. The error says
    /// why the build failed and what the name holds, which after a retag that did not
    /// succeed can be the new image.
    pub async fn run(&self) -> Result<(), String> {
        let account = Tracker::new(self.image, self.report);
        account.stage(Stage::Checking);
        let info = info_arguments();
        let answered = match self
            .stoppable(tokio::time::timeout(
                self.limits.docker_answer,
                self.output_of(&info),
            ))
            .await
        {
            Stoppable::Stopped => return self.abort_before_commit(&account, None).await,
            Stoppable::Done(answered) => answered,
        };
        let failed = match answered {
            Ok(Ok(output)) if output.succeeded => None,
            Ok(Ok(output)) => Some((FailureCause::DockerUnreachable, output.text())),
            Ok(Err(failure)) => Some((unanswered(&failure), failure.message)),
            Err(_) => {
                return Err(account.failed(
                    FailureCause::DockerUnreachable,
                    format!(
                        "Docker did not answer within {} s, so nothing was built",
                        self.limits.docker_answer.as_secs()
                    ),
                ));
            }
        };
        if let Some((cause, reason)) = failed {
            let message = if self.output == BuildOutput::Log {
                format!("Docker could not report its state ({reason}), so nothing was built")
            } else {
                format!("`docker info` failed ({reason}), so nothing was built")
            };
            return Err(account.failed(cause, message));
        }
        if let Stoppable::Stopped = self.stoppable(self.remove_leftovers()).await {
            return self.abort_before_commit(&account, None).await;
        }
        let now = SystemTime::now();
        let temporary = temporary_tag(self.image, now);
        let built = unix_seconds(now);
        account.stage(Stage::Building);
        self.log
            .info(&format!("Building under the temporary tag {temporary}."));
        match self.stoppable(self.build_image(&temporary, built)).await {
            Stoppable::Stopped => {
                return self.abort_before_commit(&account, Some(&temporary)).await;
            }
            Stoppable::Done(Ok(())) => {}
            Stoppable::Done(Err(failure)) => {
                let cause = match failure.cause {
                    FailureCause::Other => self.cause_of_failed_build().await,
                    cause => cause,
                };
                let message = account.failed(
                    cause,
                    format!(
                        "the build failed ({}), so {} keeps its previous image",
                        failure.message, self.image
                    ),
                );
                self.remove_temporary(&temporary).await;
                return Err(message);
            }
        }
        if self.stop.borrow().is_some() {
            return self.abort_before_commit(&account, Some(&temporary)).await;
        }
        // looked at directly before the tag moves, as Marshal may have started during
        // the build
        if let Some(refusal) = self.marshal.refusal(Remedy::Build) {
            let message = account.failed(
                FailureCause::Marshal,
                format!("{} keeps its previous image, since {refusal}", self.image),
            );
            self.remove_temporary(&temporary).await;
            return Err(message);
        }
        account.stage(Stage::Committing);
        match self.retag(&temporary, built, &account).await {
            Ok(()) => {
                // nothing after the commit can fail the image
                account.end(ImageEnd::Succeeded);
                account.stage(Stage::Cleaning);
                self.after_commit(&temporary).await;
                Ok(())
            }
            Err(end) => {
                let message = account.end(end);
                self.remove_temporary(&temporary).await;
                Err(message)
            }
        }
    }

    /// completes when a stop is asked for, with its time.
    async fn stopped(&self) -> Instant {
        super::stop_requested(&self.stop).await
    }

    /// runs `work` until it ends or a stop is asked for, which drops it, killing the
    /// client it runs.
    async fn stoppable<T>(&self, work: impl Future<Output = T>) -> Stoppable<T> {
        tokio::select! {
            biased;
            _ = self.stopped() => Stoppable::Stopped,
            done = work => Stoppable::Done(done),
        }
    }

    /// runs `work` to its end, but once a stop is asked for only until `after_stop`
    /// from it.
    async fn within_stop_budget<T>(
        &self,
        work: impl Future<Output = Result<T, String>>,
        after_stop: Duration,
    ) -> Result<T, String> {
        let mut work = pin!(work);
        tokio::select! {
            biased;
            done = &mut work => done,
            at = self.stopped() => tokio::time::timeout_at(at + after_stop, &mut work)
                .await
                .unwrap_or_else(|_| Err("the stop's time ran out".to_string())),
        }
    }

    /// runs a client to its end within `budget` and returns what it printed.
    async fn capture(&self, arguments: &[String], budget: Duration) -> Result<Output, Failure> {
        tokio::time::timeout(budget, self.output_of(arguments))
            .await
            .map_err(|_| {
                Failure::from(format!(
                    "the docker client did not finish within {} s",
                    budget.as_secs()
                ))
            })?
    }

    /// runs a client to its end and returns what it printed.
    async fn output_of(&self, arguments: &[String]) -> Result<Output, Failure> {
        let mut command = client_command(&self.program, &self.environment, arguments);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = command.spawn().map_err(|error| not_started(&error))?;
        let output = child
            .wait_with_output()
            .await
            .map_err(|error| format!("the docker client failed: {error}"))?;
        Ok(Output {
            succeeded: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    async fn checked(&self, arguments: &[String]) -> Result<Output, String> {
        let output = self
            .capture(arguments, self.limits.command_budget)
            .await
            .map_err(|failure| failure.message)?;
        if output.succeeded {
            Ok(output)
        } else {
            Err(output.text())
        }
    }

    /// removes the temporary tags of this repository that a killed `build` left; a
    /// failure is a warning. Once Marshal's lock is not free, the rest are left.
    async fn remove_leftovers(&self) {
        let listed = match self.checked(&leftover_list_arguments(self.image)).await {
            Ok(listed) => listed,
            Err(reason) => {
                self.log.warn(&format!(
                    "Leftover temporary tags could not be listed ({reason}); the next build tries again."
                ));
                return;
            }
        };
        for reference in listed
            .stdout
            .lines()
            .map(str::trim)
            .filter(|reference| is_temporary_tag(self.image, reference))
        {
            if !self.marshal.is_free() {
                self.log.info(&format!(
                    "The temporary tag {reference} is left, with any after it, since Marshal's \
                     lock is not free."
                ));
                return;
            }
            self.log.info(&format!(
                "Removing the temporary tag {reference}, left by an earlier build."
            ));
            if let Err(reason) = self.checked(&image_remove_arguments(reference)).await {
                self.log.warn(&format!(
                    "The temporary tag {reference} could not be removed ({reason}); the next build tries again."
                ));
            }
        }
    }

    /// runs the one `docker build`, streaming the context to its standard input and
    /// its output to the terminal or the log.
    async fn build_image(&self, temporary: &str, built: u64) -> Result<(), Failure> {
        let mut command = client_command(
            &self.program,
            &self.environment,
            &build_arguments(temporary, built),
        );
        let logged = self.output == BuildOutput::Log;
        command.stdin(Stdio::piped());
        if logged {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
        } else {
            command.stdout(Stdio::inherit()).stderr(Stdio::inherit());
        }
        let mut child = command.spawn().map_err(|error| not_started(&error))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let context = &self.context;
        // a client that ends early closes the pipe; its exit code says why
        let feed = async move {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(context).await;
                let _ = stdin.shutdown().await;
            }
        };
        let tail = RefCell::new(VecDeque::new());
        let forward_out = async {
            if let Some(stdout) = stdout {
                forward_lines(stdout, self.log, &tail).await;
            }
        };
        let forward_err = async {
            if let Some(stderr) = stderr {
                forward_lines(stderr, self.log, &tail).await;
            }
        };
        let (_, _, _, status) = tokio::join!(feed, forward_out, forward_err, child.wait());
        let status = status.map_err(|error| format!("the docker client failed: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            let mut message = format!(
                "{} exited with code {}",
                if logged {
                    "the image build"
                } else {
                    "docker build"
                },
                status.code().unwrap_or(-1)
            );
            let tail = tail.into_inner();
            if !tail.is_empty() {
                let lines: Vec<String> = tail.into_iter().collect();
                message.push_str(&format!("; its last output: {}", lines.join(" | ")));
            }
            Err(message.into())
        }
    }

    /// removes the temporary tag by the stop's removal deadline once a stop is asked
    /// for; a failure is a warning naming the tag.
    async fn remove_temporary(&self, temporary: &str) {
        let removal = async {
            let listed = self.checked(&image_list_arguments(temporary)).await?;
            if listed.stdout.trim().is_empty() {
                return Ok(());
            }
            self.checked(&image_remove_arguments(temporary))
                .await
                .map(|_| ())
        };
        if let Err(reason) = self
            .within_stop_budget(removal, self.limits.removal_by_after_stop)
            .await
        {
            self.log.warn(&format!(
                "The temporary tag {temporary} could not be removed ({reason}); the next build removes it."
            ));
        }
    }

    /// the cause of a `docker build` that failed for no known reason: Docker not
    /// answering `info` any more is one. A stop ends the question, and the failure,
    /// which came first, stays as it was.
    async fn cause_of_failed_build(&self) -> FailureCause {
        let info = info_arguments();
        let asked = self
            .stoppable(self.capture(&info, self.limits.answer_after_failure))
            .await;
        match asked {
            Stoppable::Done(Ok(output)) if !output.succeeded => FailureCause::DockerUnreachable,
            Stoppable::Done(Err(failure)) => unanswered(&failure),
            Stoppable::Done(Ok(_)) | Stoppable::Stopped => FailureCause::Other,
        }
    }

    /// a stop before the commit: the build client is already gone.
    async fn abort_before_commit(
        &self,
        account: &Tracker<'_>,
        temporary: Option<&str>,
    ) -> Result<(), String> {
        let message = account.end(ImageEnd::Cancelled(format!(
            "the build was stopped before it finished, so {} keeps its previous image",
            self.image
        )));
        if let Some(temporary) = temporary {
            self.remove_temporary(temporary).await;
        }
        Err(message)
    }

    /// tags the build as the configured image, which commits it. A stop during the
    /// tag gives the client [`BuildLimits::tag_grace_after_stop`] to succeed. A tag
    /// that does not succeed is judged by the configured name's build-time label: one
    /// that took effect succeeds when a stop cut it short or failed it, or when it
    /// stalled for the command budget, and fails otherwise. The error is how the
    /// image ended.
    async fn retag(
        &self,
        temporary: &str,
        built: u64,
        account: &Tracker<'_>,
    ) -> Result<(), ImageEnd> {
        let mut command = client_command(
            &self.program,
            &self.environment,
            &tag_arguments(temporary, self.image),
        );
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = command.spawn().map_err(|error| {
            let failure = not_started(&error);
            ImageEnd::Failed(Failure {
                message: format!(
                    "{}, so {} keeps its previous image",
                    failure.message, self.image
                ),
                ..failure
            })
        })?;
        account.outcome(ImageOutcome::Unknown);
        let mut waiting = Box::pin(child.wait_with_output());
        // why the tag did not succeed, whether the stop had been asked by then, and
        // whether the client was ended before it answered
        let (reason, stopped, cut_short) = tokio::select! {
            output = &mut waiting => {
                let reason = match output {
                    Ok(output) if output.status.success() => {
                        account.outcome(ImageOutcome::Replaced);
                        return Ok(());
                    }
                    Ok(output) => format!(
                        "tagging the build as {} failed: {}",
                        self.image,
                        cut_tool_text(
                            scrub_error_text(&String::from_utf8_lossy(&output.stderr), ""),
                            TAG_ERROR_CHARS
                        )
                    ),
                    Err(error) => format!("the docker client failed: {error}"),
                };
                (reason, self.stop.borrow().is_some(), false)
            }
            at = self.stopped() => {
                let graced = tokio::time::timeout_at(at + self.limits.tag_grace_after_stop, &mut waiting).await;
                if let Ok(Ok(output)) = graced
                    && output.status.success()
                {
                    account.outcome(ImageOutcome::Replaced);
                    return Ok(());
                }
                let reason = format!("the build was stopped while {} was being tagged", self.image);
                (reason, true, true)
            }
            () = tokio::time::sleep(self.limits.command_budget) => {
                let reason = format!(
                    "tagging the build as {} stalled for {} s",
                    self.image,
                    self.limits.command_budget.as_secs()
                );
                (reason, false, true)
            }
        };
        // dropping the wait kills a client still running
        drop(waiting);
        let (message, cause) = match self.holds_build(built).await {
            Ok(Held::Built) => {
                account.outcome(ImageOutcome::Replaced);
                if stopped || cut_short {
                    return Ok(());
                }
                (
                    format!(
                        "{reason}, but the tag took effect, so {} holds the new image",
                        self.image
                    ),
                    FailureCause::Other,
                )
            }
            Ok(held) => {
                account.outcome(ImageOutcome::Unchanged);
                let effect = if cut_short {
                    ", and the tag did not take effect"
                } else {
                    ""
                };
                let left = match held {
                    Held::Nothing => "holds no image",
                    _ => "keeps its previous image",
                };
                (
                    format!("{reason}{effect}, so {} {left}", self.image),
                    FailureCause::Other,
                )
            }
            Err(cause) => {
                let message = if self.output == BuildOutput::Log {
                    format!(
                        "commit unknown: {reason}, and its labels could not be read; the \
                         image {} may be the previous one or the new one",
                        self.image
                    )
                } else {
                    format!(
                        "commit unknown: {reason}, and its labels could not be read; \
                         `docker image inspect {}` tells which image it is",
                        self.image
                    )
                };
                (message, cause)
            }
        };
        Err(if stopped {
            ImageEnd::Cancelled(message)
        } else {
            ImageEnd::Failed(Failure { cause, message })
        })
    }

    /// what the configured name holds after a commit of the image built at `built`,
    /// read within [`BuildLimits::commit_inspect`]; the error is why it cannot be read.
    async fn holds_build(&self, built: u64) -> Result<Held, FailureCause> {
        let reference = checked_reference(self.image);
        let read = async {
            let inspected = self
                .output_of(&image_inspect_arguments(&reference))
                .await
                .map_err(|failure| unanswered(&failure))?;
            if inspected.succeeded {
                let labels = ImageLabels::from_inspect(inspected.stdout.as_bytes())
                    .ok_or(FailureCause::DockerUnreachable)?;
                return Ok(if labels.built == Some(built.to_string()) {
                    Held::Built
                } else {
                    Held::Previous
                });
            }
            // an inspect also fails for a name that holds nothing, as before the first
            // build, which a listing tells apart
            let listed = self
                .output_of(&image_list_arguments(familiar_reference(&reference)))
                .await
                .map_err(|failure| unanswered(&failure))?;
            if listed.succeeded && listed.stdout.trim().is_empty() {
                Ok(Held::Nothing)
            } else {
                Err(FailureCause::DockerUnreachable)
            }
        };
        tokio::time::timeout(self.limits.commit_inspect, read)
            .await
            .unwrap_or(Err(FailureCause::DockerUnreachable))
    }

    /// after the commit: removes the temporary tag, then prunes the dangling images
    /// unless a stop was asked for.
    async fn after_commit(&self, temporary: &str) {
        self.remove_temporary(temporary).await;
        if self.stop.borrow().is_some() {
            self.log.info(&format!(
                "{} is the new image; the stop skips the prune, which the next build runs.",
                self.image
            ));
            return;
        }
        match self.stoppable(self.checked(&prune_arguments())).await {
            Stoppable::Done(Ok(_)) => {}
            Stoppable::Done(Err(reason)) => self.log.warn(&format!(
                "The old runner images could not be pruned ({reason})."
            )),
            Stoppable::Stopped => self.log.info(
                "The stop ended the prune of the old runner images; the next build prunes them.",
            ),
        }
        self.log.info(&format!("{} is the new image.", self.image));
    }
}

/// a `docker` that cannot be started is a host without Docker's client.
fn not_started(error: &std::io::Error) -> Failure {
    Failure {
        cause: FailureCause::HostUnsupported,
        message: format!("the docker client could not start: {error}"),
    }
}

#[cfg(test)]
mod cut_tests {
    use super::*;

    #[test]
    fn a_line_is_cut_by_characters_and_a_short_one_is_kept() {
        let exact = "é".repeat(BUILD_TAIL_LINE_CHARS);
        assert_eq!(cut_line(&exact), exact);
        let longer = "é".repeat(BUILD_TAIL_LINE_CHARS + 1);
        assert_eq!(cut_line(&longer), format!("{exact}..."));
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::image::contract::BUILT_LABEL;
    use crate::runtime::fake::MemoryLog;
    use crate::runtime::secret::Secret;

    const IMAGE: &str = "runner:local";

    fn limits(command_budget: Duration) -> BuildLimits {
        BuildLimits {
            command_budget,
            ..BuildLimits::default()
        }
    }

    /// a fake `docker` in a temporary directory that logs each call's first two words
    /// to `calls`; its `tag` runs the shell command `tag`, and its inspect reports
    /// `inspected` or the build's own time. A file `fail-<word>` or `hang-<word>` in
    /// the directory, `<word>` being a call's first word or its first two joined with
    /// `-`, makes that call fail or hang, `vanish-<word>` has it remove the client,
    /// and `then-<word>` has it make the file it names.
    fn docker(name: &str, tag: &str, inspected: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "crewshed-build-steps-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = dir.display();
        let built = inspected.map_or_else(|| format!("$(cat '{at}/built')"), str::to_string);
        let script = format!(
            "#!/bin/sh\n\
             printf '%s %s\\n' \"$1\" \"$2\" >> '{at}/calls'\n\
             for word in \"$1\" \"$1-$2\"; do\n\
             [ ! -e \"{at}/then-$word\" ] || : > \"{at}/$(cat \"{at}/then-$word\")\"\n\
             [ ! -e \"{at}/vanish-$word\" ] || rm -- \"$0\"\n\
             [ ! -e \"{at}/fail-$word\" ] || exit 1\n\
             [ ! -e \"{at}/hang-$word\" ] || exec sleep 30\n\
             done\n\
             case \"$1\" in\n\
             build) cat > /dev/null\n\
               for argument; do case \"$argument\" in {BUILT_LABEL}=*) \
             printf '%s' \"${{argument#*=}}\" > '{at}/built' ;; esac; done ;;\n\
             tag) {tag} ;;\n\
             image) if [ \"$2\" = ls ]; then cat '{at}/leftovers' 2>/dev/null\n\
                 [ \"$4\" != \"$(cat '{at}/held' 2>/dev/null)\" ] || echo an-id; fi\n\
               if [ \"$2\" = inspect ]; then printf '[\"\",\"%s\",\"\",\"\"]\\n' \"{built}\"; fi ;;\n\
             esac\n"
        );
        let path = dir.join("docker");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        // a child another test forks while the script is still open for writing
        // keeps it busy until that child execs, so the first run is retried
        let started = std::time::Instant::now();
        while std::process::Command::new(&path)
            .arg("ready")
            .status()
            .is_err()
        {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the script never ran"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::remove_file(dir.join("calls")).unwrap();
        dir
    }

    fn calls(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    async fn run(
        dir: &Path,
        log: &MemoryLog,
        limits: BuildLimits,
        stop: watch::Receiver<Option<Instant>>,
    ) -> Result<(), String> {
        reported(dir, log, limits, stop, &RefCell::default()).await
    }

    /// [`run`], keeping every account the build tells, the latest last.
    async fn reported(
        dir: &Path,
        log: &dyn Log,
        limits: BuildLimits,
        stop: watch::Receiver<Option<Instant>>,
        reports: &RefCell<Vec<ImageAccount>>,
    ) -> Result<(), String> {
        reported_for(IMAGE, dir, log, limits, stop, reports).await
    }

    /// [`reported`] for the configured name `image`.
    async fn reported_for(
        image: &str,
        dir: &Path,
        log: &dyn Log,
        limits: BuildLimits,
        stop: watch::Receiver<Option<Instant>>,
        reports: &RefCell<Vec<ImageAccount>>,
    ) -> Result<(), String> {
        let marshal = crate::instance::roots::Roots::for_tests(dir).marshal_lock();
        let steps = Steps {
            program: dir.join("docker").into_os_string(),
            environment: Vec::new(),
            image,
            context: Vec::new(),
            log,
            limits,
            output: BuildOutput::Inherit,
            marshal: &marshal,
            stop,
            report: &|account| reports.borrow_mut().push(account.clone()),
        };
        steps.run().await
    }

    fn latest(reports: &RefCell<Vec<ImageAccount>>) -> ImageAccount {
        reports.borrow().last().cloned().expect("a report")
    }

    fn stages(reports: &RefCell<Vec<ImageAccount>>) -> Vec<Stage> {
        let mut entered: Vec<Stage> = reports
            .borrow()
            .iter()
            .filter_map(|account| account.stage)
            .collect();
        entered.dedup();
        entered
    }

    /// the outcome and the cause of a build that failed; `None` for the cause of one
    /// that was cancelled.
    fn not_built(account: &ImageAccount) -> (ImageOutcome, Option<FailureCause>) {
        match &account.end {
            Some(ImageEnd::Failed(failure)) => (account.outcome, Some(failure.cause)),
            Some(ImageEnd::Cancelled(_)) => (account.outcome, None),
            other => panic!("the image was built or has not ended: {other:?}"),
        }
    }

    /// Marshal starts at the first log line that begins with `at`.
    struct StartsAt<'a> {
        at: &'static str,
        log: &'a MemoryLog,
        lock: &'a std::fs::File,
    }

    impl Log for StartsAt<'_> {
        fn info(&self, line: &str) {
            if line.starts_with(self.at) {
                let _ = self.lock.try_lock();
            }
            self.log.info(line);
        }

        fn warn(&self, line: &str) {
            self.log.warn(line);
        }

        fn masks(&self) -> &crate::runtime::log::Masks {
            self.log.masks()
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn marshal_starting_between_two_leftover_tags_leaves_the_second() {
        let dir = docker("leftovers", "true", None);
        std::fs::write(
            dir.join("leftovers"),
            "runner:crewshed-build-20240101000000000\nrunner:crewshed-build-20240101000000001\n",
        )
        .unwrap();
        let marshal = crate::instance::roots::Roots::for_tests(&dir).marshal_lock();
        let held = std::fs::File::create(marshal.file()).unwrap();
        let log = MemoryLog::default();
        let starting = StartsAt {
            at: "Removing the temporary tag ",
            log: &log,
            lock: &held,
        };
        let (_stop, receiver) = watch::channel(None);
        let error = Steps {
            program: dir.join("docker").into_os_string(),
            environment: Vec::new(),
            image: IMAGE,
            context: Vec::new(),
            log: &starting,
            limits: BuildLimits::default(),
            output: BuildOutput::Inherit,
            marshal: &marshal,
            stop: receiver,
            report: &|_| {},
        }
        .run()
        .await
        .unwrap_err();
        held.unlock().unwrap();

        assert!(
            error.contains("keeps its previous image, since "),
            "{error}"
        );
        // the first leftover tag, and the tag this build made
        let removals = calls(&dir)
            .iter()
            .filter(|call| *call == "image rm")
            .count();
        assert_eq!(removals, 2, "{:?}", calls(&dir));
        assert!(
            log.lines()
                .iter()
                .any(|line| line.contains("crewshed-build-20240101000000001 is left")),
            "{:?}",
            log.lines()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_retag_that_stalls_with_no_stop_and_tagged_commits_and_still_prunes() {
        let dir = docker("stall-tagged", "exec sleep 30", None);
        let log = MemoryLog::default();
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        reported(
            &dir,
            &log,
            limits(Duration::from_secs(1)),
            receiver,
            &reports,
        )
        .await
        .unwrap();
        assert_eq!(
            (latest(&reports).outcome, latest(&reports).end),
            (ImageOutcome::Replaced, Some(ImageEnd::Succeeded))
        );
        assert_eq!(
            stages(&reports),
            [
                Stage::Checking,
                Stage::Building,
                Stage::Committing,
                Stage::Cleaning
            ]
        );
        let calls = calls(&dir);
        assert!(calls.contains(&"image inspect".to_string()), "{calls:?}");
        assert_eq!(calls.last().map(String::as_str), Some("image prune"));
        assert!(
            log.lines()
                .contains(&format!("INFO: {IMAGE} is the new image.")),
            "{:?}",
            log.lines()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_retag_that_stalls_with_no_stop_and_did_not_tag_is_reported_as_a_stall() {
        let dir = docker("stall-untagged", "exec sleep 30", Some("1"));
        let log = MemoryLog::default();
        let (_stop, receiver) = watch::channel(None);
        let error = run(&dir, &log, limits(Duration::from_secs(1)), receiver)
            .await
            .unwrap_err();
        assert_eq!(
            error,
            format!(
                "tagging the build as {IMAGE} stalled for 1 s, and the tag did not take \
                 effect, so {IMAGE} keeps its previous image"
            )
        );
        assert!(!calls(&dir).contains(&"image prune".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_retag_that_succeeds_within_the_grace_of_a_stop_commits_without_an_inspect() {
        // an inspect would find another build, so only the tag's own exit commits it
        let dir = docker("graced", "sleep 1", Some("1"));
        let log = MemoryLog::default();
        let (stop, receiver) = watch::channel(None);
        let stop_at_the_tag = async {
            let started = Instant::now();
            while !calls(&dir).iter().any(|call| call.starts_with("tag ")) {
                assert!(started.elapsed() < Duration::from_secs(10), "no tag call");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            stop.send_replace(Some(Instant::now()));
        };
        let reports = RefCell::default();
        let (outcome, ()) = tokio::join!(
            reported(
                &dir,
                &log,
                limits(Duration::from_secs(60)),
                receiver,
                &reports
            ),
            stop_at_the_tag
        );
        outcome.unwrap();
        assert_eq!(
            (latest(&reports).outcome, latest(&reports).end),
            (ImageOutcome::Replaced, Some(ImageEnd::Succeeded))
        );
        let calls = calls(&dir);
        assert!(!calls.contains(&"image inspect".to_string()), "{calls:?}");
        assert!(!calls.contains(&"image prune".to_string()), "{calls:?}");
        assert!(
            log.lines().contains(&format!(
                "INFO: {IMAGE} is the new image; the stop skips the prune, which the next \
                 build runs."
            )),
            "{:?}",
            log.lines()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `tag` that marks it is under way, waits while `hold` exists and then fails.
    const HELD_TAG: &str =
        "d=$(dirname \"$0\"); while [ -e \"$d/hold\" ]; do sleep 0.02; done; exit 1";

    /// waits until the fake `docker` has made a call that starts with `call`.
    async fn called(dir: &Path, call: &str) {
        let started = Instant::now();
        while !calls(dir).iter().any(|made| made.starts_with(call)) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "no {call} call"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn flag(dir: &Path, name: &str) {
        std::fs::write(dir.join(name), "").unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_failure_before_the_commit_leaves_the_name_and_names_its_cause() {
        let quick = BuildLimits {
            docker_answer: Duration::from_secs(1),
            ..BuildLimits::default()
        };
        let cases = [
            (
                "fail-info",
                FailureCause::DockerUnreachable,
                Stage::Checking,
            ),
            (
                "hang-info",
                FailureCause::DockerUnreachable,
                Stage::Checking,
            ),
            ("fail-build", FailureCause::Other, Stage::Building),
        ];
        for (script, cause, stage) in cases {
            let dir = docker(script, "true", None);
            flag(&dir, script);
            let (_stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            reported(&dir, &MemoryLog::default(), quick, receiver, &reports)
                .await
                .unwrap_err();
            let account = latest(&reports);
            assert_eq!(
                not_built(&account),
                (ImageOutcome::Unchanged, Some(cause)),
                "{script}"
            );
            assert_eq!(account.stage, Some(stage), "{script}");
            let _ = std::fs::remove_dir_all(&dir);
        }

        // no client at all
        let dir = docker("no-client", "true", None);
        std::fs::remove_file(dir.join("docker")).unwrap();
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        reported(&dir, &MemoryLog::default(), quick, receiver, &reports)
            .await
            .unwrap_err();
        assert_eq!(
            not_built(&latest(&reports)),
            (ImageOutcome::Unchanged, Some(FailureCause::HostUnsupported))
        );
        let _ = std::fs::remove_dir_all(&dir);

        let dir = docker("marshal-before-tag", "true", None);
        let marshal = crate::instance::roots::Roots::for_tests(&dir).marshal_lock();
        let held = std::fs::File::create(marshal.file()).unwrap();
        let log = MemoryLog::default();
        let starting = StartsAt {
            at: "Building under the temporary tag ",
            log: &log,
            lock: &held,
        };
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        reported(&dir, &starting, quick, receiver, &reports)
            .await
            .unwrap_err();
        held.unlock().unwrap();
        assert_eq!(
            not_built(&latest(&reports)),
            (ImageOutcome::Unchanged, Some(FailureCause::Marshal))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// the build's time the name's label carries, the calls that fail after the tag,
    /// what the name is then said to hold, the cause and how the error ends.
    type FailedTag = (
        Option<&'static str>,
        &'static [&'static str],
        ImageOutcome,
        FailureCause,
        &'static str,
    );

    #[tokio::test(flavor = "current_thread")]
    async fn a_tag_that_reports_a_failure_fails_the_image_and_tells_what_the_name_holds() {
        let (read, unread) = (FailureCause::Other, FailureCause::DockerUnreachable);
        let tells = "`docker image inspect runner:local` tells which image it is";
        let cases: [FailedTag; 5] = [
            (
                None,
                &[],
                ImageOutcome::Replaced,
                read,
                "but the tag took effect, so runner:local holds the new image",
            ),
            (
                Some("1"),
                &[],
                ImageOutcome::Unchanged,
                read,
                "so runner:local keeps its previous image",
            ),
            // the name holds nothing, as before a first build
            (
                None,
                &["fail-image-inspect"],
                ImageOutcome::Unchanged,
                read,
                "so runner:local holds no image",
            ),
            (
                None,
                &["fail-image-inspect", "fail-image-ls"],
                ImageOutcome::Unknown,
                unread,
                tells,
            ),
            // an inspect that answers what cannot be read
            (Some("\\\""), &[], ImageOutcome::Unknown, unread, tells),
        ];
        for (at, (inspected, scripts, outcome, cause, ending)) in cases.into_iter().enumerate() {
            let dir = docker(&format!("tag-failed-{at}"), "exit 1", inspected);
            for script in scripts {
                flag(&dir, script);
            }
            let (_stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            let log = MemoryLog::default();
            let error = reported(&dir, &log, BuildLimits::default(), receiver, &reports)
                .await
                .unwrap_err();
            assert!(error.ends_with(ending), "{at}: {error}");
            assert_eq!(not_built(&latest(&reports)), (outcome, Some(cause)), "{at}");
            assert!(!calls(&dir).contains(&"image prune".to_string()), "{at}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stalled_tag_that_cannot_be_read_back_or_did_not_tag_fails_the_image() {
        for (name, inspected, script, outcome, cause) in [
            (
                "stall-old",
                Some("1"),
                "",
                ImageOutcome::Unchanged,
                FailureCause::Other,
            ),
            (
                "stall-deaf",
                None,
                "hang-image-inspect",
                ImageOutcome::Unknown,
                FailureCause::DockerUnreachable,
            ),
        ] {
            let dir = docker(name, "exec sleep 30", inspected);
            if !script.is_empty() {
                flag(&dir, script);
            }
            let (_stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            let quick = BuildLimits {
                commit_inspect: Duration::from_secs(1),
                ..limits(Duration::from_secs(1))
            };
            reported(&dir, &MemoryLog::default(), quick, receiver, &reports)
                .await
                .unwrap_err();
            assert_eq!(
                not_built(&latest(&reports)),
                (outcome, Some(cause)),
                "{name}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_tag_failing_after_a_stop_is_judged_by_what_the_name_holds() {
        // a tag that then fails within the grace, and one the grace runs out on
        let tags = [("failed", HELD_TAG), ("hung", "exec sleep 30")];
        // what the label says, whether it can be read, and what the account then says
        let cases = [
            ("new", None, false, ImageOutcome::Replaced),
            ("old", Some("1"), false, ImageOutcome::Unchanged),
            ("deaf", None, true, ImageOutcome::Unknown),
        ];
        let quick = BuildLimits {
            tag_grace_after_stop: Duration::from_secs(1),
            ..BuildLimits::default()
        };
        for ((kind, tag), (case, inspected, unreadable, outcome)) in tags
            .into_iter()
            .flat_map(|tag| cases.map(|case| (tag, case)))
        {
            let name = &format!("stopped-{kind}-{case}");
            let dir = docker(name, tag, inspected);
            flag(&dir, "hold");
            if unreadable {
                flag(&dir, "fail-image-inspect");
                flag(&dir, "fail-image-ls");
            }
            let (stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            let log = MemoryLog::default();
            let stopper = async {
                called(&dir, "tag ").await;
                stop.send_replace(Some(Instant::now()));
                std::fs::remove_file(dir.join("hold")).unwrap();
            };
            let (result, ()) =
                tokio::join!(reported(&dir, &log, quick, receiver, &reports), stopper);
            let account = latest(&reports);
            if outcome == ImageOutcome::Replaced {
                assert_eq!(result, Ok(()), "{name}");
                assert_eq!(
                    (account.outcome, account.end),
                    (outcome, Some(ImageEnd::Succeeded)),
                    "{name}"
                );
            } else {
                result.unwrap_err();
                assert_eq!(not_built(&account), (outcome, None), "{name}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stop_after_a_tag_already_failed_does_not_make_the_image_cancelled() {
        let dir = docker("failed-then-stopped", "exit 1", None);
        // the inspect that reads the name back is still under way at the stop
        flag(&dir, "hang-image-inspect");
        let (stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        let stopper = async {
            called(&dir, "image inspect").await;
            stop.send_replace(Some(Instant::now()));
        };
        let quick = BuildLimits {
            commit_inspect: Duration::from_secs(1),
            ..BuildLimits::default()
        };
        let (result, ()) = tokio::join!(reported(&dir, &log, quick, receiver, &reports), stopper);
        result.unwrap_err();
        assert_eq!(
            not_built(&latest(&reports)),
            (ImageOutcome::Unknown, Some(FailureCause::DockerUnreachable))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stop_during_the_build_cancels_an_image_that_keeps_its_name() {
        let dir = docker("stopped-build", "true", None);
        flag(&dir, "hang-build");
        let (stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        let stopper = async {
            called(&dir, "build ").await;
            stop.send_replace(Some(Instant::now()));
        };
        let (result, ()) = tokio::join!(
            reported(&dir, &log, BuildLimits::default(), receiver, &reports),
            stopper
        );
        result.unwrap_err();
        assert_eq!(
            not_built(&latest(&reports)),
            (ImageOutcome::Unchanged, None)
        );
        assert_eq!(stages(&reports), [Stage::Checking, Stage::Building]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_build_that_succeeds_passes_its_stages_and_ends_replaced() {
        let dir = docker("succeeded", "true", None);
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        reported(&dir, &log, BuildLimits::default(), receiver, &reports)
            .await
            .unwrap();
        assert_eq!(
            (latest(&reports).outcome, latest(&reports).end),
            (ImageOutcome::Replaced, Some(ImageEnd::Succeeded))
        );
        assert_eq!(
            stages(&reports),
            [
                Stage::Checking,
                Stage::Building,
                Stage::Committing,
                Stage::Cleaning
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_client_gone_when_the_name_is_read_back_is_an_unsupported_host() {
        // the client removes itself ahead of the inspect, or ahead of the listing
        for (name, tag, scripts) in [
            ("gone-inspect", "rm -- \"$0\"; exit 1", &[][..]),
            (
                "gone-listing",
                "exit 1",
                &["vanish-image-inspect", "fail-image-inspect"][..],
            ),
        ] {
            let dir = docker(name, tag, None);
            for script in scripts {
                flag(&dir, script);
            }
            let (_stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            let log = MemoryLog::default();
            reported(&dir, &log, BuildLimits::default(), receiver, &reports)
                .await
                .unwrap_err();
            assert_eq!(
                not_built(&latest(&reports)),
                (ImageOutcome::Unknown, Some(FailureCause::HostUnsupported)),
                "{name}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_build_asks_whether_docker_still_answers() {
        let quick = BuildLimits {
            answer_after_failure: Duration::from_secs(3),
            ..BuildLimits::default()
        };
        // what `info` does once the build has failed, and the cause that gives
        for (name, info, cause) in [
            ("answers", None, FailureCause::Other),
            (
                "refuses",
                Some("fail-info"),
                FailureCause::DockerUnreachable,
            ),
            ("silent", Some("hang-info"), FailureCause::DockerUnreachable),
        ] {
            let dir = docker(name, "true", None);
            flag(&dir, "fail-build");
            if let Some(info) = info {
                std::fs::write(dir.join("then-build"), info).unwrap();
            }
            let (_stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            let log = MemoryLog::default();
            reported(&dir, &log, quick, receiver, &reports)
                .await
                .unwrap_err();
            assert_eq!(
                not_built(&latest(&reports)),
                (ImageOutcome::Unchanged, Some(cause)),
                "{name}"
            );
            assert_eq!(stages(&reports).last(), Some(&Stage::Building), "{name}");
            let asked = calls(&dir)
                .iter()
                .filter(|call| call.starts_with("info "))
                .count();
            assert_eq!(asked, 2, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
        // a client gone by then is a host without Docker
        let dir = docker("unanswerable", "true", None);
        flag(&dir, "vanish-build");
        flag(&dir, "fail-build");
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        reported(&dir, &log, quick, receiver, &reports)
            .await
            .unwrap_err();
        assert_eq!(
            not_built(&latest(&reports)),
            (ImageOutcome::Unchanged, Some(FailureCause::HostUnsupported))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stop_ends_the_question_after_a_failed_build_and_the_image_stays_failed() {
        let dir = docker("stopped-asking", "true", None);
        flag(&dir, "fail-build");
        std::fs::write(dir.join("then-build"), "hang-info").unwrap();
        let long = BuildLimits {
            answer_after_failure: Duration::from_secs(60),
            ..BuildLimits::default()
        };
        let (stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        let stop_at_the_question = async {
            let started = Instant::now();
            while calls(&dir)
                .iter()
                .filter(|call| call.starts_with("info "))
                .count()
                < 2
            {
                assert!(started.elapsed() < Duration::from_secs(10), "no question");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            stop.send_replace(Some(Instant::now()));
            Instant::now()
        };
        let (outcome, stopped) = tokio::join!(
            reported(&dir, &log, long, receiver, &reports),
            stop_at_the_question
        );
        outcome.unwrap_err();
        assert!(stopped.elapsed() < Duration::from_secs(10));
        assert_eq!(
            not_built(&latest(&reports)),
            (ImageOutcome::Unchanged, Some(FailureCause::Other))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_long_tool_error_leaves_a_commit_verdict_within_the_agents_cut() {
        let long = "printf 'x%.0s' $(seq 1 900) >&2; exit 1";
        for (name, scripts, verdict) in [
            (
                "long-taken",
                &[][..],
                "but the tag took effect, so runner:local holds the new image",
            ),
            (
                "long-empty",
                &["fail-image-inspect"][..],
                "so runner:local holds no image",
            ),
            (
                "long-unknown",
                &["fail-image-inspect", "fail-image-ls"][..],
                "`docker image inspect runner:local` tells which image it is",
            ),
        ] {
            let dir = docker(name, long, None);
            for script in scripts {
                flag(&dir, script);
            }
            let (_stop, receiver) = watch::channel(None);
            let log = MemoryLog::default();
            let error = run(&dir, &log, BuildLimits::default(), receiver)
                .await
                .unwrap_err();
            let kept = scrub_error_text(&error, "");
            assert!(kept.contains(verdict), "{name}: {kept}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn the_listed_name_leaves_out_docker_hub_and_its_library_namespace() {
        for (name, listed) in [
            ("runner:local", "runner:local"),
            ("docker.io/library/runner:local", "runner:local"),
            ("index.docker.io/library/runner:local", "runner:local"),
            ("library/runner:local", "runner:local"),
            ("docker.io/runner:local", "runner:local"),
            ("docker.io/org/runner:local", "org/runner:local"),
            (
                "docker.io/library/team/runner:local",
                "library/team/runner:local",
            ),
            (
                "ghcr.io/library/runner:local",
                "ghcr.io/library/runner:local",
            ),
            ("localhost:5000/runner:local", "localhost:5000/runner:local"),
        ] {
            assert_eq!(familiar_reference(name), listed, "{name}");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_fully_qualified_name_that_holds_an_image_is_not_taken_to_hold_none() {
        // the listing knows the image by its short form only, as before Engine 29.5
        let dir = docker("qualified", "exit 1", None);
        flag(&dir, "fail-image-inspect");
        std::fs::write(dir.join("held"), "runner:local").unwrap();
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        reported_for(
            "docker.io/library/runner:local",
            &dir,
            &log,
            BuildLimits::default(),
            receiver,
            &reports,
        )
        .await
        .unwrap_err();
        assert_eq!(latest(&reports).outcome, ImageOutcome::Unknown);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_build_dropped_during_its_tag_leaves_an_unknown_image() {
        // dropped while the tag is under way
        let dir = docker("dropped-tag", "exec sleep 30", None);
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        tokio::select! {
            result = reported(&dir, &log, BuildLimits::default(), receiver, &reports) => {
                panic!("the build ended: {result:?}");
            }
            () = called(&dir, "tag ") => {}
        }
        let account = latest(&reports);
        assert_eq!(
            (account.stage, account.outcome, account.end),
            (Some(Stage::Committing), ImageOutcome::Unknown, None)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_build_dropped_while_it_removes_the_temporary_tag_has_recorded_its_end() {
        // how the tag answers, the script that fails the build, and the line Marshal
        // starts at; each failure is recorded ahead of the removal
        let cases = [
            (
                "build",
                "true",
                Some("fail-build"),
                None,
                FailureCause::Other,
            ),
            (
                "marshal",
                "true",
                None,
                Some("Building under the temporary tag "),
                FailureCause::Marshal,
            ),
            ("tag", "exit 1", None, None, FailureCause::Other),
        ];
        for (name, tag, script, marshal_at, cause) in cases {
            let dir = docker(&format!("dropped-removal-{name}"), tag, Some("1"));
            // a listing that holds something has the removal go on to `image rm`
            std::fs::write(dir.join("leftovers"), "an image\n").unwrap();
            for script in script.into_iter().chain(["hang-image-rm"]) {
                flag(&dir, script);
            }
            let marshal = crate::instance::roots::Roots::for_tests(&dir).marshal_lock();
            let held = std::fs::File::create(marshal.file()).unwrap();
            let log = MemoryLog::default();
            let starting = StartsAt {
                at: marshal_at.unwrap_or("Marshal does not start"),
                log: &log,
                lock: &held,
            };
            let (_stop, receiver) = watch::channel(None);
            let reports = RefCell::default();
            tokio::select! {
                result = reported(&dir, &starting, BuildLimits::default(), receiver, &reports) => {
                    panic!("the build ended: {result:?}");
                }
                () = called(&dir, "image rm") => {}
            }
            held.unlock().unwrap();
            assert_eq!(
                not_built(&latest(&reports)),
                (ImageOutcome::Unchanged, Some(cause)),
                "{name}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_client_that_cannot_start_the_tag_leaves_the_image_unchanged() {
        // the client removes itself as it builds, so the tag cannot be started
        let dir = docker("vanished", "true", None);
        flag(&dir, "vanish-build");
        let (_stop, receiver) = watch::channel(None);
        let reports = RefCell::default();
        let log = MemoryLog::default();
        reported(&dir, &log, BuildLimits::default(), receiver, &reports)
            .await
            .unwrap_err();
        let account = latest(&reports);
        assert_eq!(
            not_built(&account),
            (ImageOutcome::Unchanged, Some(FailureCause::HostUnsupported))
        );
        assert_eq!(account.stage, Some(Stage::Committing));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_build_line_longer_than_the_limit_is_cut_once_not_split() {
        let mut output = "x".repeat(20 * 1024).into_bytes();
        output.extend_from_slice(b"\nshort\n");
        let log = MemoryLog::default();
        let tail = RefCell::new(VecDeque::new());
        forward_lines(output.as_slice(), &log, &tail).await;
        let lines = log.lines();
        assert_eq!(lines.len(), 2, "{} records", lines.len());
        let cut = lines[0].strip_prefix("INFO: docker build: ").unwrap();
        assert!(cut.ends_with("..."), "{}", &cut[cut.len() - 8..]);
        assert!(cut.trim_end_matches("...").len() <= 8 * 1024);
        assert_eq!(lines[1], "INFO: docker build: short");
        let tail: Vec<String> = tail.into_inner().into();
        assert_eq!(
            tail,
            vec![format!("{}...", "x".repeat(70)), "short".to_string()]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_masked_value_across_the_cut_of_a_build_line_leaves_no_part_of_it_in_the_log() {
        let secret = "jit-0123456789abcdef";
        let mut output = "x".repeat(8 * 1024 - 5).into_bytes();
        output.extend_from_slice(secret.as_bytes());
        output.extend_from_slice(b"\nshort\n");
        let log = MemoryLog::default();
        log.mask(&Secret::new(secret.to_string()));
        let tail = RefCell::new(VecDeque::new());
        forward_lines(output.as_slice(), &log, &tail).await;
        let lines = log.lines();
        assert_eq!(lines.len(), 2, "{} records", lines.len());
        assert!(
            lines[0].ends_with("..."),
            "{}",
            &lines[0][lines[0].len() - 8..]
        );
        assert!(
            !lines[0].contains("jit-"),
            "{}",
            &lines[0][lines[0].len() - 8..]
        );
        assert_eq!(lines[1], "INFO: docker build: short");
        let tail: Vec<String> = tail.into_inner().into();
        assert_eq!(
            tail,
            vec![format!("{}...", "x".repeat(70)), "short".to_string()]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_masked_value_that_fills_the_kept_text_of_a_build_line_still_records_the_cut() {
        let secret = "s".repeat(8 * 1024 + 10);
        let mut output = secret.clone().into_bytes();
        output.extend_from_slice(b"\nnext\n");
        let log = MemoryLog::default();
        log.mask(&Secret::new(secret));
        let tail = RefCell::new(VecDeque::new());
        forward_lines(output.as_slice(), &log, &tail).await;
        assert_eq!(
            log.lines(),
            vec!["INFO: docker build: ...", "INFO: docker build: next"]
        );
        let tail: Vec<String> = tail.into_inner().into();
        assert_eq!(tail, vec!["...".to_string(), "next".to_string()]);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_build_line_cut_by_the_end_of_the_output_ends_the_forwarding() {
        let output = "y".repeat(20 * 1024).into_bytes();
        let log = MemoryLog::default();
        let tail = RefCell::new(VecDeque::new());
        forward_lines(output.as_slice(), &log, &tail).await;
        assert_eq!(log.lines().len(), 1, "{:?}", log.lines().len());
        assert_eq!(tail.borrow().len(), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_build_line_of_exactly_the_limit_is_not_marked_as_cut() {
        let mut output = "z".repeat(8 * 1024).into_bytes();
        output.extend_from_slice(b"\nnext\n");
        let log = MemoryLog::default();
        let tail = RefCell::new(VecDeque::new());
        forward_lines(output.as_slice(), &log, &tail).await;
        let lines = log.lines();
        assert_eq!(lines.len(), 2, "{} records", lines.len());
        assert!(!lines[0].ends_with("..."));
        assert_eq!(lines[1], "INFO: docker build: next");
    }
}
