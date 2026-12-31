use crate::test_support;
use gpui_kit::{
    self as gpui, Context, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    PromptLevel, Render, Styled as _, TestAppContext, VisualTestContext, Window, component, div,
    fallback_prompt_renderer, point, px, size,
};
use std::{cell::Cell, rc::Rc};

struct Background(Rc<Cell<bool>>);

impl Render for Background {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let intercept = self.0.clone();
        div().size_full().capture_any_mouse_down(move |_, _, cx| {
            if intercept.get() {
                cx.stop_propagation();
            }
        })
    }
}

const CHOICES: [&str; 3] = ["Cancel", "Don't Save", "Save"];

#[gpui::test]
fn stock_fallback_exposes_click_to_background_capture(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| cx.set_prompt_builder(fallback_prompt_renderer));
    let intercept = Rc::new(Cell::new(true));
    let handle = cx.open_window(size(px(800.), px(600.)), |_, _| {
        Background(intercept.clone())
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    let ask = |view: &mut VisualTestContext| {
        let answer = view.update(|window, cx| {
            window.prompt(
                PromptLevel::Warning,
                "Save changes before proceeding?",
                None,
                &CHOICES,
                cx,
            )
        });
        view.run_until_parked();
        answer
    };
    // GPUI's stock prompt has no selectors. Find a live button first
    // without relying on a particular font's metrics.
    intercept.set(false);
    let mut answer = ask(&mut view);
    let (at, choice) = (0..600)
        .step_by(4)
        .find_map(|y| {
            let at = point(px(400.), px(y as f32));
            view.simulate_click(at, Modifiers::default());
            answer.try_recv().unwrap().map(|index| (at, index))
        })
        .expect("a clickable stock prompt button");
    intercept.set(true);
    let mut answer = ask(&mut view);
    view.simulate_click(at, Modifiers::default());
    assert_eq!(answer.try_recv().unwrap(), None);
    intercept.set(false);
    view.simulate_click(at, Modifiers::default());
    assert_eq!(answer.try_recv().unwrap(), Some(choice));
}

#[gpui::test]
fn each_button_works_over_capture_with_long_detail(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(super::install);
    let handle = cx.open_window(size(px(530.), px(380.)), |_, _| {
        Background(Rc::new(Cell::new(true)))
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    let detail = format!(
        "File: /home/steven/.config/Blue/desktop/examples/{}.blue",
        "long-project-name/".repeat(80)
    );
    for (index, selector) in ["prompt-0", "prompt-1", "prompt-2"].into_iter().enumerate() {
        let mut answer = view.update(|window, cx| {
            window.prompt(
                PromptLevel::Warning,
                "Save changes before proceeding?",
                Some(&detail),
                &CHOICES,
                cx,
            )
        });
        view.run_until_parked();
        let bounds = view.debug_bounds(selector).expect("prompt button");
        let outside = point(px(2.), px(2.));
        view.simulate_click(outside, Modifiers::default());
        view.simulate_mouse_down(bounds.center(), MouseButton::Left, Modifiers::default());
        view.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
        assert_eq!(answer.try_recv().unwrap(), None);
        view.simulate_mouse_down(bounds.center(), MouseButton::Left, Modifiers::default());
        view.simulate_mouse_up(bounds.center(), MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(bounds.center(), MouseButton::Left, Modifiers::default());
        assert_eq!(answer.try_recv().unwrap(), None);
        let mut at = bounds.center();
        if index == 0 {
            at.x = bounds.left() + px(3.);
        }
        if index == 2 {
            at.x = bounds.right() - px(3.);
        }
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
        assert_eq!(
            answer.try_recv().unwrap(),
            Some(index),
            "{selector} at {at:?}"
        );
        assert!(!view.update(|window, _| window.has_active_prompt()));
    }
}

#[gpui::test]
fn keyboard_respects_roles_and_original_order(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(super::install);
    let view = cx.add_empty_window();
    for (buttons, keys, expected) in [
        (&CHOICES[..], "tab enter", 1),
        (&CHOICES[..], "shift-tab space", 2),
        (&["Apply", "Discard", "Cancel"][..], "tab escape", 2),
        (&["Cancel", "Allow Once"][..], "enter", 0),
        (&["OK"][..], "enter", 0),
        (&["Keep", "Discard"][..], "escape tab space", 0),
    ] {
        let mut answer = view.update(|window, cx| {
            window.prompt(PromptLevel::Warning, "Question", None, buttons, cx)
        });
        view.run_until_parked();
        view.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke {
                key: "enter".into(),
                ..Default::default()
            },
            is_held: true,
            prefer_character_input: false,
        });
        assert_eq!(answer.try_recv().unwrap(), None);
        for key in keys.split_whitespace() {
            press(view, key);
        }
        view.run_until_parked();
        assert_eq!(answer.try_recv().unwrap(), Some(expected), "{keys}");
    }
}

#[gpui::test]
fn cancel_then_discard_dirty_project_without_writing(cx: &mut TestAppContext) {
    close_dirty_project(cx, "prompt-1");
}

#[gpui::test]
fn cancel_then_save_dirty_project(cx: &mut TestAppContext) {
    close_dirty_project(cx, "prompt-2");
}

fn close_dirty_project(cx: &mut TestAppContext, choice: &'static str) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    cx.update(super::install);
    let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
    view.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |s, cx| {
            s.set_value("i1 0 1 660", window, cx);
            s.focus(window, cx);
        });
    });
    view.run_until_parked();
    for selector in ["prompt-0", choice] {
        view.dispatch_action(crate::CloseProject);
        view.run_until_parked();
        let at = view
            .debug_bounds(selector)
            .expect("dirty project prompt")
            .center();
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
        assert!(!view.update(|window, _| window.has_active_prompt()));
        assert!(!cx.did_prompt_for_new_path());
        let saved = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
        if selector == "prompt-2" {
            assert!(saved.contains("i1 0 1 660"));
        } else {
            assert_eq!(saved, test_support::SINE);
        }
        if selector == "prompt-0" {
            assert!(cx.read(|cx| project.read(cx).pending(cx)));
        }
    }
    assert!(view.update(|window, cx| {
        let root = window.root::<component::Root>().flatten().unwrap();
        crate::window_content(root.read(cx), cx)
            .downcast::<crate::welcome::Welcome>()
            .is_ok()
    }));
}

