//! Exercise the rendered shell and the same GPUI action dispatch used by menus.
use super::{Playback, score_editor_test::open_nested_group, transport::Layout};
use crate::{
    Input,
    zoom::{self, ActualSize, ZoomIn, ZoomOut, preferences::Preferences},
};
use gpui_kit::{
    self as gpui, Focusable, KeyDownEvent, Keystroke, Modifiers, MouseButton, OwnedMenuItem,
    Pixels, TestAppContext, VisualTestContext,
    component::{
        Theme, ThemeMode,
        dock::{DockPlacement, PanelId},
    },
    point, px, size,
};

use crate::test_support::{init, open};

fn starter() -> Input {
    crate::csd_demo()
}

fn approx(actual: Pixels, expected: Pixels) {
    // Layout is snapped to device pixels.
    assert!(
        (f32::from(actual) - f32::from(expected)).abs() <= 1.01,
        "{actual:?} != {expected:?}"
    );
}

fn check(view: &mut VisualTestContext, percent: u16) {
    view.run_until_parked();
    let scale = f32::from(percent) / 100.;
    let viewport = view.update(|window, cx| {
        assert_eq!(zoom::percent(cx), percent);
        assert_eq!(window.rem_size(), px(16. * scale));
        assert_eq!(Theme::global(cx).mono_font_size, px(13. * scale));
        window.viewport_size()
    });
    let toolbar = view.debug_bounds("blue-toolbar").unwrap();
    let height = view.update(|window, _| Layout::new(window).height_rem());
    approx(toolbar.size.height, px(16. * height * scale));
    assert!(toolbar.bottom() < viewport.height);
    for selector in ["blue-play", "blue-stop"] {
        let b = view.debug_bounds(selector).unwrap();
        assert!(
            b.size.width > px(0.)
                && b.size.height > px(0.)
                && b.left() >= px(0.)
                && b.right() <= viewport.width
                && b.top() >= toolbar.top()
                && b.bottom() <= toolbar.bottom(),
            "{selector} {b:?} toolbar {toolbar:?} viewport {viewport:?} at {percent}%"
        );
    }
}

