//! a token entered in the window: what leaves the session for it, what the window says
//! of it, and that neither the window, the clipboard, the accessibility tree nor the log
//! keeps it. a test that something is absent first shows that it could have been found.
#![allow(clippy::indexing_slicing)]

#[cfg(target_os = "macos")]
use gpui_kit::OwnedMenuItem;
use gpui_kit::base::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, EntityInputHandler as _, WindowVisibility, div};

use super::guards::{ask_to_stop, click_drawn};
use super::*;
#[cfg(target_os = "macos")]
use crate::gpui_shell::{native::app_menu, test_support::question, window_state::InWindow as _};
#[cfg(target_os = "macos")]
use crewshed_session::Then;

/// plainly not a credential.
const TOKEN: &str = "zq9-NOT-REAL-xj8-vk7-wy6";
const MARKER: &str = "what was on the clipboard before";
const REDO: &str = if cfg!(target_os = "macos") {
    "cmd-shift-z"
} else {
    "ctrl-y"
};
const EMPTY: &str = "Unavailable: the field is empty.";
const SAVING: &str = "Unavailable while the token is being saved.";
const SAVED: &str = "Token for owner/app saved.";

/// whether `text` holds the token, a part of it, or a mask that would give its length.
fn holds(text: &str) -> bool {
    let parts = TOKEN.as_bytes().windows(6);
    let mut parts = parts.map(|part| std::str::from_utf8(part).unwrap());
    parts.any(|part| text.contains(part)) || text.contains("••••") || text.contains("****")
}

