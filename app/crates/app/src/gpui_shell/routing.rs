use crewshed_core::agent::config::ConfigChange;
use crewshed_session::{ConfigAnswer, ConfigRequest, Failure, with_problems};
use crewshed_view::EditorAccess;
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::input::{Input, InputAccessibility, InputEditorStyle, InputState};
use gpui_kit::base::{Dialog, DialogBackdrop, DialogPopup, InputBase, RoleOverride};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable as _, KeyDownEvent, Pixels, Role,
    ScrollHandle, Text, Window, div, px,
};
use serde_json::json;

use super::{Screen, button, line, palette, unavailable};

// said of the label as it stands, so they go when the field comes to say something else
const SAVED: &str = "Routing label saved.";
const UNCHANGED: &str = "Change the routing label before reviewing.";

/// one handle for each control that takes focus, kept for as long as the app runs, so
/// that an action holds its focus whether it can be taken or not.
#[derive(Clone)]
struct Focus {
    read: FocusHandle,
    review: FocusHandle,
    effects: FocusHandle,
    cancel: FocusHandle,
    apply: FocusHandle,
}

impl Focus {
    fn new(cx: &mut App) -> Self {
        Self {
            read: cx.focus_handle(),
            review: cx.focus_handle(),
            effects: cx.focus_handle(),
            cancel: cx.focus_handle(),
            apply: cx.focus_handle(),
        }
    }

    /// a control of the editor that had the focus and is no longer shown hands it on:
    /// the read action to `after_read`, any other to `shown`. focus that is anywhere
    /// else stays there. says whether it moved.
    fn hand_on(
        &self,
        shown: &FocusHandle,
        after_read: &FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let gone = |own: &FocusHandle| own != shown && own.is_focused(window);
        let to = if gone(&self.read) {
            after_read
        } else if [&self.review, &self.effects, &self.cancel, &self.apply]
            .into_iter()
            .any(gone)
        {
            shown
        } else {
            return false;
        };
        to.focus(window, cx);
        true
    }
}

#[derive(Default)]
pub(super) struct Routing {
    // The file revision belongs to the read, even when a check returns a new revision.
    source: Option<(String, String)>,
    draft: String,
    input: Option<Entity<InputState>>,
    review: Option<ConfigChange>,
    focus: Option<Focus>,
    /// whether the open review's dialog has taken the focus.
    dialog_shown: bool,
    /// whether the focus was handed to the review action while a request ran, which may
    /// stand lower once the answer is in.
    handed: bool,
    effects_scroll: ScrollHandle,
    busy: bool,
    needs_read: bool,
    generation: u64,
    message: String,
}

impl Routing {
    #[cfg(all(test, debug_assertions))]
    pub(super) fn input(&self) -> Option<&Entity<InputState>> {
        self.input.as_ref()
    }

    /// the main window has closed, and its field and review go with it.
    pub(super) fn closed(&mut self, cx: &App) {
        self.keep_input(cx);
        self.invalidate_review();
    }

    /// a new window shows the file as it is now: a read with no unsaved draft is
    /// forgotten, and offered again.
    pub(super) fn opening(&mut self) {
        if self
            .source
            .as_ref()
            .is_some_and(|(_, label)| self.draft == *label)
        {
            self.source = None;
            self.needs_read = false;
            self.message.clear();
        }
    }

    pub(super) fn close_outdated_review(&mut self, access: Option<&EditorAccess>) {
        if access.is_none_or(|access| {
            access.reason.is_some()
                || self
                    .review
                    .as_ref()
                    .is_some_and(|change| change.applies == access.stopped)
        }) {
            self.invalidate_review();
        }
    }

    /// takes what the field holds as the draft. the field stays, and with it its cursor and
    /// undo history.
    fn copy_input(&mut self, cx: &App) {
        if let Some(input) = &self.input {
            self.draft = input.read(cx).value().to_string();
        }
    }

    /// takes the draft and lets the field go, so that the next one starts from the draft.
    fn keep_input(&mut self, cx: &App) {
        self.copy_input(cx);
        self.input = None;
    }

