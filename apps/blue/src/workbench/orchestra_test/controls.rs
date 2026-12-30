use super::{Playback, ProjectEditor, click, show};
use crate::test_support::open_score;
use gpui_kit::{
    self as gpui, App, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    component::dock::DockPlacement, point, px,
};

const STUDY: &str = include_str!("../../../../../rust/fixtures/bsb-controls.blue");

fn open(
    cx: &mut TestAppContext,
    xml: &str,
) -> (tempfile::TempDir, Entity<ProjectEditor>, VisualTestContext) {
    let (dir, project, view, _) = open_with_shell(cx, xml);
    (dir, project, view)
}

fn open_with_shell(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<ProjectEditor>,
    VisualTestContext,
    Entity<crate::workbench::Workbench>,
) {
    let (dir, shell, mut view) = open_score(cx, xml, true);
    view.update(|window, cx| {
        window.activate_window();
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx)
        });
    });
    view.run_until_parked();
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    (dir, project, view, shell)
}

fn xml(project: &Entity<ProjectEditor>, cx: &App) -> String {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .project()
        .unwrap()
        .checked_save_xml()
        .unwrap()
}

fn tap(view: &mut VisualTestContext, x: f32, y: f32) {
    let pos = view.debug_bounds("bsb-performance").unwrap().origin + point(px(x), px(y));
    view.simulate_click(pos, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn bank_axes_toggle_and_line_round_trip_as_independent_steps(cx: &mut TestAppContext) {
    let (dir, project, mut view) = open(cx, STUDY);
    let initial = cx.read(|cx| xml(&project, cx));
    for (x, y, expected) in [
        (111., 118., "<selected>false</selected>"),
        (323., 174., "<value>0.5</value>"),
        (560., 63., "<value>0.5</value>"),
        (367., 41., "<xValue>0.75"),
        (225., 287., "<linePoint"),
    ] {
        tap(&mut view, x, y);
        let after = cx.read(|cx| xml(&project, cx));
        assert_ne!(initial, after, "unchanged at {x},{y}");
        if x == 225. {
            assert_eq!(
                after.matches("<linePoint ").count(),
                initial.matches("<linePoint ").count() + 1
            );
        }
        assert!(after.contains(expected), "missing {expected} at {x},{y}");
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), initial);
        cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), after);
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    tap(&mut view, 347., 174.);
    tap(&mut view, 560., 63.);
    tap(&mut view, 367., 41.);
    tap(&mut view, 225., 287.);
    let edited = cx.read(|cx| project.read(cx).csd().unwrap().to_string());
    assert!(
        edited.contains("; other controls 0.75 0.5 0.75"),
        "{edited}"
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reloaded = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(&*reloaded.csd().unwrap(), edited);
}

#[gpui::test]
fn line_selection_and_right_click_do_not_leave_the_knob_active(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = open(cx, STUDY);
    tap(&mut view, 225., 287.);
    tap(&mut view, 53., 66.);
    tap(&mut view, 317., 360.);
    let first = cx.read(|cx| xml(&project, cx));
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), first);
    tap(&mut view, 53., 66.);
    let pos = view.debug_bounds("bsb-performance").unwrap().origin + point(px(225.), px(287.));
    view.simulate_mouse_down(pos, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(pos, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    let deleted = cx.read(|cx| xml(&project, cx));
    assert_ne!(first, deleted);
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), deleted);
}

