use super::*;
use crate::workbench::PanelKey;
use blue_data::project::{MixerEdit, MixerPanControl, MixerPanMode, ProjectOperation};
use gpui_kit::{Keystroke, Pixels, Point, point, px, size};

const GEAR: &str = "mixer-settings-gear";
const ENABLED: &str = "mixer-panning-enabled";
const BUS_MODE: &str = "mixer-pan-mode-1";
const BUS_POSITION: &str = "mixer-pan-position-1";
const BUS_WIDTH: &str = "mixer-pan-width-1";
const BUS_LEFT: &str = "mixer-pan-left-1";
const BUS_RIGHT: &str = "mixer-pan-right-1";

fn enable(view: &mut VisualTestContext) {
    click(view, GEAR);
    click(view, ENABLED);
    click(view, "mixer-settings-close");
    assert!(view.debug_bounds(BUS_MODE).is_some());
}

fn focus_label(view: &mut VisualTestContext) -> Option<String> {
    let json = view
        .update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .unwrap();
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let focused = tree["gpui_focus"].as_str()?;
    tree["nodes"][focused]["aria"]["label"]
        .as_str()
        .map(str::to_owned)
}

fn choose(view: &mut VisualTestContext, selector: &'static str) {
    click(view, BUS_MODE);
    click(view, selector);
}

fn drag(view: &mut VisualTestContext) -> Point<Pixels> {
    let start = view.debug_bounds(BUS_POSITION).unwrap().center();
    let modifiers = Modifiers::default();
    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, MouseButton::Left, modifiers);
    let moved = start + point(px(20.), px(4.));
    view.simulate_mouse_move(moved, Some(MouseButton::Left), modifiers);
    view.run_until_parked();
    moved
}

fn release(view: &mut VisualTestContext, point: Point<Pixels>) {
    view.simulate_mouse_up(point, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn panning_settings_commit_and_replay_without_losing_inactive_controls(cx: &mut TestAppContext) {
    let (dir, _shell, project, mut view) = setup(cx);
    let initial = mixer(cx, &project);
    assert!(!initial.panning_enabled);
    assert!(view.debug_bounds(BUS_MODE).is_none());

    click(&mut view, GEAR);
    assert!(view.debug_bounds("mixer-settings-form").is_some());
    click(&mut view, "mixer-pan-law-4.5");
    click(&mut view, "mixer-pan-boost");
    assert!(view.debug_bounds("mixer-pan-boost-warning").is_some());
    click(&mut view, ENABLED);
    assert_history(cx, &project, true, Some("Enable Mixer Panning"));
    key(&mut view, "escape");
    assert!(view.debug_bounds("mixer-settings-form").is_none());
    let enabled = mixer(cx, &project);
    assert!(enabled.panning_enabled);
    assert_eq!(enabled.pan_law_db, -4.5);
    assert!(enabled.pan_off_center_boost);
    assert!(view.debug_bounds(BUS_POSITION).is_some());
    assert!(view.debug_bounds(BUS_WIDTH).is_none());

    choose(&mut view, "mixer-pan-choice-Stereo Pan");
    assert_eq!(
        mixer(cx, &project).channels[1].pan_mode,
        MixerPanMode::StereoPan
    );
    assert_history(cx, &project, true, Some("Set Channel Pan Mode"));

    click(&mut view, BUS_POSITION);
    key(&mut view, "end");
    let stereo = mixer(cx, &project);
    assert_eq!(stereo.channels[1].pan, 1.);
    assert_eq!(stereo.channels[1].pan_width, 1.);
    assert!(view.debug_bounds("mixer-effective-width-1").is_some());
    assert_history(cx, &project, true, Some("Set Channel Pan Position"));
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Set Channel Pan Position"));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let stored = reopened.history().unwrap().document().mixer_snapshot();
    assert_eq!(stored.channels[1].pan, 1.);
    assert_eq!(stored.channels[1].pan_mode, MixerPanMode::StereoPan);
    assert_eq!(stored.pan_law_db, -4.5);
    assert!(stored.pan_off_center_boost);
    project_key(&mut view, "alt-z");
    assert_history(cx, &project, true, Some("Set Channel Pan Mode"));
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), stereo);
    assert_history(cx, &project, false, Some("Set Channel Pan Position"));
    key(&mut view, "home");
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), stereo);

    choose(&mut view, "mixer-pan-choice-Dual Pan");
    assert_history(cx, &project, true, Some("Set Channel Pan Mode"));
    project_key(&mut view, "alt-shift-z");
    assert_eq!(
        mixer(cx, &project).channels[1].pan_mode,
        MixerPanMode::DualPan
    );
    assert_eq!(mixer(cx, &project).channels[1].pan, 1.);
    windows::double_click(&mut view, BUS_LEFT);
    key(&mut view, "end");
    assert_eq!(mixer(cx, &project).channels[1].dual_pan_left, 1.);
    windows::double_click(&mut view, BUS_RIGHT);
    key(&mut view, "home");
    assert_eq!(mixer(cx, &project).channels[1].dual_pan_right, 0.);
    assert_eq!(mixer(cx, &project).channels[1].pan, 1.);
    assert_eq!(mixer(cx, &project).channels[1].id, initial.channels[1].id);
    click(&mut view, GEAR);
    click(&mut view, ENABLED);
    click(&mut view, "mixer-settings-close");
    assert!(view.debug_bounds(BUS_LEFT).is_none());
    project_key(&mut view, "alt-z");
    assert!(view.debug_bounds(BUS_LEFT).is_some());
    let restored = mixer(cx, &project);
    assert_eq!(restored.channels[1].dual_pan_left, 1.);
    assert_eq!(restored.channels[1].dual_pan_right, 0.);
    windows::double_click(&mut view, BUS_LEFT);
    assert_eq!(mixer(cx, &project).channels[1].dual_pan_left, 0.);
    assert_history(cx, &project, true, Some("Set Channel Left Pan"));
}

