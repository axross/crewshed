//! exercise the real foreground event loop with the engine's display-free Linux windows.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, mpsc};
use std::time::Duration;

use crewshed_session::{Act, Present, Shown, Then};
use crewshed_view::{Clock, Connection, Input, build};
use gpui_kit::{App, AsyncApp, KeyUpEvent, Keystroke, PlatformInput, QuitMode};

use super::test_support::{Lines, idle_handle, question};
use super::window_state::InWindow as _;
use super::{Delivery, Desktop, Effect, Resident, attach, bridge, question::Pending};

#[test]
fn a_closed_window_reopens_on_the_latest_view() {
    let (done, finished) = mpsc::channel();
    let foreground = std::thread::spawn(move || {
        gpui_kit::platform::headless()
            .with_quit_mode(QuitMode::Explicit)
            .run(exercise);
        done.send(()).unwrap();
    });
    finished.recv_timeout(Duration::from_secs(15)).unwrap();
    foreground.join().unwrap();
}

/// a window opens after its request, and a message arrives after it is sent. the
/// outer test bounds the complete event loop.
async fn until(cx: &mut AsyncApp, ready: impl Fn(&App) -> bool) {
    while !cx.update(|cx| ready(cx)) {
        cx.background_executor()
            .timer(Duration::from_millis(10))
            .await;
    }
}

fn exercise(cx: &mut App) {
    gpui_kit::init(cx);
    let (bridge, inbox) = bridge::channel();
    let handle = idle_handle(bridge.clone());
    let desktop = Desktop::of_this_platform(bridge.clone(), cx).unwrap();
    let log = Arc::new(Lines::default());
    attach(handle, bridge.clone(), inbox, true, log, desktop, cx);
    let screen = cx.global::<Resident>().screen.clone();
    assert!(cx.windows().is_empty());
    screen.update(cx, |screen, cx| {
        screen.deliver(Delivery::Effect(question(Then::Quit)), cx);
        screen.deliver(Delivery::Effect(question(Then::Act(Act::StopAll))), cx);
        assert!(screen.question.is_opening());
    });
    cx.spawn(async move |cx| {
        until(cx, |cx| screen.read(cx).question.open().is_some()).await;
        let standalone = cx.update(|cx| {
            let standalone = screen.read(cx).question.open().unwrap().window();
            assert_eq!(cx.windows(), [standalone]);
            standalone
        });
        standalone
            .update(cx, |_, window, cx| {
                let keystroke = Keystroke::parse("enter").unwrap();
                window.dispatch_keystroke(keystroke.clone(), cx);
                window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
            })
            .unwrap();
        cx.update(|cx| {
            assert!(screen.read(cx).question.open().is_none());
            assert!(cx.windows().is_empty());
        });
        bridge.send(Effect::Show);
        until(cx, |cx| screen.read(cx).main.open().is_some()).await;
        let first = cx.update(|cx| {
            let first = *screen.read(cx).main.open().unwrap();
            // the headless platform reports every window hidden. deliver the same
            // visibility change as a desktop window becoming visible.
            screen.update(cx, |screen, cx| {
                screen.deliver(Delivery::Effect(Effect::WindowShown), cx);
                for then in [Then::Act(Act::StopAll), Then::Quit] {
                    screen.deliver(Delivery::Effect(question(then)), cx);
                    assert!(matches!(
                        screen.question.open(),
                        Some(Pending::InMain(_, _))
                    ));
                }
            });
            assert_eq!(cx.windows(), [first]);
            first
        });
        first
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.update(|cx| {
            assert!(screen.read(cx).main.open().is_none());
            assert!(screen.read(cx).question.open().is_none());
        });
        let expected = build(&Input::new(
            Connection::StartingCrewshed,
            None,
            Clock::new(0, 0),
        ));
        bridge.present(&Shown {
            revision: 2,
            view: expected.clone(),
            announce: vec!["while closed".into()],
        });
        // the foreground mailbox delivers the snapshot independently of any window.
        until(cx, |cx| screen.read(cx).view.is_some()).await;
        cx.update(|cx| screen.update(cx, |screen, cx| screen.show(cx)));
        until(cx, |cx| screen.read(cx).main.open().is_some()).await;
        cx.update(|cx| {
            let state = screen.read(cx);
            assert_eq!(state.view.as_deref(), Some(&expected));
            assert_ne!(state.main.open(), Some(&first));
            assert!(state.announcements.is_empty());
            assert!(state.announced.is_empty());
        });
        bridge.send(Effect::Shutdown);
    })
    .detach();
}
