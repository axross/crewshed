//! the first pool's token: which one it uses, where it stands, and a masked field to
//! save a new one. the field holds what is typed until it is sent or cleared, and
//! nothing else in the window keeps it.

use crewshed_view::{Action, TokenRow, View};
use gpui_kit::base::input::{InputAccessibility, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Context, Div, Entity, FocusHandle, Focusable as _, Role, ScrollHandle,
    Window, div,
};

use super::routing::revealing;
use super::{Screen, line, palette, text_field, unavailable};

const EMPTY: &str = "Unavailable: the field is empty.";
const SAVING: &str = "Unavailable while the token is being saved.";
const NO_ACTION: &str = "Token storage is unavailable.";

/// whose token it is: a repository's, or an organization's, which has its own call.
#[derive(Clone, PartialEq, Eq)]
struct Owner {
    organization: bool,
    key: String,
}

/// what the field is for. when any of it changes, what was typed is not for it.
#[derive(Clone, PartialEq, Eq)]
struct Subject {
    pool: String,
    owner: Owner,
    available: bool,
}

/// what the view says of the first pool's token.
struct Offer<'a> {
    subject: Subject,
    row: &'a TokenRow,
    /// why no token can be saved now.
    reason: Option<&'a str>,
}

fn offer(view: &View) -> Option<Offer<'_>> {
    let list = view.list()?;
    let pool = list.pools.first()?;
    let key = pool.organization.as_ref().unwrap_or(&pool.repository);
    let rows = match pool.organization {
        Some(_) => &list.tokens.organizations,
        None => &list.tokens.rows,
    };
    let row = rows
        .iter()
        .find(|row| row.organization.as_ref().unwrap_or(&row.repository) == key)?;
    let control = row.controls.iter().find(|control| {
        matches!(
            control.action,
            Action::SetToken(_) | Action::ReplaceToken(_)
        )
    });
    let reason = match control {
        Some(control) if control.available => None,
        control => Some(
            control
                .and_then(|control| control.reason.as_deref())
                .unwrap_or(NO_ACTION),
        ),
    };
    let subject = Subject {
        pool: pool.name.clone(),
        owner: Owner {
            organization: pool.organization.is_some(),
            key: key.clone(),
        },
        available: reason.is_none(),
    };
    Some(Offer {
        subject,
        row,
        reason,
    })
}

struct Field {
    input: Entity<InputState>,
    window: AnyWindowHandle,
}

#[derive(Default)]
pub(super) struct Token {
    /// one field for as long as its window lives, so that focus stays on it.
    field: Option<Field>,
    subject: Option<Subject>,
    /// one handle for Save for as long as the app runs, so that it holds focus whether
    /// it can be taken or not.
    save: Option<FocusHandle>,
    saving: bool,
    /// the last save the session could not answer, and what it said.
    unanswered: Option<(Owner, String)>,
    /// what stood above the field and Save in the last frame.
    above: Option<(String, Option<String>, bool)>,
}

impl Token {
    #[cfg(all(test, debug_assertions))]
    pub(super) fn input(&self) -> Option<&Entity<InputState>> {
        self.field.as_ref().map(|field| &field.input)
    }

    /// empties the field, and with it its undo and redo history, once the current
    /// update ends: from wherever this is asked, the window is free by then.
    pub(super) fn clear(&self, cx: &mut App) {
        if let Some(empty) = self.emptying() {
            cx.defer(empty);
        }
    }

    /// what empties the field, for a caller that cannot wait until then.
    pub(super) fn emptying(&self) -> Option<impl FnOnce(&mut App) + use<>> {
        let field = self.field.as_ref()?;
        let (input, window) = (field.input.clone(), field.window);
        Some(move |cx: &mut App| {
            let _ = window.update(cx, |_, window, cx| {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            });
        })
    }

    /// the main window has closed, and its field goes with it.
    pub(super) fn closed(&mut self) {
        self.field = None;
    }