#[gpui::test]
fn pan_drag_previews_once_and_cancels_on_escape_resize_revision_and_reparent(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut main) = setup(cx);
    enable(&mut main);
    let original = mixer(cx, &project);
    let running = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.watch_edits())
    });

    let end = drag(&mut main);
    assert_eq!(mixer(cx, &project), original);
    assert!(!running.load(Ordering::Acquire));
    assert!(main.update(|window, cx| window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)));
    release(&mut main, end);
    assert_eq!(mixer(cx, &project), original);
    assert!(!running.load(Ordering::Acquire));

    let end = drag(&mut main);
    main.simulate_resize(size(px(1100.), px(700.)));
    main.run_until_parked();
    release(&mut main, end);
    assert_eq!(mixer(cx, &project), original);

    let end = drag(&mut main);
    main.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let op = ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetPanLaw { db: -6. }));
        assert!(shell.update(cx, |shell, cx| shell.apply_project_command(
            op.into(),
            window,
            cx
        )));
    });
    main.run_until_parked();
    release(&mut main, end);
    assert!(running.load(Ordering::Acquire));
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    assert_history(cx, &project, true, Some("Set Mixer Pan Law"));

    let end = drag(&mut main);
    release(&mut main, end);
    release(&mut main, end);
    let value = mixer(cx, &project).channels[1].pan;
    assert!(value > 0.5 && value < 1.);
    assert_history(cx, &project, true, Some("Set Channel Pan Position"));
    project_key(&mut main, "alt-z");
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    assert_history(cx, &project, true, Some("Set Mixer Pan Law"));

    let end = drag(&mut main);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    release(&mut main, end);
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);

    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    click(&mut child, GEAR);
    assert!(child.debug_bounds("mixer-settings-form").is_some());
    assert!(main.debug_bounds("mixer-settings-form").is_none());
    click(&mut child, "mixer-settings-close");
    let end = drag(&mut child);
    child.deactivate_window();
    child.run_until_parked();
    child.update(|window, _| window.activate_window());
    release(&mut child, end);
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    click(&mut child, BUS_POSITION);
    key(&mut child, "right");
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.51);
    assert_history(cx, &project, true, Some("Set Channel Pan Position"));
}

