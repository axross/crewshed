//! The selectable native shell. Its foreground entity outlives every window;
//! only the session's completion ends the ordinary application loop.

mod activation;
mod bridge;
mod desktop;
#[cfg(any(windows, target_os = "macos"))]
mod native;
mod question;
mod routing;
mod token;
mod unavailable;
mod window_state;

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crewshed_session::{Act, Chosen, Confirmable, Handle, Log, NoUpdates, Present, Then, choose};
use crewshed_view::View;
use gpui_kit::base::input::{Input, InputEditorStyle, InputState};
use gpui_kit::base::{Button, ColorTokens, InputBase, RoleOverride, ScrollBounce};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Context, Div, ElementId, Entity, Global, QuitMode,
    Result as EngineResult, Role, ScrollHandle, SharedString, Task, TestSupportExt as _, Text,
    TitlebarOptions, Window, WindowAppearance, WindowId, WindowOptions, div,
};
use tokio::runtime::{Builder, Handle as RuntimeHandle};

use crate::host::Host;
use bridge::{Bridge, Delivery, Effect};
use desktop::{Desktop, Display, Tray};
use window_state::WindowState;

pub fn run() -> ExitCode {
    let runtime = match Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: Marshal cannot start its session runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    let primary = match runtime.block_on(activation::claim()) {
        Ok(Some(primary)) => primary,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: Marshal cannot establish GUI activation: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (bridge, inbox) = bridge::channel();
    let activation = bridge.clone();
    let listener = runtime.spawn(primary.listen(move || activation.send(Effect::Show)));
    let executor = runtime.handle().clone();
    let status = Rc::new(Cell::new(ExitCode::SUCCESS));
    let result = Rc::clone(&status);
    let app = gpui_kit::application().with_quit_mode(QuitMode::Explicit);
    #[cfg(any(windows, target_os = "macos"))]
    let app = app.with_windowing(gpui_kit::WindowingRequest::Headless);
    let reopen = bridge.clone();
    app.on_reopen(move |_| reopen.send(Effect::Show));
    app.run(move |cx| {
        if let Err(error) = start(executor, bridge, inbox, cx) {
            eprintln!("error: Marshal cannot start: {error}");
            result.set(ExitCode::FAILURE);
            cx.quit();
        }
    });
    // A platform-forced exit can return before the session ends. Never wait
    // for a callback on the event loop that has already returned.
    listener.abort();
    runtime.shutdown_timeout(Duration::from_secs(2));
    status.get()
}

struct Resident {
    screen: Entity<Screen>,
    _receiver: gpui_kit::Task<()>,
}
impl Global for Resident {}

fn start(
    runtime: RuntimeHandle,
    bridge: Arc<Bridge>,
    inbox: bridge::Inbox,
    cx: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    let host = Host::resolve()?;
    let at_login = host.at_login;
    let log = Arc::clone(&host.log);
    gpui_kit::init(cx);
    let (handle, session) = host.session(bridge.clone(), |_, _, _, _| (None, Arc::new(NoUpdates)));
    let desktop = Desktop::of_this_platform(Arc::clone(&bridge), cx)?;
    attach(
        handle,
        Arc::clone(&bridge),
        inbox,
        at_login,
        log,
        desktop,
        cx,
    );
    runtime.spawn(async move {
        session.await;
        bridge.send(Effect::Shutdown);
    });
    Ok(())
}

fn attach(
    handle: Handle,
    bridge: Arc<Bridge>,
    mut inbox: bridge::Inbox,
    at_login: bool,
    log: Arc<dyn Log>,
    desktop: Desktop,
    cx: &mut App,
) {
    let Desktop { tray, display } = desktop;
    let screen = cx.new(|_| Screen {
        tray,
        display,
        log,
        handle,
        bridge,
        routing: routing::Routing::default(),
        token: token::Token::default(),
        main: WindowState::Closed,
        question: WindowState::Closed,
        launching: true,
        quitting: false,
        view: None,
        visible: false,
        announcement_id: 0,
        announcements: Vec::new(),
        announced: String::new(),
    });
    let observed = screen.clone();
    cx.on_window_closed(move |cx, id| {
        observed.update(cx, |screen, cx| screen.window_closed(id, cx));
    })
    .detach();
    // the platform can end the app before the session does, as at the end of a
    // Windows session.
    let ending = screen.downgrade();
    cx.on_app_quit(move |cx| {
        let empty = ending.update(cx, |screen, _| {
            screen.stop_opening();
            screen.token.emptying()
        });
        // the windows go next, so the token field is emptied now, not in a later turn
        if let Ok(Some(empty)) = empty {
            empty(cx);
        }
        std::future::ready(())
    })
    .detach();
    screen.update(cx, |screen, _| {
        if at_login {
            screen.finish_launch();
        } else {
            screen.bridge.send(Effect::Show);
        }
    });
    let receiver = cx.spawn(async move |cx| {
        while let Some(delivery) = inbox.recv().await {
            let screen = cx.update(|cx| cx.global::<Resident>().screen.clone());
            let shows = matches!(delivery, Delivery::Effect(Effect::Show));
            if shows || matches!(delivery, Delivery::Effect(Effect::Question { .. })) {
                let attaching = screen.update(cx, |screen, cx| screen.attach_display(cx));
                if let Some(attaching) = attaching
                    && let Err(error) = attaching.await
                {
                    screen.update(cx, |screen, _| screen.cannot_attach(&error, shows));
                    continue;
                }
            }
            let ends = matches!(delivery, Delivery::Effect(Effect::Shutdown));
            screen.update(cx, |screen, cx| screen.deliver(delivery, cx));
            if ends {
                break;
            }
        }
    });
    cx.set_global(Resident {
        screen,
        _receiver: receiver,
    });
}

struct Screen {
    tray: Box<dyn Tray>,
    display: Option<Box<dyn Display>>,
    log: Arc<dyn Log>,
    handle: Handle,
    bridge: Arc<Bridge>,
    routing: routing::Routing,
    token: token::Token,
    main: WindowState<AnyWindowHandle>,
    question: WindowState<question::Pending>,
    /// until the log says that the launch is complete.
    launching: bool,
    /// the app is ending, so no window is opened from here on.
    quitting: bool,
    view: Option<Box<View>>,
    visible: bool,
    announcement_id: u64,
    announcements: Vec<String>,
    announced: String,
}

impl Screen {
    fn deliver(&mut self, delivery: Delivery, cx: &mut Context<Self>) {
        match delivery {
            Delivery::Snapshot(view) => {
                self.tray.show(&view, cx);
                self.routing
                    .close_outdated_review(view.window.editor.as_ref());
                self.token.follow(&view, cx);
                self.view = Some(view);
            }
            Delivery::Effect(Effect::Show) => self.show(cx),
            Delivery::Effect(Effect::Menu(id)) => self.run_menu_item(&id, cx),
            Delivery::Effect(Effect::Announce(message)) => {
                if self.visible && self.main.open().is_some() {
                    self.announcements.push(message);
                }
            }
            Delivery::Effect(Effect::WindowShown) => self.visible = true,
            Delivery::Effect(Effect::ClearSecrets) => {
                self.visible = false;
                self.token.clear(cx);
                self.announcements.clear();
                self.announced.clear();
            }
            Delivery::Effect(Effect::Question { question, then }) => {
                self.routing.invalidate_review();
                question::ask(self, question, then, cx);
            }
            Delivery::Effect(Effect::Shutdown) => {
                self.stop_opening();
                cx.quit();
            }
        }
        cx.notify();
    }

    /// brings the main window up: the one that is open or opening, or a new one.
    fn show(&mut self, cx: &mut Context<Self>) {
        if self.quitting || self.main.is_opening() {
            return;
        }
        let Some(&main) = self.main.open() else {
            self.open_main(cx);
            return;
        };
        cx.activate(true);
        if let Err(error) = main.update(cx, |_, window, _| window.activate_window()) {
            self.cannot_show("window", &error, cx);
        }
    }

    fn open_main(&mut self, cx: &mut Context<Self>) {
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Marshal".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let screen = cx.entity();
        let request = window_state::request(options, cx, move |window, cx| {
            screen.update(cx, |screen, cx| screen.main_built(window, cx));
            screen
        });
        let opening = cx.spawn(async move |screen, cx| {
            let opened = request.await;
            let _ = screen.update(cx, |screen, cx| match opened {
                Ok((window, _)) => screen.main_opened(window, cx),
                Err(error) => {
                    screen.main = WindowState::Closed;
                    screen.cannot_show("window", &error, cx);
                    screen.finish_launch();
                }
            });
        });
        self.main = WindowState::opening(opening);
    }

    fn main_built(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.main.built(window.window_handle()) {
            window_state::discard(window, cx);
            return;
        }
        self.routing.opening();
        let handle = self.handle.clone();
        let bridge = Arc::clone(&self.bridge);
        let set_visible = move |visible| {
            handle.window_shown(visible);
            bridge.send(if visible {
                Effect::WindowShown
            } else {
                Effect::ClearSecrets
            });
        };
        // the platform asks here for its close button; cmd-w comes through close_window
        let screen = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let id = window.window_handle().window_id();
            let _ = screen.update(cx, |screen, cx| screen.closing(id, cx));
            true
        });
        set_visible(window.is_visible());
        window
            .observe_window_visibility(move |visibility, _, _| set_visible(visibility.is_visible()))
            .detach();
    }

    fn main_opened(&mut self, window: AnyWindowHandle, cx: &mut Context<Self>) {
        self.main = WindowState::Open(window);
        #[cfg(target_os = "macos")]
        cx.set_activation_policy(gpui_kit::ActivationPolicy::Regular);
        cx.activate(true);
        self.log.info("Marshal opened its window.");
        let handle = self.handle.clone();
        let bridge = Arc::clone(&self.bridge);
        cx.spawn(async move |_, _| {
            if let Ok(shown) = handle.read_view(None).await {
                bridge.present(&shown);
            }
        })
        .detach();
        self.finish_launch();
        cx.notify();
    }

    /// logs, once, that the launch is complete: the tray is there, and a window the
    /// launch asked for has opened or failed to.
    fn finish_launch(&mut self) {
        if std::mem::take(&mut self.launching) {
            self.log.info("Marshal finished launching.");
        }
    }

    /// the user is closing `window`, which still stands. a main window has its token
    /// field emptied before it goes, so that nothing that holds the field has the token.
    fn closing(&mut self, window: WindowId, cx: &mut Context<Self>) {
        if self.main.is_window(window) {
            self.token.clear(cx);
        }
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut Context<Self>) {
        if self.main.is_window(id) {
            self.main = WindowState::Closed;
            self.routing.closed(cx);
            self.token.closed();
            #[cfg(target_os = "macos")]
            cx.set_activation_policy(gpui_kit::ActivationPolicy::Accessory);
            self.handle.window_shown(false);
            self.bridge.send(Effect::ClearSecrets);
            // a window closed while it was opening is never reported as opened.
            self.finish_launch();
        }
        if self.question.is_window(id) {
            self.question = WindowState::Closed;
        }
        cx.notify();
        self.release_unused_display(cx);
    }

    fn stop_opening(&mut self) {
        self.quitting = true;
        self.main.cancel_opening();
        self.question.cancel_opening();
    }

    /// the attaching to wait for before a window is shown; none when none is needed.
    fn attach_display(&self, cx: &App) -> Option<Task<EngineResult<()>>> {
        let display = self.display.as_ref()?;
        (!self.quitting && !display.is_attached(cx)).then(|| display.attach(cx))
    }

    fn cannot_attach(&mut self, error: &dyn std::fmt::Display, shows: bool) {
        self.log
            .warn(&format!("Marshal cannot attach its display: {error}"));
        if shows {
            self.finish_launch();
        }
    }

    /// releases the display once no window is open or opening.
    fn release_unused_display(&self, cx: &mut Context<Self>) {
        let Some(display) = &self.display else { return };
        if !cx.windows().is_empty()
            || self.main.is_opening()
            || self.question.is_opening()
            || !display.is_attached(cx)
        {
            return;
        }
        let released = display.release(cx);
        let log = Arc::clone(&self.log);
        cx.spawn(async move |_, _| match released.await {
            Ok(()) => log.info("Marshal released the display."),
            Err(error) => log.warn(&format!("Marshal cannot release its display: {error}")),
        })
        .detach();
    }

    fn cannot_show(&self, what: &str, error: &dyn std::fmt::Display, cx: &mut Context<Self>) {
        self.log
            .warn(&format!("Marshal cannot show its {what}: {error}"));
        self.release_unused_display(cx);
    }

    fn run_menu_item(&self, id: &str, cx: &mut Context<Self>) {
        let Some(item) = self.view.as_ref().and_then(|view| {
            view.menu
                .items
                .iter()
                .find(|item| crewshed_tray::menu_id(&item.action) == Some(id))
        }) else {
            return;
        };
        match choose(item, self.visible && self.main.open().is_some()) {
            Chosen::Open => self.bridge.send(Effect::Show),
            Chosen::Quit => self.handle.quit(),
            Chosen::AskInMainWindow { question, then } => {
                let act = match then {
                    Confirmable::StopAll => Act::StopAll,
                    Confirmable::StopBuild => Act::StopBuild,
                };
                self.bridge.send(Effect::Question {
                    question,
                    then: Then::Act(act),
                });
            }
            Chosen::AskInOwnWindow { question, then } => {
                self.bridge.send(Effect::Question { question, then })
            }
            choice @ (Chosen::Run(_) | Chosen::TryAgain) => {
                let handle = self.handle.clone();
                cx.spawn(async move |_, _| {
                    let result = if let Chosen::Run(act) = choice {
                        handle.act(act).await
                    } else {
                        handle.try_again().await
                    };
                    if let Err(error) = result {
                        eprintln!("warning: Marshal menu action failed: {error}");
                    }
                })
                .detach();
            }
            Chosen::Nothing => {}
        }
    }
}

