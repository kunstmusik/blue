use super::{Playback, click, rows::tone_peak, show};
use crate::{project::ProjectEditor, test_support::open_score};
use gpui_kit::{self as gpui, App, Modifiers, MouseButton, TestAppContext, point, px};

const STUDY: &str = include_str!("../../../../../rust/fixtures/bsb-controls.blue");

fn change_gain(cx: &mut TestAppContext) -> (String, String) {
    let (dir, shell, mut view) = open_score(cx, STUDY, true);
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let initial = cx.read(|cx| project.read(cx).csd().unwrap().to_string());
    assert!(initial.contains("gk_blue_auto0 init 0.25"));
    let area = view.debug_bounds("bsb-performance").unwrap();
    // Measured nested dial at 23,59. Its top is halfway along the sweep.
    let down = area.origin + point(px(34.), px(89.));
    let top = area.origin + point(px(53.), px(66.));
    for cancel in [true, false] {
        view.simulate_mouse_down(down, MouseButton::Left, Modifiers::default());
        view.simulate_mouse_move(top, Some(MouseButton::Left), Modifiers::default());
        view.run_until_parked();
        cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
        if cancel {
            view.simulate_keystrokes("escape");
        }
        view.simulate_mouse_up(top, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        if cancel {
            cx.read(|cx| assert!(project.read(cx).history().unwrap().undo_label().is_none()));
        }
    }
    let next = cx.read(|cx| {
        let project = project.read(cx);
        let h = project.history().unwrap();
        assert_eq!(h.undo_label(), Some("Change BlueSynthBuilder control"));
        assert!(h.dirty());
        project.csd().unwrap().to_string()
    });
    assert!(next.contains("gk_blue_auto0 init 0.5"));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reloaded = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(&*reloaded.csd().unwrap(), next.as_str());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(&*p.csd().unwrap(), initial.as_str());
        assert!(p.history().unwrap().dirty());
        assert!(p.history().unwrap().undo_label().is_none());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(&*p.csd().unwrap(), next.as_str());
        assert!(!p.history().unwrap().dirty());
    });
    (initial, next)
}

#[gpui::test]
fn keyboard_control_focus_does_not_follow_a_click_on_a_label(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    show(&mut view, &shell);
    let start = view.debug_bounds("bsb-performance").unwrap().origin;
    let result = |cx: &App| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.read(cx).csd().unwrap().to_string()
    };
    view.simulate_click(start + point(px(53.), px(66.)), Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("up");
    view.run_until_parked();
    let changed = cx.read(result);
    assert!(changed.contains("gk_blue_auto0 init 0.51"));
    view.simulate_click(start + point(px(110.), px(54.)), Modifiers::default());
    view.simulate_keystrokes("end");
    view.run_until_parked();
    assert_eq!(cx.read(result), changed);
}

#[gpui::test]
fn xy_controller_keyboard_focus_moves_between_independent_axes(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    show(&mut view, &shell);
    let values = |cx: &App| xy_values(&shell.read(cx).playback, cx);

    // A pad click still edits both axes and focuses X. Each keyboard focus
    // indicator follows its axis guide, and Tab moves focus to Y.
    let x_guide = view.debug_bounds("bsb-stop-3").unwrap();
    let y_guide = view.debug_bounds("bsb-stop-4").unwrap();
    assert!(x_guide.size.width < x_guide.size.height);
    assert!(y_guide.size.width > y_guide.size.height);
    let center = point(y_guide.center().x, x_guide.center().y);
    view.simulate_click(center, Modifiers::none());
    view.run_until_parked();
    let (initial_x, initial_y, revision) = cx.read(values);
    assert_eq!((initial_x, initial_y), (0.5, 0.5));

    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(values), (initial_x, initial_y, revision));
    view.simulate_keystrokes("home");
    view.run_until_parked();
    assert_eq!(cx.read(values), (0., initial_y, revision + 1));
    let x_at_min = view.debug_bounds("bsb-stop-3").unwrap();
    let previous_y = view.debug_bounds("bsb-stop-4").unwrap();
    assert_eq!(x_at_min.origin.x, previous_y.origin.x);
    view.simulate_keystrokes("tab left");
    view.run_until_parked();
    assert_eq!(cx.read(values), (0., initial_y, revision + 1));
    view.simulate_keystrokes("end");
    view.run_until_parked();
    assert_eq!(cx.read(values), (0., 1., revision + 2));
    assert_eq!(view.debug_bounds("bsb-stop-3"), Some(x_at_min));
    assert!(view.debug_bounds("bsb-stop-4").unwrap().origin.y > previous_y.origin.y);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(values), (0., initial_y, revision + 3));
}

fn xy_values(playback: &Playback, cx: &App) -> (f64, f64, u32) {
    let Playback::Project(project) = playback else {
        panic!("expected editable project");
    };
    let project = project.read(cx);
    let history = project.history().unwrap();
    let interface = history
        .document()
        .bsb_interface(&project.instruments()[0].id)
        .unwrap();
    let pad = interface.widgets.iter().find(|w| w.id == "pad").unwrap();
    let blue_data::project::BsbKind::XyController { x_axis, y_axis, .. } = &pad.kind else {
        panic!("expected an XY control");
    };
    (x_axis.value, y_axis.value, history.document().revision())
}