/// reports the running agent's state as `change` leaves it.
fn report_with(shell: &Shell, change: impl FnOnce(&mut Value), cx: &mut TestAppContext) {
    let path = format!(
        "{}/../view/tests/fixtures/running.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut snapshot: Value = serde_json::from_str(&text).unwrap();
    change(&mut snapshot);
    let snapshot: Snapshot = serde_json::from_value(snapshot).unwrap();
    shell
        .pushes
        .send(Pushed::Snapshot(Box::new(snapshot)))
        .unwrap();
    shell.settle(cx);
}

type Change = fn(&mut Value);

fn organization_pool(snapshot: &mut Value) {
    snapshot["pools"][0]["organization"] = json!("acme");
    snapshot["organizations"] =
        json!([{"organization": "acme", "has_token": true, "pools": ["app"]}]);
}

fn with_pool(cx: &mut TestAppContext) -> Shell {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    shell
}

fn field(shell: &Shell, cx: &mut TestAppContext) -> Entity<InputState> {
    cx.read(|cx| shell.screen.read(cx).token.input().unwrap().clone())
}

fn held(input: &Entity<InputState>, cx: &mut TestAppContext) -> String {
    cx.read(|cx| input.read(cx).value().to_string())
}

fn clipboard(cx: &mut TestAppContext) -> String {
    cx.read_from_clipboard().unwrap().text().unwrap()
}

fn mark_clipboard(cx: &mut TestAppContext) {
    cx.write_to_clipboard(ClipboardItem::new_string(MARKER.into()));
}

/// puts the token into the field, which has a history that would bring it back.
fn typed(shell: &Shell, cx: &mut TestAppContext) -> Entity<InputState> {
    shell.click("token-input", cx);
    shell.type_text(TOKEN, cx);
    let input = field(shell, cx);
    assert_eq!(held(&input, cx), TOKEN);
    shell.press("secondary-z", cx);
    assert_ne!(held(&input, cx), TOKEN);
    shell.press(REDO, cx);
    assert_eq!(held(&input, cx), TOKEN);
    input
}

/// the platform's undo, redo, copy and cut keys reach an ordinary field, so that their
/// finding nothing in the token's field says something.
fn keys_work(shell: &Shell, cx: &mut TestAppContext) {
    read_label(shell, "initial", cx);
    shell.click("routing-input", cx);
    retype(shell, "pool-b", cx);
    shell.press("secondary-z", cx);
    assert_ne!(shell.field(cx).as_deref(), Some("pool-b"));
    shell.press(REDO, cx);
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    for (key, left) in [("secondary-c", "pool-b"), ("secondary-x", "")] {
        mark_clipboard(cx);
        shell.press("secondary-a", cx);
        shell.press(key, cx);
        assert_eq!(clipboard(cx), "pool-b", "{key}");
        assert_eq!(shell.field(cx).as_deref(), Some(left), "{key}");
    }
}

/// `old`, the field that held the token, is empty, and so is the window's, which undo,
/// redo, copy and cut leave so.
fn gone(shell: &Shell, old: &Entity<InputState>, cx: &mut TestAppContext) {
    assert_eq!(held(old, cx), "");
    shell.click("token-input", cx);
    let now = field(shell, cx);
    mark_clipboard(cx);
    for key in [
        "secondary-z",
        REDO,
        "secondary-a",
        "secondary-c",
        "secondary-x",
    ] {
        shell.press(key, cx);
        assert_eq!(held(&now, cx), "", "{key}");
        assert_eq!(held(old, cx), "", "{key}");
    }
    assert_eq!(clipboard(cx), MARKER);
}

fn sent(shell: &Shell) -> Vec<(&'static str, String, String)> {
    shell.agent.state().tokens.clone()
}

fn set(times: usize) -> Vec<(&'static str, String, String)> {
    let call = ("token_set", "owner/app".to_owned(), TOKEN.to_owned());
    vec![call; times]
}

/// Save is the unavailable action, keeps the keyboard, and says `why` as text.
fn inert(shell: &Shell, why: &str, cx: &mut TestAppContext) {
    assert!(shell.unavailable("token-save", cx));
    assert!(shell.reads(why, cx), "{why}");
    shell.act(cx, |window, _| {
        let save = window.find("token-save");
        assert_eq!(save.label(), Some("Save token"));
        assert_eq!(save.description(), Some(why));
    });
}

#[gpui_kit::test]
fn a_token_is_saved_by_keyboard_alone(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    keys_work(&shell, cx);
    assert!(shell.reads("Token for owner/app", cx));
    assert!(shell.reads("Token set", cx));
    assert!(!shell.shows("token-status", cx));
    // from the label's field: its action, then the token's field
    shell.click("routing-input", cx);
    shell.press("tab", cx);
    shell.press("tab", cx);
    let input = field(&shell, cx);
    shell.act(cx, |window, cx| {
        assert!(input.read(cx).focus_handle(cx).is_focused(window));
    });

    for (times, key) in [(1, "enter"), (2, "space")] {
        // typed the first time and pasted, as a token usually is, the second
        if times == 1 {
            shell.type_text(TOKEN, cx);
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(TOKEN.into()));
            shell.press("secondary-v", cx);
        }
        assert_eq!(held(&input, cx), TOKEN);
        shell.press("tab", cx);
        assert!(shell.focused("token-save", cx));
        shell.press(key, cx);
        assert_eq!(sent(&shell), set(times), "{key}");
        assert_eq!(shell.times_read(SAVED, cx), 1);
        assert_eq!(held(&input, cx), "");
        assert!(shell.focused("token-save", cx));
        inert(&shell, EMPTY, cx);
        shell.press("shift-tab", cx);
    }
    gone(&shell, &input, cx);
}

#[gpui_kit::test]
fn the_first_pools_own_token_is_saved_by_pointer_where_there_was_none(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    // the pool of the one repository with no token, moved to the front
    let docs_first = |snapshot: &mut Value| {
        let pools = snapshot["pools"].as_array_mut().unwrap();
        let docs = pools.iter().position(|pool| pool["name"] == "docs");
        pools.swap(0, docs.unwrap());
    };
    report_with(&shell, docs_first, cx);
    keys_work(&shell, cx);
    assert!(shell.reads("Token for owner/docs", cx));
    assert!(shell.reads("No token", cx));
    let input = typed(&shell, cx);
    shell.click("token-save", cx);
    let call = ("token_set", "owner/docs".into(), TOKEN.into());
    assert_eq!(sent(&shell), [call]);
    // the agent had skipped this pool for want of the token
    assert!(shell.reads("Token for owner/docs saved. Starting pool docs.", cx));
    gone(&shell, &input, cx);
}

