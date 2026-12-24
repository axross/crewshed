//! what closes a review or stops one opening, what outlasts a covered or closed window,
//! and where the keyboard is left after a request.

use crewshed_session::{Act, Then};
use gpui_kit::{MouseDownEvent, MouseUpEvent, Role};

use super::super::test_support::question;
use super::*;

/// reports the window hidden, as macOS does for a fully covered window, or shown again.
fn cover(shell: &Shell, covered: bool, cx: &mut TestAppContext) {
    shell.bridge.send(if covered {
        Effect::ClearSecrets
    } else {
        Effect::WindowShown
    });
    shell.settle(cx);
}

/// a confirmation to stop takes the shown window over.
pub(super) fn ask_to_stop(shell: &Shell, cx: &mut TestAppContext) {
    shell.bridge.send(Effect::WindowShown);
    shell.bridge.send(question(Then::Act(Act::StopAll)));
    shell.settle(cx);
    assert!(shell.shows("confirm", cx));
}

fn changed_file() -> Answer {
    Err(Failure::Config {
        code: "config_changed".into(),
        message: "config.toml changed after it was read".into(),
        problems: vec![],
    })
}

#[gpui_kit::test]
fn an_apply_whose_effects_changed_writes_nothing_and_shows_them(cx: &mut TestAppContext) {
    let token = "ghp_0123456789abcdefghij";
    let stopping =
        json!({"pool": token, "change": token, "runners_before": 1, "stops_runners": true});
    let other = json!({"revision": "r2", "applies": true, "effects": [stopping]});
    let other = ConfigAnswer::Change(serde_json::from_value(other).unwrap());
    let shell = reviewed([change("r2", 1), Ok(other)], cx);
    let added = "<token>: <token> (1 → 0 runners). Running jobs may fail.";
    assert!(!shell.reads(added, cx));
    shell.press("tab", cx);
    assert!(shell.focused("apply-routing", cx));
    shell.press("enter", cx);

    let check = || edit("r1", "pool-b", true);
    assert_eq!(shell.requests()[1..], [check(), check()]);
    let again = "The effects changed. Review them again.";
    assert_eq!(shell.times_read(again, cx), 1);
    shell.act(cx, |window, _| {
        let said = window.find("routing-status").bounds();
        assert!(said.top() >= window.find("routing-title").bounds().bottom());
        assert!(said.bottom() <= window.find("routing-effects").bounds().top());
    });
    assert!(shell.reads(added, cx));
    assert!(shell.focused("cancel-routing", cx));
    shell.press("escape", cx);
    assert!(shell.focused("review-routing", cx));
    assert!(!shell.reads(again, cx));
}

#[gpui_kit::test]
fn only_apply_writes_and_cancel_keeps_the_field(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1)], cx);
    // Enter on the effects list approves nothing
    shell.press("shift-tab", cx);
    assert!(shell.focused("routing-effects", cx));
    let sent = shell.requests();
    shell.answer([change("r2", 1), change("r2", 1)]);
    shell.press("enter", cx);
    assert!(shell.shows("cancel-routing", cx));
    assert_eq!(shell.requests(), sent);
    shell.agent.state().answers.clear();
    shell.press("tab", cx);
    for by in ["click", "enter", "space"] {
        if !shell.shows("cancel-routing", cx) {
            shell.answer([change("r2", 1)]);
            shell.click("review-routing", cx);
        }
        assert!(shell.focused("cancel-routing", cx), "{by}");
        let sent = shell.requests();
        // what an apply would take, were Cancel to apply
        shell.answer([change("r2", 1), change("r2", 1)]);
        if by == "click" {
            shell.click("cancel-routing", cx);
        } else {
            shell.stroke(by, cx);
        }
        let gone = shell.drawn(cx, |window| window.try_find("cancel-routing").is_none());
        assert!(gone, "{by}");
        assert!(shell.focused("review-routing", cx), "{by}");
        assert_eq!(shell.requests(), sent, "{by}");
        shell.agent.state().answers.clear();
    }
    // it is still the field the label was typed into, so the typing can be undone
    shell.click("routing-input", cx);
    shell.press("secondary-z", cx);
    assert_ne!(shell.field(cx).as_deref(), Some("pool-b"));
}