fn down(view: &mut VisualTestContext, key: &'static str) {
    view.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
}

fn up(view: &mut VisualTestContext, key: &'static str) {
    view.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
    });
}

fn press(view: &mut VisualTestContext, key: &'static str) {
    down(view, key);
    up(view, key);
}

#[gpui::test]
fn repeated_downs_and_changes_cannot_confirm_a_second_choice(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(super::install);
    let view = cx.add_empty_window();
    for (key, expected) in [("enter", 1), ("space", 1), ("escape", 0)] {
        let mut answer = view.update(|window, cx| {
            window.prompt(PromptLevel::Warning, "Question", None, &CHOICES, cx)
        });
        view.run_until_parked();
        down(view, "enter");
        down(view, "tab");
        down(view, "tab");
        up(view, "tab");
        up(view, "enter");
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        down(view, key);
        view.deactivate_window();
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        up(view, key);
        assert_eq!(answer.try_recv().unwrap(), None);
        down(view, key);
        down(view, key);
        assert_eq!(answer.try_recv().unwrap(), None);
        up(view, key);
        assert_eq!(answer.try_recv().unwrap(), Some(expected));
    }
}

#[gpui::test]
fn new_project_shortcut_is_blocked_only_during_prompt(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(super::install);
    let handle = cx.open_window(size(px(800.), px(600.)), |_, _| {
        Background(Rc::new(Cell::new(false)))
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    let mut answer = view
        .update(|window, cx| window.prompt(PromptLevel::Warning, "Question", None, &CHOICES, cx));
    view.run_until_parked();
    let new = if cfg!(target_os = "macos") {
        "cmd-n"
    } else {
        "ctrl-n"
    };
    view.simulate_keystrokes(new);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    press(&mut view, "escape");
    assert_eq!(answer.try_recv().unwrap(), Some(0));
    view.simulate_keystrokes(new);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}

pub(crate) fn check_prompt_focus(view: &mut VisualTestContext, title: &str, label: &str) {
    view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        // The dialog owns keyboard focus and reports the selected row to AccessKit.
        let focused = &tree["nodes"][tree["gpui_focus"].as_str().unwrap()]["aria"];
        assert_eq!(focused["role"], "Dialog");
        assert_eq!(focused["label"], title);
        let active = &tree["nodes"][tree["active_descendant_focus"].as_str().unwrap()]["aria"];
        assert_eq!(active["role"], "Button");
        assert_eq!(active["label"], label);
    });
}

