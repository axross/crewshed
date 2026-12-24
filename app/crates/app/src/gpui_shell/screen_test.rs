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
use crewshed_view::{Clock, Connection, Input as ViewInput, View};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, Focusable as _, InputEvent as _, KeyDownEvent,
    KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, Window,
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

use super::test_support::{Lines, session};
use super::{Bridge, Delivery, Desktop, Effect, Resident, Screen, Tray, attach, bridge};

type Answer = Result<ConfigAnswer, Failure>;

#[derive(Default)]
struct AgentState {
    requests: Vec<ConfigRequest>,
    answers: VecDeque<Answer>,
    /// the next request is answered only once this is released.
    held: Option<oneshot::Receiver<()>>,
    pushes: Option<mpsc::UnboundedReceiver<Pushed>>,
    calls: Vec<String>,
    /// each token call: its method, whose token it is and the value.
    tokens: Vec<(&'static str, String, String)>,
    /// what the next calls are answered with; any other succeeds.
    refusals: VecDeque<Failure>,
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
        let (held, answer) = {
            let mut state = self.state();
            state.requests.push(request);
            let unexpected = Err(Failure::Other("no answer queued".into()));
            let answer = state.answers.pop_front().unwrap_or(unexpected);
            (state.held.take(), answer)
        };
        if let Some(held) = held {
            let _ = held.await;
        }
        answer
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

    async fn call(&self, method: Method) -> Result<(), Failure> {
        let (held, answer) = {
            let mut state = self.state();
            state.calls.push(format!("{method:?}"));
            match method {
                Method::TokenSet { repository, token } => {
                    let value = token.expose().to_owned();
                    state.tokens.push(("token_set", repository, value));
                }
                Method::OrganizationTokenSet {
                    organization,
                    token,
                } => {
                    let value = token.expose().to_owned();
                    let call = ("organization_token_set", organization, value);
                    state.tokens.push(call);
                }
                _ => {}
            }
            (state.held.take(), state.refusals.pop_front())
        };
        if let Some(held) = held {
            let _ = held.await;
        }
        answer.map_or(Ok(()), Err)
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
    log: Arc<Lines>,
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
        // the session and the shell log to the same place, as they do in the app
        let log = Arc::new(Lines::default());
        let (session, handle) = session(agent.clone(), bridge.clone(), log.clone());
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
        let shell_log = log.clone();
        cx.update(|cx| attach(handle, bridge.clone(), inbox, false, shell_log, desktop, cx));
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
            log,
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

    /// keeps the next request's answer back until the returned sender is dropped.
    fn hold(&self) -> oneshot::Sender<()> {
        let (release, held) = oneshot::channel();
        self.agent.state().held = Some(held);
        release
    }

    fn requests(&self) -> Vec<ConfigRequest> {
        self.agent.state().requests.clone()
    }

    /// reads what the window last drew by itself. `act` draws it anew first, which would
    /// hide a change that never asked for a frame.
    fn drawn<R>(&self, cx: &mut TestAppContext, read: impl FnOnce(&mut Window) -> R) -> R {
        cx.update_window(self.window, |_, window, _| read(window))
            .unwrap()
    }

    /// the labels of the accessibility nodes with `role`.
    fn labels(&self, role: &str, cx: &mut TestAppContext) -> Vec<String> {
        let tree = self.act(cx, |window, _| window.debug_a11y_tree_json().unwrap());
        let tree: Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree.get("nodes").and_then(Value::as_object).unwrap();
        nodes
            .values()
            .filter_map(|node| node.get("aria"))
            .filter(|aria| aria.get("role").is_some_and(|it| it == role))
            .map(|aria| {
                let label = aria.get("label").and_then(Value::as_str);
                label.unwrap_or_default().to_owned()
            })
            .collect()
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

    /// sends a key with no frame drawn after it, as `press` does: what the window then
    /// shows is what the key's own handling asked for.
    fn stroke(&self, key: &'static str, cx: &mut TestAppContext) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.act(cx, |window, cx| {
            let down = KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            };
            window.dispatch_event(down.to_platform_input(), cx);
            window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
        });
    }

    /// a pointer click on the middle of where `id` is painted.
    fn click(&self, id: &'static str, cx: &mut TestAppContext) {
        self.act(cx, |window, cx| window.click(id, cx));
    }

    /// whether the window paints `id` at all.
    fn shows(&self, id: &'static str, cx: &mut TestAppContext) -> bool {
        self.act(cx, |window, _| window.try_find(id).is_some())
    }