    /// closes the open review, and has a check still running open none.
    pub(super) fn invalidate_review(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        // what a dialog said goes with it
        if self.review.take().is_some() {
            self.message.clear();
        }
    }

    /// with no editor on screen, none of its controls may keep the focus: Tab would go
    /// nowhere from a control that is not there.
    fn drop_focus(&self, window: &mut Window, cx: &mut App) {
        let control = self.focus.as_ref().is_some_and(|focus| {
            [
                &focus.read,
                &focus.review,
                &focus.effects,
                &focus.cancel,
                &focus.apply,
            ]
            .iter()
            .any(|own| own.is_focused(window))
        });
        let field = self.input.as_ref();
        if control || field.is_some_and(|input| input.focus_handle(cx).is_focused(window)) {
            window.blur(cx);
        }
    }

    fn request(&self, check: bool) -> Option<ConfigRequest> {
        let (revision, original) = self.source.as_ref()?;
        if self.draft == *original || self.needs_read {
            return None;
        }
        let edit = if self.draft.is_empty() {
            json!({"op": "remove", "path": "routing_label"})
        } else {
            json!({"op": "set", "path": "routing_label", "value": self.draft})
        };
        Some(ConfigRequest::Edit {
            revision: revision.clone(),
            edits: json!([edit]),
            check,
        })
    }

    pub(super) fn read(&mut self, answer: ConfigAnswer) -> Result<(), String> {
        let ConfigAnswer::Read(file) = answer else {
            return Err("Unexpected configuration response.".into());
        };
        if file.too_large || !matches!(file.status.as_str(), "valid" | "invalid") {
            return Err("The agent cannot provide editable configuration values.".into());
        }
        let label = file
            .settings
            .get("routing_label")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if self
            .source
            .as_ref()
            .is_none_or(|(_, original)| self.draft == *original)
        {
            self.draft = label.to_owned();
        }
        self.source = Some((file.revision, label.to_owned()));
        self.needs_read = false;
        Ok(())
    }

    fn failure(&mut self, failure: &Failure) {
        self.message = match failure {
            // the agent's message alone names no rule, its problems do
            Failure::Config {
                message, problems, ..
            } => crewshed_view::plain(&with_problems(message, problems)),
            _ => failure.words(),
        };
        if matches!(failure, Failure::Lost | Failure::TimedOut)
            || matches!(failure, Failure::Config { code, .. } if code == "config_changed")
        {
            self.needs_read = true;
            if !self.message.ends_with('.') {
                self.message.push('.');
            }
            self.message
                .push_str(" Read the current configuration and review again.");
        }
    }
}

fn access(screen: &Screen) -> Option<&EditorAccess> {
    screen.view.as_ref()?.window.editor.as_ref()
}

fn read_file(screen: &mut Screen, cx: &mut Context<Screen>) {
    if screen.routing.busy || access(screen).is_none_or(|a| a.read_reason.is_some()) {
        return;
    }
    screen.routing.keep_input(cx);
    screen.routing.busy = true;
    screen.routing.message = "Reading configuration…".into();
    cx.notify();
    let handle = screen.handle.clone();
    cx.spawn(async move |weak, cx| {
        let answer = handle.config(ConfigRequest::Read).await;
        let _ = weak.update(cx, |screen, cx| {
            let editor = &mut screen.routing;
            editor.busy = false;
            editor.message = match answer {
                Ok(answer) => editor.read(answer).err().unwrap_or_default(),
                Err(error) => error.words(),
            };
            cx.notify();
        });
    })
    .detach();
}

fn checked(screen: &Screen, change: &ConfigChange, generation: u64) -> bool {
    screen.routing.generation == generation
        && access(screen).is_some_and(|a| a.reason.is_none() && a.stopped != change.applies)
}