#[gpui::test]
fn options_and_subchannels_use_the_painted_bounds_and_original_keys(cx: &mut TestAppContext) {
    let source = STUDY.replacen(
        "<score>",
        "<mixer><subChannels><channel><name>Bus</name></channel></subChannels></mixer><score>",
        1,
    );
    let (_dir, project, mut view) = open(cx, &source);
    let start = view.debug_bounds("bsb-performance").unwrap().origin;
    for (selector, option, x, expected) in [
        (
            "bsb-choice-5",
            "bsb-option-square",
            47.,
            "<selectedIndex>1</selectedIndex>",
        ),
        (
            "bsb-choice-6",
            "bsb-channel-Bus",
            143.,
            "<channelOutput>Bus</channelOutput>",
        ),
    ] {
        let bounds = view.debug_bounds(selector).unwrap();
        assert!(
            bounds.contains(&(start + point(px(x), px(171.)))),
            "{selector}: {bounds:?}"
        );
        let before = cx.read(|cx| xml(&project, cx));
        tap(&mut view, x, 171.);
        click(&mut view, option);
        view.run_until_parked();
        assert!(
            cx.read(|cx| xml(&project, cx)).contains(expected),
            "{expected}"
        );
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), before);
    }
}

#[gpui::test]
fn editing_a_nested_gain_does_not_bake_display_size_into_the_project(cx: &mut TestAppContext) {
    let section =
        r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="section">"#;
    let wave = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" uniqueId="wave""#;
    let source = STUDY.replace(section,&format!(r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="outer">
        <x>8</x><y>9</y><groupName>Rack</groupName><width>20</width><height>20</height><titleEnabled>true</titleEnabled>{section}"#))
        .replace(wave,&format!("</bsbObject>{wave}"));
    let (dir, project, mut view) = open(cx, &source);
    let initial = cx.read(|cx| xml(&project, cx));
    // Rack and Oscillator each have a 20 px title and one body border.
    tap(&mut view, 62., 96.);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert!(reopened.csd().unwrap().contains("gk_blue_auto0 init 0.5"));
    let interface = reopened
        .history()
        .unwrap()
        .document()
        .bsb_interface(&reopened.instruments()[0].id)
        .unwrap();
    let mut group = &interface.widgets[0];
    for name in ["Rack", "Oscillator"] {
        let blue_data::project::BsbKind::Group {
            width,
            height,
            title,
            children,
            ..
        } = &group.kind
        else {
            panic!("missing {name}")
        };
        assert_eq!(title, name);
        assert_eq!((*width, *height), (20, 20));
        group = &children[0];
    }
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), initial);
}

#[gpui::test]
fn a_later_bank_covers_the_menu_beneath_it(cx: &mut TestAppContext) {
    let source = STUDY.replace("wave</objectName><x>12</x>", "wave</objectName><x>274</x>");
    let (_dir, project, mut view) = open(cx, &source);
    tap(&mut view, 323., 174.);
    assert!(view.debug_bounds("bsb-option-square").is_none());
    cx.read(|cx| {
        assert!(
            project
                .read(cx)
                .csd()
                .unwrap()
                .contains("; other controls 0.5 ")
        )
    });
}

fn scroll_to_banks(view: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    let origin = view.debug_bounds("bsb-performance").unwrap().origin;
    view.simulate_event(gpui::ScrollEvent {
        position: origin + point(px(60.), px(90.)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-1000.))),
        ..Default::default()
    });
    view.run_until_parked();
    view.debug_bounds("bsb-performance").unwrap().origin
}

#[gpui::test]
#[ignore = "opt-in headless nested BSB bank edit and history measurement"]
fn desktop_composition_edit_nested_bsb(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = open(cx, &crate::test_support::nested_banks());
    view.simulate_resize(gpui::size(px(1200.), px(768.)));
    view.run_until_parked();
    scroll_to_banks(&mut view);
    let initial = cx.read(|cx| xml(&project, cx));
    crate::test_support::composition::measure_edit_history(
        "nested-bsb",
        &mut view,
        |view| {
            let origin = view.debug_bounds("bsb-performance").unwrap().origin;
            let end = origin + point(px(85.), px(503.));
            view.simulate_mouse_down(
                origin + point(px(60.), px(468.)),
                MouseButton::Left,
                Modifiers::none(),
            );
            view.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
            view.run_until_parked();
            view.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
            end
        },
        |view, end| view.simulate_mouse_up(end, MouseButton::Left, Modifiers::none()),
        |cx, edited| {
            let editor = project.read(cx);
            let history = editor.history().unwrap();
            assert_eq!(history.dirty(), edited);
            assert_eq!(
                history.undo_label(),
                edited.then_some("Change BlueSynthBuilder control")
            );
            let values = if edited {
                "0.5 0.75 0.25 0.75"
            } else {
                assert_eq!(xml(&project, cx), initial);
                "0.25 0.75 0.25 0.75"
            };
            assert!(
                editor
                    .csd()
                    .unwrap()
                    .contains(&format!("; other controls {values} "))
            );
        },
    );
}