#[gpui_kit::test]
fn an_organizations_token_is_saved_through_its_own_call(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    report_with(&shell, organization_pool, cx);
    assert!(shell.reads("Token for acme", cx));
    typed(&shell, cx);
    shell.click("token-save", cx);
    let call = ("organization_token_set", "acme".into(), TOKEN.into());
    assert_eq!(sent(&shell), [call]);
}

#[gpui_kit::test]
fn a_refused_token_is_said_in_the_agents_words_and_is_gone(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    keys_work(&shell, cx);
    let input = typed(&shell, cx);
    let refusal = Failure::Refused("the agent will not take it".into());
    shell.agent.state().refusals.push_back(refusal);
    shell.click("token-save", cx);
    assert_eq!(sent(&shell), set(1));
    let why = "Not saved: the agent will not take it. The field is empty; enter the token again.";
    assert!(shell.reads(why, cx));
    inert(&shell, EMPTY, cx);
    gone(&shell, &input, cx);

    // what came of it is said of the empty field only: a token being typed is another
    assert!(shell.reads(why, cx));
    shell.type_text("x", cx);
    assert!(!shell.shows("token-status", cx));
    shell.press("backspace", cx);
    assert!(shell.reads(why, cx));
}

#[gpui_kit::test]
fn a_save_the_session_cannot_answer_says_so_of_that_token_alone(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    let unwritten = |snapshot: &mut Value| {
        snapshot["repositories"][0]["repository"] = json!("nonsense");
        snapshot["pools"][0]["repository"] = json!("nonsense");
    };
    report_with(&shell, unwritten, cx);
    typed(&shell, cx);
    shell.click("token-save", cx);
    let why = "Could not confirm that the token was saved: A repository is written owner/name.";
    assert!(sent(&shell).is_empty());
    assert!(shell.reads(why, cx));
    shell.click("token-input", cx);
    shell.type_text("x", cx);
    assert!(!shell.shows("token-status", cx));
    shell.press("backspace", cx);
    assert!(shell.reads(why, cx));

    shell.report("running", cx);
    assert!(!shell.reads(why, cx));
    report_with(&shell, unwritten, cx);
    assert!(shell.reads(why, cx));

    // once a later save is answered, there is nothing left to say of this one
    shell.report("running", cx);
    typed(&shell, cx);
    shell.click("token-save", cx);
    assert!(shell.reads(SAVED, cx));
    report_with(&shell, unwritten, cx);
    assert!(!shell.reads(why, cx));
}

#[gpui_kit::test]
fn a_field_of_only_spaces_is_refused_in_words_and_sends_nothing(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    shell.click("token-input", cx);
    shell.type_text("   ", cx);
    shell.click("token-save", cx);
    let why = "Not saved: the token is empty. The field is empty; enter the token again.";
    assert!(shell.reads(why, cx));
    assert!(sent(&shell).is_empty());
    let input = field(&shell, cx);
    assert_eq!(held(&input, cx), "");
}

#[gpui_kit::test]
fn an_empty_field_cannot_be_saved_and_the_window_says_why(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    shell.click("token-input", cx);
    shell.press("tab", cx);
    assert!(shell.focused("token-save", cx));
    inert(&shell, EMPTY, cx);
    for key in ["space", "enter"] {
        shell.press(key, cx);
    }
    shell.click("token-save", cx);
    assert!(sent(&shell).is_empty());
    assert!(!shell.shows("token-status", cx));

    // typing is all it takes, and the window draws that by itself
    shell.click("token-input", cx);
    shell.type_text(TOKEN, cx);
    let offered = shell.drawn(cx, |window| window.find("token-save").disabled());
    assert_ne!(offered, Some(true));
    shell.press("tab", cx);
    shell.press("space", cx);
    assert_eq!(sent(&shell), set(1));
}