fn review(screen: &mut Screen, apply: bool, cx: &mut Context<Screen>) {
    if screen.routing.busy || access(screen).is_none_or(|a| a.reason.is_some()) {
        return;
    }
    screen.routing.copy_input(cx);
    let Some(request) = screen.routing.request(true) else {
        screen.routing.message = UNCHANGED.into();
        cx.notify();
        return;
    };
    let editor = &mut screen.routing;
    let approved = editor.review.take();
    if apply && approved.is_none() {
        return;
    }
    let generation = editor.generation;
    let handle = screen.handle.clone();
    editor.dialog_shown = false;
    editor.busy = true;
    editor.message = "Checking configuration changes…".into();
    cx.notify();
    cx.spawn(async move |weak, cx| {
        let answer = handle.config(request).await;
        let write = weak.update(cx, |screen, cx| {
            cx.notify();
            screen.routing.busy = false;
            match answer {
                Ok(ConfigAnswer::Change(change)) if checked(screen, &change, generation) => {
                    let editor = &mut screen.routing;
                    if apply && approved.as_ref() == Some(&change) {
                        editor.busy = true;
                        editor.message = "Applying configuration…".into();
                        let sent = editor.draft.clone();
                        return editor.request(false).map(|request| (request, sent));
                    }
                    editor.review = Some(change);
                    editor.message = if apply {
                        "The effects changed. Review them again.".into()
                    } else {
                        String::new()
                    };
                }
                Err(failure) => screen.routing.failure(&failure),
                _ => screen.routing.message = "Review again. Marshal's state changed.".into(),
            }
            None
        });
        if let Ok(Some((request, sent))) = write {
            let result = handle.config(request).await;
            let _ = weak.update(cx, |screen, cx| {
                let editor = &mut screen.routing;
                editor.busy = false;
                match result {
                    // the window goes on to show the label the agent has written
                    Ok(ConfigAnswer::Change(change)) => {
                        editor.source = Some((change.revision, sent));
                        editor.message = SAVED.into();
                    }
                    Err(failure) => editor.failure(&failure),
                    _ => editor.message = "Unexpected configuration response.".into(),
                }
                cx.notify();
            });
        }
    })
    .detach();
}

fn dismiss(screen: &mut Screen, cx: &mut Context<Screen>) {
    screen.routing.invalidate_review();
    cx.notify();
}

/// brings `target` wholly into the panel's view, or its top where it is the taller. Kit
/// does this only for a key that moves the focus, not where the app moves it.
fn reveal(panel: &ScrollHandle, target: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let view = panel.bounds();
    let shift = (view.bottom() - target.bottom())
        .min(px(0.))
        .max(view.top() - target.top());
    if shift != px(0.) {
        let panel = panel.clone();
        // the frame being drawn has already placed its content
        window.defer(cx, move |window, _| {
            let mut offset = panel.offset();
            offset.y += shift;
            panel.set_offset(offset);
            window.refresh();
        });
    }
}

/// what the editor has to say, announced as it changes.
fn status(message: &str) -> impl IntoElement {
    div()
        .id("routing-status")
        .role(Role::Status)
        .child(Text::new(
            "routing-status-text".into(),
            message.to_owned().into(),
        ))
        .test_support()
}

