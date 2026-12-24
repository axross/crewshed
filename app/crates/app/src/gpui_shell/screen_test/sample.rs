//! what a test can check of the window without a screen: that the review's actions stay
//! inside a narrow window, that Tab reaches the controls and paints the ring, that the
//! text and rings named here keep their contrast, and that an unavailable review stays
//! inert. the colour of drawn text is not available, so a contrast check takes the colour
//! the shell's own element sets, and reads the fill and the border painted on the frame.
//! widths are made up too: GPUI's test platform gives every character the same one.

use std::time::Duration;

use crewshed_session::{Act, Then};
use gpui_kit::{
    ElementId, Hsla, Rgba, Role, ScaledPixels, ScrollDelta, Styled as _, point, px, size,
};

use super::super::test_support::question;
use super::super::{DarkWindows, button, palette, panel, unavailable};
use super::*;

/// whether two rectangles are the same to the device pixel.
fn near(a: gpui_kit::Bounds<ScaledPixels>, b: gpui_kit::Bounds<ScaledPixels>) -> bool {
    [
        a.left() - b.left(),
        a.top() - b.top(),
        a.right() - b.right(),
        a.bottom() - b.bottom(),
    ]
    .iter()
    .all(|apart| apart.0.abs() < 1.)
}

/// the colour painted last on the middle of `id`'s top edge: its border or ring if it has
/// one. GPUI paints a square border as filled strips and a rounded one as a bordered quad.
fn edge(window: &Window, id: &'static str) -> Hsla {
    let bounds = window.find(id).bounds().scale(window.scale_factor());
    let mut at = bounds.center();
    at.y = bounds.top() + ScaledPixels::from(0.5);
    let quads = window.painted_quads();
    let on = quads.iter().rev().filter(|quad| {
        quad.bounds
            .intersect(&quad.content_mask.bounds)
            .contains(&at)
    });
    on.filter_map(|quad| {
        let bordered = quad.border_widths.top.0 > 0.;
        bordered
            .then_some(quad.border_color)
            .or(quad.background.as_solid())
    })
    .find(|colour| colour.a > 0.)
    .unwrap()
}

/// the fill painted last under the middle of `id`: the background its text lies on.
fn fill(window: &Window, id: impl Into<ElementId>) -> Hsla {
    let centre = window
        .find(id)
        .bounds()
        .center()
        .scale(window.scale_factor());
    let quads = window.painted_quads();
    let under = quads.iter().rev().filter(|quad| {
        quad.bounds
            .intersect(&quad.content_mask.bounds)
            .contains(&centre)
    });
    under
        .filter_map(|quad| quad.background.as_solid())
        .find(|colour| colour.a > 0.)
        .unwrap()
}