#[gpui_kit::test]
fn while_a_save_runs_nothing_more_can_be_typed_or_sent(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    typed(&shell, cx);
    shell.click("token-save", cx);
    assert!(shell.reads(SAVED, cx));

    typed(&shell, cx);
    let release = shell.hold();
    shell.press("tab", cx);
    shell.stroke("enter", cx);
    assert!(shell.drawn(cx, |window| window.try_find("token-input").is_none()));
    // the last save's words are not said of this one
    assert!(!shell.shows("token-status", cx));
    assert!(shell.focused("token-save", cx));
    inert(&shell, SAVING, cx);
    for key in ["space", "enter"] {
        shell.press(key, cx);
    }
    shell.click("token-save", cx);
    assert_eq!(sent(&shell), set(2));
    drop(release);
    shell.settle(cx);
    assert!(shell.drawn(cx, |window| window.try_find("token-input").is_some()));
    assert!(shell.shows("token-status", cx));
    assert!(shell.focused("token-save", cx));
    inert(&shell, EMPTY, cx);
}

#[gpui_kit::test]
fn a_click_on_a_frame_that_is_out_of_date_saves_nothing(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    let offered = current_view(&shell, cx);
    shell.report("quitting", cx);
    let quitting = current_view(&shell, cx);
    deliver(&shell, offered.clone(), cx);

    // the state turns as the click arrives: the action is drawn as available still
    typed(&shell, cx);
    let screen = shell.screen.clone();
    shell.act(cx, |window, cx| {
        screen.update(cx, |screen, cx| {
            screen.deliver(Delivery::Snapshot(quitting), cx);
        });
        click_drawn(window, "token-save", cx);
    });
    assert!(sent(&shell).is_empty());
    deliver(&shell, offered, cx);

    // the field is emptied as the click arrives
    typed(&shell, cx);
    shell.press("secondary-a", cx);
    shell.act(cx, |window, cx| {
        let keystroke = Keystroke::parse("backspace").unwrap();
        let down = KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        click_drawn(window, "token-save", cx);
    });
    assert!(sent(&shell).is_empty());
    assert!(!shell.shows("token-status", cx));

    // two clicks on the one frame
    typed(&shell, cx);
    let release = shell.hold();
    shell.act(cx, |window, cx| {
        click_drawn(window, "token-save", cx);
        click_drawn(window, "token-save", cx);
    });
    drop(release);
    shell.settle(cx);
    assert_eq!(sent(&shell), set(1));
}

#[gpui_kit::test]
fn a_hidden_window_keeps_no_token(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    keys_work(&shell, cx);
    let input = typed(&shell, cx);
    cx.simulate_window_visibility_change(shell.window, WindowVisibility::Hidden);
    shell.settle(cx);
    assert_eq!(held(&input, cx), "");
    cx.simulate_window_visibility_change(shell.window, WindowVisibility::Visible);
    shell.settle(cx);
    // the same field, so the keyboard is still in it
    assert_eq!(field(&shell, cx), input);
    shell.act(cx, |window, cx| {
        assert!(input.read(cx).focus_handle(cx).is_focused(window));
    });
    gone(&shell, &input, cx);
}

#[gpui_kit::test]
fn a_hidden_window_does_not_give_back_a_token_deleted_by_hand(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    let input = typed(&shell, cx);
    shell.press("secondary-a", cx);
    shell.press("backspace", cx);
    // the field reads empty while its history still holds the token
    shell.press("secondary-z", cx);
    assert_eq!(held(&input, cx), TOKEN);
    shell.press(REDO, cx);
    assert_eq!(held(&input, cx), "");
    cx.simulate_window_visibility_change(shell.window, WindowVisibility::Hidden);
    shell.settle(cx);
    cx.simulate_window_visibility_change(shell.window, WindowVisibility::Visible);
    shell.settle(cx);
    gone(&shell, &input, cx);
}

/// the dropped field, drawn again, so that keys can reach it and its history.
struct Kept(Entity<InputState>);

impl Render for Kept {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(Input::new(&self.0))
    }
}

