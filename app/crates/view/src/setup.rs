//! the setup list: the state message of a first run, which names what is left to do before the
//! runners can start, in order, each step with its state. It gives the page its steps as data,
//! and the live region its announcement.

use serde::Serialize;

use crate::banner::{Banner, BannerKind, Tone, banner, spoken};
use crate::images;
use crate::next_step::NextStep;
use crate::state::Context;
use crate::text::MIGRATES_ON_NEXT_START;

const HEADING: &str = "Set up Marshal";

/// what a step says while an earlier one is not done, so that it has nothing to read yet.
const NOT_KNOWN: &str = "Not known until the configuration is read";

/// where a step stands: the first step not done is the next one, and the steps after it wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepProgress {
    Done,
    Next,
    Later,
}

impl StepProgress {
    /// the progress as the word that starts a step for assistive technology.
    const fn word(self) -> &'static str {
        match self {
            Self::Done => "Done: ",
            Self::Next => "Next: ",
            Self::Later => "Later: ",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetupStep {
    pub name: &'static str,
    pub progress: StepProgress,
    /// the progress's word, which the page puts before the name, visually hidden.
    pub progress_word: &'static str,
    pub state: String,
}

fn step(name: &'static str, progress: StepProgress, state: &str) -> SetupStep {
    SetupStep {
        name,
        progress,
        progress_word: progress.word(),
        state: state.to_string(),
    }
}

/// what the Configuration step says while the file is missing: where it should be, and what to
/// do about it.
fn configuration_missing(context: &Context<'_>) -> String {
    let path = &context.configuration_path;
    match NextStep::of(context) {
        NextStep::QuitAndLaunch => format!(
            "{path} does not exist. {MIGRATES_ON_NEXT_START}: {}.",
            NextStep::QuitAndLaunch.choose()
        ),
        next => format!(
            "{path} does not exist. Create it as Marshal's operations document describes, \
             then {}.",
            next.choose()
        ),
    }
}

/// the setup list of a configuration that is missing: the Configuration step is next, and the
/// steps after it have nothing to read until the file is.
pub(crate) fn list(context: &Context<'_>) -> Banner {
    let configuration = configuration_missing(context);
    let announcement = spoken(HEADING, &format!("Next: Configuration, {configuration}"));
    let mut list = banner(
        BannerKind::SetUp,
        Tone::Neutral,
        HEADING,
        Vec::new(),
        announcement,
    );
    // the list is said again for another next step, and not for other words of the same one
    list.announce_key = Some("configuration".to_string());
    list.steps = vec![
        step("Configuration", StepProgress::Next, &configuration),
        step(
            images::title(&context.input.words),
            StepProgress::Later,
            NOT_KNOWN,
        ),
        step("Tokens", StepProgress::Later, NOT_KNOWN),
        step("Start All", StepProgress::Later, "Not started yet"),
    ];
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_progress_has_its_hidden_word_and_the_name_the_page_reads() {
        for (progress, word, name) in [
            (StepProgress::Done, "Done: ", "done"),
            (StepProgress::Next, "Next: ", "next"),
            (StepProgress::Later, "Later: ", "later"),
        ] {
            assert_eq!(progress.word(), word);
            assert_eq!(serde_json::json!(progress), name);
        }
    }
}