#[gpui::test]
fn live_pan_preview_is_discarded_on_blur(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    enable(&mut view);
    let player = start_live_preview_test(cx, &shell, &project);
    let original = mixer(cx, &project);
    let bus = &original.channels[1];
    let parameter = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_control_parameter_id(&bus.id, Some(MixerPanControl::Position))
            .unwrap()
            .to_owned()
    });

    let moved = drag(&mut view);
    let [(owner, id, value)] = cx
        .read(|cx| player.read(cx).preview_values())
        .try_into()
        .unwrap();
    assert_eq!(owner, bus.id);
    assert_eq!(id, parameter);
    assert!(value > bus.pan);
    assert_eq!(mixer(cx, &project), original);

    view.update(|window, cx| window.focus(&shell.read(cx).focus.clone(), cx));
    view.run_until_parked();
    assert!(cx.read(|cx| player.read(cx).preview_values().is_empty()));
    release(&mut view, moved);
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, true, Some("Enable Mixer Panning"));
}

#[gpui::test]
fn automated_position_is_read_only_while_stereo_width_remains_editable(cx: &mut TestAppContext) {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>
        <stereoPanMode>stereoPan</stereoPanMode>
        <parameter name="Pan" uniqueId="automated-pan" min="0" max="1"
                   automationEnabled="true" value="0.5" curve="STEP">
          <points><point time="0" value="0.5"/><point time="1" value="0.75"/></points>
        </parameter>"#,
        1,
    );
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    enable(&mut view);
    let before = mixer(cx, &project);
    assert!(before.channels[0].pan_automated[0]);
    assert!(!before.channels[0].pan_automated[1]);
    assert_eq!(before.channels[0].pan_mode, MixerPanMode::StereoPan);
    view.simulate_accessibility_activation();
    let locked = super::level::slider(&mut view, "1 Stereo Pan Position");
    assert_eq!(locked["description"], "Pan is controlled by automation");
    windows::double_click(&mut view, "mixer-pan-position-0");
    key(&mut view, "end");
    assert_eq!(mixer(cx, &project), before);
    windows::double_click(&mut view, "mixer-pan-width-0");
    key(&mut view, "home");
    assert_eq!(mixer(cx, &project).channels[0].pan_width, 0.);
    assert_history(cx, &project, true, Some("Set Channel Pan Width"));
}

#[gpui::test]
fn accepted_media_layout_cancels_an_obsolete_pan_drag_without_dropping_text(
    cx: &mut TestAppContext,
) {
    use crate::{Input, test_support};
    use std::collections::HashMap;

    let dir = super::pan_audio::media_study();
    let path = dir.path().join("score.blue");
    let xml = std::fs::read_to_string(&path).unwrap().replace(
        "<channel>\n      <name>Master",
        "<channel association=\"mono-track\">\n      <name>Master",
    );
    std::fs::write(&path, xml).unwrap();
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            path,
            true,
            None,
            Some(dir.path().canonicalize().unwrap()),
        )),
    );
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    key(&mut view, "shift-f5");
    click(&mut view, "mixer-chain-0-pre");
    key(&mut view, "shift-escape");
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project");
        };
        project.clone()
    });
    let before = mixer(cx, &project);
    let observe = |view: &mut VisualTestContext, channels| {
        view.update(|_, cx| {
            project.update(cx, |p, cx| p.accept_render_media(channels, cx));
        });
        view.run_until_parked();
    };

    observe(&mut view, HashMap::new());
    assert!(view.debug_bounds("mixer-pan-mode-0").is_some());
    let start = view.debug_bounds("mixer-pan-position-0").unwrap().center();
    let modifiers = Modifiers::default();
    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, MouseButton::Left, modifiers);
    let moved = start + point(px(25.), px(0.));
    view.simulate_mouse_move(moved, Some(MouseButton::Left), modifiers);
    view.run_until_parked();
    observe(
        &mut view,
        HashMap::from([("mono.wav".into(), 1), ("stereo.wav".into(), 2)]),
    );
    release(&mut view, moved);
    assert!(view.debug_bounds("mixer-mono-pan-0").is_some());
    assert_eq!(before.channels[2].association, "mono-track");
    assert!(view.debug_bounds("mixer-pan-mode-2").is_some());
    assert!(view.debug_bounds("mixer-pan-mode-0").is_none());
    assert!(view.debug_bounds("mixer-pan-mode-1").is_some());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("0.75");
    view.run_until_parked();
    observe(&mut view, HashMap::new());
    assert!(view.debug_bounds("mixer-pan-mode-0").is_some());
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project).extra_render_time, 0.75);
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
}