#[gpui_kit::test]
fn a_closed_window_keeps_no_token(cx: &mut TestAppContext) {
    let mut shell = with_pool(cx);
    keys_work(&shell, cx);
    let old = typed(&shell, cx);
    close(&shell, cx);
    assert_eq!(held(&old, cx), "");
    reopen(&mut shell, cx);
    gone(&shell, &old, cx);
    assert_ne!(field(&shell, cx), old);

    let (_, probe) = cx.add_window_view(|_, _| Kept(old.clone()));
    let press = |key: &str, probe: &mut VisualTestContext| {
        probe.update(|window, cx| {
            window.render_frame(cx);
            old.update(cx, |input, cx| input.focus(window, cx));
            window.press(key, cx);
        });
    };
    for key in ["secondary-z", REDO] {
        press(key, probe);
        assert_eq!(probe.read(|cx| old.read(cx).value().to_string()), "");
    }
    // the keys do reach it
    probe.update(|window, cx| window.input("x", cx));
    press("secondary-z", probe);
    assert_eq!(probe.read(|cx| old.read(cx).value().to_string()), "");
    press(REDO, probe);
    assert_eq!(probe.read(|cx| old.read(cx).value().to_string()), "x");

    // the new window's field is cleared like the first
    let new = typed(&shell, cx);
    cx.simulate_window_visibility_change(shell.window, WindowVisibility::Hidden);
    shell.settle(cx);
    assert_eq!(held(&new, cx), "");

    // a window that goes without being asked lets go of its field and what is in it
    cx.simulate_window_visibility_change(shell.window, WindowVisibility::Visible);
    shell.settle(cx);
    let held_weakly = typed(&shell, cx).downgrade();
    drop(new);
    shell.act(cx, |window, _| window.remove_window());
    assert!(held_weakly.upgrade().is_none());
}

/// the menu bar and key bindings the app installs on macOS.
#[cfg(target_os = "macos")]
fn install_menu(shell: &Shell, cx: &mut TestAppContext) {
    let bridge = shell.bridge.clone();
    cx.update(|cx| app_menu::install(bridge, cx));
    shell.act(cx, |window, _| window.activate_window());
}