#[gpui::test]
fn nested_banks_keep_drag_ownership_and_cancel_before_recall(cx: &mut TestAppContext) {
    let (dir, project, mut view, shell) = open_with_shell(cx, &crate::test_support::nested_banks());
    let dragging = |cx: &App| {
        shell
            .read(cx)
            .orchestra
            .as_ref()
            .unwrap()
            .read(cx)
            .surface
            .read(cx)
            .dragging()
    };
    view.simulate_resize(gpui::size(px(1200.), px(768.)));
    view.run_until_parked();
    let start = view.debug_bounds("bsb-performance").unwrap().origin;
    let origin = scroll_to_banks(&mut view);
    assert!(origin.y < start.y);
    let initial = cx.read(|cx| xml(&project, cx));
    let verify = |cx: &App, values: &str, undo, dirty| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert_eq!(h.undo_label(), undo);
        assert_eq!(h.dirty(), dirty);
        let expected = format!("; other controls {values} ");
        assert!(p.csd().unwrap().contains(&expected));
        assert!(h.document().to_disk_csd().unwrap().contains(&expected));
    };
    const ORIGINAL: &str = "0.25 0.75 0.25 0.75";
    const LOUD: &str = "0.75 0.25 0.875 0.125";
    const RECALL: &str = "Recall BlueSynthBuilder preset";
    let mods = Modifiers::none();
    let left = MouseButton::Left;
    // Gaps and the clipped far edge of each bank must not acquire a drag.
    for (x, y) in [(85., 485.), (252., 503.), (85., 516.), (303., 503.)] {
        tap(&mut view, x, y);
    }
    cx.read(|cx| verify(cx, ORIGINAL, None, false));
    // Start in one rail and move over its neighbor. Only the captured
    // member should change, even when the pointer ends in another rail.
    for (x, y, dx, dy, expected) in [
        (60., 468., 85., 503., "0.5 0.75 0.25 0.75"),
        (110., 503., 85., 468., "0.25 0.5 0.25 0.75"),
        (225., 525., 280., 503., "0.25 0.75 0.5 0.75"),
        (280., 480., 225., 503., "0.25 0.75 0.25 0.5"),
    ] {
        let end = origin + point(px(dx), px(dy));
        view.simulate_mouse_down(origin + point(px(x), px(y)), left, mods);
        view.simulate_mouse_move(end, Some(left), mods);
        view.run_until_parked();
        cx.read(|cx| verify(cx, ORIGINAL, None, false));
        view.simulate_mouse_up(end, left, mods);
        view.run_until_parked();
        cx.read(|cx| verify(cx, expected, Some("Change BlueSynthBuilder control"), true));
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), initial);
    }

    let last = origin + point(px(280.), px(503.));
    view.simulate_mouse_down(last, left, mods);
    view.run_until_parked();
    assert!(cx.read(dragging));
    for _ in 0..2 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 120);
    assert!(!cx.read(dragging));
    view.simulate_mouse_up(last, left, mods);
    view.run_until_parked();
    cx.read(|cx| verify(cx, ORIGINAL, None, false));
    view.simulate_resize(gpui::size(px(1300.), px(920.)));
    view.run_until_parked();
    click(&mut view, "bsb-presets");
    click(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "bsb-presets-manager-close");
    cx.read(|cx| verify(cx, LOUD, Some(RECALL), true));
    // Use the new scrolled origin and physical offsets at 120%, including
    // after Undo rebuilds the controls from the recalled preset.
    for (x, expected) in [
        (102., "0.75 0.5 0.875 0.125"),
        (336., "0.75 0.25 0.875 0.5"),
    ] {
        let origin = scroll_to_banks(&mut view);
        view.simulate_click(origin + point(px(x), px(603.6)), mods);
        view.run_until_parked();
        cx.read(|cx| verify(cx, expected, Some("Change BlueSynthBuilder control"), true));
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        cx.read(|cx| verify(cx, LOUD, Some(RECALL), true));
    }
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        reopened.csd().unwrap(),
        cx.read(|cx| project.read(cx).csd().unwrap())
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| verify(cx, ORIGINAL, None, true));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| verify(cx, LOUD, Some(RECALL), false));
}

