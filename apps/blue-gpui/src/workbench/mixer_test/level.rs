use super::*;
use crate::workbench::PanelKey;
use blue_data::project::{MixerEdit, ProjectOperation};
use gpui_kit::{
    Keystroke, MouseExitEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta,
    ScrollEvent, point, px, size,
};
use serde_json::Value;

const SOURCE: &str = "mixer-fader-0";
const BUS: &str = "mixer-fader-1";
const EDIT: &str = "Set Channel Level";

fn press(view: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    let bounds = view.debug_bounds(selector).unwrap();
    // Away from the cap and the unity mark.
    let position = point(bounds.center().x, bounds.top() + px(3.));
    view.simulate_mouse_move(position, None, Modifiers::default());
    view.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    position
}

fn drag_to(view: &mut VisualTestContext, position: Point<Pixels>) {
    view.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::default());
    view.run_until_parked();
}

fn release(view: &mut VisualTestContext, position: Point<Pixels>) {
    view.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
}

pub(super) fn slider(view: &mut VisualTestContext, name: &str) -> Value {
    let json = view
        .update(|window, cx| {
            // GPUI Kit caches the dock subtree. Force a fresh AccessKit tree.
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .unwrap();
    let tree: Value = serde_json::from_str(&json).unwrap();
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .find(|aria| aria["role"] == "Slider" && aria["label"] == name)
        .unwrap_or_else(|| {
            let labels = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(|node| {
                    Some((
                        node["aria"]["role"].as_str()?,
                        node["aria"]["label"].as_str()?,
                    ))
                })
                .collect::<Vec<_>>();
            panic!("missing accessible slider {name}: {labels:?}");
        })
        .clone()
}

#[gpui::test]
fn relative_level_preview_keeps_original_precision_and_release_outside_commits_once(
    cx: &mut TestAppContext,
) {
    let original = -31.56789;
    let xml = STUDY.replacen("<level>0</level>", "<level>-31.56789</level>", 1);
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml);
    let before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    view.simulate_accessibility_activation();

    let start = press(&mut view, SOURCE);
    let initial = slider(&mut view, "Gain for 1");
    assert_eq!(initial["numeric_value"], original);
    assert_eq!(initial["value"], "-31.57 dB");
    assert_eq!(initial["orientation"], "Vertical");
    assert_eq!(initial["min_numeric_value"], -96.);
    assert_eq!(initial["max_numeric_value"], 12.);
    assert_eq!(initial["numeric_value_step"], 0.1);
    assert!(
        initial["on_action"]
            .as_array()
            .unwrap()
            .contains(&Value::from("Increment"))
    );
    // A second press over another rail cannot take the same active pointer.
    let second = point(view.debug_bounds(BUS).unwrap().center().x, start.y);
    drag_to(&mut view, second);
    view.simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    let outside = start + point(px(38.), px(60.));
    drag_to(&mut view, outside);
    let preview = slider(&mut view, "Gain for 1")["numeric_value"]
        .as_f64()
        .unwrap();
    assert!(preview < original);
    assert_eq!(mixer(cx, &project), before);
    assert!(!run.load(Ordering::Acquire));

    drag_to(&mut view, start);
    assert_eq!(slider(&mut view, "Gain for 1")["numeric_value"], original);
    release(&mut view, start);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    let start = press(&mut view, SOURCE);
    let outside = start + point(px(38.), px(60.));
    drag_to(&mut view, outside);
    release(&mut view, outside);
    release(&mut view, outside);
    assert!(run.load(Ordering::Acquire));
    let after = mixer(cx, &project);
    let mut expected = before.clone();
    expected.channels[0].level = preview;
    assert_eq!(after, expected);
    assert_history(cx, &project, true, Some(EDIT));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), after);
}

