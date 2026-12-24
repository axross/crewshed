use crewshed_session::{Act, Handle, Then};
use crewshed_view::Confirmation;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, Bounds, Context, Entity, FocusHandle, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowKind, WindowOptions, px, size,
};

use super::Screen;
use super::window_state::{self, InWindow, WindowState};

pub(super) enum Pending {
    InMain(AnyWindowHandle, Entity<Question>),
    Separate(AnyWindowHandle),
}

impl InWindow for Pending {
    fn window(&self) -> AnyWindowHandle {
        match self {
            Self::InMain(window, _) | Self::Separate(window) => *window,
        }
    }
}

pub(super) struct Question {
    words: Confirmation,
    cancel: FocusHandle,
    then: Option<Then>,
    handle: Handle,
    main: Option<WeakEntity<Screen>>,
    /// what had the focus in the main window before the question took it over.
    back: Option<FocusHandle>,
}

pub(super) fn ask(screen: &mut Screen, words: Confirmation, then: Then, cx: &mut Context<Screen>) {
    if screen.quitting || screen.question.is_opening() {
        return;
    }
    if let Some(pending) = screen.question.open() {
        match pending
            .window()
            .update(cx, |_, window, _| window.activate_window())
        {
            Ok(()) => cx.activate(true),
            Err(error) => screen.cannot_show("question", &error, cx),
        }
        return;
    }
    let cancel = cx.focus_handle();
    let mut question = Question {
        words,
        cancel: cancel.clone(),
        then: Some(then),
        handle: screen.handle.clone(),
        main: None,
        back: None,
    };
    // a main window that is still opening is not shown, so the question has its own.
    if matches!(then, Then::Act(Act::StopAll | Act::StopBuild))
        && screen.visible
        && let Some(&main) = screen.main.open()
    {
        question.main = Some(cx.weak_entity());
        match main.update(cx, |_, window, cx| {
            window.activate_window();
            let back = window.focused(cx);
            cancel.focus(window, cx);
            back
        }) {
            Ok(back) => {
                question.back = back;
                screen.token.clear(cx);
                let question = cx.new(|_| question);
                screen.question = WindowState::Open(Pending::InMain(main, question));
                cx.activate(true);
            }
            Err(error) => screen.cannot_show("question", &error, cx),
        }
    } else {
        open_own_window(screen, question, cancel, cx);
    }
}

fn open_own_window(
    screen: &mut Screen,
    question: Question,
    cancel: FocusHandle,
    cx: &mut Context<Screen>,
) {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Marshal".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(440.), px(240.)),
            cx,
        ))),
        kind: WindowKind::Floating,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let owner = cx.entity();
    let request = window_state::request(options, cx, move |window, cx| {
        if !owner.update(cx, |screen, _| {
            screen.question.built(window.window_handle())
        }) {
            window_state::discard(window, cx);
        }
        cancel.focus(window, cx);
        cx.new(|_| question)
    });
    let opening = cx.spawn(async move |screen, cx| {
        let opened = request.await;
        let _ = screen.update(cx, |screen, cx| match opened {
            Ok((window, _)) => {
                screen.question = WindowState::Open(Pending::Separate(window));
                cx.activate(true);
                screen.log.info("Marshal opened a question window.");
            }
            Err(error) => {
                screen.question = WindowState::Closed;
                screen.cannot_show("question", &error, cx);
            }
        });
    });
    screen.question = WindowState::opening(opening);
}

impl Question {
    fn answer(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(then) = self.then.take() else { return };
        if let Some(main) = &self.main {
            let _ = main.update(cx, |screen, cx| {
                screen.question = WindowState::Closed;
                cx.notify();
            });
            // a control that is gone by now hands the focus on as the window renders
            if let Some(back) = self.back.take() {
                back.focus(window, cx);
            }
        } else {
            window.remove_window();
        }
        if yes {
            match then {
                Then::Quit => self.handle.quit(),
                Then::Act(act) => {
                    let handle = self.handle.clone();
                    cx.spawn(async move |_, _| {
                        let _ = handle.act(act).await;
                    })
                    .detach();
                }
            }
        }
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (panel, colors) = super::panel(window, cx);
        panel
            .on_key_down(
                cx.listener(|question, key: &gpui_kit::KeyDownEvent, window, cx| {
                    if key.keystroke.key == "escape" {
                        question.answer(false, window, cx);
                    }
                }),
            )
            .child(super::line("question-title", self.words.title.clone()))
            .child(super::line("question-body", self.words.body.clone()))
            .child(
                super::button("cancel", self.words.cancel.clone(), &colors)
                    .track_focus(&self.cancel)
                    .on_click(
                        cx.listener(|question, _, window, cx| question.answer(false, window, cx)),
                    ),
            )
            .child(
                super::button("confirm", self.words.confirm.clone(), &colors).on_click(
                    cx.listener(|question, _, window, cx| question.answer(true, window, cx)),
                ),
            )
    }
}
