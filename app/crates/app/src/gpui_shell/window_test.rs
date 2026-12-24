//! the shell's windows on GPUI's test platform, on every system the app builds on. it
//! has no tray and no display to give up, so each test puts its own in.
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crewshed_session::{Act, Present, Shown, Then};
use crewshed_view::{Clock, Connection, Input, View, build};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Result, Task, TestAppContext,
};

use super::test_support::{Lines, idle_handle, question};
use super::window_state::{InWindow as _, RefuseWindows};
use super::{Bridge, Desktop, Display, Effect, Resident, Screen, Tray, attach, bridge};

const LAUNCHED: &str = "Marshal finished launching.";
const OPENED: &str = "Marshal opened its window.";
const ASKED: &str = "Marshal opened a question window.";
const RELEASED: &str = "Marshal released the display.";

struct FakeTray(Rc<RefCell<Option<View>>>);

impl Tray for FakeTray {
    fn show(&mut self, view: &View, _cx: &mut App) {
        *self.0.borrow_mut() = Some(view.clone());
    }
}

/// starts detached, as Windows does.
#[derive(Default)]
struct DisplayState {
    attached: Cell<bool>,
    releases: Cell<u32>,
    refuses_attach: Cell<bool>,
    refuses_release: Cell<bool>,
    release_takes: Cell<Duration>,
}

struct FakeDisplay(Rc<DisplayState>);

impl Display for FakeDisplay {
    fn is_attached(&self, _cx: &App) -> bool {
        self.0.attached.get()
    }

    fn attach(&self, _cx: &App) -> Task<Result<()>> {
        if self.0.refuses_attach.get() {
            return Task::ready(Err(std::io::Error::other("no display").into()));
        }
        self.0.attached.set(true);
        Task::ready(Ok(()))
    }

    fn release(&self, cx: &App) -> Task<Result<()>> {
        self.0.releases.set(self.0.releases.get() + 1);
        if self.0.refuses_release.get() {
            return Task::ready(Err(std::io::Error::other("still in use").into()));
        }
        self.0.attached.set(false);
        let done = cx.background_executor().timer(self.0.release_takes.get());
        cx.background_executor().spawn(async move {
            done.await;
            Ok(())
        })
    }
}

struct Shell {
    screen: Entity<Screen>,
    bridge: Arc<Bridge>,
    log: Arc<Lines>,
    tray: Rc<RefCell<Option<View>>>,
    display: Rc<DisplayState>,
}

impl Shell {
    fn launch(at_login: bool, cx: &mut TestAppContext) -> Self {
        Self::launch_on(Rc::default(), at_login, cx)
    }

    fn launch_on(display: Rc<DisplayState>, at_login: bool, cx: &mut TestAppContext) -> Self {
        cx.update(gpui_kit::init);
        let (bridge, inbox) = bridge::channel();
        let log = Arc::new(Lines::default());
        let tray = Rc::new(RefCell::new(None));
        let desktop = Desktop {
            tray: Box::new(FakeTray(tray.clone())),
            display: Some(Box::new(FakeDisplay(display.clone()))),
        };
        let handle = idle_handle(bridge.clone());
        cx.update(|cx| {
            attach(
                handle,
                bridge.clone(),
                inbox,
                at_login,
                log.clone(),
                desktop,
                cx,
            )
        });
        cx.run_until_parked();
        let screen = cx.read(|cx| cx.global::<Resident>().screen.clone());
        Self {
            screen,
            bridge,
            log,
            tray,
            display,
        }
    }

    fn send(&self, effect: Effect, cx: &mut TestAppContext) {
        self.bridge.send(effect);
        cx.run_until_parked();
    }