/// chooses the installed menu bar's `item`, as the system does for a click on it.
#[cfg(target_os = "macos")]
fn choose_item(shell: &Shell, menu: &str, item: &str, cx: &mut TestAppContext) {
    let menus = cx.read(|cx| cx.get_menus().unwrap());
    let items = &menus.iter().find(|it| it.name == menu).unwrap().items;
    let action = items.iter().find_map(|it| match it {
        OwnedMenuItem::Action { name, action, .. } if name == item => Some(action),
        _ => None,
    });
    cx.update(|cx| cx.dispatch_action(action.unwrap().as_ref()));
    shell.settle(cx);
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn cmd_w_and_the_menus_close_empty_the_field(cx: &mut TestAppContext) {
    let mut shell = with_pool(cx);
    install_menu(&shell, cx);
    keys_work(&shell, cx);
    // the Edit menu's items reach an ordinary field
    shell.click("routing-input", cx);
    retype(&shell, "pool-c", cx);
    mark_clipboard(cx);
    choose_item(&shell, "Edit", "Select All", cx);
    choose_item(&shell, "Edit", "Copy", cx);
    assert_eq!(clipboard(cx), "pool-c");
    choose_item(&shell, "Edit", "Cut", cx);
    assert_eq!(shell.field(cx).as_deref(), Some(""));

    for by_menu in [false, true] {
        shell.act(cx, |window, _| window.activate_window());
        let old = typed(&shell, cx);
        mark_clipboard(cx);
        for item in ["Select All", "Copy", "Cut"] {
            choose_item(&shell, "Edit", item, cx);
        }
        assert_eq!(clipboard(cx), MARKER);
        assert_eq!(held(&old, cx), TOKEN);

        if by_menu {
            choose_item(&shell, "Window", "Close", cx);
        } else {
            shell.press("cmd-w", cx);
        }
        assert!(cx.update(|cx| cx.windows().is_empty()), "menu: {by_menu}");
        assert_eq!(held(&old, cx), "", "menu: {by_menu}");
        reopen(&mut shell, cx);
        gone(&shell, &old, cx);
    }
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn cmd_w_on_a_question_window_leaves_the_field(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    install_menu(&shell, cx);
    let input = typed(&shell, cx);
    shell.bridge.send(question(Then::Quit));
    shell.settle(cx);
    let asked = cx.read(|cx| shell.screen.read(cx).question.open().unwrap().window());
    cx.update_window(asked, |_, window, cx| {
        window.activate_window();
        window.render_frame(cx);
        window.press("cmd-w", cx);
    })
    .unwrap();
    shell.settle(cx);
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    assert_eq!(held(&input, cx), TOKEN);
}

#[gpui_kit::test]
fn the_end_of_the_app_empties_the_field(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    let input = typed(&shell, cx);
    // what the platform runs for every quit, the end of the system's session included
    cx.update(|cx| cx.shutdown());
    assert_eq!(held(&input, cx), "");
}

#[gpui_kit::test]
fn a_question_that_takes_the_window_over_keeps_no_token(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    keys_work(&shell, cx);
    let input = typed(&shell, cx);
    ask_to_stop(&shell, cx);
    assert_eq!(held(&input, cx), "");
    shell.click("cancel", cx);
    shell.act(cx, |window, cx| {
        assert!(input.read(cx).focus_handle(cx).is_focused(window));
    });
    gone(&shell, &input, cx);
}

#[gpui_kit::test]
fn a_change_of_pool_owner_or_availability_clears_the_field(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    keys_work(&shell, cx);
    let changes: [(&str, Change); 4] = [
        ("pool", |snapshot| {
            snapshot["pools"][0]["name"] = json!("other")
        }),
        ("owner", organization_pool),
        ("no pool", |snapshot| snapshot["pools"] = json!([])),
        ("availability", |snapshot| {
            snapshot["agent"]["state"] = json!("quitting")
        }),
    ];
    for (what, change) in changes {
        let input = typed(&shell, cx);
        // what leaves the token's subject alone leaves the field too
        let before = current_view(&shell, cx);
        report_with(
            &shell,
            |snapshot| snapshot["pools"][0]["runners_up"] = json!(1),
            cx,
        );
        assert_ne!(current_view(&shell, cx), before);
        assert_eq!(held(&input, cx), TOKEN, "{what}");
        report_with(&shell, change, cx);
        assert_eq!(held(&input, cx), "", "{what}");
        shell.report("running", cx);
        gone(&shell, &input, cx);
    }

    // the whole list goes, and comes back as it was
    let offered = current_view(&shell, cx);
    let input = typed(&shell, cx);
    deliver(&shell, view_of_no_agent(false), cx);
    assert_eq!(held(&input, cx), "");
    deliver(&shell, offered, cx);
    gone(&shell, &input, cx);
}

#[gpui_kit::test]
fn an_action_the_agent_does_not_offer_says_why(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    typed(&shell, cx);
    // the field goes, and the keyboard goes to the action that says why
    shell.report("quitting", cx);
    assert!(!shell.shows("token-input", cx));
    assert!(shell.focused("token-save", cx));
    inert(&shell, "Unavailable: Crewshed is quitting.", cx);
    for key in ["space", "enter"] {
        shell.press(key, cx);
    }
    shell.click("token-save", cx);
    assert!(sent(&shell).is_empty());

    shell.report("running", cx);
    assert!(shell.focused("token-save", cx));
    let mut view = current_view(&shell, cx);
    let crewshed_view::Body::List(list) = &mut view.window.body else {
        panic!("the running agent lists its pools");
    };
    list.tokens.rows[0].controls.clear();
    deliver(&shell, view, cx);
    assert!(!shell.shows("token-input", cx));
    inert(&shell, "Token storage is unavailable.", cx);
}

#[gpui_kit::test]
fn tab_still_moves_when_the_token_goes_from_under_the_focus(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    let offered = current_view(&shell, cx);
    for on_field in [false, true] {
        shell.click("token-input", cx);
        if !on_field {
            shell.press("tab", cx);
            assert!(shell.focused("token-save", cx));
        }
        deliver(&shell, view_of_no_agent(false), cx);
        assert!(!shell.shows("token-name", cx));
        shell.press("tab", cx);
        assert!(shell.focused("quit", cx), "field: {on_field}");
        // focus that is not the token's stays where it is
        deliver(&shell, offered.clone(), cx);
        deliver(&shell, view_of_no_agent(false), cx);
        assert!(shell.focused("quit", cx), "field: {on_field}");
        deliver(&shell, offered.clone(), cx);
    }
}

#[gpui_kit::test]
fn the_accessibility_tree_never_holds_the_token(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    read_label(&shell, "initial", cx);
    let tree = |step: &str, cx: &mut TestAppContext| {
        let tree = shell.act(cx, |window, _| window.debug_a11y_tree_json().unwrap());
        // the tree is there and holds what an ordinary field holds
        assert!(shell.reads("initial", cx), "{step}");
        assert!(!holds(&tree), "{step}");
        tree
    };
    assert!(holds(TOKEN) && holds("••••••••"));
    tree("before", cx);
    let input = typed(&shell, cx);
    let typed_tree: Value = serde_json::from_str(&tree("typed", cx)).unwrap();
    assert_eq!(
        shell.labels("PasswordInput", cx),
        ["Token for owner/app"],
        "the field has a name"
    );
    let nodes = typed_tree["nodes"].as_object().unwrap().values();
    let secret: Vec<_> = nodes
        .filter(|node| node["aria"]["role"] == "PasswordInput")
        .collect();
    assert!(secret[0]["aria"].get("value").is_none());
    // the value stays out of the tree even where the mask is lifted
    let lift = |cx: &mut TestAppContext| {
        shell.act(cx, |window, cx| {
            input.update(cx, |input, cx| input.toggle_masked(window, cx));
        });
    };
    lift(cx);
    tree("unmasked", cx);
    // the clipboard keys reach this field, so it is the mask that stops them below
    for (key, left) in [("secondary-c", TOKEN), ("secondary-x", "")] {
        mark_clipboard(cx);
        shell.press("secondary-a", cx);
        shell.press(key, cx);
        assert_eq!(clipboard(cx), TOKEN, "{key}");
        assert_eq!(held(&input, cx), left, "{key}");
    }
    shell.press("secondary-z", cx);
    lift(cx);
    // what the platform's input method is told of the field
    let told = shell.act(cx, |window, cx| {
        input.update(cx, |input, cx| {
            input.text_for_range(0..TOKEN.len(), &mut None, window, cx)
        })
    });
    assert!(!told.unwrap().contains(&TOKEN[..6]));

    // nor do the clipboard keys take it out while it is there
    mark_clipboard(cx);
    for key in ["secondary-a", "secondary-c", "secondary-x"] {
        shell.press(key, cx);
    }
    assert_eq!(clipboard(cx), MARKER);
    assert_eq!(held(&input, cx), TOKEN);

    let release = shell.hold();
    shell.click("token-save", cx);
    tree("saving", cx);
    drop(release);
    shell.settle(cx);
    tree("saved", cx);
    typed(&shell, cx);
    let refusal = Failure::Refused("not this one".into());
    shell.agent.state().refusals.push_back(refusal);
    shell.click("token-save", cx);
    tree("refused", cx);
}

#[gpui_kit::test]
fn no_line_of_the_log_holds_the_token(cx: &mut TestAppContext) {
    let shell = with_pool(cx);
    typed(&shell, cx);
    shell.click("token-save", cx);
    typed(&shell, cx);
    let refusal = Failure::Refused("not this one".into());
    shell.agent.state().refusals.push_back(refusal);
    shell.click("token-save", cx);
    assert_eq!(sent(&shell), set(2));
    let lines = shell.log.all();
    for own in [
        "Marshal opened its window.",
        "A token for owner/app was not saved: not this one",
    ] {
        assert!(lines.iter().any(|line| line == own), "{own}: {lines:?}");
    }
    assert!(!holds(&lines.join("\n")));
}
