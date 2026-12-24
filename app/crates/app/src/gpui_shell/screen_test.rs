//! the main window's pool, routing label and controls, as the shell renders them on
//! GPUI's test platform. a session runs on a paused tokio runtime that the test turns by
//! hand, on the test's own thread, against an agent that keeps each configuration request.
#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crewshed_core::agent::config::{ConfigChange, ConfigRead};
use crewshed_core::agent::snapshot::Snapshot;
use crewshed_session::{
    AgentInfo, ConfigAnswer, ConfigRequest, Connected, Dial, DialError, Failure, Link, Method,
    Pushed,
};
use crewshed_view::View;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, TestAppContext, VisualTestContext, Window,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::test_support::{Lines, session};
use super::{Bridge, Desktop, Effect, Resident, Screen, Tray, attach, bridge};

type Answer = Result<ConfigAnswer, Failure>;

#[derive(Default)]
struct AgentState {
    requests: Vec<ConfigRequest>,
    answers: VecDeque<Answer>,
    pushes: Option<mpsc::UnboundedReceiver<Pushed>>,
}

/// an agent that keeps each configuration request and answers with what the test queued.
#[derive(Clone, Default)]
struct Agent(Arc<Mutex<AgentState>>);

impl Agent {
    fn state(&self) -> MutexGuard<'_, AgentState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Dial for Agent {
    type Link = Self;

    async fn dial(&self) -> Result<Connected<Self>, DialError> {
        let pushes = self.state().pushes.take().ok_or(DialError::NoAgent)?;
        Ok(Connected {
            link: self.clone(),
            pushes,
            agent: AgentInfo {
                edits: true,
                ..Default::default()
            },
        })
    }
}

impl Link for Agent {
    async fn config(&self, request: ConfigRequest) -> Answer {
        let mut state = self.state();
        state.requests.push(request);
        let unexpected = Err(Failure::Other("no answer queued".into()));
        state.answers.pop_front().unwrap_or(unexpected)
    }

    async fn subscribe(&self) -> Result<(), Failure> {
        Ok(())
    }

    async fn subscribe_github(&self) -> Result<(), Failure> {
        Ok(())
    }

    async fn renew_github(&self) -> Result<(), Failure> {
        Ok(())
    }

    async fn call(&self, _method: Method) -> Result<(), Failure> {
        Ok(())
    }

    async fn drain_for_update(&self, _version: &str) -> Result<Option<u32>, Failure> {
        Ok(None)
    }
}

struct NoTray;

impl Tray for NoTray {
    fn show(&mut self, _view: &View, _cx: &mut App) {}
}

struct Shell {
    runtime: tokio::runtime::Runtime,
    agent: Agent,
    pushes: mpsc::UnboundedSender<Pushed>,
    bridge: Arc<Bridge>,
    screen: Entity<Screen>,
    window: AnyWindowHandle,
}

impl Shell {
    /// the shell with its main window open, connected to an agent that has reported
    /// nothing yet.
    fn launch(cx: &mut TestAppContext) -> Self {
        cx.update(gpui_kit::init);
        let (bridge, inbox) = bridge::channel();
        let agent = Agent::default();
        let (pushes, receiver) = mpsc::unbounded_channel();
        agent.state().pushes = Some(receiver);
        let (session, handle) = session(agent.clone(), bridge.clone());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        runtime.spawn(session.run());
        let desktop = Desktop {
            tray: Box::new(NoTray),
            display: None,
        };
        let log = Arc::new(Lines::default());
        cx.update(|cx| attach(handle, bridge.clone(), inbox, false, log, desktop, cx));
        cx.run_until_parked();
        let screen = cx.read(|cx| cx.global::<Resident>().screen.clone());
        let window = cx.read(|cx| *screen.read(cx).main.open().unwrap());
        let mut shell = Self {
            runtime,
            agent,
            pushes,
            bridge,
            screen,
            window,
        };
        shell.attach_to_window(cx);
        shell
    }

    fn attach_to_window(&mut self, cx: &mut TestAppContext) {
        self.window = cx.read(|cx| *self.screen.read(cx).main.open().unwrap());
        VisualTestContext::from_window(self.window, cx).simulate_accessibility_activation();
        self.settle(cx);
    }