/// the WCAG contrast ratio of two opaque colours.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    let luminance = |colour: Hsla| {
        assert_eq!(colour.a, 1., "a colour to compare is opaque");
        let linear = |part: f32| match part {
            ..=0.04045 => part / 12.92,
            _ => ((part + 0.055) / 1.055).powf(2.4),
        };
        let colour = Rgba::from(colour);
        0.2126 * linear(colour.r) + 0.7152 * linear(colour.g) + 0.0722 * linear(colour.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// whether `id` is painted whole: inside the window and cut by no container.
fn whole(window: &Window, id: &'static str) -> bool {
    let bounds = window.find(id).bounds();
    let viewport = window.viewport_size();
    let inside = bounds.left() >= px(0.)
        && bounds.top() >= px(0.)
        && bounds.right() <= viewport.width
        && bounds.bottom() <= viewport.height;
    let bounds = bounds.scale(window.scale_factor());
    // a rounded fill is painted in parts, so what shows is their union
    let shown = window
        .painted_quads()
        .iter()
        .filter(|quad| near(quad.bounds, bounds))
        .map(|quad| quad.bounds.intersect(&quad.content_mask.bounds))
        .reduce(|shown, part| shown.union(&part));
    inside && shown.is_some_and(|shown| near(shown, bounds))
}

fn unavailable_now(shell: &Shell, id: &'static str, cx: &mut TestAppContext) {
    let disabled = shell.act(cx, |window, _| window.find(id).disabled());
    assert_eq!(disabled, Some(true), "{id} is unavailable");
}

#[gpui_kit::test]
fn the_reviews_actions_stay_inside_a_narrow_window(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    cx.simulate_window_resize(shell.window, size(px(300.), px(240.)));
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    let actions = |shell: &Shell, cx: &mut TestAppContext| {
        shell.act(cx, |window, _| {
            assert_eq!(window.viewport_size(), size(px(300.), px(240.)));
            assert!(whole(window, "cancel-routing"));
            assert!(whole(window, "apply-routing"));
        });
    };
    let first_line = |shell: &Shell, cx: &mut TestAppContext| {
        shell.drawn(cx, |window| {
            window.find("routing-effect-label").bounds().top()
        })
    };

    shell.answer([change("r2", 1)]);
    shell.click("review-routing", cx);
    actions(&shell, cx);
    // a border is all that shows where the dialog ends: a line above what it holds and one
    // below
    shell.act(cx, |window, cx| {
        let border = palette(window, cx).border;
        let scale = window.scale_factor();
        let title = window.find("routing-title").bounds().scale(scale);
        let apply = window.find("apply-routing").bounds().scale(scale);
        // GPUI paints a square border as a fill cut to a strip along each side
        let lines: Vec<_> = window
            .painted_quads()
            .iter()
            .filter(|quad| quad.background.as_solid() == Some(border))
            .map(|quad| quad.bounds.intersect(&quad.content_mask.bounds))
            .filter(|line| line.size.height.0 <= scale && line.size.width >= title.size.width)
            .collect();
        assert!(lines.iter().any(|line| line.bottom() <= title.top()));
        assert!(lines.iter().any(|line| line.top() >= apply.bottom()));
    });
    shell.press("escape", cx);

    shell.answer([change("r2", 50)]);
    shell.click("review-routing", cx);
    actions(&shell, cx);
    let top = first_line(&shell, cx);
    shell.act(cx, |window, cx| {
        let far = ScrollDelta::Pixels(point(px(0.), px(-10_000.)));
        window.scroll("routing-effects", far, cx);
    });
    assert!(first_line(&shell, cx) < top, "the effects scrolled");
    actions(&shell, cx);

    // the keyboard scrolls them too, and Escape closes the review
    shell.press("shift-tab", cx);
    assert!(shell.act(cx, |window, _| whole(window, "routing-effects")));
    let end = first_line(&shell, cx);
    shell.stroke("home", cx);
    let home = first_line(&shell, cx);
    assert!(home > end);
    for (on, back) in [("down", "up"), ("pagedown", "pageup")] {
        shell.stroke(on, cx);
        assert!(first_line(&shell, cx) < home, "{on}");
        shell.stroke(back, cx);
        assert_eq!(first_line(&shell, cx), home, "{back}");
    }
    shell.stroke("end", cx);
    assert!(first_line(&shell, cx) < home);
    shell.press("escape", cx);
    assert!(shell.act(cx, |window, _| window.try_find("cancel-routing").is_none()));
    // Escape from the effects list hands the keyboard back too
    assert!(shell.focused("review-routing", cx));

    // what says the effects changed leaves the actions inside as well
    shell.answer([change("r2", 50), change("r2", 51)]);
    shell.click("review-routing", cx);
    // a new review starts at the top, wherever the last one was left
    assert_eq!(first_line(&shell, cx), top);
    shell.click("apply-routing", cx);
    assert!(shell.reads("The effects changed. Review them again.", cx));
    actions(&shell, cx);
}

#[gpui_kit::test]
fn tab_brings_each_control_into_a_short_window(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    cx.simulate_window_resize(shell.window, size(px(300.), px(240.)));

    // `key` moves to each of `ids` in turn, and what it reaches is painted whole
    let shell = &shell;
    let reaches = |key: &str, ids: &[&'static str], cx: &mut TestAppContext| {
        for &id in ids {
            shell.press(key, cx);
            if id.ends_with("-input") {
                assert!(input_focused(shell, id, cx), "{key} to {id}");
            } else {
                assert!(shell.focused(id, cx), "{key} to {id}");
            }
            let seen = shell.act(cx, |window, _| whole(window, id));
            assert!(seen, "{id} is in view after {key}");
        }
    };
    let round = [
        "review-routing",
        "token-input",
        "token-save",
        "quit",
        "routing-input",
        "review-routing",
    ];
    reaches("tab", &round, cx);
    let back = [
        "routing-input",
        "quit",
        "token-save",
        "token-input",
        "review-routing",
    ];
    reaches("shift-tab", &back, cx);
    // with the reason why an action is unavailable under it
    shell.report("building", cx);
    reaches("tab", &round[1..], cx);
    reaches("shift-tab", &back, cx);
}

#[gpui_kit::test]
fn focus_the_app_moves_is_brought_into_view(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    let in_view =
        |id: &'static str, cx: &mut TestAppContext| shell.act(cx, |window, _| whole(window, id));
    let to_top = |cx: &mut TestAppContext| {
        shell.act(cx, |window, cx| {
            let far = ScrollDelta::Pixels(point(px(0.), px(10_000.)));
            window.scroll("routing-input", far, cx);
        });
    };
    let tab_to = |id: &'static str, cx: &mut TestAppContext| {
        for _ in 0..6 {
            if !shell.focused(id, cx) {
                shell.press("tab", cx);
            }
        }
        assert!(shell.focused(id, cx));
    };

    // the field after a first read, in a window too low for it and the action under it
    cx.simulate_window_resize(shell.window, size(px(300.), px(50.)));
    shell.answer([read("r1", json!({"routing_label": "initial"}))]);
    shell.press("tab", cx);
    shell.press("enter", cx);
    assert!(shell.field_focused(cx));
    assert!(in_view("routing-input", cx));
    retype(&shell, "pool-b", cx);

    // the read action, where a review finds the file changed
    // from the top, so that Tab leaves the review action at the window's lower edge
    cx.simulate_window_resize(shell.window, size(px(300.), px(240.)));
    to_top(cx);
    tab_to("review-routing", cx);
    shell.answer([Err(Failure::Config {
        code: "config_changed".into(),
        message: "config.toml changed after it was read".into(),
        problems: vec![],
    })]);
    shell.press("enter", cx);
    assert!(shell.focused("read-routing", cx));
    assert!(in_view("read-routing", cx));

    // the review action, which a long refusal of an apply leaves far lower than where it
    // was handed the focus
    shell.answer([read("r2", json!({"routing_label": "initial"}))]);
    shell.press("enter", cx);
    tab_to("review-routing", cx);
    let refused = || Err(Failure::Other("refused ".repeat(20)));
    shell.answer([change("r2", 1), refused()]);
    shell.press("enter", cx);
    shell.press("tab", cx);
    shell.press("enter", cx);
    assert!(shell.focused("review-routing", cx));
    assert!(in_view("review-routing", cx));

    // where the focus stays, so does what the user scrolled to
    let top =
        |cx: &mut TestAppContext| shell.act(cx, |window, _| window.find("summary").bounds().top());
    to_top(cx);
    let scrolled = top(cx);
    shell.answer([Err(Failure::Other("refused again".into()))]);
    shell.stroke("enter", cx);
    assert_eq!(top(cx), scrolled);

    // nor does the view go after a request the user has left
    shell.answer([change("r2", 1), refused()]);
    shell.press("enter", cx);
    shell.press("tab", cx);
    let check = shell.hold();
    shell.press("enter", cx);
    cx.simulate_window_resize(shell.window, size(px(300.), px(60.)));
    tab_to("quit", cx);
    let left = top(cx);
    drop(check);
    shell.settle(cx);
    assert_eq!(top(cx), left);
}