#[gpui_kit::test]
fn a_state_that_makes_the_editor_unavailable_closes_the_review(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1)], cx);
    assert!(shell.shows("cancel-routing", cx));
    shell.press("shift-tab", cx);
    assert!(shell.focused("routing-effects", cx));
    shell.report("building", cx);
    assert!(!shell.shows("cancel-routing", cx));
    // the keyboard goes back to the action, which says why it cannot be taken
    assert!(shell.focused("review-routing", cx));

    // an agent that offers no editor takes the review with it
    shell.report("running", cx);
    shell.answer([change("r2", 1)]);
    shell.click("review-routing", cx);
    let offered = current_view(&shell, cx);
    deliver(&shell, view_of_no_agent(false), cx);
    deliver(&shell, offered, cx);
    assert!(shell.shows("review-routing", cx));
    assert!(!shell.shows("cancel-routing", cx));
}

/// a click where `id` was last drawn, with no frame drawn first: input can reach a window
/// before it shows what the last input or the agent changed.
pub(super) fn click_drawn(window: &mut Window, id: &'static str, cx: &mut App) {
    let position = window.find(id).bounds().center();
    let down = MouseDownEvent {
        position,
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(down.to_platform_input(), cx);
    let up = MouseUpEvent {
        position,
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(up.to_platform_input(), cx);
}

#[gpui_kit::test]
fn a_click_on_a_frame_that_is_out_of_date_sends_nothing(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    let twice = |id: &'static str, cx: &mut TestAppContext| {
        shell.act(cx, |window, cx| {
            click_drawn(window, id, cx);
            click_drawn(window, id, cx);
        });
    };
    // the state turns as the click arrives: the action is drawn as available still
    let turned = |id: &'static str, cx: &mut TestAppContext| {
        let offered = current_view(&shell, cx);
        let screen = shell.screen.clone();
        shell.act(cx, |window, cx| {
            screen.update(cx, |screen, cx| {
                screen.deliver(Delivery::Snapshot(view_of_no_agent(true)), cx);
            });
            click_drawn(window, id, cx);
        });
        deliver(&shell, offered, cx);
    };

    turned("read-routing", cx);
    assert!(shell.requests().is_empty());

    shell.answer([read("r1", json!({"routing_label": "initial"}))]);
    let release = shell.hold();
    twice("read-routing", cx);
    assert_eq!(shell.requests().len(), 1);
    drop(release);
    shell.settle(cx);

    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    turned("review-routing", cx);
    assert_eq!(shell.requests().len(), 1);

    shell.answer([change("r2", 1)]);
    twice("review-routing", cx);
    assert_eq!(shell.requests().len(), 2);

    // Apply, where it was until the Cancel just before
    shell.act(cx, |window, cx| {
        click_drawn(window, "cancel-routing", cx);
        click_drawn(window, "apply-routing", cx);
    });
    assert_eq!(shell.requests().len(), 2);
}

#[gpui_kit::test]
fn tab_still_moves_when_the_editor_goes_from_under_the_focus(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    let offered = current_view(&shell, cx);
    for on_field in [false, true] {
        shell.click("routing-input", cx);
        if !on_field {
            shell.press("tab", cx);
            assert!(shell.focused("review-routing", cx));
        }
        deliver(&shell, view_of_no_agent(false), cx);
        shell.press("tab", cx);
        assert!(shell.focused("quit", cx), "field: {on_field}");
        // focus that is not the editor's stays where it is
        deliver(&shell, offered.clone(), cx);
        deliver(&shell, view_of_no_agent(false), cx);
        assert!(shell.focused("quit", cx), "field: {on_field}");
        deliver(&shell, offered.clone(), cx);
    }
}

#[gpui_kit::test]
fn a_review_closes_when_the_agent_stops(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1)], cx);
    assert!(shell.shows("cancel-routing", cx));
    shell.report("stopped_by_you", cx);
    assert!(!shell.shows("cancel-routing", cx));
}