#[gpui::test]
fn zoom_shortcuts_and_menu_preserve_focused_input(cx: &mut TestAppContext) {
    init(cx);
    let (shell, mut view) = open(cx, starter());
    let editor = view.update(|_, cx| {
        let Playback::Editor(source, _) = &shell.read(cx).playback else {
            panic!()
        };
        source.read(cx).editor.clone()
    });
    let before = view.update(|_, cx| editor.read(cx).value());
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    for (key, level) in [
        ("+", 110),
        ("shift-=", 120),
        ("shift-+", 130),
        ("-", 120),
        ("0", 100),
    ] {
        view.simulate_keystrokes(&format!("{modifier}-{key}"));
        check(&mut view, level);
        view.update(|window, cx| {
            assert!(editor.focus_handle(cx).is_focused(window));
            assert_eq!(editor.read(cx).value(), before);
        });
    }
    // Physical key and layout-produced character can both match a shortcut.
    view.simulate_event(KeyDownEvent {
        keystroke: Keystroke {
            key: "=".into(),
            key_char: Some("+".into()),
            modifiers: Modifiers {
                platform: cfg!(target_os = "macos"),
                control: !cfg!(target_os = "macos"),
                shift: true,
                ..Default::default()
            },
        },
        prefer_character_input: false,
        is_held: false,
    });
    check(&mut view, 110);
    view.dispatch_action(ActualSize);
    let menus = cx.read(|cx| cx.get_menus().unwrap());
    assert_eq!(menus[1].name.as_ref(), "File");
    assert_eq!(menus[2].name.as_ref(), "Edit");
    assert_eq!(menus[3].name.as_ref(), "View");
    assert_eq!(menus[4].name.as_ref(), "Project");
    let expected = [("Zoom In", 110), ("Zoom Out", 100), ("Actual Size", 100)];
    assert!(menus[3].items.len() >= expected.len());
    for (entry, (label, level)) in menus[3].items.iter().zip(expected) {
        let OwnedMenuItem::Action { name, action, .. } = entry else {
            panic!()
        };
        assert_eq!(name, label);
        if label == "Actual Size" {
            view.dispatch_action(ZoomOut);
        }
        view.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
        check(&mut view, level);
    }
    // The in-window View trigger and keyboard navigation also work without a native menu.
    if cfg!(target_os = "macos") {
        assert!(view.debug_bounds("blue-view").is_none());
        return;
    }
    let button = view.debug_bounds("blue-view").unwrap();
    view.simulate_click(button.center(), Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("down enter");
    check(&mut view, 110);
}

#[gpui::test]
fn zoom_all_levels_reflow_existing_and_late_roots(cx: &mut TestAppContext) {
    init(cx);
    let (shell, mut first) = open(cx, starter());
    let editor = first.update(|_, cx| {
        let Playback::Editor(source, _) = &shell.read(cx).playback else {
            panic!()
        };
        source.read(cx).editor.clone()
    });
    let original = first.update(|_, cx| editor.read(cx).line_height().unwrap());
    for _ in 0..6 {
        first.dispatch_action(ZoomOut);
    }
    check(&mut first, 50);
    let (_, mut second) = open(cx, starter());
    second.simulate_resize(size(px(750.), px(620.)));
    for percent in (50..=300).step_by(10) {
        if percent != 50 {
            first.dispatch_action(ZoomIn);
        }
        for window in [&mut first, &mut second] {
            check(window, percent);
            let scale = f32::from(percent) / 100.;
            approx(
                window.debug_bounds("source-status").unwrap().size.height,
                px(27. * scale),
            );
            assert!(window.debug_bounds("source-editor").unwrap().size.height > px(0.));
            window.update(|window, _| window.refresh());
            check(window, percent);
        }
        let line = first.update(|_, cx| editor.read(cx).line_height().unwrap());
        approx(line, original * (f32::from(percent) / 100.));
    }
    second.dispatch_action(ZoomIn);
    check(&mut first, 300);
    let (_, mut late) = open(cx, starter());
    check(&mut late, 300);
    second.simulate_scale_factor_change(2.);
    check(&mut second, 300);
    late.dispatch_action(ActualSize);
    for window in [&mut first, &mut second, &mut late] {
        check(window, 100);
    }
    assert_eq!(
        first.update(|_, cx| editor.read(cx).line_height().unwrap()),
        original
    );
}

#[gpui::test]
fn zoom_tracks_theme_overrides_and_preserves_dock_state(cx: &mut TestAppContext) {
    init(cx);
    let (shell, mut view) = open(cx, starter());
    let area = view.update(|_, cx| shell.read(cx).area.clone());
    let dock = DockPlacement::Bottom;
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(dock, px(203.), window, cx)
        })
    });
    for _ in 0..3 {
        view.dispatch_action(ZoomIn);
        view.dispatch_action(ZoomIn);
        view.dispatch_action(ActualSize);
        check(&mut view, 100);
        assert_eq!(
            view.update(|_, cx| area.read(cx).dock_size(dock)),
            Some(px(203.))
        );
    }
    view.dispatch_action(ZoomOut);
    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.layout(window, cx));
        Theme::change(ThemeMode::Light, None, cx);
    });
    check(&mut view, 90);
    view.update(|_, cx| {
        Theme::update(cx, |t| {
            t.font_size = px(18.);
            t.mono_font_size = px(15.);
        })
    });
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(window.rem_size(), px(18. * 0.9));
        assert_eq!(Theme::global(cx).mono_font_size, px(15. * 0.9));
        Theme::update(cx, |t| t.font_size = px(20.));
    });
    view.dispatch_action(ActualSize);
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(window.rem_size(), px(20.));
        assert_eq!(Theme::global(cx).mono_font_size, px(15.));
    });
}

#[gpui::test]
fn zoom_restores_before_open_and_limits_do_not_save(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zoom-percent");
    std::fs::write(&path, "300").unwrap();
    cx.update(|cx| {
        crate::configure(cx);
        zoom::install(cx, Some(Preferences::at(path.clone())));
    });
    let (_, mut view) = open(cx, starter());
    check(&mut view, 300);
    view.dispatch_action(ZoomIn);
    check(&mut view, 300);
    // A write would replace this noncanonical input with a trailing newline.
    drop(view);
    cx.update(zoom::finish_writes);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "300");
}