#[gpui::test]
fn level_drag_cancellation_never_publishes_or_overwrites_a_competing_edit(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    let begin = |view: &mut VisualTestContext| {
        let start = press(view, BUS);
        let moved = start + point(px(0.), px(48.));
        drag_to(view, moved);
        moved
    };
    let moved = begin(&mut view);
    assert!(view.update(|window, cx| {
        window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)
    }));
    release(&mut view, moved);

    let moved = begin(&mut view);
    view.simulate_mouse_move(moved, None, Modifiers::default());
    release(&mut view, moved);

    let moved = begin(&mut view);
    view.simulate_event(MouseExitEvent {
        position: moved,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    });
    release(&mut view, moved);

    let moved = begin(&mut view);
    view.update(|window, cx| {
        // The focus notification may still be pending when the release arrives.
        let focus = shell.read(cx).focus.clone();
        window.focus(&focus, cx);
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position: moved,
                button: MouseButton::Left,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    });
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);

    let moved = begin(&mut view);
    view.deactivate_window();
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    release(&mut view, moved);

    let moved = begin(&mut view);
    view.simulate_resize(size(px(1100.), px(700.)));
    view.run_until_parked();
    release(&mut view, moved);

    view.simulate_resize(size(px(920.), px(360.)));
    view.run_until_parked();
    let moved = begin(&mut view);
    let area = view.debug_bounds("mixer-main").unwrap();
    let strip = view.debug_bounds("mixer-strip-1").unwrap();
    assert!(area.size.height < strip.size.height);
    view.update(|window, cx| {
        // A scroll changes the coordinate space before layout can remeasure it.
        window.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position: moved,
                delta: ScrollDelta::Pixels(point(px(0.), px(-48.))),
                ..Default::default()
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position: moved,
                button: MouseButton::Left,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    });
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);

    view.simulate_resize(size(px(1100.), px(700.)));
    view.run_until_parked();
    let moved = begin(&mut view);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    release(&mut view, moved);

    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    let moved = begin(&mut view);
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let op = ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: before.channels[1].id.clone(),
            level: -12.,
        }));
        assert!(shell.update(cx, |shell, cx| shell.apply_project_command(
            op.into(),
            window,
            cx
        )));
    });
    view.run_until_parked();
    release(&mut view, moved);
    assert_eq!(mixer(cx, &project).channels[1].level, -12.);
    assert_history(cx, &project, true, Some(EDIT));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn fader_keys_and_accessibility_allow_bypassed_gain_and_protect_automation(
    cx: &mut TestAppContext,
) {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>
        <parameter name="Volume" uniqueId="automated-volume" label="dB" min="-96" max="12"
                   automationEnabled="true" value="-12" curve="STEP">
          <points><point time="0" value="-12"/><point time="1" value="-6"/></points>
        </parameter>"#,
        1,
    );
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    view.simulate_accessibility_activation();
    let automated = slider(&mut view, "Gain for 1");
    assert_eq!(
        automated["description"],
        "Level is controlled by automation"
    );
    assert!(
        automated["on_action"]
            .as_array()
            .is_none_or(|actions| !actions.contains(&Value::from("Increment")))
    );
    let before = mixer(cx, &project);
    let position = press(&mut view, SOURCE);
    drag_to(&mut view, position + point(px(0.), px(80.)));
    release(&mut view, position);
    windows::double_click(&mut view, SOURCE);
    assert_eq!(mixer(cx, &project), before);

    click(&mut view, "mixer-enabled");
    assert!(!mixer(cx, &project).enabled);
    click(&mut view, BUS);
    for (shortcut, expected) in [
        ("down", -0.1),
        ("shift-left", -1.1),
        ("pageup", -0.1),
        ("right", 0.),
        ("home", -96.),
        ("left", -96.),
        ("end", 12.),
        ("pagedown", 11.),
        ("shift-up", 12.),
    ] {
        key(&mut view, shortcut);
        assert_eq!(mixer(cx, &project).channels[1].level, expected);
        assert_eq!(slider(&mut view, "Gain for Bus")["numeric_value"], expected);
        assert_history(cx, &project, true, Some(EDIT));
    }
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project).channels[1].level, 11.);
    let reset = view.debug_bounds(BUS).unwrap().origin + point(px(2.), px(3.));
    double_click_at(&mut view, reset);
    assert_eq!(mixer(cx, &project).channels[1].level, 0.);
    assert_history(cx, &project, true, Some(EDIT));
}

