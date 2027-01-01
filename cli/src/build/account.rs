//! the account of a build: for each image it covers, what the build did to what the
//! image's name holds, the stage it reached and how it ended, with the cause of a
//! failure as a value, so that no caller reads a message; see
//! `docs/core/build-images.md#what-a-build-reports`.

use std::cell::RefCell;

/// what a build did to what an image's name holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageOutcome {
    /// the name holds this build's image.
    Replaced,
    /// the build did not change what the name holds.
    Unchanged,
    /// the commit was issued, and what the name holds is not known.
    Unknown,
}

/// the stages of an image's build, in the order it passes them; an image leaves out
/// the ones it has no use for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Checking,
    Pulling,
    Preparing,
    Building,
    Committing,
    Cleaning,
}

/// why an image failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCause {
    /// Marshal's lock was not free before a base was fetched or an image committed.
    Marshal,
    /// Docker's client, Tart or Softnet is missing or unfit, or macOS is too old for
    /// the golden macOS VM.
    HostUnsupported,
    /// Docker did not answer `info`, at the start or after a failed build, or the
    /// configured name could not be read after a commit.
    DockerUnreachable,
    /// Tart did not answer `--version`, could not list its VMs, or did not end a
    /// local call within its time.
    TartUnreachable,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub cause: FailureCause,
    pub message: String,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            cause: FailureCause::Other,
            message,
        }
    }
}

/// `text`, a tool's own error in a commit's verdict, cut to `chars` characters, so
/// the verdict and its guidance stay within what the agent keeps of a build's error.
pub(super) fn cut_tool_text(text: String, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text,
    }
}

/// how an image's build ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageEnd {
    Succeeded,
    /// the image failed; a stop asked for later, as while its remains were removed,
    /// does not change this.
    Failed(Failure),
    /// a stop kept the image's build from completing; the message says what is left.
    Cancelled(String),
    /// a stop was asked for before the image's build started.
    NotStarted,
}

/// one image a build covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageAccount {
    /// the image's name: the configured `imageName`, or the golden macOS VM's fixed
    /// one.
    pub name: String,
    /// `Unknown` from the moment the commit is issued until it is decided, so a build
    /// dropped in between leaves it so.
    pub outcome: ImageOutcome,
    /// the last stage the image entered; `None` before its build starts.
    pub stage: Option<Stage>,
    /// `None` until it is decided, ahead of the removal of what a failed image left.
    pub end: Option<ImageEnd>,
}

impl ImageAccount {
    pub(crate) fn waiting(name: &str) -> Self {
        Self {
            name: name.to_string(),
            outcome: ImageOutcome::Unchanged,
            stage: None,
            end: None,
        }
    }
}

/// one image's account while its build runs, told to `report` at the start and at
/// each change, so a caller that drops the build still holds how far it got.
pub(crate) struct Tracker<'a> {
    account: RefCell<ImageAccount>,
    report: &'a dyn Fn(&ImageAccount),
}

impl<'a> Tracker<'a> {
    pub(crate) fn new(name: &str, report: &'a dyn Fn(&ImageAccount)) -> Self {
        let tracker = Self {
            account: RefCell::new(ImageAccount::waiting(name)),
            report,
        };
        tracker.change(|_| {});
        tracker
    }

    fn change(&self, change: impl FnOnce(&mut ImageAccount)) {
        change(&mut self.account.borrow_mut());
        (self.report)(&self.account.borrow());
    }

    pub(crate) fn stage(&self, stage: Stage) {
        self.change(|account| account.stage = Some(stage));
    }

    pub(crate) fn outcome(&self, outcome: ImageOutcome) {
        self.change(|account| account.outcome = outcome);
    }

    /// records how the image ended and returns the message of a failed or cancelled
    /// one, which is empty for the others.
    pub(crate) fn end(&self, end: ImageEnd) -> String {
        let message = match &end {
            ImageEnd::Failed(failure) => failure.message.clone(),
            ImageEnd::Cancelled(message) => message.clone(),
            ImageEnd::Succeeded | ImageEnd::NotStarted => String::new(),
        };
        self.change(|account| account.end = Some(end));
        message
    }

    pub(crate) fn failed(&self, cause: FailureCause, message: String) -> String {
        self.end(ImageEnd::Failed(Failure { cause, message }))
    }
}