    /// turns the session and the shell in turn until a request and its answers have gone
    /// through. both run on this thread, so no time passes and nothing races.
    fn settle(&self, cx: &mut TestAppContext) {
        for _ in 0..20 {
            self.runtime.block_on(tokio::task::yield_now());
            cx.run_until_parked();
        }
    }

    /// reports the state one of the view's fixtures records.
    fn report(&self, fixture: &str, cx: &mut TestAppContext) {
        let path = format!(
            "{}/../view/tests/fixtures/{fixture}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(path).unwrap();
        let snapshot: Snapshot = serde_json::from_str(&text).unwrap();
        self.pushes
            .send(Pushed::Snapshot(Box::new(snapshot)))
            .unwrap();
        self.settle(cx);
    }

    fn answer(&self, answers: impl IntoIterator<Item = Answer>) {
        self.agent.state().answers.extend(answers);
    }

    fn requests(&self) -> Vec<ConfigRequest> {
        self.agent.state().requests.clone()
    }

    /// renders a frame, then runs `act` on the window and everything that follows.
    fn act<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let done = cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                act(window, cx)
            })
            .unwrap();
        self.settle(cx);
        done
    }

    fn press(&self, key: &str, cx: &mut TestAppContext) {
        self.act(cx, |window, cx| window.press(key, cx));
    }

    /// a pointer click on the middle of where `id` is painted.
    fn click(&self, id: &'static str, cx: &mut TestAppContext) {
        self.act(cx, |window, cx| window.click(id, cx));
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        self.act(cx, |window, cx| window.input(text, cx));
    }

    fn focused(&self, id: &'static str, cx: &mut TestAppContext) -> bool {
        self.act(cx, |window, _| window.find(id).focused() == Some(true))
    }

    /// the text the routing label field holds, if the window shows the field.
    fn field(&self, cx: &mut TestAppContext) -> Option<String> {
        self.act(cx, |window, cx| {
            window.try_find("routing-input")?;
            let input = self.screen.read(cx).routing.input()?;
            Some(input.read(cx).value().to_string())
        })
    }

    /// whether the accessibility tree has a node that reads exactly `words`.
    fn reads(&self, words: &str, cx: &mut TestAppContext) -> bool {
        let tree = self.act(cx, |window, _| window.debug_a11y_tree_json().unwrap());
        any_value(&serde_json::from_str(&tree).unwrap(), words)
    }
}

fn any_value(tree: &Value, words: &str) -> bool {
    match tree {
        Value::Object(map) => map
            .iter()
            .any(|(key, value)| (key == "value" && value == words) || any_value(value, words)),
        Value::Array(list) => list.iter().any(|value| any_value(value, words)),
        _ => false,
    }
}

fn read(revision: &str, settings: Value) -> Answer {
    let file = json!({"revision": revision, "status": "valid", "settings": settings});
    Ok(ConfigAnswer::Read(
        serde_json::from_value::<ConfigRead>(file).unwrap(),
    ))
}

fn change(revision: &str, pools: usize) -> Answer {
    let effects: Vec<_> = (0..pools)
        .map(|n| json!({"pool": format!("worker-{n}"), "change": "restarted"}))
        .collect();
    // a running agent applies a change at once
    let change = json!({"revision": revision, "effects": effects, "applies": true});
    Ok(ConfigAnswer::Change(
        serde_json::from_value::<ConfigChange>(change).unwrap(),
    ))
}

fn edit(revision: &str, label: &str, check: bool) -> ConfigRequest {
    ConfigRequest::Edit {
        revision: revision.into(),
        edits: json!([{"op": "set", "path": "routing_label", "value": label}]),
        check,
    }
}

/// what a review and then an apply send: the check, the check again, then the write.
fn saved(revision: &str, label: &str) -> [ConfigRequest; 4] {
    let check = || edit(revision, label, true);
    [
        ConfigRequest::Read,
        check(),
        check(),
        edit(revision, label, false),
    ]
}

/// a running agent whose routing label has been read into the window.
fn with_label(label: &str, cx: &mut TestAppContext) -> Shell {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    shell.answer([read("r1", json!({"routing_label": label}))]);
    shell.click("read-routing", cx);
    assert_eq!(shell.field(cx).as_deref(), Some(label));
    shell
}

/// replaces the field's text, as a keyboard does, with the field focused.
fn retype(shell: &Shell, label: &str, cx: &mut TestAppContext) {
    shell.press("secondary-a", cx);
    shell.type_text(label, cx);
    assert_eq!(shell.field(cx).as_deref(), Some(label));
}