    fn field_focused(&self, cx: &mut TestAppContext) -> bool {
        self.act(cx, |window, cx| {
            let input = self.screen.read(cx).routing.input();
            input.is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
        })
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

    fn unavailable(&self, id: &'static str, cx: &mut TestAppContext) -> bool {
        self.act(cx, |window, _| window.find(id).disabled() == Some(true))
    }

    /// whether the accessibility tree has a node that reads exactly `words`.
    fn reads(&self, words: &str, cx: &mut TestAppContext) -> bool {
        self.times_read(words, cx) > 0
    }

    fn times_read(&self, words: &str, cx: &mut TestAppContext) -> usize {
        let tree = self.act(cx, |window, _| window.debug_a11y_tree_json().unwrap());
        values(&serde_json::from_str(&tree).unwrap(), words)
    }
}

fn values(tree: &Value, words: &str) -> usize {
    match tree {
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| {
                usize::from(key == "value" && value == words) + values(value, words)
            })
            .sum(),
        Value::Array(list) => list.iter().map(|value| values(value, words)).sum(),
        _ => 0,
    }
}

fn current_view(shell: &Shell, cx: &mut TestAppContext) -> Box<View> {
    cx.read(|cx| shell.screen.read(cx).view.clone().unwrap())
}

/// the view while no agent answers, with the editor the shell asks for or without one.
fn view_of_no_agent(editor: bool) -> Box<View> {
    let input = ViewInput::new(Connection::NoAgent, None, Clock::new(0, 0)).editor(editor);
    Box::new(crewshed_view::build(&input))
}

/// hands the window a view, as the session's presenter does.
fn deliver(shell: &Shell, view: Box<View>, cx: &mut TestAppContext) {
    shell.screen.update(cx, |screen, cx| {
        screen.deliver(Delivery::Snapshot(view), cx);
    });
    shell.settle(cx);
}

fn read(revision: &str, settings: Value) -> Answer {
    let file = json!({"revision": revision, "status": "valid", "settings": settings});
    Ok(ConfigAnswer::Read(
        serde_json::from_value::<ConfigRead>(file).unwrap(),
    ))
}

fn change(revision: &str, pools: usize) -> Answer {
    // a running agent applies a change at once
    checked_change(revision, pools, true)
}

fn checked_change(revision: &str, pools: usize, applies: bool) -> Answer {
    let effects: Vec<_> = (0..pools)
        .map(|n| json!({"pool": format!("worker-{n}"), "change": "restarted"}))
        .collect();
    let change = json!({"revision": revision, "effects": effects, "applies": applies});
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
    read_label(&shell, label, cx);
    shell
}

fn read_label(shell: &Shell, label: &str, cx: &mut TestAppContext) {
    shell.answer([read("r1", json!({"routing_label": label}))]);
    shell.click("read-routing", cx);
    assert_eq!(shell.field(cx).as_deref(), Some(label));
}

/// replaces the field's text, as a keyboard does, with the field focused.
fn retype(shell: &Shell, label: &str, cx: &mut TestAppContext) {
    shell.press("secondary-a", cx);
    shell.type_text(label, cx);
    assert_eq!(shell.field(cx).as_deref(), Some(label));
}

/// a changed draft whose review was asked for, answered by `answers`.
fn reviewed(answers: impl IntoIterator<Item = Answer>, cx: &mut TestAppContext) -> Shell {
    let shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.answer(answers);
    shell.click("review-routing", cx);
    shell
}

/// closes the main window as its close button does: the window is asked, and then goes.
fn close(shell: &Shell, cx: &mut TestAppContext) {
    assert!(VisualTestContext::from_window(shell.window, cx).simulate_close());
    shell.act(cx, |window, _| window.remove_window());
    assert!(cx.update(|cx| cx.windows().is_empty()));
}

