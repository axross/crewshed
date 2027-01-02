//! what a command prints and ends with: results on standard output, messages and
//! errors on standard error, one JSON document per result with `--json`.

use std::io::Write;

use crewshed_client::error::{Category, ReasonCode, RpcError};
use crewshed_client::loss::Loss;
use serde::Serialize;

pub fn preview_words(loss: &Loss) -> String {
    let mut lines = Vec::new();
    for (runners, effect) in [
        (&loss.runners, "runner would stop"),
        (&loss.running_jobs, "job would fail"),
        (&loss.unknown_jobs, "job status unknown, a job may fail"),
    ] {
        for runner in runners {
            lines.push(format!("{:?} slot {}: {effect}", runner.pool, runner.slot));
        }
    }
    if loss.build {
        lines.push("A build would end.".into());
    }
    if loss.start {
        lines.push("A start would end.".into());
    }
    for owner in &loss.tokens {
        lines.push(format!("The token for {owner:?} would be removed."));
    }
    for item in &loss.evidence {
        lines.push(format!(
            "Evidence {:?} for {:?} would be removed.",
            item.name, item.pool
        ));
    }
    for row in &loss.export_room {
        let room = match row.room {
            Some(true) => "available",
            Some(false) => "insufficient",
            None => "unknown",
        };
        lines.push(format!("Export room for {:?}: {room}.", row.pool));
    }
    if !loss.export_room.is_empty() {
        lines.push("The core attempts removal even if export fails.".into());
    }
    if lines.is_empty() {
        "Nothing would be lost.".into()
    } else {
        lines.join("\n")
    }
}

/// an interrupted wait.
pub const EXIT_INTERRUPTED: u8 = 130;

/// the next step after a failure that only a defect gives.
pub const REPORT_A_DEFECT: &str = "Report this as a defect.";

/// the exit code of each category of error, as `docs/core/command-line.md` lists them.
pub fn exit_code(category: Category) -> u8 {
    match category {
        Category::Internal => 1,
        Category::Usage => 2,
        Category::CoreNotRunning => 3,
        Category::CoreBlocked => 4,
        Category::ConfirmationRequired => 5,
        Category::Refused => 6,
        Category::Busy => 7,
        Category::Conflict => 8,
        Category::InvalidInput => 9,
        Category::NotFound => 10,
        Category::Unavailable => 11,
        Category::Credential => 12,
        Category::Failed => 13,
        Category::Cancelled => 14,
        Category::Unsupported => 15,
        Category::OutcomeUnknown => 16,
    }
}

pub struct Output<'a> {
    json: bool,
    quiet: bool,
    deferred_version: Option<String>,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    /// whether a result did not reach standard output.
    lost: bool,
}

impl<'a> Output<'a> {
    pub fn new(json: bool, out: &'a mut dyn Write, err: &'a mut dyn Write) -> Self {
        Self {
            json,
            quiet: false,
            deferred_version: None,
            out,
            err,
            lost: false,
        }
    }

    /// the code of a command that did what was asked.
    pub fn done(&mut self) -> u8 {
        self.flush_version_notice();
        u8::from(self.lost)
    }

    pub fn flush_version_notice(&mut self) {
        if let Some(message) = self.deferred_version.take() {
            self.notice(&message);
        }
    }

    pub fn json(&self) -> bool {
        self.json
    }

    pub fn quiet_json(&mut self) {
        self.quiet = self.json;
    }

    pub fn version_notice(&mut self, message: String) {
        if self.quiet {
            self.deferred_version = Some(message);
        } else {
            self.notice(&message);
        }
    }

    pub fn describe(&mut self) -> u8 {
        let description = crewshed_client::catalogue::command_line();
        self.json = true;
        self.result(&description, "");
        self.done()
    }

    pub fn help(&mut self, text: &str) -> u8 {
        self.lost |= write!(self.out, "{text}").is_err();
        self.done()
    }

    /// prints `document` as JSON, or `words` for a person.
    pub fn result(&mut self, document: &impl Serialize, words: &str) {
        let written = if self.json {
            match serde_json::to_string(document) {
                Ok(text) => writeln!(self.out, "{text}"),
                Err(error) => Err(error.into()),
            }
        } else {
            writeln!(self.out, "{words}")
        };
        self.lost |= written.is_err();
    }

    /// a message that is no result and no error.
    pub fn note(&mut self, message: &str) {
        if self.quiet {
            return;
        }
        self.notice(message);
    }

    pub fn notice(&mut self, message: &str) {
        // there is nowhere left to report a failure to write this
        let _ = writeln!(self.err, "crewshed: {message}");
    }