#[gpui::test]
fn fader_press_settles_valid_text_then_drags_and_rejects_invalid_or_composing_text(
    cx: &mut TestAppContext,
) {
    const VALUE: &str = "mixer-level-value-1";
    const INPUT: &str = "mixer-level-input-1";
    let (_dir, shell, project, mut view) = setup(cx);
    let original = mixer(cx, &project);
    let drag_down = |view: &mut VisualTestContext| {
        let start = press(view, BUS);
        let moved = start + point(px(0.), px(60.));
        drag_to(view, moved);
        release(view, moved);
    };

    windows::double_click(&mut view, VALUE);
    view.simulate_input("-1dB");
    drag_down(&mut view);
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    assert!(view.debug_bounds("mixer-status").is_some());

    windows::double_click(&mut view, VALUE);
    view.update(|window, cx| {
        let panel = shell.read(cx).mixer.clone().unwrap();
        panel.update(cx, |panel, cx| panel.test_set_composing("-12", window, cx));
    });
    view.run_until_parked();
    drag_down(&mut view);
    assert!(view.debug_bounds(INPUT).is_some());
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    key(&mut view, "escape");

    windows::double_click(&mut view, VALUE);
    view.simulate_input("-12");
    view.run_until_parked();
    let start = press(&mut view, BUS);
    assert!(view.debug_bounds(INPUT).is_none());
    assert_eq!(mixer(cx, &project).channels[1].level, -12.);
    assert_history(cx, &project, true, Some(EDIT));
    let moved = start + point(px(0.), px(60.));
    drag_to(&mut view, moved);
    release(&mut view, moved);
    assert!(mixer(cx, &project).channels[1].level < -12.);
    assert_history(cx, &project, true, Some(EDIT));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project).channels[1].level, -12.);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
}

fn double_click_at(view: &mut VisualTestContext, position: Point<Pixels>) {
    let modifiers = Modifiers::default();
    let button = MouseButton::Left;
    view.simulate_mouse_move(position, None, modifiers);
    view.simulate_event(gpui::MouseDownEvent {
        position,
        button,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        position,
        button,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
}

#[gpui::test]
fn a_fader_drag_cannot_preview_into_a_replacement_run(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let player = start_live_preview_test(cx, &shell, &project);
    view.simulate_accessibility_activation();
    let before = mixer(cx, &project);
    let source = &before.channels[0];
    let parameter = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_control_parameter_id(&source.id, None)
            .unwrap()
            .to_owned()
    });

    let start = press(&mut view, SOURCE);
    drag_to(&mut view, start + point(px(0.), px(24.)));
    let preview = slider(&mut view, "Gain for 1")["numeric_value"]
        .as_f64()
        .unwrap();
    assert_ne!(preview, source.level);
    assert_eq!(
        cx.read(|cx| player.read(cx).preview_values()),
        [(source.id.clone(), parameter, preview)]
    );
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    let replacement = start_live_preview_test(cx, &shell, &project);
    let moved = start + point(px(0.), px(40.));
    drag_to(&mut view, moved);
    assert!(cx.read(|cx| replacement.read(cx).preview_values().is_empty()));
    key(&mut view, "escape");
    release(&mut view, moved);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn docking_cancels_the_origin_frame_drag_and_detached_keys_publish(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup(cx);
    let original = mixer(cx, &project);
    let player = start_live_preview_test(cx, &shell, &project);
    let start = press(&mut main, BUS);
    let moved = start + point(px(0.), px(70.));
    drag_to(&mut main, moved);
    assert_eq!(cx.read(|cx| player.read(cx).preview_values().len()), 1);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |panel, cx| panel.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    assert!(cx.read(|cx| player.read(cx).preview_values().is_empty()));
    release(&mut main, moved);
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);

    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();

    click(&mut child, BUS);
    key(&mut child, "pagedown");
    assert_eq!(mixer(cx, &project).channels[1].level, -1.);
    assert_history(cx, &project, true, Some(EDIT));
    let reset = child.debug_bounds(BUS).unwrap().origin + point(px(2.), px(3.));
    double_click_at(&mut child, reset);
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, true, Some(EDIT));
}