#[gpui::test]
fn zoom_cancels_a_tab_drag_and_preserves_maximization(cx: &mut TestAppContext) {
    init(cx);
    let (shell, mut view) = open(cx, starter());
    let (area, panel) = view.update(|_, cx| {
        let shell = shell.read(cx);
        (
            shell.area.clone(),
            PanelId::from(shell.groups[2].1[0].entity_id()),
        )
    });
    let bounds = view.update(|_, cx| area.read(cx).bounds());
    let from = view
        .debug_bounds("blue-dock-grip-OutputTopComponent")
        .unwrap()
        .center();
    let to = point(bounds.left() + px(300.), bounds.top() + px(180.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(point(from.x + px(10.), from.y), MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.dispatch_action(ZoomIn);
    check(&mut view, 110);
    view.update(|_, cx| assert!(!cx.has_active_drag()));
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    let zoomed = view.update(|window, cx| {
        area.update(cx, |a, cx| {
            let layout = a.layout(DockPlacement::Bottom).unwrap();
            assert!(layout.contains_panel(panel));
            let node = layout.node_ids()[0];
            a.set_zoomed_in(node, window, cx);
            node
        })
    });
    view.dispatch_action(ActualSize);
    check(&mut view, 100);
    view.update(|_, cx| assert_eq!(area.read(cx).zoomed_group(), Some(zoomed)));
}

#[gpui::test]
fn zoom_scales_score_targets_and_preserves_project_edits(cx: &mut TestAppContext) {
    use crate::project::Command;
    init(cx);
    use crate::test_support::TARGETS;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("multi.blue");
    std::fs::write(&path, TARGETS).unwrap();
    let input =
        crate::parse_input(["--edit-project".into(), path.clone().into_os_string()].into_iter())
            .unwrap();
    let (shell, mut view) = open(cx, input);
    view.simulate_resize(size(px(1800.), px(1350.)));
    view.run_until_parked();
    let phrase = "timeline-block-0-0-0";
    let normal_height = view.debug_bounds(phrase).unwrap().size.height;
    let preview = view.update(|_, cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let score = |cx: &gpui::App| preview.read(cx).draft.as_ref().unwrap().score.clone();
    for _ in 0..5 {
        view.dispatch_action(ZoomOut);
    }
    for n in 5..=30 {
        if n != 5 {
            view.dispatch_action(ZoomIn);
        }
        check(&mut view, n * 10);
        let nested = n % 2 == 0;
        if nested {
            open_nested_group(&mut view);
        } else if let Some(back) = view.debug_bounds("timeline-back") {
            view.simulate_click(back.center(), Modifiers::default());
            view.run_until_parked();
        }
        let bounds = view.debug_bounds(phrase).unwrap();
        approx(bounds.size.height, normal_height * (f32::from(n) / 10.));
        view.simulate_click(bounds.center(), Modifiers::default());
        view.run_until_parked();
        let note = if nested { "550" } else { "440" };
        view.update(|_, cx| {
            assert!(
                score(cx).read(cx).value().contains(note),
                "phrase {note} at {}%",
                n * 10
            )
        });
    }
    view.simulate_resize(size(px(780.), px(640.)));
    let text = "i1 0 2 660 0.2";
    view.update(|window, cx| {
        window.activate_window();
        score(cx).update(cx, |editor, cx| {
            editor.focus(window, cx);
        })
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(text);
    view.run_until_parked();
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-- cmd-+"
    } else {
        "ctrl-- ctrl-+"
    });
    check(&mut view, 300);
    view.update(|window, cx| {
        assert_eq!(score(cx).read(cx).value().as_ref(), text);
        assert!(score(cx).focus_handle(cx).is_focused(window));
        let p = preview.read(cx);
        let history = p.history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        assert!(p.csd().unwrap().contains("550"));
    });
    let menus = cx.read(|cx| cx.get_menus().unwrap());
    assert!(!menus[2].items.iter().any(|entry| matches!(
        entry, OwnedMenuItem::Action { name, .. }
            if name == "Apply Project Edits" || name == "Discard Draft"
    )));
    let input = view.update(|window, cx| {
        let input = score(cx);
        assert!(
            window
                .bindings_for_action_in(&crate::ApplyProject, &input.focus_handle(cx))
                .is_empty()
        );
        input
    });
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    let dirty = |cx: &gpui::App| preview.read(cx).history().unwrap().dirty();
    view.update(|window, cx| {
        assert!(dirty(cx));
        assert_eq!(score(cx), input);
        assert!(input.focus_handle(cx).is_focused(window));
        assert!(preview.read(cx).csd().unwrap().contains("660"));
    });
    view.dispatch_action(ActualSize);
    check(&mut view, 100);
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            assert!(dirty(cx));
            s.project_command(Command::Undo, window, cx);
            assert!(!dirty(cx));
            assert!(preview.read(cx).csd().unwrap().contains("550"));
            s.project_command(Command::Redo, window, cx);
            assert!(dirty(cx));
            assert_eq!(score(cx).read(cx).value().as_ref(), text);
        })
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), TARGETS);
}