    /// runs `act` on the screen and nothing that it has started.
    fn update(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Screen, &mut Context<Screen>)) {
        cx.update(|cx| self.screen.update(cx, act));
    }

    fn main(&self, cx: &TestAppContext) -> Option<AnyWindowHandle> {
        cx.read(|cx| self.screen.read(cx).main.open().copied())
    }

    fn question_window(&self, cx: &TestAppContext) -> Option<AnyWindowHandle> {
        cx.read(|cx| {
            self.screen
                .read(cx)
                .question
                .open()
                .map(|question| question.window())
        })
    }
}

fn windows(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| cx.windows().len())
}

fn close(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_sign_in_launch_stays_in_the_tray(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    assert_eq!(windows(cx), 0);
    assert_eq!(shell.log.all(), [LAUNCHED]);

    // the window and its line are there once one is asked for
    shell.send(Effect::Show, cx);
    assert_eq!(windows(cx), 1);
    assert_eq!(shell.log.all(), [LAUNCHED, OPENED]);
}

#[gpui_kit::test]
fn a_launch_by_hand_is_complete_once_its_window_has_opened(cx: &mut TestAppContext) {
    let shell = Shell::launch(false, cx);
    assert_eq!(windows(cx), 1);
    assert_eq!(shell.log.all(), [OPENED, LAUNCHED]);
}

#[gpui_kit::test]
fn a_show_request_on_an_open_window_activates_that_window(cx: &mut TestAppContext) {
    let shell = Shell::launch(false, cx);
    let main = shell.main(cx).unwrap();

    // the main window is shown, so it asks a stop question itself
    shell.send(question(Then::Act(Act::StopAll)), cx);
    assert_eq!(windows(cx), 1);
    assert_eq!(shell.question_window(cx), Some(main));
    shell.update(cx, |screen, _| screen.question = super::WindowState::Closed);

    shell.send(question(Then::Quit), cx);
    let asked = shell.question_window(cx).unwrap();
    assert_eq!(windows(cx), 2);
    cx.update_window(asked, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.active_window()), Some(asked));

    shell.send(Effect::Show, cx);
    assert_eq!(windows(cx), 2);
    assert_eq!(shell.main(cx), Some(main));
    assert_eq!(cx.read(|cx| cx.active_window()), Some(main));
}

#[gpui_kit::test]
fn closing_and_reopening_leaves_one_app_on_the_latest_view(cx: &mut TestAppContext) {
    let shell = Shell::launch(false, cx);
    let first = shell.main(cx).unwrap();
    close(first, cx);
    assert_eq!(windows(cx), 0);
    assert_eq!(shell.main(cx), None);

    let latest = build(&Input::new(Connection::NoAgent, None, Clock::new(0, 0)));
    shell.bridge.present(&Shown {
        revision: 1,
        view: latest.clone(),
        announce: vec!["while closed".into()],
    });
    cx.run_until_parked();
    assert_eq!(shell.tray.borrow().as_ref(), Some(&latest));

    shell.send(Effect::Show, cx);
    assert_eq!(windows(cx), 1);
    assert_ne!(shell.main(cx), Some(first));
    cx.read(|cx| {
        let screen = shell.screen.read(cx);
        assert_eq!(screen.view.as_deref(), Some(&latest));
        assert!(screen.announced.is_empty());
    });
}

#[gpui_kit::test]
fn several_show_requests_while_opening_lead_to_one_window(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    shell.update(cx, |screen, cx| {
        screen.show(cx);
        screen.show(cx);
        screen.show(cx);
        assert!(screen.main.is_opening());
    });
    cx.run_until_parked();
    assert_eq!(windows(cx), 1);

    shell.bridge.send(Effect::Show);
    shell.bridge.send(Effect::Show);
    cx.run_until_parked();
    assert_eq!(windows(cx), 1);
    assert_eq!(shell.log.all(), [LAUNCHED, OPENED]);
}

#[gpui_kit::test]
fn several_questions_while_opening_lead_to_one_question_window(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    shell.update(cx, |screen, cx| {
        for then in [Then::Quit, Then::Act(Act::StopAll), Then::Quit] {
            screen.deliver(super::Delivery::Effect(question(then)), cx);
            assert!(screen.question.is_opening());
        }
    });
    cx.run_until_parked();
    assert_eq!(windows(cx), 1);
    assert_eq!(shell.log.all(), [LAUNCHED, ASKED]);

    close(shell.question_window(cx).unwrap(), cx);
    assert_eq!(shell.question_window(cx), None);
}