/// closes `window` as its close button does. the menu's Close and cmd-w come here,
/// since a window that the app removes is not asked first.
#[cfg(target_os = "macos")]
fn close_window(window: AnyWindowHandle, cx: &mut App) {
    let screen = cx.global::<Resident>().screen.clone();
    screen.update(cx, |screen, cx| screen.closing(window.window_id(), cx));
    // queued after the emptying, which needs the window
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    });
}

/// while a test holds it, windows take the dark palette, since GPUI's test window is
/// always light.
#[cfg(all(test, debug_assertions))]
pub(super) struct DarkWindows;

#[cfg(all(test, debug_assertions))]
impl Global for DarkWindows {}

/// the colours of the window's appearance. the light ring takes the muted text colour,
/// since the palette's own ring is too faint beside a button.
fn palette(window: &Window, _cx: &App) -> ColorTokens {
    let dark = matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    #[cfg(all(test, debug_assertions))]
    let dark = dark || _cx.has_global::<DarkWindows>();
    if dark {
        return ColorTokens::dark();
    }
    let mut colors = ColorTokens::light();
    colors.ring = colors.muted_foreground;
    colors
}

/// a line of text that assistive technology reads, in a place a test can find.
fn line(id: impl Into<ElementId>, text: impl Into<SharedString>) -> impl IntoElement {
    let id = id.into();
    div()
        .id(id.clone())
        .child(Text::new(id, text.into()))
        .test_support()
}

