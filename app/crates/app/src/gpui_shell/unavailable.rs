//! an action that cannot be taken now. it still takes keyboard focus, shows why, and
//! does nothing when pressed or clicked.

use gpui_kit::base::{A11yDisabledExt, ColorTokens, Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Role, Window, div};

pub(super) fn action(
    id: &'static str,
    label: &str,
    reason: &str,
    colors: &ColorTokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let focus = window
        .use_keyed_state(id, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    let popup = reason.to_owned();
    let button = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .aria_description(reason.to_owned())
        .track_focus(&focus.tab_stop(true))
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .focus_visible(|style| style.border_color(colors.ring))
        .tooltip(move |_, cx| cx.new(|_| Reason(popup.clone())).into())
        .child(label.to_owned())
        .a11y_disabled(true);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_1()
        .child(button)
        .child(reason.to_owned())
}

struct Reason(String);

impl Render for Reason {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (_, colors) = super::panel(window);
        Tooltip::new("unavailable-reason")
            .bg(colors.background)
            .text_color(colors.foreground)
            .border_1()
            .border_color(colors.border)
            .p_2()
            .child(self.0.clone())
    }
}