#[gpui_kit::test]
fn a_question_that_takes_the_window_over_closes_the_review(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1)], cx);
    assert!(shell.shows("cancel-routing", cx));
    ask_to_stop(&shell, cx);
    assert!(shell.reads("Stop?", cx));
    assert!(shell.reads("A runner is working.", cx));
    shell.click("cancel", cx);
    assert!(!shell.shows("cancel-routing", cx));
    // the keyboard goes back to what had it, or to what stands in its place
    assert!(shell.focused("review-routing", cx));

    shell.click("routing-input", cx);
    ask_to_stop(&shell, cx);
    shell.press("escape", cx);
    assert!(shell.field_focused(cx));

    // the label's review action, then the token's field and Save stand before Quit
    for _ in 0..4 {
        shell.press("tab", cx);
    }
    assert!(shell.focused("quit", cx));
    ask_to_stop(&shell, cx);
    shell.click("cancel", cx);
    assert!(shell.focused("quit", cx));

    // nothing was stopped until it was confirmed
    assert!(shell.agent.state().calls.is_empty());
    ask_to_stop(&shell, cx);
    shell.click("confirm", cx);
    assert_eq!(shell.agent.state().calls, ["StopAll"]);
}

/// a check is running, `meanwhile` happens, and its answer opens no review. the test
/// that the same answer opens one when nothing happens is the save by keyboard.
fn late_check_opens_no_review(
    meanwhile: impl FnOnce(&mut Shell, oneshot::Sender<()>, &mut TestAppContext),
    cx: &mut TestAppContext,
) {
    let mut shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.answer([change("r2", 1)]);
    let release = shell.hold();
    shell.click("review-routing", cx);
    assert!(shell.reads("Checking configuration changes…", cx));

    meanwhile(&mut shell, release, cx);
    shell.settle(cx);
    assert_eq!(shell.requests().len(), 2);
    // the held answer did arrive, and was turned down
    assert!(shell.reads("Review again. Marshal's state changed.", cx));
    assert!(shell.shows("routing-input", cx));
    assert!(!shell.shows("cancel-routing", cx));
}

#[gpui_kit::test]
fn a_check_answered_after_the_window_closed_opens_no_review(cx: &mut TestAppContext) {
    late_check_opens_no_review(
        |shell, release, cx| {
            close(shell, cx);
            drop(release);
            shell.settle(cx);
            reopen(shell, cx);
        },
        cx,
    );
}

#[gpui_kit::test]
fn a_check_answered_after_a_question_took_over_opens_no_review(cx: &mut TestAppContext) {
    late_check_opens_no_review(
        |shell, release, cx| {
            ask_to_stop(shell, cx);
            drop(release);
            shell.settle(cx);
            shell.click("cancel", cx);
        },
        cx,
    );
}

#[gpui_kit::test]
fn a_check_answered_after_the_agent_stopped_opens_no_review(cx: &mut TestAppContext) {
    late_check_opens_no_review(
        |shell, release, cx| {
            shell.report("stopped_by_you", cx);
            drop(release);
        },
        cx,
    );
}

#[gpui_kit::test]
fn a_check_answered_after_a_passing_build_opens_no_review(cx: &mut TestAppContext) {
    late_check_opens_no_review(
        |shell, release, cx| {
            shell.report("building", cx);
            shell.report("running", cx);
            drop(release);
        },
        cx,
    );
}

#[gpui_kit::test]
fn an_apply_checked_after_the_window_closed_writes_nothing(cx: &mut TestAppContext) {
    let mut shell = reviewed([change("r2", 1), change("r2", 1)], cx);
    let release = shell.hold();
    shell.click("apply-routing", cx);
    close(&shell, cx);
    drop(release);
    shell.settle(cx);
    reopen(&mut shell, cx);

    let check = || edit("r1", "pool-b", true);
    assert_eq!(shell.requests()[1..], [check(), check()]);
    assert!(shell.reads("Review again. Marshal's state changed.", cx));
}

