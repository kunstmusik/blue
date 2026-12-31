use super::TimingMap;
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
    workbench::{PanelKey, Playback, Workbench},
};
use blue_data::project::{ProjectOperation, ScoreTimingEdit};
use gpui_kit::{self as gpui, App, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::sync::atomic::Ordering;

const TIMING: &str = r#"<score>
    <timeContext>
      <tempoMap>
        <enabled>true</enabled>
        <visible>true</visible>
        <tempoPoint tempo="90" curve="LINEAR">
          <timePosition type="BEATS"><csoundBeats>0</csoundBeats></timePosition>
        </tempoPoint>
        <tempoPoint tempo="120" curve="CONSTANT">
          <timePosition type="BEATS"><csoundBeats>3</csoundBeats></timePosition>
        </tempoPoint>
      </tempoMap>
      <meterMap>
        <measureMeterPair><measureNumber>1</measureNumber><meter><numBeats>4</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
        <measureMeterPair><measureNumber>2</measureNumber><meter><numBeats>3</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
      </meterMap>
    </timeContext>"#;

fn project(shell: &Entity<Workbench>, cx: &App) -> Entity<ProjectEditor> {
    let Playback::Project(project) = &shell.read(cx).playback else {
        unreachable!()
    };
    project.clone()
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn assert_named_form(view: &mut VisualTestContext, name: &str, form: &'static str, inset: f32) {
    crate::style::probe::Probe::assert_named_dialog(view, name);
    let frame = view.debug_bounds("dialog-0").unwrap();
    let body = view.debug_bounds(form).unwrap();
    let rem = view.update(|window, _| window.rem_size());
    // The title occupies one Kit line between the top inset and body gap.
    let top = if inset == 0. { 12. } else { 16. };
    let title_band = crate::style::unit(top + 20. + 8.).to_pixels(rem);
    let side = crate::style::unit(inset).to_pixels(rem);
    let tolerance = gpui::px(2.);
    assert!(
        (body.top() - frame.top() - title_band).abs() <= tolerance,
        "{name}: {body:?} in {frame:?}"
    );
    assert!((body.left() - frame.left() - side).abs() <= tolerance);
    assert!((frame.right() - body.right() - side).abs() <= tolerance);
}

fn replace(view: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(view, selector);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(text);
    view.run_until_parked();
}

#[gpui::test]
fn tempo_map_validates_then_publishes_one_reversible_edit(cx: &mut TestAppContext) {
    let xml = SINE.replacen("<score>", TIMING, 1);
    let (dir, shell, mut view) = open_score(cx, &xml, true);
    let project = cx.read(|cx| project(&shell, cx));
    let time = |cx: &App| project.read(cx).transport().unwrap().seconds_at(5.);
    let before = cx.read(time);
    // Prepared playback must survive rejected draft text and invalidate on a commit.
    let token = view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    view.dispatch_action(crate::EditTempoMap);
    view.run_until_parked();
    assert_named_form(&mut view, "Edit Tempo Map", "tempo-map-editor", 0.);
    replace(&mut view, "timing-value-0", "0");
    click(&mut view, "timing-map-ok");
    assert!(view.debug_bounds("timing-map-error").is_some());
    assert!(view.debug_bounds("tempo-map-editor").is_some());
    assert!(!token.load(Ordering::Acquire));
    cx.read(|cx| {
        assert_eq!(time(cx), before);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    replace(&mut view, "timing-value-0", "105");
    click(&mut view, "timing-map-add");
    replace(&mut view, "timing-coordinate-2", "5");
    replace(&mut view, "timing-value-2", "132");
    click(&mut view, "timing-map-ok");
    assert!(view.debug_bounds("tempo-map-editor").is_none());
    assert!(token.load(Ordering::Acquire));
    let applied = cx.read(time);
    assert_ne!(applied, before);
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Edit Tempo Map"));
        let points = history.document().score_timing().unwrap().tempo_points;
        assert_eq!(points.len(), 3);
        assert_eq!((points[2].beat, points[2].bpm), (5., 132.));
        assert_eq!(points[0].curve, blue_data::time::Curve::Linear);
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(
        ProjectEditor::open(dir.path().join("score.blue"), true)
            .transport()
            .unwrap()
            .seconds_at(5.),
        applied
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(time), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(time), applied);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn meter_map_cancel_retains_redo_and_initial_measure(cx: &mut TestAppContext) {
    let xml = SINE.replacen("<score>", TIMING, 1);
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = cx.read(|cx| project(&shell, cx));
    view.dispatch_action(crate::EditMeterMap);
    view.run_until_parked();
    assert_named_form(&mut view, "Edit Time Signature Map", "meter-map-editor", 0.);
    click(&mut view, "timing-delete-0");
    assert!(view.debug_bounds("timing-value-1").is_some());
    replace(&mut view, "timing-value-1", "7/3");
    click(&mut view, "timing-map-ok");
    assert!(view.debug_bounds("timing-map-error").is_some());
    replace(&mut view, "timing-value-1", "7/8");
    click(&mut view, "timing-map-ok");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.dispatch_action(crate::EditMeterMap);
    view.run_until_parked();
    replace(&mut view, "timing-value-0", "9/8");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    click(&mut view, "draft-keep-editing");
    assert!(view.debug_bounds("meter-map-editor").is_some());
    click(&mut view, "timing-map-cancel");
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds("meter-map-editor").is_none());
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.redo_label(), Some("Edit Meter Map"));
        assert!(!history.dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let meter = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing()
            .unwrap()
            .meters;
        assert_eq!(
            (meter[0].bar, meter[0].numerator, meter[0].denominator),
            (1, 4, 4)
        );
        assert_eq!(
            (meter[1].bar, meter[1].numerator, meter[1].denominator),
            (2, 7, 8)
        );
    });
}

#[gpui::test]
fn changing_the_score_revision_retires_a_floating_map(cx: &mut TestAppContext) {
    let xml = SINE.replacen("<score>", TIMING, 1);
    let (_dir, shell, mut main) = open_score(cx, &xml, true);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Score, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    main.dispatch_action(crate::EditTempoMap);
    main.run_until_parked();
    child.run_until_parked();
    assert!(main.debug_bounds("tempo-map-editor").is_none());
    assert!(child.debug_bounds("tempo-map-editor").is_some());
    replace(&mut child, "timing-value-0", "144");
    click(&mut child, "timing-map-cancel");
    assert!(child.debug_bounds("draft-discard").is_some());

    main.update(|window, cx| {
        let project = project(&shell, cx);
        let operation = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing_patch(ScoreTimingEdit::SetTempoEnabled { enabled: false });
        shell.update(cx, |shell, cx| {
            shell.project_command(ProjectOperation::ScoreTiming(operation).into(), window, cx);
        });
    });
    main.run_until_parked();
    child.run_until_parked();
    assert!(child.debug_bounds("draft-discard").is_none());
    assert!(child.debug_bounds("tempo-map-editor").is_none());
    cx.read(|cx| {
        let project = project(&shell, cx);
        let timing = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing()
            .unwrap();
        assert!(!timing.tempo_enabled);
        assert_eq!(timing.tempo_points[0].bpm, 90.);
    });
    child.update(|window, cx| {
        let timeline = shell.read(cx).timeline.as_ref().unwrap().clone();
        timeline.update(cx, |timeline, cx| {
            timeline.show_timing_map(TimingMap::Meter, window, cx)
        });
    });
    child.run_until_parked();
    assert!(child.debug_bounds("meter-map-editor").is_some());
}

#[gpui::test]
fn populated_ruler_settings_distinguish_equal_formats_and_keep_the_draft_local(
    cx: &mut TestAppContext,
) {
    use crate::style::{TextRole, palette, probe};
    use gpui::{Role, base::test_support::find, px, rgb, size};
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| project(&shell, cx));
    view.simulate_accessibility_activation();
    click(&mut view, "timeline-ruler-menu");
    click(&mut view, "timeline-configure-ruler");
    view.simulate_resize(size(px(900.), px(650.)));
    view.dispatch_action(crate::zoom::ZoomIn);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 120);

    let toggle = |view: &mut VisualTestContext| {
        view.update(|window, _| find(window, &[], &"score-ruler-enabled".into()).unwrap())
    };
    let off = toggle(&mut view);
    assert_eq!(off.role(), Some(Role::CheckBox));
    assert_eq!(off.checked(), Some(false));
    view.simulate_click(off.bounds().center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(toggle(&mut view).checked(), Some(true));
    click(&mut view, "score-ruler-primary");
    view.simulate_keystrokes("end up up up enter");
    view.run_until_parked();
    click(&mut view, "score-ruler-smpte");
    view.simulate_keystrokes("end up enter");
    view.run_until_parked();

    // Measure the normal state after closing the hovered format menu.
    view.simulate_mouse_move(gpui::point(px(1.), px(1.)), None, Modifiers::default());
    view.run_until_parked();
    let metrics = probe::Probe::start();
    assert_named_form(&mut view, "Ruler Configuration", "score-ruler-editor", 16.);
    assert_eq!(toggle(&mut view).label(), Some("Secondary ruler enabled"));
    for (id, label) in [
        ("score-ruler-primary", "Primary ruler format, Time"),
        ("score-ruler-secondary", "Secondary ruler format, Time"),
        ("score-ruler-smpte", "SMPTE format, 59.94 fps (DF)"),
    ] {
        let selector = view.update(|window, _| find(window, &[], &id.into()).unwrap());
        assert_eq!(selector.role(), Some(Role::Button));
        assert_eq!(selector.label(), Some(label));
        assert!(selector.visible());
        metrics.assert_label(id, TextRole::Body, rgb(palette::FOREGROUND).into());
    }
    for heading in ["Primary Ruler", "Secondary Ruler", "SMPTE Settings"] {
        metrics.assert_label(heading, TextRole::Headline, rgb(palette::FOREGROUND).into());
    }
    metrics.assert_label("Enabled", TextRole::Body, rgb(palette::FOREGROUND).into());
    let cancel = metrics.assert_dialog_button(
        &mut view,
        "score-ruler-cancel",
        "Cancel",
        palette::DIALOG_LABEL,
    );
    let ok = metrics.assert_dialog_button(&mut view, "score-ruler-ok", "OK", palette::DIALOG_LABEL);
    assert!(cancel.bounds().right() <= ok.bounds().left());
    let frame = view.debug_bounds("dialog-0").unwrap();
    view.update(|window, _| {
        // GPUI snaps the frame edges to device pixels and paints the
        // background and rounded border as separate masked quads.
        let scale = window.scale_factor();
        let bounds = frame.scale(scale);
        let radius = crate::style::unit(8.)
            .to_pixels(window.rem_size())
            .scale(scale);
        let quads = window.painted_quads();
        for (button, fill) in [(&cancel, palette::BUTTON), (&ok, palette::DIALOG_PRIMARY)] {
            let center = button.bounds().center().scale(scale);
            assert!(
                quads.iter().any(|q| q.bounds.contains(&center)
                    && q.background.as_solid() == Some(rgb(fill).into()))
            );
        }
        assert!(quads.iter().any(|q| {
            q.background.as_solid() == Some(rgb(palette::DIALOG_FOOTER).into())
                && q.bounds.contains(&ok.bounds().center().scale(scale))
                && (q.bounds.left().0 - bounds.left().0).abs() <= 2. * scale
                && (q.bounds.right().0 - bounds.right().0).abs() <= 2. * scale
        }));
        let mut frame_quads = quads.iter().filter(|q| {
            (q.bounds.left().0 - bounds.left().0).abs() <= 0.51
                && (q.bounds.right().0 - bounds.right().0).abs() <= 0.51
                && (q.bounds.top().0 - bounds.top().0).abs() <= 0.51
                && (q.bounds.bottom().0 - bounds.bottom().0).abs() <= 0.51
        });
        assert!(
            frame_quads
                .clone()
                .any(|q| q.background.as_solid() == Some(rgb(palette::DIALOG_BACKGROUND).into()))
        );
        assert!(
            frame_quads.any(|q| q.border_color == rgb(palette::DIALOG_DIVIDER).into()
                && q.corner_radii.top_left == radius)
        );
    });
    crate::test_support::press_key(&mut view, "escape");
    assert!(view.debug_bounds("score-ruler-editor").is_none());
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(!project.history().unwrap().dirty());
        let transport = project.transport().unwrap();
        assert!(!transport.secondary_ruler_enabled());
        assert_eq!(transport.smpte_frame_rate(), 24.);
    });
}