#[gpui::test]
fn zoom_resets_exactly_from_every_level_in_a_small_window(cx: &mut TestAppContext) {
    init(cx);
    let (_, mut view) = open(cx, starter());
    view.simulate_resize(size(px(480.), px(510.)));
    check(&mut view, 100);
    let baseline = view.debug_bounds("source-editor").unwrap();
    for steps in -5..=20 {
        for _ in steps..0 {
            view.dispatch_action(ZoomOut);
        }
        for _ in 0..steps {
            view.dispatch_action(ZoomIn);
        }
        check(&mut view, (100 + steps * 10) as u16);
        view.dispatch_action(ActualSize);
        check(&mut view, 100);
        assert_eq!(view.debug_bounds("source-editor").unwrap(), baseline);
    }
}

#[gpui::test]
fn zoom_ends_splitter_resize_until_the_next_drag(cx: &mut TestAppContext) {
    init(cx);
    let (shell, mut view) = open(cx, starter());
    let area = view.update(|_, cx| shell.read(cx).area.clone());
    let dock = DockPlacement::Bottom;
    let height =
        |view: &mut VisualTestContext| view.update(|_, cx| area.read(cx).dock_size(dock).unwrap());
    let from = view.update(|_, cx| {
        let a = area.read(cx);
        let bounds = a.bounds();
        point(
            bounds.center().x,
            bounds.bottom() - a.dock_size(dock).unwrap() + px(1.),
        )
    });
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(point(from.x, from.y + px(10.)), MouseButton::Left, mods);
    view.run_until_parked();
    view.simulate_mouse_move(point(from.x, from.y + px(30.)), MouseButton::Left, mods);
    view.run_until_parked();
    view.update(|_, cx| assert!(cx.has_active_drag()));
    let resized = height(&mut view);
    assert!(resized < px(260.), "drag did not resize dock: {resized:?}");
    view.dispatch_action(ZoomIn);
    check(&mut view, 110);
    let projected = height(&mut view);
    approx(projected, resized * 1.1);
    let to = point(from.x, from.y + px(120.));
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(height(&mut view), projected);
    view.dispatch_action(ActualSize);
    check(&mut view, 100);
    assert_eq!(height(&mut view), resized);
}

#[gpui::test]
fn zoom_leaves_authored_timeline_and_piano_roll_scales_untouched(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roll.blue");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/soundObjects/pianoRoll.blue"),
        &path,
    )
    .unwrap();
    let input =
        crate::parse_input(["--edit-project".into(), path.into_os_string()].into_iter()).unwrap();
    let (shell, mut view) = open(cx, input);
    let snapshot = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            let Playback::Project(p) = &shell.read(cx).playback else {
                panic!()
            };
            let history = p.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert!(history.undo_label().is_none());
            history.document().project().unwrap().save_xml()
        })
    };
    let authored = snapshot(&mut view);
    assert!(authored.contains("<zoomIterations>-20</zoomIterations>"));
    assert!(authored.contains("<pixelSecond>40</pixelSecond>"));
    assert!(authored.contains("<noteHeight>13</noteHeight>"));
    for _ in 0..20 {
        view.dispatch_action(ZoomIn);
    }
    check(&mut view, 300);
    view.update(|window, cx| shell.update(cx, |s, cx| s.layout(window, cx)));
    check(&mut view, 300);
    assert_eq!(snapshot(&mut view), authored);
    view.dispatch_action(ActualSize);
    check(&mut view, 100);
    assert_eq!(snapshot(&mut view), authored);
}

