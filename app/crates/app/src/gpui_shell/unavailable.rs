//! an action, as a button or, while it cannot be taken, as one that still takes keyboard
//! focus, shows why, and does nothing when pressed or clicked.

use gpui_kit::TestSupportExt as _;
use gpui_kit::base::{A11yDisabledExt, ColorTokens, Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, FocusHandle, Role, SharedString, Stateful, Window,
    div,
};

use super::{button, line, palette};

/// the look of an unavailable action. it has no fill, so its text lies on whatever is
/// behind it.
pub(super) fn face(id: &'static str, label: &str, colors: &ColorTokens) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .focus_visible(|style| style.border_color(colors.ring))
        .child(label.to_owned())
}

/// the action, or the unavailable one when there is a `reason` it cannot be taken.
/// `said_above` leaves out the reason's own line, where the window already shows it.
pub(super) fn action(
    id: &'static str,
    label: &str,
    reason: Option<&str>,
    said_above: bool,
    focus: &FocusHandle,
    colors: &ColorTokens,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let Some(reason) = reason else {
        return button(id, label.to_owned(), colors)
            .track_focus(focus)
            .on_click(on_click)
            .into_any_element();
    };
    let popup = reason.to_owned();
    let inert = face(id, label, colors)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .aria_description(reason.to_owned())
        .tooltip(move |_, cx| cx.new(|_| Reason(popup.clone())).into())
        .test_support()
        .track_focus(&focus.clone().tab_stop(true))
        .a11y_disabled(true);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_1()
        .child(inert)
        .children((!said_above).then(|| {
            line(
                SharedString::from(format!("{id}-reason")),
                reason.to_owned(),
            )
        }))
        .into_any_element()
}

struct Reason(String);

impl Render for Reason {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(window, cx);
        Tooltip::new("unavailable-reason")
            .bg(colors.background)
            .text_color(colors.foreground)
            .border_1()
            .border_color(colors.border)
            .p_2()
            .child(self.0.clone())
    }
}