#[gpui_kit::test]
fn save_stays_in_view_as_what_stands_above_it_changes(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    shell.report("running", cx);
    cx.simulate_window_resize(shell.window, size(px(300.), px(240.)));
    let in_view =
        |id: &'static str, cx: &mut TestAppContext| shell.act(cx, |window, _| whole(window, id));
    let to_top = |on: &'static str, cx: &mut TestAppContext| {
        shell.act(cx, |window, cx| {
            let far = ScrollDelta::Pixels(point(px(0.), px(10_000.)));
            window.scroll(on, far, cx);
        });
    };
    // past the label's action
    shell.press("tab", cx);
    shell.press("tab", cx);
    assert!(input_focused(&shell, "token-input", cx));
    shell.type_text("not-a-real-token", cx);
    shell.press("tab", cx);
    assert!(in_view("token-save", cx));

    // a long refusal stands above Save once it is answered
    let refusal = Failure::Refused("refused ".repeat(20));
    shell.agent.state().refusals.push_back(refusal);
    shell.press("enter", cx);
    assert!(shell.shows("token-status", cx));
    assert!(shell.focused("token-save", cx));
    assert!(in_view("token-save", cx));

    // a new token takes that result from above the field, which would lift it out
    shell.press("shift-tab", cx);
    shell.act(cx, |window, cx| {
        let up = point(px(0.), -window.find("token-input").bounds().top());
        window.scroll("token-input", ScrollDelta::Pixels(up), cx);
    });
    assert!(in_view("token-input", cx));
    shell.type_text("x", cx);
    assert!(!shell.shows("token-status", cx));
    assert!(in_view("token-input", cx));
    shell.press("backspace", cx);
    shell.press("tab", cx);

    // as do the state and the result, when either grows while the field stays
    for grown in ["state", "result"] {
        let mut view = current_view(&shell, cx);
        let crewshed_view::Body::List(list) = &mut view.window.body else {
            panic!("the running agent lists its pools");
        };
        let row = list.tokens.rows.first_mut().unwrap();
        if grown == "state" {
            row.state_text = "rejected ".repeat(40);
        } else {
            row.status = Some("refused ".repeat(80));
        }
        deliver(&shell, view, cx);
        assert!(shell.focused("token-save", cx), "{grown}");
        assert!(in_view("token-save", cx), "{grown}");
    }

    // where nothing above it changes, what the user scrolled to stays
    let top =
        |cx: &mut TestAppContext| shell.act(cx, |window, _| window.find("summary").bounds().top());
    let revealed = top(cx);
    to_top("token-save", cx);
    let scrolled = top(cx);
    assert_ne!(scrolled, revealed);
    shell.stroke("enter", cx);
    assert_eq!(top(cx), scrolled);

    // nor does the view move for a change above Save while the keyboard is elsewhere
    let offered = current_view(&shell, cx);
    let changed = |change: fn(&mut crewshed_view::TokenRow)| {
        let mut view = offered.clone();
        let crewshed_view::Body::List(list) = &mut view.window.body else {
            panic!("the running agent lists its pools");
        };
        change(list.tokens.rows.first_mut().unwrap());
        view
    };
    shell.press("tab", cx);
    assert!(shell.focused("quit", cx));
    to_top("quit", cx);
    let scrolled = top(cx);
    deliver(
        &shell,
        changed(|row| row.state_text = "accepted".into()),
        cx,
    );
    assert_eq!(top(cx), scrolled);

    // the field going from above Save, with nothing else there changed, lifts Save out
    deliver(&shell, offered.clone(), cx);
    shell.press("shift-tab", cx);
    assert!(shell.focused("token-save", cx));
    to_top("token-save", cx);
    cx.simulate_window_resize(shell.window, size(px(300.), px(60.)));
    shell.act(cx, |window, cx| {
        let up = point(px(0.), -window.find("token-save").bounds().top());
        window.scroll("summary", ScrollDelta::Pixels(up), cx);
    });
    assert!(in_view("token-save", cx));
    deliver(&shell, changed(|row| row.controls.clear()), cx);
    assert!(!shell.shows("token-input", cx));
    assert!(in_view("token-save", cx));
    cx.simulate_window_resize(shell.window, size(px(300.), px(240.)));
    deliver(&shell, offered.clone(), cx);

    // the keyboard moves from a field that goes to Save, wherever the view was
    shell.press("shift-tab", cx);
    assert!(input_focused(&shell, "token-input", cx));
    to_top("token-input", cx);
    cx.simulate_window_resize(shell.window, size(px(300.), px(60.)));
    assert!(!in_view("token-input", cx));
    shell.report("quitting", cx);
    assert!(shell.focused("token-save", cx));
    assert!(in_view("token-save", cx));
}