fn confirmation(
    screen: &mut Screen,
    window: &mut Window,
    cx: &mut Context<Screen>,
) -> Option<Dialog> {
    let editor = &mut screen.routing;
    let change = editor.review.as_ref()?;
    let Focus {
        effects,
        cancel,
        apply,
        ..
    } = editor.focus.get_or_insert_with(|| Focus::new(cx)).clone();
    if !std::mem::replace(&mut editor.dialog_shown, true) {
        editor.effects_scroll = ScrollHandle::new();
        cancel.focus(window, cx);
    }
    let colors = palette(window, cx);
    let scroll = editor.effects_scroll.clone();
    let mut details = div()
        .id("routing-effects")
        .role(Role::Group)
        .aria_label("Configuration changes")
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .focus_visible(|style| style.border_1().border_color(colors.ring))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let height = scroll.bounds().size.height;
            let mut offset = scroll.offset();
            let bottom = -scroll.max_offset().y;
            offset.y = match event.keystroke.key.as_str() {
                "up" => offset.y + px(24.),
                "down" => offset.y - px(24.),
                "pageup" => offset.y + height,
                "pagedown" => offset.y - height,
                "home" => px(0.),
                "end" => bottom,
                _ => return,
            }
            .clamp(bottom, px(0.));
            scroll.set_offset(offset);
            window.refresh();
            cx.stop_propagation();
        })
        .child(line(
            "routing-effect-label",
            format!("Routing label: {}", editor.draft),
        ))
        .child(line(
            "routing-effect-when",
            if change.applies {
                "Applies now."
            } else {
                "Takes effect at the next Start All."
            },
        ));
    for (index, effect) in change.effects.iter().enumerate() {
        let warning = if effect.stops_runners {
            " Running jobs may fail."
        } else {
            ""
        };
        let effect = format!(
            "{}: {} ({} → {} runners).{}",
            crewshed_view::plain(&effect.pool),
            crewshed_view::plain(&effect.change),
            effect.runners_before,
            effect.runners_after,
            warning
        );
        details = details.child(line(("routing-effect", index), effect));
    }
    let weak = cx.weak_entity();
    let actions = div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .gap_2()
        .child(
            button("cancel-routing", "Cancel".into(), &colors)
                .track_focus(&cancel)
                .on_click(cx.listener(|screen, _, _, cx| dismiss(screen, cx))),
        )
        .child(
            button("apply-routing", "Apply".into(), &colors)
                .track_focus(&apply)
                .on_click(cx.listener(|screen, _, _, cx| review(screen, true, cx))),
        );
    let viewport = window.viewport_size();
    let popup = DialogPopup::new()
        .w(px(540.).min(viewport.width * 0.95))
        .max_h(viewport.height * 0.95)
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .overflow_hidden()
        // the backdrop is not dimmed, so the border is all that shows where the dialog ends
        .border_1()
        .border_color(colors.border)
        .bg(colors.background)
        .child(
            div()
                .flex_shrink_0()
                .child(line("routing-title", "Apply routing label change?")),
        )
        .children(
            (!editor.message.is_empty())
                .then(|| div().flex_shrink_0().child(status(&editor.message))),
        )
        .child(details.test_support().track_focus(&effects.tab_stop(true)))
        .child(actions);
    Some(
        Dialog::new(cx)
            .accessibility_label("Apply routing label change?")
            .backdrop(DialogBackdrop::new().size_full())
            .popup(popup)
            .on_ok(move |_, window, cx| {
                if apply.is_focused(window) {
                    let _ = weak.update(cx, |screen, cx| review(screen, true, cx));
                }
                cancel.is_focused(window)
            })
            .on_close(cx.listener(|screen, _, _, cx| dismiss(screen, cx))),
    )
}