#[gpui::test]
fn narrow_orchestra_reaches_bsb_at_maximum_zoom(cx: &mut TestAppContext) {
    reach_stacked_interface(cx, 900., 650.);
}

#[gpui::test]
fn wide_orchestra_reaches_bsb_at_maximum_zoom(cx: &mut TestAppContext) {
    reach_stacked_interface(cx, 1200., 768.);
}

fn reach_stacked_interface(cx: &mut TestAppContext, width: f32, height: f32) {
    use gpui::{ScrollDelta, ScrollEvent, size};

    let (_dir, project, mut view) = open(cx, STUDY);
    view.simulate_resize(size(px(width), px(height)));
    view.run_until_parked();
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
        view.run_until_parked();
    }
    assert_eq!(cx.read(crate::zoom::percent), 300);
    let panel = view.debug_bounds("orchestra").unwrap();
    let scroll = |view: &mut VisualTestContext, position, dy| {
        assert!(panel.contains(&position));
        view.simulate_mouse_move(position, None, Modifiers::default());
        // Each gesture chooses its own scroller. Continuing an earlier
        // trackpad gesture correctly stays with the parent instead.
        for (touch_phase, delta) in [
            (gpui::TouchPhase::Started, px(0.)),
            (gpui::TouchPhase::Moved, dy),
            (gpui::TouchPhase::Ended, px(0.)),
        ] {
            view.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), delta)),
                touch_phase,
                ..Default::default()
            });
            view.run_until_parked();
        }
    };

    // In the stacked layout scroll Orchestra itself first, outside the
    // assignment list. The canvas starts below the visible portion of the pane.
    let margin = panel.origin + point(px(6.), px(6.));
    let toggle = view.debug_bounds("bsb-edit-mode").unwrap().center();
    scroll(&mut view, margin, panel.center().y - toggle.y);
    assert!(panel.contains(&view.debug_bounds("bsb-edit-mode").unwrap().center()));
    click(&mut view, "bsb-edit-mode");
    assert!(view.debug_bounds("bsb-design-canvas").is_some());
    click(&mut view, "bsb-edit-mode");
    assert!(view.debug_bounds("bsb-performance").is_some());

    // Reveal the performance viewport, then scroll inside it to the dropdown.
    scroll(&mut view, margin, px(-5000.));
    let choice = view.debug_bounds("bsb-choice-5").unwrap().center();
    scroll(&mut view, panel.center(), panel.center().y - choice.y);
    let button = view.debug_bounds("bsb-choice-5").unwrap();
    assert!(panel.contains(&button.center()), "{button:?} in {panel:?}");
    let before = cx.read(|cx| xml(&project, cx));
    click(&mut view, "bsb-choice-5");
    click(&mut view, "bsb-option-square");
    assert!(
        cx.read(|cx| xml(&project, cx))
            .contains("<selectedIndex>1</selectedIndex>")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), before);
}