#[gpui_kit::test]
fn the_window_shows_the_reported_pool_or_why_there_is_none(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    assert!(!shell.reads("app", cx));

    shell.report("running", cx);
    let (name, line) = cx.read(|cx| {
        let view = shell.screen.read(cx).view.as_deref().unwrap();
        let pool = &view.list().unwrap().pools[0];
        (pool.name.clone(), pool.line.clone())
    });
    assert_eq!(name, "app");
    assert!(shell.reads(&name, cx));
    assert!(shell.reads(&line, cx));

    let none = "No pools are listed while there is no configuration.";
    assert!(!shell.reads(none, cx));
    shell.report("stopped_no_configuration", cx);
    assert!(shell.reads(none, cx));
    assert!(!shell.reads(&name, cx));
}

#[gpui_kit::test]
fn a_label_is_edited_and_saved_by_keyboard_alone(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    shell.answer([
        read("r1", json!({"routing_label": "initial"})),
        change("r2", 1),
        change("r2", 1),
        change("r2", 1),
    ]);
    shell.press("tab", cx);
    assert!(shell.focused("read-routing", cx));
    shell.press("enter", cx);
    assert_eq!(shell.field(cx).as_deref(), Some("initial"));

    shell.press("tab", cx);
    retype(&shell, "pool-b", cx);
    shell.press("tab", cx);
    assert!(shell.focused("review-routing", cx));
    shell.press("space", cx);
    assert!(shell.focused("cancel-routing", cx));
    assert!(shell.reads("Applies now.", cx));
    assert!(shell.reads("worker-0: restarted (0 → 0 runners).", cx));
    shell.press("tab", cx);
    assert!(shell.focused("apply-routing", cx));
    shell.press("enter", cx);

    assert_eq!(shell.requests(), saved("r1", "pool-b"));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    assert!(shell.reads("Routing label saved.", cx));

    // the window holds what was saved: the next edit starts from it
    shell.answer([change("r3", 1)]);
    shell.click("routing-input", cx);
    retype(&shell, "pool-c", cx);
    shell.click("review-routing", cx);
    assert_eq!(shell.requests()[4..], [edit("r2", "pool-c", true)]);
}

#[gpui_kit::test]
fn a_label_is_edited_and_saved_by_pointer(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    shell.answer([
        read("r1", json!({})),
        change("r2", 1),
        change("r2", 1),
        change("r2", 1),
    ]);
    shell.click("read-routing", cx);
    shell.click("routing-input", cx);
    shell.type_text("pool-b", cx);
    shell.click("review-routing", cx);
    shell.click("apply-routing", cx);

    assert_eq!(shell.requests(), saved("r1", "pool-b"));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    assert!(shell.reads("Routing label saved.", cx));
}

#[gpui_kit::test]
fn a_refused_save_keeps_the_draft_and_says_why(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    let refusal = serde_json::from_value(json!({"path": "routing_label", "message": "is taken"}));
    shell.answer([
        change("r2", 1),
        change("r2", 1),
        Err(Failure::Config {
            code: "config_invalid".into(),
            message: "the configuration breaks the rules".into(),
            problems: vec![refusal.unwrap()],
        }),
    ]);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.click("review-routing", cx);
    shell.click("apply-routing", cx);

    assert_eq!(shell.requests(), saved("r1", "pool-b"));
    let why = "the configuration breaks the rules routing_label is taken";
    assert!(shell.reads(why, cx));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));

    // the draft is still unsaved, against the same file
    shell.answer([change("r2", 1)]);
    shell.click("review-routing", cx);
    assert_eq!(shell.requests()[4..], [edit("r1", "pool-b", true)]);
}

#[gpui_kit::test]
fn an_unsaved_draft_survives_closing_and_reopening_the_window(cx: &mut TestAppContext) {
    let mut shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);

    let first = shell.window;
    shell.act(cx, |window, _| window.remove_window());
    assert!(cx.update(|cx| cx.windows().is_empty()));
    shell.bridge.send(Effect::Show);
    shell.settle(cx);
    shell.attach_to_window(cx);
    assert_ne!(shell.window, first);
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));

    shell.answer([change("r2", 1)]);
    shell.click("review-routing", cx);
    assert_eq!(shell.requests()[1..], [edit("r1", "pool-b", true)]);
}

mod sample;