    pub fn verbatim(&mut self, document: &impl Serialize, text: &str) {
        if self.json {
            self.result(document, "");
        } else {
            self.lost |= self.out.write_all(text.as_bytes()).is_err();
        }
        self.lost |= self.out.flush().is_err();
    }

    /// never accept a confirmation unless the preview reached the terminal.
    pub fn ask(&mut self, message: &str) -> bool {
        writeln!(self.err, "crewshed: {message}")
            .and_then(|()| self.err.flush())
            .is_ok()
    }

    /// prints `error` and gives its exit code.
    pub fn error(&mut self, error: &RpcError) -> u8 {
        if self.json {
            let message = self
                .deferred_version
                .take()
                .map(|notice| format!("{}\n{notice}", error.message));
            let document = crewshed_client::catalogue::CommandError {
                data: &error.data,
                message: message.as_deref().unwrap_or(&error.message),
            };
            if let Ok(text) = serde_json::to_string(&document) {
                let _ = writeln!(self.err, "{text}");
            }
        } else {
            self.note(&error.message);
            if let Some(loss) = &error.data.preview {
                self.note(&preview_words(loss));
            }
            for problem in error.data.problems.iter().flatten() {
                if let Some(line) = problem.line {
                    let _ = write!(self.err, "line {line}: ");
                }
                if let Some(path) = &problem.path {
                    let _ = write!(self.err, "{path}: ");
                }
                let _ = writeln!(self.err, "{}", problem.message);
            }
            if let Some(omitted) = error.data.problems_omitted.filter(|count| *count > 0) {
                let _ = writeln!(self.err, "{omitted} more problems omitted.");
            }
            if let Some(next) = &error.data.next_step {
                let _ = writeln!(self.err, "{next}");
            }
        }
        exit_code(error.data.category)
    }

    /// a fault of the command line or of what the core answered.
    pub fn fault(&mut self, message: &str) -> u8 {
        self.error(&RpcError::of(
            ReasonCode::CoreFault,
            message,
            REPORT_A_DEFECT,
        ))
    }
}

#[cfg(test)]
mod tests {
    use crewshed_client::error::ErrorData;

    use super::*;

    #[test]
    fn each_category_ends_with_its_exit_code_of_the_command_line_page() {
        let page = include_str!("../../../docs/core/command-line.md");
        for &code in ReasonCode::ALL {
            let category = code.category();
            let word = serde_json::to_value(category).unwrap();
            let word = format!("`{}`", word.as_str().unwrap());
            let listed = page.lines().any(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                matches!(cells.as_slice(), [_, exit, named, _, _]
                    if *named == word && *exit == exit_code(category).to_string())
            });
            assert!(listed, "{word} {}", exit_code(category));
        }
    }

    #[test]
    fn a_json_error_is_the_errors_data_with_its_message() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let error = RpcError {
            code: -32000,
            message: "why".to_string(),
            data: ErrorData::new(ReasonCode::NoCore),
        };
        let code = Output::new(true, &mut out, &mut err).error(&error);
        assert_eq!(code, 3);
        assert!(out.is_empty());
        let printed: serde_json::Value = serde_json::from_slice(&err).unwrap();
        assert_eq!(printed["message"], "why");
        assert_eq!(printed["reason"], "no_core");
        assert_eq!(printed["category"], "core_not_running");
    }

    #[test]
    fn an_invalid_configuration_reports_the_omitted_count_to_a_person() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut error = RpcError::of(ReasonCode::ConfigInvalid, "invalid", "Check config.toml.");
        error.data.problems_omitted = Some(42);
        assert_eq!(Output::new(false, &mut out, &mut err).error(&error), 9);
        assert!(
            String::from_utf8(err)
                .unwrap()
                .contains("42 more problems omitted.")
        );
        assert!(out.is_empty());
    }

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_result_that_is_not_written_is_a_failure() {
        let (mut out, mut err) = (Broken, Vec::new());
        let mut output = Output::new(false, &mut out, &mut err);
        output.result(&1, "one");
        assert_eq!(output.done(), 1);
    }

    #[test]
    fn a_broken_stream_stops_the_follow_in_both_formats() {
        for json in [false, true] {
            let (mut out, mut err) = (Broken, Vec::new());
            let mut output = Output::new(json, &mut out, &mut err);
            output.verbatim(&1, "one");
            assert_eq!(output.done(), 1);
        }
    }

    #[test]
    fn a_confirmation_requires_a_visible_preview() {
        let (mut out, mut err) = (Vec::new(), Broken);
        assert!(!Output::new(false, &mut out, &mut err).ask("Confirm?"));
    }
}