#[gpui_kit::test]
fn a_question_while_the_main_window_is_opening_has_its_own_window(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    for then in [Then::Quit, Then::Act(Act::StopAll)] {
        shell.update(cx, |screen, cx| {
            screen.show(cx);
            // a window can say it is shown before the shell is told that it is open
            screen.deliver(super::Delivery::Effect(Effect::WindowShown), cx);
            screen.deliver(super::Delivery::Effect(question(then)), cx);
            assert!(screen.main.is_opening());
            assert!(screen.question.is_opening());
        });
        cx.run_until_parked();
        assert_eq!(windows(cx), 2);
        let (main, asked) = (shell.main(cx).unwrap(), shell.question_window(cx).unwrap());
        assert_ne!(main, asked);
        close(asked, cx);
        close(main, cx);
    }
}

#[gpui_kit::test]
fn a_failed_opening_is_logged_and_the_next_request_tries_again(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(RefuseWindows));
    let shell = Shell::launch(false, cx);
    assert_eq!(windows(cx), 0);
    assert_eq!(
        shell.log.all(),
        [
            "Marshal cannot show its window: the test refuses windows",
            LAUNCHED,
            RELEASED,
        ]
    );

    shell.send(question(Then::Quit), cx);
    assert_eq!(windows(cx), 0);
    assert_eq!(
        shell.log.all()[3..],
        [
            "Marshal cannot show its question: the test refuses windows",
            RELEASED,
        ]
    );

    cx.update(|cx| cx.remove_global::<RefuseWindows>());
    shell.send(Effect::Show, cx);
    shell.send(question(Then::Quit), cx);
    assert_eq!(windows(cx), 2);
    assert_eq!(shell.log.all()[5..], [OPENED, ASKED]);
}

#[gpui_kit::test(iterations = 20)]
fn quitting_while_a_window_is_opening_leaves_none(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    // without the end of the app, these two requests open two windows
    shell.bridge.send(Effect::Show);
    shell.bridge.send(question(Then::Quit));
    cx.run_until_parked();
    assert_eq!(windows(cx), 2);
    close(shell.question_window(cx).unwrap(), cx);
    close(shell.main(cx).unwrap(), cx);

    shell.bridge.send(Effect::Show);
    shell.bridge.send(question(Then::Quit));
    shell.send(Effect::Shutdown, cx);
    assert_eq!(windows(cx), 0);

    shell.update(cx, |screen, cx| {
        screen.show(cx);
        screen.deliver(super::Delivery::Effect(question(Then::Quit)), cx);
    });
    cx.run_until_parked();
    assert_eq!(windows(cx), 0);
}

#[gpui_kit::test(iterations = 20)]
fn the_end_of_the_session_while_a_window_is_opening_leaves_none(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    shell.update(cx, |screen, cx| {
        screen.show(cx);
        screen.deliver(super::Delivery::Effect(question(Then::Quit)), cx);
        assert!(screen.main.is_opening());
        assert!(screen.question.is_opening());
    });
    // what the platform runs when the system ends the app
    cx.update(|cx| cx.shutdown());
    cx.run_until_parked();
    assert_eq!(windows(cx), 0);
    assert_eq!(shell.log.all(), [LAUNCHED]);
}

