//! what closes a review or stops one opening, what outlasts a covered or closed window,
//! and where the keyboard is left after a request.

use crewshed_session::{Act, Then};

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
fn ask_to_stop(shell: &Shell, cx: &mut TestAppContext) {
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
    let shell = reviewed([change("r2", 1), change("r2", 2)], cx);
    let added = "worker-1: restarted (0 → 0 runners).";
    assert!(!shell.reads(added, cx));
    shell.press("tab", cx);
    assert!(shell.focused("apply-routing", cx));
    shell.press("enter", cx);

    let check = || edit("r1", "pool-b", true);
    assert_eq!(shell.requests()[1..], [check(), check()]);
    assert!(shell.reads("The effects changed. Review them again.", cx));
    assert!(shell.reads(added, cx));
    assert!(shell.focused("cancel-routing", cx));
    shell.press("escape", cx);
    assert!(shell.focused("review-routing", cx));
}

#[gpui_kit::test]
fn a_state_that_makes_the_editor_unavailable_closes_the_review(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1)], cx);
    assert!(shell.shows("cancel-routing", cx));
    shell.report("building", cx);
    assert!(!shell.shows("cancel-routing", cx));
    // the keyboard goes back to the action, which says why it cannot be taken
    assert!(shell.focused("review-routing", cx));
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
    shell.click("cancel", cx);
    assert!(shell.shows("review-routing", cx));
    assert!(!shell.shows("cancel-routing", cx));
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
fn a_changed_file_is_read_again_and_the_draft_saved(cx: &mut TestAppContext) {
    let shell = reviewed([change("r2", 1), changed_file()], cx);
    shell.press("tab", cx);
    shell.press("enter", cx);
    let why = "config.toml changed after it was read. Read the current configuration and \
               review again.";
    assert!(shell.reads(why, cx));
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
    close(&shell, cx);
    reopen(&mut shell, cx);
    assert!(!shell.shows("routing-input", cx));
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
}

#[gpui_kit::test]
fn a_request_leaves_focus_where_the_user_moved_it(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.press("tab", cx);
    shell.answer([Err(Failure::Other("refused".into()))]);
    let release = shell.hold();
    shell.press("enter", cx);
    shell.press("tab", cx);
    assert!(shell.focused("quit", cx));
    drop(release);
    shell.settle(cx);
    assert!(shell.shows("review-routing", cx));
    assert!(shell.focused("quit", cx));
}