#[gpui::test]
fn smpte_ruler_draft_is_local_until_confirmed_and_survives_save_and_replay(
    cx: &mut TestAppContext,
) {
    let (dir, shell, mut view) = open_score(cx, &SINE.replacen("<score>", TIMING, 1), true);
    let project = cx.read(|cx| project(&shell, cx));
    let choose = |view: &mut VisualTestContext| {
        click(view, "timeline-ruler-menu");
        click(view, "timeline-configure-ruler");
        click(view, "score-ruler-primary");
        view.simulate_keystrokes("end up up enter");
        view.run_until_parked();
        click(view, "score-ruler-smpte");
        view.simulate_keystrokes("end up enter");
        view.run_until_parked();
    };
    choose(&mut view);
    click(&mut view, "score-ruler-cancel");
    cx.read(|cx| {
        let preview = project.read(cx);
        assert!(!preview.history().unwrap().dirty());
        assert_eq!(preview.transport().unwrap().smpte_frame_rate(), 24.);
    });
    choose(&mut view);
    click(&mut view, "score-ruler-ok");
    cx.read(|cx| {
        let preview = project.read(cx);
        let t = preview.transport().unwrap();
        assert_eq!(t.ruler_formats(), ["SMPTE", "TIME"]);
        assert_eq!(t.smpte_frame_rate(), 59.94);
        assert!(t.smpte_drop_frame());
        assert_eq!(
            preview.history().unwrap().undo_label(),
            Some("Configure Score Rulers")
        );
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert!(reopened.transport().unwrap().smpte_drop_frame());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let preview = project.read(cx);
        assert!(preview.history().unwrap().dirty());
        assert_eq!(preview.transport().unwrap().smpte_frame_rate(), 24.);
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn smpte_toolbar_modes_are_local_but_the_pair_follows_project_history(cx: &mut TestAppContext) {
    use crate::workbench::transport::Readout;
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| project(&shell, cx));
    let menu = |view: &mut VisualTestContext, keys: &str| {
        let point = view.debug_bounds("blue-time").unwrap().center();
        view.simulate_mouse_down(point, gpui::MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(point, gpui::MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        view.simulate_keystrokes(keys);
        view.run_until_parked();
    };
    menu(&mut view, "up right enter");
    cx.read(|cx| {
        assert_eq!(shell.read(cx).playhead_modes, [Readout::Sync, Readout::Off]);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    menu(&mut view, "down right up up up right up up enter");
    cx.read(|cx| {
        assert_eq!(
            shell.read(cx).playhead_modes,
            [Readout::Format("SMPTE"), Readout::Off]
        );
        let preview = project.read(cx);
        assert!(preview.transport().unwrap().smpte_drop_frame());
        assert_eq!(
            preview.history().unwrap().undo_label(),
            Some("Change SMPTE Format")
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(shell.read(cx).playhead_modes[0], Readout::Format("SMPTE"));
        let preview = project.read(cx);
        assert_eq!(preview.transport().unwrap().smpte_frame_rate(), 24.);
        assert!(!preview.history().unwrap().dirty());
    });
    menu(&mut view, "down right enter");
    cx.read(|cx| {
        assert_eq!(shell.read(cx).playhead_modes[0], Readout::Sync);
        assert_eq!(
            project.read(cx).history().unwrap().redo_label(),
            Some("Change SMPTE Format")
        );
    });
    // A pending invalid inspector field must survive the command. The
    // readout mode, project rate and redo branch all stay unchanged.
    click(&mut view, "timeline-block-0-0-0");
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    replace(&mut view, "score-properties-duration", "0");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    menu(&mut view, "up right up up up right up up enter");
    cx.read(|cx| {
        let owner = shell.read(cx);
        assert!(owner.property_draft(cx));
        assert_eq!(owner.playhead_modes, [Readout::Sync, Readout::Off]);
        let preview = project.read(cx);
        let history = preview.history().unwrap();
        assert_eq!(history.document().revision(), revision);
        assert!(!history.dirty());
        assert_eq!(history.redo_label(), Some("Change SMPTE Format"));
    });
}

#[gpui::test]
fn smpte_ruler_keeps_a_marker_rename_and_its_composition(cx: &mut TestAppContext) {
    use gpui::{EntityInputHandler, MouseButton::Left, MouseDownEvent, MouseUpEvent};
    let xml = crate::test_support::TARGETS.replacen(
        "<score>",
        r#"<markersList><marker name="Opening" time="1"/></markersList><score>"#,
        1,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let position = view.debug_bounds("timeline-marker-0").unwrap().center();
    let modifiers = Modifiers::default();
    view.simulate_click(position, modifiers);
    view.simulate_event(MouseDownEvent {
        button: Left,
        position,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(MouseUpEvent {
        button: Left,
        position,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
    let input = cx.read(|cx| timeline.read(cx).marker_rename_input().unwrap().clone());
    view.simulate_input("Verse");
    for composing in [false, true] {
        view.update(|window, cx| {
            if composing {
                input.update(cx, |input, cx| {
                    input.replace_and_mark_text_in_range(None, "七", None, window, cx)
                });
            }
            let before = input.read(cx).value().to_string();
            timeline.update(cx, |timeline, cx| timeline.show_ruler_settings(window, cx));
            assert_eq!(timeline.read(cx).marker_rename_input(), Some(&input));
            assert_eq!(input.read(cx).value().to_string(), before);
            assert_eq!(input.read(cx).is_composing(), composing);
        });
        view.run_until_parked();
        assert!(view.debug_bounds("score-ruler-editor").is_none());
        assert!(view.debug_bounds("timeline-marker-name").is_some());
    }
}