/// whether the keyboard is in the field that `id` frames.
fn input_focused(shell: &Shell, id: &'static str, cx: &mut TestAppContext) -> bool {
    shell.act(cx, |window, cx| {
        let screen = shell.screen.read(cx);
        let input = if id == "routing-input" {
            screen.routing.input()
        } else {
            screen.token.input()
        };
        input.unwrap().read(cx).focus_handle(cx).is_focused(window)
    })
}

/// Tab moves to each of `ids` in turn and round again, and only the focused one wears
/// the ring. a text field wears none.
fn tab_through(shell: &Shell, ids: &[&'static str], cx: &mut TestAppContext) {
    for &at in ids.iter().cycle().take(ids.len() + 1) {
        shell.press("tab", cx);
        shell.act(cx, |window, cx| {
            let ring = palette(window, cx).ring;
            for &id in ids {
                let worn = edge(window, id) == ring;
                let expected = id == at && !id.ends_with("-input");
                assert_eq!(worn, expected, "the ring of {id} with {at} focused");
            }
        });
        if at.ends_with("-input") {
            assert!(input_focused(shell, at, cx));
        }
    }
}

#[gpui_kit::test]
fn tab_reaches_each_control_in_order_and_paints_the_ring(cx: &mut TestAppContext) {
    let shell = Shell::launch(cx);
    // with no agent there is nothing to read
    deliver(&shell, view_of_no_agent(true), cx);
    unavailable_now(&shell, "read-routing", cx);
    shell.act(cx, |window, cx| {
        let ring = palette(window, cx).ring;
        assert_ne!(edge(window, "read-routing"), ring);
        assert_ne!(edge(window, "quit"), ring);
    });
    tab_through(&shell, &["read-routing", "quit"], cx);
    shell.report("running", cx);
    let unread = ["token-input", "token-save", "quit", "read-routing"];
    tab_through(&shell, &unread, cx);

    shell.answer([read("r1", json!({"routing_label": "initial"}))]);
    shell.click("read-routing", cx);
    // the read leaves the keyboard in the field
    let all = [
        "review-routing",
        "token-input",
        "token-save",
        "quit",
        "routing-input",
    ];
    tab_through(&shell, &all, cx);

    // the review opens on Cancel and keeps the focus inside
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.press("tab", cx);
    shell.answer([change("r2", 1)]);
    shell.press("enter", cx);
    assert!(shell.focused("cancel-routing", cx));
    let review = ["apply-routing", "routing-effects", "cancel-routing"];
    tab_through(&shell, &review, cx);
    shell.press("escape", cx);

    shell.report("building", cx);
    shell.click("routing-input", cx);
    tab_through(&shell, &all, cx);
    shell.report("quitting", cx);
    unavailable_now(&shell, "quit", cx);
    unavailable_now(&shell, "token-save", cx);
    // the field goes with the action it belongs to
    let left = ["token-save", "quit", "routing-input", "review-routing"];
    tab_through(&shell, &left, cx);

    // a confirmation to stop takes a shown window over, and opens on Cancel
    shell.bridge.send(Effect::WindowShown);
    shell.bridge.send(question(Then::Act(Act::StopAll)));
    shell.settle(cx);
    assert!(shell.focused("cancel", cx));
    tab_through(&shell, &["confirm", "cancel"], cx);
}

/// each of `ids` has text of `colour` that is readable on what is painted behind it.
fn readable(shell: &Shell, colour: Hsla, ids: &[&'static str], cx: &mut TestAppContext) {
    shell.act(cx, |window, _| {
        for &id in ids {
            let ratio = contrast(colour, fill(window, id));
            assert!(ratio >= 4.5, "the text of {id} has {ratio}:1");
        }
    });
}

/// Tab, until `id` is focused and wears a ring that stands out from its own fill and the
/// window's.
fn ringed(shell: &Shell, id: &'static str, cx: &mut TestAppContext) {
    for _ in 0..4 {
        if !shell.focused(id, cx) {
            shell.press("tab", cx);
        }
    }
    assert!(shell.focused(id, cx));
    shell.act(cx, |window, cx| {
        let ring = edge(window, id);
        assert_eq!(ring, palette(window, cx).ring, "the ring of {id}");
        // a line of text lies straight on the window's background
        let plain = match window.try_find("summary") {
            Some(_) => "summary",
            None => "question-title",
        };
        for behind in [fill(window, id), fill(window, plain)] {
            let ratio = contrast(ring, behind);
            assert!(ratio >= 3., "the ring of {id} has {ratio}:1");
        }
    });
}

/// checks the text and rings it names, in each state that shows them, and returns the
/// background they were painted on, to show which palette that was. the tooltip, the
/// announcement line and the highlight of selected text are not checked.
fn contrast_sample(cx: &mut TestAppContext) -> Hsla {
    let shell = Shell::launch(cx);
    // GPUI does not report a painted element's text colour, so these are the colours a
    // freshly built panel, button and unavailable action set. a colour that something
    // further down set over one of them would not be seen
    let (plain, on_button, on_unavailable) = shell.act(cx, |window, cx| {
        let colors = palette(window, cx);
        let plain = panel(window, cx).0.style().text.color.unwrap();
        let on_button = button("sample", String::new(), &colors)
            .style()
            .text
            .color
            .unwrap();
        let mut face = unavailable::face("sample", "", &colors);
        (plain, on_button, face.style().text.color.unwrap_or(plain))
    });

    // with no agent there is nothing to read
    deliver(&shell, view_of_no_agent(true), cx);
    readable(&shell, plain, &["summary", "read-routing-reason"], cx);
    readable(&shell, on_unavailable, &["read-routing"], cx);
    ringed(&shell, "read-routing", cx);
    shell.report("running", cx);
    read_label(&shell, "initial", cx);

    // the text cursor is all that shows a text field has the focus
    shell.click("routing-input", cx);
    shell.act(cx, |window, _| window.activate_window());
    shell.settle(cx);
    shell.act(cx, |window, _| {
        let field = window
            .find("routing-input")
            .bounds()
            .scale(window.scale_factor());
        let quads = window.painted_quads();
        let cursor = quads
            .iter()
            .find(|quad| quad.bounds.size.width.0 < 8. && field.contains(&quad.bounds.origin))
            .and_then(|quad| quad.background.as_solid())
            .unwrap();
        assert!(contrast(cursor, fill(window, "routing-input")) >= 3.);
    });

    // the token's lines, and Save while the field is empty and while it is not
    readable(&shell, plain, &["token-name", "token-state"], cx);
    readable(&shell, plain, &["token-save-reason"], cx);
    readable(&shell, on_unavailable, &["token-save"], cx);
    shell.click("token-input", cx);
    shell.press("tab", cx);
    ringed(&shell, "token-save", cx);
    shell.click("token-input", cx);
    shell.type_text("not-a-real-token", cx);
    readable(&shell, on_button, &["token-save"], cx);
    shell.press("tab", cx);
    ringed(&shell, "token-save", cx);

    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    shell.answer([Err(Failure::Other("refused".into())), change("r2", 1)]);
    shell.click("review-routing", cx);
    let text = [
        "summary",
        "pool-name",
        "pool-line",
        "routing-label",
        "routing-input",
        "routing-status",
    ];
    readable(&shell, plain, &text, cx);
    readable(&shell, on_button, &["review-routing", "quit"], cx);
    shell.click("routing-input", cx);
    shell.press("tab", cx);
    ringed(&shell, "review-routing", cx);

    shell.press("enter", cx);
    let effects = [
        "routing-title",
        "routing-effect-label",
        "routing-effect-when",
    ];
    readable(&shell, plain, &effects, cx);
    shell.act(cx, |window, _| {
        let effect = fill(window, ("routing-effect", 0_usize));
        assert!(contrast(plain, effect) >= 4.5);
    });
    let actions = ["cancel-routing", "apply-routing"];
    readable(&shell, on_button, &actions, cx);
    ringed(&shell, "cancel-routing", cx);
    shell.press("tab", cx);
    ringed(&shell, "apply-routing", cx);
    shell.press("escape", cx);

    shell.report("building", cx);
    readable(&shell, plain, &["review-routing-reason"], cx);
    readable(&shell, on_unavailable, &["review-routing"], cx);
    shell.click("routing-input", cx);
    shell.press("tab", cx);
    ringed(&shell, "review-routing", cx);

    shell.report("quitting", cx);
    readable(&shell, plain, &["quit-reason"], cx);
    readable(&shell, on_unavailable, &["quit"], cx);
    ringed(&shell, "quit", cx);

    // no configuration: a note stands where the pool was
    shell.report("stopped_no_configuration", cx);
    readable(&shell, plain, &["summary", "pools-note"], cx);
    let background = shell.act(cx, |window, _| fill(window, "summary"));

    shell.bridge.send(Effect::WindowShown);
    shell.bridge.send(question(Then::Act(Act::StopAll)));
    shell.settle(cx);
    readable(&shell, plain, &["question-title", "question-body"], cx);
    readable(&shell, on_button, &["cancel", "confirm"], cx);
    ringed(&shell, "cancel", cx);
    ringed(&shell, "confirm", cx);
    background
}

#[gpui_kit::test]
fn text_and_ring_keep_their_contrast_in_the_light_palette(cx: &mut TestAppContext) {
    assert!(contrast(contrast_sample(cx), gpui_kit::black()) > 10.);
}

#[gpui_kit::test]
fn text_and_ring_keep_their_contrast_in_the_dark_palette(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(DarkWindows));
    assert!(contrast(contrast_sample(cx), gpui_kit::white()) > 10.);
}

#[gpui_kit::test]
fn an_unavailable_action_says_why_and_no_key_or_click_activates_it(cx: &mut TestAppContext) {
    let shell = with_label("initial", cx);
    shell.click("routing-input", cx);
    retype(&shell, "pool-b", cx);
    let activate = |by: &str, cx: &mut TestAppContext| {
        if by == "click" {
            shell.click("review-routing", cx);
        } else {
            shell.click("routing-input", cx);
            shell.press("tab", cx);
            assert!(shell.focused("review-routing", cx));
            shell.press(by, cx);
        }
    };
    // each of these activates the action while it is available
    for (by, sent) in [("space", 2), ("enter", 3), ("click", 4)] {
        shell.answer([change("r2", 1)]);
        activate(by, cx);
        assert_eq!(shell.requests().len(), sent, "{by}");
        assert!(shell.act(cx, |window, _| window.try_find("cancel-routing").is_some()));
        shell.press("escape", cx);
    }

    shell.report("building", cx);
    let why = "Unavailable while Crewshed starts, stops, builds or quits.";
    assert!(shell.reads(why, cx));
    shell.act(cx, |window, _| {
        let action = window.find("review-routing");
        assert_eq!(action.role(), Some(Role::Button));
        assert_eq!(action.label(), Some("Review routing label"));
        assert_eq!(action.description(), Some(why));
        assert_eq!(action.disabled(), Some(true));
    });
    shell.act(cx, |window, cx| window.hover("review-routing", cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    shell.settle(cx);
    // the words in it are the description above, and no frame reports them
    assert_eq!(shell.labels("Tooltip", cx).len(), 1);
    for by in ["space", "enter", "click"] {
        activate(by, cx);
        assert_eq!(shell.requests().len(), 4, "{by}");
        assert!(shell.act(cx, |window, _| window.try_find("cancel-routing").is_none()));
    }
}