#[gpui_kit::test]
fn the_display_is_not_released_while_a_window_is_opening(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    shell.send(question(Then::Quit), cx);
    let asked = shell.question_window(cx).unwrap();
    assert!(shell.display.attached.get());

    cx.update(|cx| {
        shell.screen.update(cx, |screen, cx| screen.show(cx));
        asked
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        assert!(cx.windows().is_empty());
        assert!(shell.screen.read(cx).main.is_opening());
    });
    assert_eq!(shell.display.releases.get(), 0);
    cx.run_until_parked();
    assert_eq!(shell.display.releases.get(), 0);

    // with nothing opening, closing the last window does release it
    close(shell.main(cx).unwrap(), cx);
    assert_eq!(shell.display.releases.get(), 1);
    assert!(!shell.display.attached.get());
}

#[gpui_kit::test]
fn the_display_is_not_released_while_a_question_window_is_opening(cx: &mut TestAppContext) {
    let shell = Shell::launch(false, cx);
    let main = shell.main(cx).unwrap();
    cx.update(|cx| {
        shell.screen.update(cx, |screen, cx| {
            screen.deliver(super::Delivery::Effect(question(Then::Quit)), cx)
        });
        main.update(cx, |_, window, _| window.remove_window())
            .unwrap();
        assert!(cx.windows().is_empty());
        assert!(shell.screen.read(cx).question.is_opening());
    });
    cx.run_until_parked();
    assert_eq!(shell.display.releases.get(), 0);

    close(shell.question_window(cx).unwrap(), cx);
    assert_eq!(shell.display.releases.get(), 1);
}

#[gpui_kit::test]
fn a_main_window_closed_while_it_is_opening_completes_the_launch(cx: &mut TestAppContext) {
    let shell = Shell::launch(false, cx);
    let main = shell.main(cx).unwrap();
    // the moment between the engine building the window and telling the shell
    shell.update(cx, |screen, _| {
        screen.launching = true;
        screen.main = super::WindowState::opening(Task::ready(()));
        assert!(screen.main.built(main));
    });
    close(main, cx);
    assert!(!cx.read(|cx| shell.screen.read(cx).main.is_opening()));
    assert_eq!(shell.log.all(), [OPENED, LAUNCHED, LAUNCHED, RELEASED]);

    shell.send(Effect::Show, cx);
    assert_eq!(windows(cx), 1);
}

#[gpui_kit::test]
fn a_question_window_closed_while_it_is_opening_can_be_asked_again(cx: &mut TestAppContext) {
    let shell = Shell::launch(true, cx);
    shell.send(question(Then::Quit), cx);
    let asked = shell.question_window(cx).unwrap();
    // the moment between the engine building the window and telling the shell
    shell.update(cx, |screen, _| {
        screen.question = super::WindowState::opening(Task::ready(()));
        assert!(screen.question.built(asked));
    });
    close(asked, cx);
    assert!(!cx.read(|cx| shell.screen.read(cx).question.is_opening()));

    shell.send(question(Then::Quit), cx);
    assert_eq!(windows(cx), 1);
}

#[gpui_kit::test]
fn a_release_is_logged_when_it_has_finished(cx: &mut TestAppContext) {
    let shell = Shell::launch(false, cx);
    shell.display.release_takes.set(Duration::from_secs(5));
    close(shell.main(cx).unwrap(), cx);
    assert_eq!(shell.display.releases.get(), 1);
    assert_eq!(shell.log.all(), [OPENED, LAUNCHED]);

    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(shell.log.all(), [OPENED, LAUNCHED, RELEASED]);
}

#[gpui_kit::test]
fn a_display_that_cannot_be_attached_or_released_is_logged(cx: &mut TestAppContext) {
    let display = Rc::new(DisplayState::default());
    display.refuses_attach.set(true);
    let shell = Shell::launch_on(display, false, cx);
    assert_eq!(windows(cx), 0);
    assert_eq!(
        shell.log.all(),
        ["Marshal cannot attach its display: no display", LAUNCHED]
    );

    shell.display.refuses_attach.set(false);
    shell.display.refuses_release.set(true);
    shell.send(Effect::Show, cx);
    close(shell.main(cx).unwrap(), cx);
    assert_eq!(
        shell.log.all()[2..],
        [OPENED, "Marshal cannot release its display: still in use"]
    );
}