fn panel(window: &Window, cx: &App) -> (Div, ColorTokens) {
    let colors = palette(window, cx);
    let panel = div()
        .size_full()
        .flex()
        .flex_col()
        .items_start()
        .gap_4()
        .p_4()
        .bg(colors.background)
        .text_color(colors.foreground);
    (panel, colors)
}

fn button(id: &'static str, label: String, colors: &ColorTokens) -> Button {
    Button::new(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .bg(colors.secondary)
        .text_color(colors.secondary_foreground)
        .focus_visible(|style| style.border_color(colors.ring))
        .accessibility_label(label.clone())
        .child(label)
}

/// a text field in Kit's frame, which, unlike a plain one, tells the panel where the
/// field is when Tab reaches it.
fn text_field(
    id: &'static str,
    input: &Entity<InputState>,
    colors: &ColorTokens,
    cx: &mut App,
) -> InputBase {
    // Kit takes the cursor's colour from its own theme, which stays light, and the cursor
    // is all that shows a text field has focus
    let style = InputEditorStyle {
        caret: colors.foreground,
        ..Default::default()
    };
    input.update(cx, |input, _| input.set_editor_style(style));
    InputBase::new(id)
        // the field inside is what assistive technology reads
        .role(RoleOverride::Presentational)
        .w_full()
        .border_1()
        .border_color(colors.border)
        .child(Input::new(input))
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // one handle, so that Quit keeps its focus when it turns unavailable or back, and
        // asked for on every frame, so that a confirmation does not cost the handle
        let quit_focus = window
            .use_keyed_state("quit-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        // kept through a confirmation too, which gives focus back to a control further down
        let panel_scroll = window
            .use_keyed_state("panel-scroll", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        if let Some(question::Pending::InMain(_, question)) = self.question.open() {
            return div().size_full().child(question.clone()).into_any_element();
        }
        let summary = self
            .view
            .as_ref()
            .map_or("Connecting to the agent", |view| &view.menu.summary);
        if !self.announcements.is_empty() {
            self.announcement_id = self.announcement_id.wrapping_add(1);
            self.announced = self.announcements.join("\n");
            self.announcements.clear();
        }
        let (panel, colors) = panel(window, cx);
        let mut panel = panel.child(line("summary", summary.to_owned()));
        if let Some(list) = self.view.as_deref().and_then(View::list) {
            if let Some(pool) = list.pools.first() {
                panel = panel
                    .child(line("pool-name", pool.name.clone()))
                    .child(line("pool-line", pool.line.clone()));
            } else if let Some(note) = &list.pools_note {
                panel = panel.child(line("pools-note", note.clone()));
            }
        }
        let quit_item = self.view.as_ref().and_then(|view| {
            view.menu
                .items
                .iter()
                .find(|item| item.action == crewshed_view::Action::Quit)
        });
        let quit_label = quit_item.map_or("Quit Marshal", |item| item.label.as_str());
        let quit_reason = match quit_item {
            Some(item) if item.available => None,
            item => Some(
                item.and_then(|item| item.reason.as_deref())
                    .unwrap_or("Waiting for the agent's state."),
            ),
        };
        let quit = unavailable::action(
            "quit",
            quit_label,
            quit_reason,
            false,
            &quit_focus,
            &colors,
            cx.listener(|screen, _, _, _| screen.bridge.send(Effect::Menu("quit".into()))),
        );
        let panel = panel
            .id("marshal-panel")
            .overflow_y_scroll()
            .track_scroll(&panel_scroll)
            .child(routing::controls(self, &panel_scroll, window, cx))
            .child(token::controls(self, &panel_scroll, window, cx))
            .child(
                div()
                    .id(("announcement", self.announcement_id))
                    .role(Role::Status)
                    .child(self.announced.clone()),
            )
            .child(quit);
        // only inside a scroll area of its own does Kit bring the control that Tab reaches into
        // view. the panel goes on scrolling itself, without a bounce
        ScrollBounce::new("panel-bounce", &panel_scroll, panel)
            .enabled(false)
            .scroll_wheel(false)
            .into_any_element()
    }
}

#[cfg(all(test, debug_assertions, target_os = "linux"))]
mod lifecycle_test;
#[cfg(all(test, debug_assertions))]
mod screen_test;
#[cfg(all(test, debug_assertions))]
mod test_support;
#[cfg(all(test, debug_assertions))]
mod window_test;