#[gpui::test]
fn narrow_zoom_reveals_last_cancel_and_scrolls_detail(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    let probe = Probe::start();
    test_support::init(cx);
    cx.update(super::install);
    let handle = cx.open_window(size(px(450.), px(360.)), |_, _| {
        Background(Rc::new(Cell::new(false)))
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.simulate_accessibility_activation();
    let detail = format!(
        "Files to review:\n{}{}.csd",
        "/home/steven/projects/".repeat(12),
        "x".repeat(200)
    );
    let mut answer = view.update(|window, cx| {
        window.set_rem_size(px(32.));
        window.prompt(
            PromptLevel::Warning,
            "Review files",
            Some(&detail),
            &["First", "Second", "Third", "Fourth", "Cancel"],
            cx,
        )
    });
    view.run_until_parked();
    let text = gpui::rgb(palette::FOREGROUND).into();
    probe.assert_weight(
        "prompt-title",
        TextRole::Title2,
        gpui::FontWeight::BOLD,
        text,
    );
    probe.assert_label(
        "prompt-detail",
        TextRole::Body,
        gpui::rgb(palette::MUTED).into(),
    );
    let visible = |view: &mut VisualTestContext, selector, label: &str| {
        check_prompt_focus(view, "Review files", label);
        let clip = view.debug_bounds("prompt-choices").unwrap();
        let row = view.debug_bounds(selector).unwrap();
        assert!(
            !row.is_empty()
                && row.left() >= clip.left() - px(1.)
                && row.right() <= clip.right() + px(1.)
                && row.top() >= clip.top() - px(1.)
                && row.bottom() <= clip.bottom() + px(1.),
            "{row:?} inside {clip:?}"
        );
    };
    visible(&mut view, "prompt-4", "Cancel");
    assert!(
        view.debug_bounds("prompt-4").unwrap().top()
            > view.debug_bounds("prompt-3").unwrap().bottom()
    );
    view.simulate_resize(size(px(400.), px(300.)));
    view.run_until_parked();
    visible(&mut view, "prompt-4", "Cancel");
    let message = view.debug_bounds("prompt-message").unwrap();
    let title = view.debug_bounds("prompt-title").unwrap();
    assert!(title.center().y >= message.top() && title.center().y < message.bottom());
    for _ in 0..40 {
        press(&mut view, "pagedown");
    }
    let end = view.debug_bounds("prompt-detail").unwrap().bottom();
    assert!(
        end <= message.bottom() + px(1.) && end >= message.top(),
        "end {end:?} in {message:?}"
    );
    press(&mut view, "tab");
    visible(&mut view, "prompt-0", "First");
    press(&mut view, "shift-tab");
    visible(&mut view, "prompt-4", "Cancel");
    press(&mut view, "enter");
    assert_eq!(answer.try_recv().unwrap(), Some(4));
}

#[gpui::test]
fn rendered_error_and_recovery_choices_share_the_window_type_roles(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    test_support::init(cx);
    cx.update(super::install);
    let view = cx.add_empty_window();
    view.simulate_accessibility_activation();
    for (title, detail, options) in [
        (
            "Recover unsaved project changes?",
            "Keep the original file.",
            &["Cancel", "Recover"][..],
        ),
        (
            "Recovery",
            "Could not read this recovery copy.",
            &["OK"][..],
        ),
    ] {
        let probe = Probe::start();
        let mut answer =
            view.update(|w, cx| w.prompt(PromptLevel::Warning, title, Some(detail), options, cx));
        view.run_until_parked();
        let text = gpui::rgb(palette::FOREGROUND).into();
        let dialogs = crate::style::probe::named_nodes(view, gpui::Role::Dialog, title);
        assert_eq!(dialogs.len(), 1);
        probe.assert_weight(
            "prompt-title",
            TextRole::Title2,
            gpui::FontWeight::BOLD,
            text,
        );
        probe.assert_label(
            "prompt-detail",
            TextRole::Body,
            gpui::rgb(palette::MUTED).into(),
        );
        press(view, "enter");
        view.run_until_parked();
        assert_eq!(answer.try_recv().unwrap(), Some(0));
    }
}

pub(crate) fn answer_revert(view: &mut VisualTestContext, confirm: bool) {
    let choice = if confirm { "prompt-1" } else { "prompt-0" };
    let bounds = view.debug_bounds(choice).expect("project Revert prompt");
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn revert_requires_explicit_choice_and_restores_the_platform_builder(cx: &mut TestAppContext) {
    test_support::init(cx);
    let view = cx.add_empty_window();
    for (keys, expected) in [
        ("enter", false),
        ("space", false),
        ("tab escape", false),
        ("tab enter", true),
        ("shift-tab space", true),
    ] {
        let answer = Rc::new(Cell::new(None));
        let result = answer.clone();
        view.update(|window, cx| {
            let reply = super::confirm_revert(window, cx);
            cx.spawn(async move |_| result.set(Some(reply.await)))
                .detach();
        });
        view.run_until_parked();
        for key in keys.split_whitespace() {
            press(view, key);
        }
        view.run_until_parked();
        assert_eq!(answer.get(), Some(expected), "{keys}");
        assert!(!view.update(|w, _| w.has_active_prompt()));
    }
    let mut next =
        view.update(|window, cx| window.prompt(PromptLevel::Info, "Next", None, &["OK"], cx));
    view.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(next.try_recv().unwrap(), Some(0));
}

#[gpui::test]
fn apply_and_save_place_discard_between_cancel_and_commit(cx: &mut TestAppContext) {
    use super::{Decision, Pending};
    test_support::init(cx);
    cx.update(super::install);
    let view = cx.add_empty_window();
    for (keys, expected) in [
        ("enter", Decision::Cancel),
        ("space", Decision::Cancel),
        ("tab escape", Decision::Cancel),
        ("tab enter", Decision::Discard),
        ("shift-tab space", Decision::Commit),
    ] {
        for question in [Pending::Apply, Pending::Save] {
            let answer = Rc::new(Cell::new(None));
            let result = answer.clone();
            view.update(|window, cx| {
                let reply = question.ask("Pending", "Details", window, cx);
                cx.spawn(async move |_| result.set(Some(reply.await)))
                    .detach();
            });
            view.run_until_parked();
            for key in keys.split_whitespace() {
                press(view, key);
            }
            view.run_until_parked();
            assert_eq!(answer.get(), Some(expected), "{keys}");
        }
    }
}

#[gpui::test]
fn escape_keeps_cancellation_when_return_or_space_overlap_revert(cx: &mut TestAppContext) {
    test_support::init(cx);
    let view = cx.add_empty_window();
    for key in ["enter", "space"] {
        for release_first in [true, false] {
            let answer = Rc::new(Cell::new(None));
            let result = answer.clone();
            view.update(|window, cx| {
                let reply = super::confirm_revert(window, cx);
                cx.spawn(async move |_| result.set(Some(reply.await)))
                    .detach();
            });
            view.run_until_parked();
            press(view, "tab");
            down(view, "escape");
            down(view, key);
            if release_first {
                up(view, "escape");
                up(view, key);
            } else {
                up(view, key);
                up(view, "escape");
            }
            view.run_until_parked();
            assert_eq!(answer.get(), Some(false));
        }
    }
}

#[gpui::test]
fn escape_takes_priority_over_a_revert_click_in_either_press_order(cx: &mut TestAppContext) {
    test_support::init(cx);
    let view = cx.add_empty_window();
    for escape_first in [false, true] {
        let answer = Rc::new(Cell::new(None));
        let result = answer.clone();
        view.update(|window, cx| {
            let reply = super::confirm_revert(window, cx);
            cx.spawn(async move |_| result.set(Some(reply.await)))
                .detach();
        });
        view.run_until_parked();
        let at = view.debug_bounds("prompt-1").unwrap().center();
        if escape_first {
            down(view, "escape");
        }
        view.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        if !escape_first {
            down(view, "escape");
        }
        view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        assert_eq!(answer.get(), None);
        up(view, "escape");
        view.run_until_parked();
        assert_eq!(answer.get(), Some(false));
    }
}

#[gpui::test]
fn revert_keeps_tab_navigation_inside_the_workbench_prompt(cx: &mut TestAppContext) {
    // The Kit Root behind a real project supplies focusable controls and
    // production Tab traversal. An empty test window cannot catch an escape.
    let (_dir, _shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    cx.update(super::install);
    view.simulate_accessibility_activation();
    let answer = Rc::new(Cell::new(None));
    let result = answer.clone();
    view.update(|window, cx| {
        let reply = super::confirm_revert(window, cx);
        cx.spawn(async move |_| result.set(Some(reply.await)))
            .detach();
    });
    view.run_until_parked();
    let title = "Revert to last saved version?";
    check_prompt_focus(&mut view, title, "Cancel");
    view.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("tab").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    up(&mut view, "tab");
    check_prompt_focus(&mut view, title, "Cancel");
    for (key, label) in [
        ("tab", "Revert"),
        ("shift-tab", "Cancel"),
        ("tab", "Revert"),
    ] {
        down(&mut view, key);
        down(&mut view, key);
        up(&mut view, key);
        check_prompt_focus(&mut view, title, label);
    }
    for (key, release) in [("enter", "shift-enter"), ("space", "shift-space")] {
        down(&mut view, key);
        up(&mut view, release);
        assert_eq!(answer.get(), None);
    }
    down(&mut view, "escape");
    press(&mut view, "tab");
    press(&mut view, "enter");
    press(&mut view, "shift-tab");
    check_prompt_focus(&mut view, title, "Revert");
    assert_eq!(answer.get(), None);
    // Release Escape before releasing Shift.
    up(&mut view, "shift-escape");
    view.run_until_parked();
    assert_eq!(answer.get(), Some(false));
    assert!(!view.update(|window, _| window.has_active_prompt()));
}

fn check_action_row(view: &mut VisualTestContext, fills: &[u32], selected: usize) {
    use crate::style::palette;
    let frame = view.debug_bounds("prompt-frame").unwrap();
    let footer = view.debug_bounds("prompt-choices").unwrap();
    assert_eq!(frame.size.width, px(360.));
    assert_eq!(footer.left(), frame.left() + px(1.));
    assert_eq!(footer.right(), frame.right() - px(1.));
    assert_eq!(footer.bottom(), frame.bottom() - px(1.));
    let mut right = footer.right() - px(22.);
    for (index, fill) in fills.iter().enumerate().rev() {
        let button = view
            .debug_bounds(["prompt-0", "prompt-1", "prompt-2"][index])
            .unwrap();
        assert_eq!(button.size.height, px(32.));
        assert!(
            (button.right() - right).abs() <= px(1.),
            "{button:?} expected right {right:?}"
        );
        right = button.left() - px(8.);
        view.update(|window, _| {
            let bounds = button.scale(window.scale_factor());
            let quads = window.painted_quads();
            let mut overlaps = quads.iter().filter(|q| q.bounds.contains(&bounds.center()));
            assert!(
                overlaps
                    .clone()
                    .any(|q| q.background.as_solid() == Some(gpui::rgb(*fill).into())),
                "fill for button {index}"
            );
            let ring = overlaps.find(|q| q.border_color == gpui::rgb(palette::DIALOG_FOCUS).into());
            assert_eq!(ring.is_some(), index == selected, "focus on button {index}");
            if let Some(ring) = ring {
                assert!(
                    (bounds.left().0 - ring.bounds.left().0 - 4. * window.scale_factor()).abs()
                        <= 1.
                );
            }
        });
    }
}

#[gpui::test]
fn focus_moves_independently_of_action_emphasis(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    test_support::init(cx);
    cx.update(super::install);
    let view = cx.add_empty_window();
    view.simulate_accessibility_activation();
    view.update(|window, _| window.set_rem_size(px(16.)));
    let probe = Probe::start();
    let _answer = view.update(super::confirm_revert);
    view.run_until_parked();
    let title = "Revert to last saved version?";
    let fills = [palette::BUTTON, palette::DIALOG_DANGER];
    check_prompt_focus(view, title, "Cancel");
    check_action_row(view, &fills, 0);
    press(view, "tab");
    check_prompt_focus(view, title, "Revert");
    check_action_row(view, &fills, 1);
    probe.assert_label(
        "Revert",
        TextRole::Body,
        gpui::rgb(palette::DIALOG_LABEL).into(),
    );
    probe.assert_label(
        "Cancel",
        TextRole::Body,
        gpui::rgb(palette::DIALOG_LABEL).into(),
    );
    press(view, "escape");
    view.run_until_parked();
    for question in [super::Pending::Apply, super::Pending::Save] {
        let _answer = view.update(|window, cx| question.ask("Pending", "Details", window, cx));
        view.run_until_parked();
        check_action_row(
            view,
            &[
                palette::BUTTON,
                palette::DIALOG_DANGER,
                palette::DIALOG_PRIMARY,
            ],
            0,
        );
        press(view, "escape");
        view.run_until_parked();
    }
    // A generic prompt with identical labels must not inherit decision semantics.
    let _answer = view.update(|w, cx| w.prompt(PromptLevel::Warning, "Other", None, &CHOICES, cx));
    view.run_until_parked();
    check_action_row(view, &[palette::BUTTON; 3], 0);
    press(view, "escape");
}