#[gpui_kit::test]
fn a_lost_or_late_answer_asks_for_a_read_and_shows_the_draft(cx: &mut TestAppContext) {
    let shell = reviewed([Err(Failure::Lost)], cx);
    for late in [false, true] {
        if late {
            shell.answer([Err(Failure::TimedOut)]);
            shell.click("review-routing", cx);
        }
        assert!(shell.reads("Edited routing label: pool-b", cx));
        assert!(!shell.shows("routing-input", cx));
        shell.answer([read("r2", json!({"routing_label": "initial"}))]);
        shell.click("read-routing", cx);
        assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    }
}

#[gpui_kit::test]
fn a_changed_file_is_read_again_and_the_draft_saved(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1), changed_file()], cx);
    shell.press("tab", cx);
    shell.press("enter", cx);
    let why = "config.toml changed after it was read. Read the current configuration and \
               review again.";
    assert!(shell.reads(why, cx));
    assert!(shell.reads("Edited routing label: pool-b", cx));
    assert!(shell.focused("read-routing", cx));

    shell.answer([read("r9", json!({"routing_label": "elsewhere"}))]);
    shell.press("enter", cx);
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    assert!(shell.field_focused(cx));

    shell.answer([change("r10", 1), change("r10", 1), change("r10", 1)]);
    shell.click("review-routing", cx);
    shell.click("apply-routing", cx);
    assert_eq!(shell.requests()[3..], saved("r9", "pool-b"));
    assert!(shell.reads("Routing label saved.", cx));
}

#[gpui_kit::test]
fn a_label_is_saved_while_the_agent_is_stopped(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("stopped_by_you", cx);
    let unapplied = || checked_change("r2", 0, false);
    shell.answer([
        read("r1", json!({"routing_label": "initial"})),
        unapplied(),
        unapplied(),
        unapplied(),
    ]);
    shell.click("read-routing", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.click("review-routing", cx);
    assert!(shell.reads("Takes effect at the next Start All.", cx));
    shell.click("apply-routing", cx);
    assert_eq!(shell.requests(), saved("r1", "pool-b"));
    assert!(shell.reads("Routing label saved.", cx));
}

#[gpui_kit::test]
fn a_reopened_window_reads_again_where_nothing_was_unsaved(cx: &mut TestAppContext) {
    let mut shell = with_label("initial", cx);
    let unchanged = "Change the routing label before reviewing.";
    shell.press("tab", cx);
    shell.stroke("enter", cx);
    assert!(shell.drawn(cx, |window| window.try_find("routing-status").is_some()));
    assert!(shell.reads(unchanged, cx));
    close(&shell, cx);
    reopen(&mut shell, cx);
    assert!(!shell.shows("routing-input", cx));
    assert!(!shell.reads(unchanged, cx));
    shell.answer([read("r2", json!({"routing_label": "changed-outside"}))]);
    shell.click("read-routing", cx);
    assert_eq!(shell.field(cx).as_deref(), Some("changed-outside"));
}

#[gpui_kit::test]
fn a_covered_window_keeps_its_field_as_it_was(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    let field =
        |cx: &mut TestAppContext| cx.read(|cx| shell.screen.read(cx).routing.input().cloned());
    let before = field(cx);
    cover(&shell, true, cx);
    cover(&shell, false, cx);
    // the same field, so its cursor and its undo history are the same too
    assert_eq!(field(cx), before);
    assert!(shell.field_focused(cx));
    assert_eq!(shell.field(cx).as_deref(), Some("pool-b"));
    shell.press("secondary-z", cx);
    assert_ne!(shell.field(cx).as_deref(), Some("pool-b"));
}

#[gpui_kit::test]
fn a_covered_window_keeps_its_review_until_the_state_changes(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1)], cx);
    cover(&shell, true, cx);
    cover(&shell, false, cx);
    assert!(shell.focused("cancel-routing", cx));

    cover(&shell, true, cx);
    shell.report("building", cx);
    cover(&shell, false, cx);
    assert!(!shell.shows("cancel-routing", cx));
}

