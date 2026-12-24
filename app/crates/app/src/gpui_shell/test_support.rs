//! what the shell's window tests share: a session that is never run, a log that keeps
//! its lines, and the question a live session's menu would ask.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crewshed_core::{agent::Launch, instance::roots::Roots};
use crewshed_session::{
    Dial, Handle, Library, Log, NoUpdates, OwnExecutable, Present, Seams, Session, Then, WallClock,
};
use crewshed_view::Confirmation;

use super::Effect;

#[derive(Default)]
pub(super) struct Lines(Mutex<Vec<String>>);

impl Lines {
    pub(super) fn all(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Log for Lines {
    fn info(&self, line: &str) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
    }

    fn warn(&self, line: &str) {
        self.info(line);
    }
}

/// a handle to a session that is never run. reads resolve as disconnected while the
/// test delivers what a live session would send to its presenter.
pub(super) fn idle_handle(present: Arc<dyn Present>) -> Handle {
    let dial = Library::new(Roots::for_tests(&std::env::temp_dir()), "test");
    session(dial, present, Arc::default()).1
}

/// a session that reaches its agent through `dial`. it does nothing until it is run.
pub(super) fn session<D: Dial>(
    dial: D,
    present: Arc<dyn Present>,
    log: Arc<Lines>,
) -> (Session<D>, Handle) {
    Session::new(Seams {
        dial,
        launcher: Arc::new(OwnExecutable::at(PathBuf::new(), log.clone())),
        present,
        log,
        time: Arc::new(WallClock::new(|| 0)),
        version: "test".into(),
        agent_version: "test".into(),
        launch: Launch::Stopped,
        fresh: false,
        updater: None,
        processes: Arc::new(NoUpdates),
        record: Arc::new(NoUpdates),
        words: crewshed_view::HOST,
        login_item: None,
    })
}

pub(super) fn question(then: Then) -> Effect {
    Effect::Question {
        question: Confirmation {
            title: "Stop?".into(),
            body: "A runner is working.".into(),
            confirm: "Stop".into(),
            cancel: "Cancel".into(),
        },
        then,
    }
}