#[gpui::test]
fn stepping_during_a_repainted_pan_drag_uses_the_committed_value(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    enable(&mut view);
    view.simulate_accessibility_activation();
    let moved = drag(&mut view);
    assert!(
        super::level::slider(&mut view, "Bus Stereo Balance")["numeric_value"]
            .as_f64()
            .unwrap()
            > 0.6
    );
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    key(&mut view, "right");
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.51);
    release(&mut view, moved);
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.51);
    assert_history(cx, &project, true, Some("Set Channel Pan Position"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    assert_history(cx, &project, true, Some("Enable Mixer Panning"));
}

#[gpui::test]
fn default_mixer_rail_keeps_settings_and_the_mode_menu_reachable(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project");
        };
        project.clone()
    });
    view.simulate_resize(size(px(900.), px(650.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    key(&mut view, "shift-f5");
    view.simulate_accessibility_activation();
    click(&mut view, GEAR);
    assert!(view.debug_bounds("mixer-settings-form").is_some());
    assert_eq!(focus_label(&mut view).as_deref(), Some("Enable Meters"));
    key(&mut view, "tab");
    assert_eq!(focus_label(&mut view).as_deref(), Some("Enable Panning"));
    activate_control(&mut view, "space");
    assert!(mixer(cx, &project).panning_enabled);
    key(&mut view, "tab");
    assert_eq!(focus_label(&mut view).as_deref(), Some("−3 dB (Default)"));
    for (direction, expected) in [
        ("right", -4.5),
        ("right", -6.),
        ("right", 0.),
        ("left", -6.),
    ] {
        key(&mut view, direction);
        assert_eq!(mixer(cx, &project).pan_law_db, expected);
    }
    key(&mut view, "tab");
    activate_control(&mut view, "space");
    assert!(view.debug_bounds("mixer-pan-boost-warning").is_some());
    key(&mut view, "escape");
    assert!(view.debug_bounds("mixer-settings-form").is_none());

    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let id = shell
                .pane_for(PanelKey::Mixer, cx)
                .unwrap()
                .entity_id()
                .into();
            shell.minimize(id, false, window, cx);
        });
    });
    view.run_until_parked();
    click(&mut view, "blue-rail-Mixer");
    let rail = view.debug_bounds("blue-slideout").unwrap();
    click(&mut view, GEAR);
    // Toggle a setting outside the slideout first. The new top control
    // moves the law row down over the rail in this constrained window.
    let meters = "mixer-meters-enabled";
    assert!(!rail.contains(&view.debug_bounds(meters).unwrap().center()));
    click(&mut view, meters);
    assert!(mixer(cx, &project).meters_enabled);
    assert!(view.debug_bounds("blue-slideout").is_some());
    click(&mut view, "mixer-pan-law-3");
    assert_eq!(mixer(cx, &project).pan_law_db, -3.);
    assert!(view.debug_bounds("mixer-settings-form").is_some());
    click(&mut view, "mixer-settings-close");
    assert!(view.debug_bounds("blue-slideout").is_some());
    choose(&mut view, "mixer-pan-choice-Stereo Pan");
    assert_eq!(
        mixer(cx, &project).channels[1].pan_mode,
        MixerPanMode::StereoPan
    );
    assert!(view.debug_bounds("blue-slideout").is_some());
}

#[gpui::test]
fn a_full_off_thumb_double_click_seeks_then_resets(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    enable(&mut view);
    let bounds = view.debug_bounds(BUS_POSITION).unwrap();
    let at = point(bounds.right() - px(14.), bounds.center().y);
    let modifiers = Modifiers::default();
    view.simulate_click(at, modifiers);
    view.run_until_parked();
    let sought = mixer(cx, &project).channels[1].pan;
    assert!(sought > 0.75 && sought < 1.);

    view.simulate_event(gpui::MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        position: at,
        button: MouseButton::Left,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
    assert_eq!(mixer(cx, &project).channels[1].pan, 0.5);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project).channels[1].pan, sought);
}