#[gpui_kit::test]
fn a_refused_apply_leaves_the_keyboard_on_the_review_action(cx: &mut TestAppContext) {
    let refused = Err(Failure::Other("refused".into()));
    let shell = reviewed([change("r2", 1), refused], cx);
    shell.press("tab", cx);
    assert!(shell.focused("apply-routing", cx));
    shell.press("enter", cx);
    assert!(shell.reads("refused", cx));
    assert!(shell.focused("review-routing", cx));

    // the one action keeps the keyboard as it turns unavailable and back
    shell.report("building", cx);
    assert!(shell.reads(
        "Unavailable while Crewshed starts, stops, builds or quits.",
        cx
    ));
    assert!(shell.focused("review-routing", cx));
    shell.report("running", cx);
    assert!(shell.focused("review-routing", cx));
    assert!(shell.reads("refused", cx));

    let checked = || change("r2", 1);
    shell.answer([checked(), checked(), read("r2", json!({}))]);
    shell.click("review-routing", cx);
    shell.click("apply-routing", cx);
    assert!(shell.reads("Unexpected configuration response.", cx));
}

/// while a request runs its action is unavailable, keeps the keyboard and sends nothing,
/// and what is running is said once.
fn inert_while_running(shell: &Shell, id: &'static str, running: &str, cx: &mut TestAppContext) {
    assert!(shell.drawn(cx, |window| window.try_find("routing-status").is_some()));
    let sent = shell.requests().len();
    assert!(shell.unavailable(id, cx));
    assert!(shell.focused(id, cx));
    for key in ["enter", "space"] {
        shell.press(key, cx);
    }
    shell.click(id, cx);
    assert_eq!(shell.requests().len(), sent);
    assert_eq!(shell.times_read(running, cx), 1);
    let role = shell.act(cx, |window, _| window.find("routing-status").role());
    assert_eq!(role, Some(Role::Status));
}

#[gpui_kit::test]
fn a_running_request_holds_its_action_and_leaves_focus_where_moved(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    shell.press("tab", cx);
    shell.answer([read("r1", json!({"routing_label": "initial"}))]);
    let release = shell.hold();
    shell.stroke("enter", cx);
    inert_while_running(&shell, "read-routing", "Reading configuration…", cx);
    drop(release);
    shell.settle(cx);
    assert!(shell.drawn(cx, |window| window.try_find("routing-input").is_some()));

    retype(&shell, "pool-b", cx);
    shell.press("tab", cx);
    shell.answer([Err(Failure::Other("refused".into()))]);
    let release = shell.hold();
    shell.stroke("enter", cx);
    let checking = "Checking configuration changes…";
    inert_while_running(&shell, "review-routing", checking, cx);

    for _ in 0..3 {
        shell.press("tab", cx);
    }
    assert!(shell.focused("quit", cx));
    drop(release);
    shell.settle(cx);
    assert!(shell.drawn(cx, |window| window.try_find("routing-input").is_some()));
    assert!(!shell.unavailable("review-routing", cx));
    assert!(shell.focused("quit", cx));

    // an apply's second check closes the dialog, and the keyboard goes to the review action
    let checked = || change("r2", 1);
    shell.answer([checked(), checked(), checked()]);
    shell.click("review-routing", cx);
    shell.press("tab", cx);
    assert!(shell.focused("apply-routing", cx));
    let check = shell.hold();
    shell.press("enter", cx);
    inert_while_running(&shell, "review-routing", checking, cx);
    // and it stays so while the write itself runs
    let write = shell.hold();
    drop(check);
    shell.settle(cx);
    assert_eq!(shell.requests().last(), Some(&edit("r1", "pool-b", false)));
    inert_while_running(&shell, "review-routing", "Applying configuration…", cx);
    assert!(!shell.shows("routing-input", cx));
    drop(write);
    shell.settle(cx);
    assert!(shell.drawn(cx, |window| window.try_find("routing-input").is_some()));
    assert!(shell.reads("Routing label saved.", cx));
}