    /// clears the field when the pool, whose token it uses or whether it can be saved
    /// changes.
    pub(super) fn follow(&mut self, view: &View, cx: &mut App) {
        let subject = offer(view).map(|offer| offer.subject);
        if self.subject != subject {
            self.clear(cx);
            self.subject = subject;
        }
    }
}

fn submit(screen: &mut Screen, cx: &mut Context<Screen>) {
    let token = &mut screen.token;
    // a click can arrive for a frame that no longer says how things stand
    let ready = |subject: &&Subject| subject.available && !token.saving;
    let Some(subject) = token.subject.as_ref().filter(ready) else {
        return;
    };
    let Some(field) = &token.field else { return };
    let value = field.input.read(cx).text().to_string();
    if value.is_empty() {
        return;
    }
    let owner = subject.owner.clone();
    token.clear(cx);
    token.saving = true;
    let handle = screen.handle.clone();
    cx.spawn(async move |screen, cx| {
        let key = owner.key.clone();
        // the session trims and checks the token, and its view says what came of it
        let result = if owner.organization {
            handle.set_organization_token(key, value).await
        } else {
            handle.set_token(key, value).await
        };
        let _ = screen.update(cx, |screen, cx| {
            screen.token.saving = false;
            screen.token.unanswered = result.err().map(|why| (owner, why));
            cx.notify();
        });
    })
    .detach();
}

pub(super) fn controls(
    screen: &mut Screen,
    panel: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Screen>,
) -> Div {
    let token = &mut screen.token;
    let save = token.save.get_or_insert_with(|| cx.focus_handle()).clone();
    let field_focused = token
        .field
        .as_ref()
        .is_some_and(|field| field.input.focus_handle(cx).is_focused(window));
    let Some(offer) = screen.view.as_deref().and_then(offer) else {
        // Tab would go nowhere from a control that is not there
        if field_focused || save.is_focused(window) {
            window.blur(cx);
        }
        return div();
    };
    let Offer {
        subject,
        row,
        reason,
    } = offer;
    let colors = palette(window, cx);
    let name = format!("Token for {}", subject.owner.key);
    let shown = reason.is_none() && !token.saving;
    let unanswered = token
        .unanswered
        .as_ref()
        .filter(|(owner, _)| *owner == subject.owner)
        .map(|(_, why)| format!("Could not confirm that the token was saved: {why}"));
    let empty = token
        .field
        .as_ref()
        .is_none_or(|field| field.input.read(cx).text().len() == 0);
    // what came of an earlier save is not said of the one that is running, nor of a new
    // token once it is typed
    let said = unanswered
        .or_else(|| row.status.clone())
        .filter(|_| !token.saving && empty);
    let mut section = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(line("token-name", name.clone()))
        .child(line("token-state", row.state_text.clone()))
        .children(said.clone().map(|said| line("token-status", said)));
    if shown {
        let field = token.field.get_or_insert_with(|| Field {
            input: cx.new(|cx| InputState::new(window, cx).masked(true)),
            window: window.window_handle(),
        });
        let accessibility = InputAccessibility::new(Some(Role::PasswordInput))
            .with_label(Some(name.into()))
            .with_value_exposed(false);
        field
            .input
            .update(cx, |input, _| input.set_accessibility(accessibility));
        section = section.child(text_field("token-input", &field.input, &colors, cx));
    } else if field_focused {
        save.focus(window, cx);
    }
    let reason = reason
        .or(token.saving.then_some(SAVING))
        .or(empty.then_some(EMPTY));
    // what changes above the field or Save can push them out of a short window
    let above = (row.state_text.clone(), said, shown);
    let changed = token.above.replace(above.clone()) != Some(above);
    let on_field = shown && field_focused;
    let moved = changed && (on_field || save.is_focused(window));
    let section = section.child(unavailable::action(
        "token-save",
        "Save token",
        reason,
        false,
        &save,
        &colors,
        cx.listener(|screen, _, _, cx| submit(screen, cx)),
    ));
    revealing(section, moved, on_field, panel)
}