pub(super) fn controls(
    screen: &mut Screen,
    panel: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Screen>,
) -> Div {
    let Some(access) = access(screen) else {
        screen.routing.drop_focus(window, cx);
        return div();
    };
    let reason = access.reason.clone();
    let read_reason = access.read_reason.clone();
    let colors = palette(window, cx);
    let mut controls = div()
        .flex()
        .flex_col()
        .gap_2()
        .children(confirmation(screen, window, cx));
    let editor = &mut screen.routing;
    let stands = |input: &Entity<InputState>| input.read(cx).value().as_ref() == editor.draft;
    if [SAVED, UNCHANGED].contains(&editor.message.as_str()) && !editor.input.iter().all(stands) {
        editor.message.clear();
    }
    if editor.review.is_some() {
        return controls;
    }
    if !editor.message.is_empty() {
        controls = controls.child(status(&editor.message));
    }
    let focus = editor.focus.get_or_insert_with(|| Focus::new(cx)).clone();
    if editor.source.is_none() || editor.needs_read {
        let moved = focus.hand_on(&focus.read, &focus.read, window, cx);
        if editor.needs_read {
            let label = Some(editor.draft.as_str()).filter(|label| !label.is_empty());
            let label = format!("Edited routing label: {}", label.unwrap_or("empty"));
            controls = controls.child(line("routing-draft", label));
        }
        let running = editor.busy.then_some(editor.message.as_str());
        let controls = controls.child(unavailable::action(
            "read-routing",
            "Read routing label",
            running.or(read_reason.as_deref()),
            editor.busy,
            &focus.read,
            &colors,
            cx.listener(|screen, _, _, cx| read_file(screen, cx)),
        ));
        return revealing(controls, moved, false, panel);
    }
    // while a request runs, only the action that began it stays, so the keyboard has a
    // place to be; what it does is ignored until the answer arrives
    let moved;
    let mut field = false;
    if editor.busy {
        moved = focus.hand_on(&focus.review, &focus.review, window, cx);
        editor.handed |= moved;
    } else {
        let input = editor.input.get_or_insert_with(|| {
            cx.new(|cx| {
                let mut state = InputState::new(window, cx).default_value(editor.draft.clone());
                state.set_accessibility(
                    InputAccessibility::new(Some(Role::TextInput))
                        .with_label(Some("Routing label".into())),
                );
                state
            })
        });
        // Kit takes the cursor's colour from its own theme, which stays light, and the cursor
        // is all that shows a text field has focus
        let style = InputEditorStyle {
            caret: colors.foreground,
            ..Default::default()
        };
        input.update(cx, |input, _| input.set_editor_style(style));
        let now = focus.hand_on(&focus.review, &input.focus_handle(cx), window, cx);
        field = input.focus_handle(cx).is_focused(window);
        let handed = std::mem::take(&mut editor.handed);
        moved = now || (handed && focus.review.is_focused(window));
        // Kit's frame, unlike a plain one, tells the panel where the field is when Tab reaches it
        controls = controls
            .child(line("routing-label", "Routing label"))
            .child(
                InputBase::new("routing-input")
                    // the field inside is what assistive technology reads
                    .role(RoleOverride::Presentational)
                    .w_full()
                    .border_1()
                    .border_color(colors.border)
                    .child(Input::new(input)),
            );
    }
    let running = editor.busy.then_some(editor.message.as_str());
    let controls = controls.child(unavailable::action(
        "review-routing",
        "Review routing label",
        running.or(reason.as_deref()),
        editor.busy,
        &focus.review,
        &colors,
        cx.listener(|screen, _, _, cx| review(screen, false, cx)),
    ));
    revealing(controls, moved, field, panel)
}

/// where the app has just `moved` the focus, brings what got it into view: the field,
/// which stands before the action, or the action, which stands last.
fn revealing(controls: Div, moved: bool, field: bool, panel: &ScrollHandle) -> Div {
    if !moved {
        return controls;
    }
    let panel = panel.clone();
    controls.on_children_prepainted(move |children, window, cx| {
        let from_end = if field { 2 } else { 1 };
        if let Some(index) = children.len().checked_sub(from_end)
            && let Some(target) = children.get(index)
        {
            reveal(&panel, *target, window, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn read(revision: &str, label: &str) -> ConfigAnswer {
        ConfigAnswer::Read(
            serde_json::from_value(json!({
                "revision": revision, "status": "valid", "settings": {"routing_label": label}
            }))
            .unwrap(),
        )
    }

    #[test]
    fn a_changed_file_requires_a_new_read_and_keeps_the_draft() {
        let mut routing = Routing::default();
        routing.read(read("original", "old")).unwrap();
        assert!(routing.request(true).is_none());
        routing.draft = "draft".into();
        routing.failure(&Failure::Config {
            code: "config_changed".into(),
            message: "File changed.".into(),
            problems: vec![],
        });
        assert!(routing.request(false).is_none());
        routing.read(read("fresh", "other")).unwrap();
        for check in [true, false] {
            assert_eq!(
                routing.request(check),
                Some(ConfigRequest::Edit {
                    revision: "fresh".into(),
                    edits: json!([{"op": "set", "path": "routing_label", "value": "draft"}]),
                    check,
                })
            );
        }
    }
}