#[gpui::test]
fn xy_controller_keeps_unlocked_keyboard_axis_and_blocks_paired_pointer(cx: &mut TestAppContext) {
    let locked = STUDY.replace(
        "</parameterList>",
        r#"<parameter name="padX" uniqueId="locked-x" min="0" max="1" value="0.3" automationEnabled="true"/></parameterList>"#,
    );
    let (_dir, shell, mut view) = open_score(cx, &locked, true);
    show(&mut view, &shell);
    let values = |cx: &App| xy_values(&shell.read(cx).playback, cx);
    let y_guide = view.debug_bounds("bsb-stop-3").unwrap();
    assert!(y_guide.size.width > y_guide.size.height);
    let before = cx.read(values);
    click(&mut view, "bsb-stop-3");
    assert_eq!(cx.read(values), before);

    // Tab from the previous control reaches only the unlocked Y guide.
    click(&mut view, "bsb-stop-2");
    let (x, y, revision) = cx.read(values);
    assert!(y < 1.);
    view.simulate_keystrokes("tab end");
    view.run_until_parked();
    assert_eq!(cx.read(values), (x, 1., revision + 1));
}

#[gpui::test]
fn zoom_cancels_old_gesture_and_scales_the_replacement_hit_area(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    show(&mut view, &shell);
    let first = view.debug_bounds("bsb-performance").unwrap().origin + point(px(53.), px(66.));
    view.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    view.dispatch_action(crate::zoom::ZoomIn);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    view.simulate_mouse_up(first, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
        p.clone()
    });
    let area = view.debug_bounds("bsb-performance").unwrap();
    assert!((f32::from(area.size.width) - 594. * 1.2).abs() < 1.);
    view.simulate_click(
        area.origin + point(px(53. * 1.2), px(66. * 1.2)),
        Modifiers::default(),
    );
    view.run_until_parked();
    cx.read(|cx| {
        assert!(
            project
                .read(cx)
                .csd()
                .unwrap()
                .contains("gk_blue_auto0 init 0.5")
        )
    });
}

/// Both project inserts share a name. Only the pre-fader knob should
/// change, so the offline sine's amplitude must double exactly once.
#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_project_effect_changes_gain_after_reopening(cx: &mut TestAppContext) {
    use blue_data::project::{BsbEdit, EffectEdit, MixerEdit, ProjectOperation};
    const MIXER: &str = include_str!("../../../../../rust/fixtures/mixer-insert-study.blue");
    let (dir, shell, mut view) = open_score(cx, MIXER, true);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let before = cx.read(|cx| project.read(cx).csd().unwrap().to_owned());
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let target = doc.mixer_snapshot().channels[2].pre[0].id.clone();
        let op = ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget: "pre-knob".into(),
                    value: 0.50,
                },
            }],
        }));
        shell.update(cx, |w, cx| {
            assert!(w.apply_project_command(op.into(), window, cx))
        });
    });
    view.run_until_parked();
    let key = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };
    view.simulate_keystrokes(key);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let after = reopened.csd().unwrap();
    let peaks = (tone_peak(&before), tone_peak(&after));
    eprintln!("Master Pre × Post gain, 440 Hz PCM peaks {peaks:?}");
    assert!(
        (979..=987).contains(&peaks.0) && (1962..=1970).contains(&peaks.1),
        "{peaks:?}"
    );
}

#[gpui::test]
fn knob_preview_escape_release_save_and_history(cx: &mut TestAppContext) {
    change_gain(cx);
}

#[gpui::test]
fn sounding_knob_moves_independently_of_history_and_cancels_on_escape_or_zoom(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    show(&mut view, &shell);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let (project, player) = cx.read(|cx| {
        let workbench = shell.read(cx);
        let Playback::Project(project) = &workbench.playback else {
            panic!("expected project");
        };
        (project.clone(), workbench.player.clone())
    });
    let target = cx.update(|cx| {
        let project = project.read(cx);
        let document = project.history().unwrap().document();
        let target = project.instruments()[0].id.clone();
        // This initializes the Player's test binding table without starting
        // an engine. The test uses the same admission and preview path.
        let document = document.clone();
        player.update(cx, |player, _| player.enable_preview_test(&document));
        target
    });
    let start = view.debug_bounds("bsb-performance").unwrap().origin;
    let at = start + point(px(53.), px(66.));
    let down = start + point(px(34.), px(89.));
    let modifiers = Modifiers::default();
    for cancel in [true, false] {
        view.simulate_mouse_down(down, MouseButton::Left, modifiers);
        view.simulate_mouse_move(at, Some(MouseButton::Left), modifiers);
        view.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                player.read(cx).preview_values(),
                vec![(target.clone(), "gain-id".into(), 0.5)]
            );
            assert!(!project.read(cx).history().unwrap().dirty());
        });
        if cancel {
            view.simulate_keystrokes("escape");
        } else {
            view.dispatch_action(crate::zoom::ZoomIn);
        }
        view.run_until_parked();
        cx.read(|cx| assert!(player.read(cx).preview_values().is_empty()));
        view.simulate_mouse_up(at, MouseButton::Left, modifiers);
        view.run_until_parked();
        cx.read(|cx| assert!(project.read(cx).history().unwrap().undo_label().is_none()));
    }

    let area = view.debug_bounds("bsb-performance").unwrap().origin;
    let zoom = view.update(|win, _| f32::from(win.rem_size()) / 16.);
    view.simulate_click(area + point(px(53. * zoom), px(66. * zoom)), modifiers);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(player.read(cx).preview_values().is_empty());
        let history = project.read(cx).history().unwrap();
        assert_eq!(
            history.undo_label(),
            Some("Change BlueSynthBuilder control")
        );
        assert_eq!(history.document().revision(), 1);
    });
}

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_nested_knob_changes_gain_after_reopening(cx: &mut TestAppContext) {
    let (before, after) = change_gain(cx);
    let peaks = (tone_peak(&before), tone_peak(&after));
    assert!(
        (1300..=1320).contains(&peaks.0) && (2600..=2640).contains(&peaks.1),
        "{peaks:?}"
    );
    eprintln!("Nested 440 Hz gain control, PCM peaks {peaks:?}");
}