/// asks for the main window again, as a second launch does.
fn reopen(shell: &mut Shell, cx: &mut TestAppContext) {
    let first = shell.window;
    shell.bridge.send(Effect::Show);
    shell.settle(cx);
    shell.attach_to_window(cx);
    assert_ne!(shell.window, first);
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
    assert!(shell.field_focused(cx));
    assert_eq!(shell.labels("TextInput", cx), ["Routing label"]);

    retype(&shell, "pool-b", cx);
    shell.press("tab", cx);
    assert!(shell.focused("review-routing", cx));
    shell.press("space", cx);
    assert!(shell.focused("cancel-routing", cx));
    assert_eq!(shell.labels("Dialog", cx), ["Apply routing label change?"]);
    assert_eq!(shell.labels("Group", cx), ["Configuration changes"]);
    assert!(!shell.shows("routing-status", cx));
    assert!(shell.reads("Routing label: pool-b", cx));
    assert!(shell.reads("Applies now.", cx));
    assert!(shell.reads("worker-0: restarted (0 → 0 runners).", cx));
    shell.press("tab", cx);
    assert!(shell.focused("apply-routing", cx));
    shell.press("enter", cx);

    assert_eq!(shell.requests(), saved("r1", "pool-b"));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    assert!(shell.reads("Routing label saved.", cx));
    assert!(shell.focused("review-routing", cx));

    // the window holds what was saved: the next edit starts from it
    shell.answer([change("r3", 1)]);
    shell.click("routing-input", cx);
    retype(&shell, "pool-c", cx);
    assert!(!shell.reads("Routing label saved.", cx));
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
fn a_read_that_gives_no_values_says_why_and_shows_no_field(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    let file = |status: &str, too_large: bool| {
        let file = json!({"revision": "r1", "status": status, "too_large": too_large});
        Ok(ConfigAnswer::Read(serde_json::from_value(file).unwrap()))
    };
    let none = "The agent cannot provide editable configuration values.";
    for (answer, why) in [
        (Err(Failure::Refused("not now".into())), "not now"),
        (file("valid", true), none),
        (file("unreadable", false), none),
        (change("r1", 1), "Unexpected configuration response."),
    ] {
        shell.answer([answer]);
        shell.click("read-routing", cx);
        assert!(shell.reads(why, cx), "{why}");
        assert!(!shell.shows("routing-input", cx), "{why}");
    }
    // a file that breaks the rules still has values, to be put right
    shell.answer([file("invalid", false)]);
    shell.click("read-routing", cx);
    assert_eq!(shell.field(cx).as_deref(), Some(""));
}

#[gpui_kit::test]
fn a_refused_save_keeps_the_draft_and_says_why(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    let unchanged = "Change the routing label before reviewing.";
    shell.click("review-routing", cx);
    assert!(shell.reads(unchanged, cx));
    let refusal = serde_json::from_value(
        json!({"path": "routing_label", "message": "is taken by ghp_0123456789abcdefghij"}),
    );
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
    assert!(!shell.reads(unchanged, cx));
    shell.click("review-routing", cx);
    shell.click("apply-routing", cx);

    assert_eq!(shell.requests(), saved("r1", "pool-b"));
    // what the agent says is shown with anything shaped like a token taken out
    let why = "the configuration breaks the rules (routing_label: is taken by <token>)";
    assert!(shell.reads(why, cx));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    // the reason stays while the label is corrected
    shell.click("routing-input", cx);
    retype(&shell, "pool-c", cx);
    assert!(shell.reads(why, cx));
    retype(&shell, "pool-b", cx);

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
    close(&shell, cx);
    reopen(&mut shell, cx);
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));

    // closed with a review open: the review goes with the window, the draft does not
    shell.answer([change("r2", 1)]);
    shell.click("review-routing", cx);
    assert!(shell.shows("cancel-routing", cx));

    close(&shell, cx);
    reopen(&mut shell, cx);
    assert!(!shell.shows("cancel-routing", cx));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));

    shell.answer([change("r2", 1)]);
    shell.click("review-routing", cx);
    let check = || edit("r1", "pool-b", true);
    assert_eq!(shell.requests()[1..], [check(), check()]);
}

#[gpui_kit::test]
fn a_cleared_label_is_sent_as_a_removal_and_kept_when_refused(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    shell.press("secondary-a", cx);
    shell.press("backspace", cx);
    assert_eq!(shell.field(cx).as_deref(), Some(""));
    shell.answer([Err(Failure::Refused("not now".into()))]);
    shell.click("review-routing", cx);

    let removal = ConfigRequest::Edit {
        revision: "r1".into(),
        edits: json!([{"op": "remove", "path": "routing_label"}]),
        check: true,
    };
    assert_eq!(shell.requests()[1..], [removal]);
    assert!(shell.reads("not now", cx));
    assert_eq!(shell.field(cx).as_deref(), Some(""));

    shell.answer([Err(Failure::Lost)]);
    shell.click("review-routing", cx);
    assert!(shell.reads("Edited routing label: empty", cx));
}

#[gpui_kit::test]
fn a_click_on_quit_reaches_the_agent(cx: &mut TestAppContext) {
    let mut shell = Shell::launch(cx);
    let quit = |shell: &Shell, cx: &mut TestAppContext| {
        shell.act(cx, |window, _| {
            let quit = window.find("quit");
            (
                quit.label().map(str::to_owned),
                quit.description().map(str::to_owned),
            )
        })
    };
    let item = |cx: &mut TestAppContext| {
        cx.read(|cx| {
            let view = shell.screen.read(cx).view.as_deref().unwrap();
            let mut items = view.menu.items.iter();
            let quit = items.find(|item| item.action == crewshed_view::Action::Quit);
            let quit = quit.unwrap();
            (Some(quit.label.clone()), quit.reason.clone())
        })
    };
    // as the window is before the session has presented a view
    shell.screen.update(cx, |screen, cx| {
        screen.view = None;
        cx.notify();
    });
    let waiting = Some("Waiting for the agent's state.".to_owned());
    assert_eq!(quit(&shell, cx), (Some("Quit Marshal".to_owned()), waiting));
    shell.report("quitting", cx);
    let quitting = item(cx);
    assert_eq!(quit(&shell, cx), quitting);
    shell.report("running", cx);
    shell.click("quit", cx);
    // Quit asks first, in a window of its own
    let main = shell.window;
    let mut others = cx.update(|cx| cx.windows());
    others.retain(|window| *window != main);
    assert_eq!(others.len(), 1);
    shell.window = others[0];
    assert!(shell.agent.state().calls.is_empty());
    shell.click("confirm", cx);
    assert_eq!(shell.agent.state().calls, ["Quit"]);
}

mod guards;
mod sample;
mod token;