#[gpui::test]
fn zoom_short_transport_keeps_time_and_editor_visible(cx: &mut TestAppContext) {
    init(cx);
    let (_, mut view) = open(cx, starter());
    for _ in 0..20 {
        view.dispatch_action(ZoomIn);
    }
    for (width, height) in [(1100., 700.), (1440., 700.), (480., 900.), (480., 510.)] {
        view.simulate_resize(size(px(width), px(height)));
        check(&mut view, 300);
        let bar = view.debug_bounds("blue-toolbar").unwrap();
        let play = view.debug_bounds("blue-play").unwrap();
        let time = view.debug_bounds("blue-time").unwrap();
        assert!(time.left() >= px(0.) && time.bottom() <= play.top() && time.right() <= px(width));
        let mut right = view.debug_bounds("blue-stop").unwrap().right();
        for selector in ["blue-follow", "blue-loop"] {
            let button = view.debug_bounds(selector).unwrap();
            assert!(button.left() >= right && button.right() <= px(width));
            assert_eq!(button.top(), play.top());
            right = button.right();
        }
        if width >= 1100. {
            approx(time.size.height, px(46.25 * 3.));
            let range = view.debug_bounds("blue-range").unwrap();
            assert!(
                range.left() >= time.right()
                    && range.right() <= px(width)
                    && range.bottom() <= play.top()
            );
        }
        assert!(view.debug_bounds("blue-notes-off").is_none());
        let editor = view.debug_bounds("source-editor").unwrap();
        assert!(
            editor.top() >= bar.bottom()
                && editor.top() < px(height)
                && editor.size.height > px(0.),
            "{editor:?} {bar:?}"
        );
    }
}

#[gpui::test]
fn score_and_live_controls_scale_in_their_panel(cx: &mut TestAppContext) {
    use crate::test_support::{SINE, open_score};
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    view.simulate_resize(size(px(1800.), px(1200.)));
    for (panel, id, height) in [
        (super::PanelKey::Score, "timeline-automation-0-0", 16.),
        (super::PanelKey::BlueLive, "blue-live-repeat", 24.),
    ] {
        view.update(|window, cx| {
            owner.update(cx, |shell, cx| shell.activate_panel(panel, window, cx))
        });
        view.dispatch_action(ActualSize);
        view.run_until_parked();
        approx(view.debug_bounds(id).unwrap().size.height, px(height));
        for _ in 0..5 {
            view.dispatch_action(ZoomIn);
        }
        view.run_until_parked();
        let bounds = view.debug_bounds(id).unwrap();
        approx(bounds.size.height, px(height * 1.5));
        view.update(|window, _| {
            let scale = window.scale_factor();
            let frame = bounds.scale(scale);
            let radius = crate::style::unit(4.)
                .to_pixels(window.rem_size())
                .scale(scale);
            let quads = window.painted_quads();
            let corners = quads
                .iter()
                .filter(|q| {
                    (q.bounds.left().0 - frame.left().0).abs() < 1.
                        && (q.bounds.right().0 - frame.right().0).abs() < 1.
                        && (q.bounds.top().0 - frame.top().0).abs() < 1.
                        && (q.bounds.bottom().0 - frame.bottom().0).abs() < 1.
                })
                .map(|q| q.corner_radii.top_left)
                .collect::<Vec<_>>();
            assert!(
                corners.contains(&radius),
                "{id} at 150% expected {radius:?}, got {corners:?}"
            );
        });
    }
}

#[gpui::test]
fn live_button_keeps_its_edge_when_hovered_and_pressed(cx: &mut TestAppContext) {
    use crate::{
        style::palette,
        test_support::{SINE, open_score},
    };
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    view.update(|window, cx| {
        owner.update(cx, |shell, cx| {
            shell.activate_panel(super::PanelKey::BlueLive, window, cx)
        })
    });
    view.run_until_parked();
    let bounds = view.debug_bounds("blue-live-repeat").unwrap();
    let at = bounds.center();
    let mods = Modifiers::default();
    for state in ["idle", "hover", "pressed"] {
        match state {
            "hover" => view.simulate_mouse_move(at, None, mods),
            "pressed" => view.simulate_mouse_down(at, MouseButton::Left, mods),
            _ => {}
        }
        view.run_until_parked();
        view.update(|window, _| {
            let frame = bounds.scale(window.scale_factor());
            assert!(
                window.painted_quads().iter().any(|quad| {
                    (quad.bounds.left().0 - frame.left().0).abs() < 1.
                        && (quad.bounds.right().0 - frame.right().0).abs() < 1.
                        && (quad.bounds.top().0 - frame.top().0).abs() < 1.
                        && (quad.bounds.bottom().0 - frame.bottom().0).abs() < 1.
                        && quad.border_color == gpui::rgb(palette::CONTROL_EDGE).into()
                }),
                "missing control edge at {state}"
            );
        });
    }
    view.simulate_mouse_up(at, MouseButton::Left, mods);
}
