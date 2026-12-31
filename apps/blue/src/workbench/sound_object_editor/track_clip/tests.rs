use super::{AudioClipSpeedMode, TimeValue, WaveformPreview};
use crate::{
    test_support::{self, TRACK_MEDIA},
    workbench::Playback,
};
use gpui_kit::{Modifiers, TestAppContext, gpui};

pub(super) fn click(view: &mut gpui_kit::VisualTestContext, selector: &'static str) {
    let point = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(point, Modifiers::none());
    view.run_until_parked();
}

#[gpui::test]
fn track_clip_drafts_validate_calibrate_and_save_exact_seconds(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("track.blue");
    std::fs::write(
        &path,
        TRACK_MEDIA.replace("<fileStart>", "<audioDuration>1</audioDuration><fileStart>"),
    )
    .unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            path.clone(),
            true,
            None,
            Some(root.clone()),
        )),
    );
    view.simulate_resize(gpui_kit::size(gpui_kit::px(1320.), gpui_kit::px(960.)));
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    let snapshot = |cx: &gpui_kit::App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let project = project.read(cx);
        let history = project.history().unwrap();
        let target = project.selected_track_clip().unwrap();
        (
            history.document().track_clip_details(target).unwrap(),
            history.document().revision(),
            history.dirty(),
        )
    };
    let input = |view: &mut gpui_kit::VisualTestContext, selector, value| {
        click(view, selector);
        view.simulate_input(value);
        view.run_until_parked();
    };
    // Show the full inspector to interact with the lower source fields.
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();
    let before = cx.read(snapshot);
    assert_eq!(before.0.media.source_end_seconds, None);
    input(&mut view, "track-clip-bpm", "120");
    assert_eq!(cx.read(snapshot), before);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let calibrated = cx.read(snapshot);
    assert_eq!(calibrated.0.media.source_bpm, Some(120.));
    assert_eq!(calibrated.0.media.source_end_seconds, Some(1.));
    assert_eq!(calibrated.0.duration, TimeValue::Beats(1.75));
    assert_eq!(calibrated.1, before.1 + 1);
    click(&mut view, "track-wave-ruler-beats");
    assert!(view.debug_bounds("track-wave-tick-0-1").is_some());
    assert_eq!(cx.read(snapshot), calibrated);
    click(&mut view, "track-wave-ruler-seconds");
    assert!(view.debug_bounds("track-wave-tick-0-0.00s").is_some());
    assert_eq!(cx.read(snapshot), calibrated);

    input(&mut view, "track-clip-source-out", "1.5");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("track-clip-field-error").is_some());
    assert_eq!(cx.read(snapshot), calibrated);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("track-clip-field-error").is_none());
    assert_eq!(cx.read(snapshot), calibrated);

    input(&mut view, "track-clip-source-in", "0.25");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let shifted = cx.read(snapshot);
    assert_eq!(shifted.0.media.source_start_seconds, 0.25);
    assert_eq!(shifted.0.media.source_end_seconds, Some(1.));
    assert_eq!(shifted.0.duration, TimeValue::Beats(1.5));
    input(&mut view, "track-clip-source-out", "0.75");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(snapshot).0.duration, TimeValue::Beats(1.));
    click(&mut view, "track-clip-speed-Original");
    let original = cx.read(snapshot);
    assert_eq!(original.0.duration, TimeValue::Seconds(0.5));
    input(&mut view, "track-clip-duration", "0.25");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(snapshot);
    assert_eq!(saved.0.start, before.0.start);
    assert_eq!(saved.0.media.source_start_seconds, 0.25);
    assert_eq!(saved.0.media.source_end_seconds, Some(0.5));
    assert_eq!(saved.0.duration, TimeValue::Seconds(0.25));
    assert_eq!(saved.1, original.1 + 1);
    assert!(!saved.2);
    let reopened = ProjectEditor::with_runtime(path, true, None, Some(root));
    let doc = reopened.history().unwrap().document();
    let target = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    assert_eq!(doc.track_clip_details(&target), Some(saved.0.clone()));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(snapshot).0, original.0);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    let replayed = cx.read(snapshot);
    assert_eq!(replayed.0, saved.0);
    assert!(!replayed.2);
}

#[gpui::test]
fn selected_track_clip_editor_uses_authorized_waveform_and_rejects_a_stale_preview(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    for granted in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("track.blue");
        let project = TRACK_MEDIA.replace(
            "</audioClip>",
            concat!(
                "</audioClip><audioClip><name>Other</name><audioFile>source.wav</audioFile>",
                "<numChannels>2</numChannels><startTime>3</startTime>",
                r#"<audioTiming version="1" mode="original" endSeconds="0.75" sourceBpm="120"/>"#,
                r#"<subjectiveDuration type="SECONDS"><totalSeconds>0.75</totalSeconds></subjectiveDuration>"#,
                "<looping>false</looping></audioClip>"
            ),
        );
        std::fs::write(&path, project).unwrap();
        test_support::write_track_wave(&dir.path().join("source.wav"), 2000, -1000);
        let mut args = vec!["--edit-project".into()];
        if granted {
            args.extend(["--audio-root".into(), dir.path().as_os_str().to_owned()]);
        }
        args.push(path.into_os_string());
        let input = crate::parse_input(args.into_iter()).unwrap();
        let (shell, mut view) = test_support::open(cx, input);
        let clip = view.debug_bounds("timeline-clip-0-0-0").unwrap().center();
        view.simulate_click(clip, Modifiers::default());
        view.run_until_parked();

        assert!(view.debug_bounds("track-clip-editor").is_some());
        assert!(view.debug_bounds("track-clip-preview").is_some());
        assert_eq!(view.debug_bounds("track-clip-waveform").is_some(), granted);
        assert_eq!(view.debug_bounds("track-wave-cursor").is_some(), granted);
        assert_eq!(
            view.debug_bounds("track-clip-waveform-status").is_some(),
            !granted
        );
        if granted {
            click(&mut view, "track-wave-zoom-in");
            assert!(view.debug_bounds("track-wave-visible-range").is_some());
            click(&mut view, "track-wave-pan-right");
            assert!(view.debug_bounds("track-wave-visible-range").is_some());
        }
        let editor = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
        let scope = view.update(|window, cx| {
            let editor = editor.read(cx);
            let state = editor.track_clip.as_ref().unwrap();
            assert_eq!(state.clip.start, TimeValue::Beats(1.));
            assert_eq!(state.clip.duration, TimeValue::Beats(0.75));
            assert_eq!(state.clip.media.source_start_seconds, 0.125);
            assert_eq!(state.previewable(), granted);
            if let Some(WaveformPreview::Ready(wave)) = &state.waveform {
                assert_eq!(wave.duration_seconds, 1.);
                assert_eq!(wave.channels.len(), 2);
                assert!(wave.channels[0][0].1 > 0.);
                assert!(wave.channels[1][0].0 < 0.);
            }
            editor
                .track_scope(&state.selection, editor.presentation, window, cx)
                .unwrap()
        });
        let other = view.debug_bounds("timeline-clip-0-0-1").unwrap().center();
        view.simulate_click(other, Modifiers::default());
        view.run_until_parked();
        assert!(view.debug_bounds("track-wave-visible-range").is_none());
        let other_target = view.update(|window, cx| {
            let editor = editor.read(cx);
            assert!(!editor.track_scope_current(&scope, window, cx));
            assert_ne!(
                editor.track_clip.as_ref().unwrap().selection.target,
                scope.selection.target
            );
            let Playback::Project(project) = &shell.read(cx).playback else {
                unreachable!()
            };
            assert!(!project.read(cx).history().unwrap().dirty());
            project.read(cx).selected_track_clip().unwrap().to_owned()
        });
        if granted {
            // Hide the initiating tab after the token was created, before the
            // queued completion. No worker result can outlive this presentation.
            view.update(|window, cx| {
                let state = editor.read(cx);
                let current = state
                    .track_scope(
                        &state.track_clip.as_ref().unwrap().selection,
                        state.presentation,
                        window,
                        cx,
                    )
                    .unwrap();
                shell.update(cx, |wb, cx| {
                    wb.audition_score_from_clip(current, window, cx);
                    assert!(wb.player.read(cx).active());
                    wb.activate_panel(crate::workbench::PanelKey::Output, window, cx);
                });
            });
            view.run_until_parked();
            view.update(|window, cx| {
                shell.update(cx, |wb, cx| {
                    assert!(!wb.player.read(cx).active());
                    wb.activate_panel(crate::workbench::PanelKey::ScoreEditor, window, cx);
                })
            });
            view.run_until_parked();
            let sync = view.debug_bounds("track-clip-speed-Sync").unwrap().center();
            view.simulate_click(sync, Modifiers::default());
            view.run_until_parked();
            let clip_state = |cx: &gpui_kit::App| {
                let Playback::Project(project) = &shell.read(cx).playback else {
                    unreachable!()
                };
                let project = project.read(cx);
                assert_eq!(project.selected_track_clip(), Some(other_target.as_str()));
                let history = project.history().unwrap();
                let clip = history
                    .document()
                    .track_clip_details(&other_target)
                    .unwrap();
                (clip.media.speed_mode, clip.duration, history.dirty())
            };
            let synced = (AudioClipSpeedMode::Sync, TimeValue::Beats(1.5), true);
            assert_eq!(cx.read(clip_state), synced);
            view.dispatch_action(crate::UndoProject);
            view.run_until_parked();
            assert_eq!(
                cx.read(clip_state),
                (
                    AudioClipSpeedMode::Original,
                    TimeValue::Seconds(0.75),
                    false
                )
            );
            view.update(|window, cx| {
                let Playback::Project(project) = &shell.read(cx).playback else {
                    unreachable!()
                };
                let project = project.clone();
                let title = project.read(cx).draft.as_ref().unwrap().title.clone();
                let before = project.read(cx).project_properties().unwrap().title;
                title.update(cx, |field, cx| field.set_value("Pending title", window, cx));
                shell.update(cx, |wb, cx| {
                    wb.audition_score(window, cx);
                    assert!(!wb.player.read(cx).active());
                });
                let p = project.read(cx);
                assert!(p.pending(cx));
                assert!(p.history().unwrap().redo_label().is_some());
                assert!(!p.history().unwrap().dirty());
                title.update(cx, |field, cx| field.set_value(before, window, cx));
            });
            view.run_until_parked();
            view.dispatch_action(crate::RedoProject);
            view.run_until_parked();
            assert_eq!(cx.read(clip_state), synced);
        }
    }
}

#[gpui::test]
fn track_clip_draft_survives_score_editor_visibility_and_saves_while_hidden(
    cx: &mut TestAppContext,
) {
    use crate::{Input, project::ProjectEditor};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("track.blue");
    std::fs::write(
        &path,
        TRACK_MEDIA.replace("<fileStart>", "<audioDuration>1</audioDuration><fileStart>"),
    )
    .unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(path, true, None, Some(root))),
    );
    view.simulate_resize(gpui_kit::size(gpui_kit::px(1320.), gpui_kit::px(960.)));
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();

    let state = |app: &gpui_kit::App| {
        let shell = shell.read(app);
        let Playback::Project(project) = &shell.playback else {
            panic!("expected editable project")
        };
        let project = project.read(app);
        let history = project.history().unwrap();
        let clip = history
            .document()
            .track_clip_details(project.selected_track_clip().unwrap())
            .unwrap();
        (
            clip.media.source_end_seconds,
            history.document().revision(),
            history.dirty(),
            shell.sound_object_draft(app),
            shell.timeline.as_ref().unwrap().read(app).roll_draft,
        )
    };
    let before = cx.read(state);
    click(&mut view, "track-clip-source-out");
    view.simulate_input("1.5");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("track-clip-field-error").is_some());
    assert_eq!(cx.read(state), (None, before.1, false, true, true));

    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    assert!(view.debug_bounds("track-clip-field-error").is_none());
    assert_eq!(cx.read(state), (None, before.1, false, true, true));

    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    assert!(view.debug_bounds("track-clip-field-error").is_some());
    if !cx.read(|cx| shell.read(cx).area.read(cx).is_zoomed()) {
        view.dispatch_action(crate::ToggleGroupZoom);
        view.run_until_parked();
    }
    click(&mut view, "track-clip-source-out");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("track-clip-field-error").is_none());
    assert_eq!(cx.read(state), before);

    click(&mut view, "track-clip-source-out");
    view.simulate_input("0.75");
    view.run_until_parked();
    assert_eq!(cx.read(state), (None, before.1, false, true, true));
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(state),
        (Some(0.75), before.1 + 1, false, false, false)
    );
}

#[gpui::test]
fn track_waveform_boundary_drag_cancels_and_commits_a_source_frame(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    use gpui_kit::{MouseButton::Left, point, px, size};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("clip.blue");
    std::fs::write(
        &path,
        include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue"),
    )
    .unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            path.clone(),
            true,
            None,
            Some(root.clone()),
        )),
    );
    view.simulate_resize(size(px(1320.), px(960.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();

    let current = |cx: &gpui_kit::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = editor.read(cx);
        let document = editor.history().unwrap().document();
        document
            .track_clip_details(editor.selected_track_clip().unwrap())
            .unwrap()
    };
    let initial = cx.read(current);
    assert_eq!(initial.media.source_start_seconds, 0.125);
    assert_eq!(initial.media.source_end_seconds, Some(0.628));
    let editor = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
    let plot = view.debug_bounds("track-wave-source").unwrap();
    let nominal_span = initial.media.source_end_seconds.unwrap() as f32;
    let start = point(
        plot.left() + plot.size.width * (0.125 / nominal_span),
        plot.center().y,
    );
    let next_frame = 12001. / 48000.;
    let end = point(
        plot.left() + plot.size.width * (next_frame as f32 / nominal_span),
        plot.center().y,
    );
    let mods = Modifiers::none();

    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.update(|window, cx| {
        let view = editor.read(cx);
        let state = view.track_clip.as_ref().unwrap();
        assert!(
            view.waveform_drag_focused(window),
            "start {start:?}, plot {plot:?}, editable {}, pending {}, active {}, focused {}, has gesture {}",
            view.project_editable, view.inspector_pending, window.is_window_active(),
            state.wave_focus.is_focused(window), state.range_drag.is_some()
        );
    });
    view.simulate_mouse_move(end, Left, mods);
    assert_eq!(cx.read(current), initial);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(current), initial);

    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    let trimmed = cx.read(current);
    assert_eq!(trimmed.media.source_start_seconds, next_frame);
    assert_eq!(
        trimmed.media.source_end_seconds,
        initial.media.source_end_seconds
    );
    assert_eq!(trimmed.start, initial.start);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), initial);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), trimmed);

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::with_runtime(path, true, None, Some(root));
    let document = reopened.history().unwrap().document();
    let key = document.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    assert_eq!(document.track_clip_details(&key), Some(trimmed));
}

#[gpui::test]
fn refreshing_a_replaced_wave_updates_detail_and_score_overview(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("track.blue");
    let source = root.join("source.wav");
    std::fs::write(&path, TRACK_MEDIA).unwrap();
    test_support::write_track_wave(&source, 1000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(path, true, None, Some(root))),
    );
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();

    let owner = cx.read(|cx| match &shell.read(cx).playback {
        Playback::Project(editor) => editor.clone(),
        _ => unreachable!(),
    });
    let peaks = |cx: &gpui_kit::App| {
        let project = owner.read(cx);
        let sample = |observation: Option<&WaveformPreview>| {
            let Some(WaveformPreview::Ready(data)) = observation else {
                panic!("waveform is unavailable");
            };
            (data.channels[0].len(), data.channels[0][0].1)
        };
        (
            sample(project.waveform("source.wav")),
            sample(project.waveform_detail("source.wav")),
        )
    };
    let a = cx.read(peaks);
    assert_eq!(a.0.0, 256);
    assert!(a.1.0 > a.0.0);
    assert_eq!(a.0.1, 1000. / 32768.);
    assert_eq!(a.0.1, a.1.1);

    test_support::write_track_wave(&source, 4000, -1000);
    view.update(|_, cx| owner.update(cx, |editor, cx| editor.reload_waveform("source.wav", cx)));
    view.run_until_parked();
    let b = cx.read(peaks);
    assert_eq!(b.0.0, a.0.0);
    assert_eq!(b.1.0, a.1.0);
    assert_eq!(b.0.1, 4000. / 32768.);
    assert_eq!(b.0.1, b.1.1);
}

#[gpui::test]
fn track_clip_waveform_fade_and_slip_gestures_commit_and_cancel(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    use gpui_kit::{MouseButton::Left, point, px, size};

    const EXCERPT: &str =
        include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("track.blue");
    std::fs::write(&path, EXCERPT).unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            path.clone(),
            true,
            None,
            Some(root.clone()),
        )),
    );
    view.simulate_resize(size(px(1320.), px(960.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();

    let current = |cx: &gpui_kit::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = editor.read(cx);
        let document = editor.history().unwrap().document();
        document
            .track_clip_details(editor.selected_track_clip().unwrap())
            .unwrap()
    };
    let initial = cx.read(current);
    let plot = view.debug_bounds("track-wave-source").unwrap();
    let nominal_span = initial.media.source_end_seconds.unwrap() as f32;
    let x_for = |sec: f64| plot.left() + plot.size.width * (sec as f32 / nominal_span);
    let mods = Modifiers::none();

    // Drag fade-in inside top 16px strip, cancel on Escape, then commit.
    let fade_in_start = point(x_for(0.125), plot.top() + px(6.));
    let fade_in_end = point(x_for(0.25), plot.top() + px(6.));
    view.simulate_mouse_move(fade_in_start, None, mods);
    view.simulate_mouse_down(fade_in_start, Left, mods);
    view.simulate_mouse_move(fade_in_end, Left, mods);
    assert_eq!(cx.read(current), initial);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(fade_in_end, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(current), initial);

    view.simulate_mouse_move(fade_in_start, None, mods);
    view.simulate_mouse_down(fade_in_start, Left, mods);
    view.simulate_mouse_move(fade_in_end, Left, mods);
    view.simulate_mouse_up(fade_in_end, Left, mods);
    view.run_until_parked();
    let faded_in = cx.read(current);
    assert!(
        faded_in.media.fade_in_seconds > 0.05 && faded_in.media.fade_in_seconds < 0.25,
        "unexpected fade_in: {}",
        faded_in.media.fade_in_seconds
    );

    // Drag fade-out inside top 16px strip past fade-in limit to verify clamping.
    let fade_out_start = point(
        (x_for(0.628) - px(1.)).max(plot.left()),
        plot.top() + px(6.),
    );
    let fade_out_end = point(x_for(0.0), plot.top() + px(6.));
    view.simulate_mouse_move(fade_out_start, None, mods);
    view.simulate_mouse_down(fade_out_start, Left, mods);
    view.simulate_mouse_move(fade_out_end, Left, mods);
    view.simulate_mouse_up(fade_out_end, Left, mods);
    view.run_until_parked();
    let faded_both = cx.read(current);
    assert!(faded_both.media.fade_out_seconds > 0.1);
    assert!(
        (faded_both.media.fade_in_seconds + faded_both.media.fade_out_seconds - (0.628 - 0.125))
            .abs()
            < 1e-4,
        "fade_in={} fade_out={}",
        faded_both.media.fade_in_seconds,
        faded_both.media.fade_out_seconds
    );

    // Slip drag interior left by 0.05s; cancel on Escape, then commit preserving exact excerpt span.
    let slip_start = point(x_for(0.35), plot.center().y);
    let slip_end = point(x_for(0.30), plot.center().y);
    view.simulate_mouse_move(slip_start, None, mods);
    view.simulate_mouse_down(slip_start, Left, mods);
    view.simulate_mouse_move(slip_end, Left, mods);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(slip_end, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(current), faded_both);

    view.simulate_mouse_move(slip_start, None, mods);
    view.simulate_mouse_down(slip_start, Left, mods);
    view.simulate_mouse_move(slip_end, Left, mods);
    view.simulate_mouse_up(slip_end, Left, mods);
    view.run_until_parked();
    let slipped = cx.read(current);
    assert!(slipped.media.source_start_seconds < faded_both.media.source_start_seconds);
    let orig_span =
        faded_both.media.source_end_seconds.unwrap() - faded_both.media.source_start_seconds;
    let new_span = slipped.media.source_end_seconds.unwrap() - slipped.media.source_start_seconds;
    assert!((orig_span - new_span).abs() < 1e-5);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), faded_both);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), slipped);

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::with_runtime(path, true, None, Some(root));
    let document = reopened.history().unwrap().document();
    let key = document.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    assert_eq!(document.track_clip_details(&key), Some(slipped));
}

#[gpui::test]
fn track_clip_waveform_reversed_fade_in_anchors_on_right(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    use gpui_kit::{MouseButton::Left, point, px, size};

    let reversed = include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue")
        .replace(
            "<audioTiming",
            r#"<audioProcessing version="1" reverse="true"/><audioTiming"#,
        );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("track.blue");
    std::fs::write(&path, reversed).unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(path, true, None, Some(root))),
    );
    view.simulate_resize(size(px(1320.), px(960.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();

    let current = |cx: &gpui_kit::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = editor.read(cx);
        let document = editor.history().unwrap().document();
        document
            .track_clip_details(editor.selected_track_clip().unwrap())
            .unwrap()
    };
    let initial = cx.read(current);
    assert!(initial.media.reverse);
    let plot = view.debug_bounds("track-wave-source").unwrap();
    let nominal_span = initial.media.source_end_seconds.unwrap() as f32;
    let x_for = |sec: f64| plot.left() + plot.size.width * (sec as f32 / nominal_span);
    let mods = Modifiers::none();

    // When reversed, fade-in sits at the visual RIGHT edge and grows leftward.
    let start = point(
        (x_for(0.628) - px(1.)).max(plot.left()),
        plot.top() + px(6.),
    );
    let end = point(x_for(0.45), plot.top() + px(6.));
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    let updated = cx.read(current);
    assert!(updated.media.fade_in_seconds > 0.1);
    assert_eq!(updated.media.fade_out_seconds, 0.);

    // Reversed fade-out anchors at the visual LEFT edge and grows rightward.
    let out_start = point(x_for(0.125), plot.top() + px(6.));
    let out_end = point(x_for(0.25), plot.top() + px(6.));
    view.simulate_mouse_move(out_start, None, mods);
    view.simulate_mouse_down(out_start, Left, mods);
    view.simulate_mouse_move(out_end, Left, mods);
    view.simulate_mouse_up(out_end, Left, mods);
    view.run_until_parked();
    let both = cx.read(current);
    assert!(both.media.fade_out_seconds > 0.05);
}

#[gpui::test]
fn track_clip_waveform_fade_out_escapes_full_duration_tie(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    use gpui_kit::{MouseButton::Left, point, px, size};

    // fade_in == 0 and fade_out == full excerpt duration (0.503s): both handles sit at 0.125.
    let full_fade_out =
        include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue")
            .replace("<audioTiming", "<fadeOut>0.503</fadeOut><audioTiming");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("track.blue");
    std::fs::write(&path, full_fade_out).unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(path, true, None, Some(root))),
    );
    view.simulate_resize(size(px(1320.), px(960.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();

    let current = |cx: &gpui_kit::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = editor.read(cx);
        let document = editor.history().unwrap().document();
        document
            .track_clip_details(editor.selected_track_clip().unwrap())
            .unwrap()
    };
    let initial = cx.read(current);
    assert_eq!(initial.media.fade_in_seconds, 0.);
    assert!((initial.media.fade_out_seconds - 0.503).abs() < 1e-6);
    let has_error = |cx: &gpui_kit::App| {
        shell
            .read(cx)
            .score_panel()
            .unwrap()
            .sound_object
            .read(cx)
            .track_clip
            .as_ref()
            .unwrap()
            .field_error
            .is_some()
    };
    click(&mut view, "track-wave-in");
    view.simulate_keystrokes("right");
    view.run_until_parked();
    assert_eq!(cx.read(current), initial);
    assert!(cx.read(has_error));
    view.simulate_keystrokes("left");
    view.run_until_parked();
    assert!(cx.read(current).media.source_start_seconds < initial.media.source_start_seconds);
    assert!(!cx.read(has_error));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), initial);
    let plot = view.debug_bounds("track-wave-source").unwrap();
    let nominal_span = initial.media.source_end_seconds.unwrap() as f32;
    let x_for = |sec: f64| plot.left() + plot.size.width * (sec as f32 / nominal_span);
    let mods = Modifiers::none();
    let start = point(x_for(0.125), plot.top() + px(6.));
    let end = point(x_for(0.35), plot.top() + px(6.));
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    let updated = cx.read(current);
    assert!(
        updated.media.fade_out_seconds < 0.4,
        "fade_out remained deadlocked at {}",
        updated.media.fade_out_seconds
    );
}

#[gpui::test]
fn track_waveform_boundary_keys_follow_focus_and_reopen_exact_frames(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    use gpui_kit::{KeyDownEvent, Keystroke, MouseButton::Left, point, px, size};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("clip.blue");
    std::fs::write(
        &path,
        include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue")
            .replace(">48000<", ">44100<")
            .replace("<fileStart>", "<audioDuration>1</audioDuration><fileStart>"),
    )
    .unwrap();
    test_support::write_track_wave(&root.join("source.wav"), 2000, -1000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            path.clone(),
            true,
            None,
            Some(root.clone()),
        )),
    );
    view.simulate_resize(size(px(1320.), px(960.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-clip-0-0-0");
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleGroupZoom);
    view.run_until_parked();

    let current = |cx: &gpui_kit::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = editor.read(cx);
        let document = editor.history().unwrap().document();
        document
            .track_clip_details(editor.selected_track_clip().unwrap())
            .unwrap()
    };
    let history = |cx: &gpui_kit::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let h = editor.read(cx).history().unwrap();
        (h.dirty(), h.redo_label().is_some())
    };
    let original = cx.read(current);
    let release = |view: &mut gpui_kit::VisualTestContext, key: &str| {
        view.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: Keystroke {
                key: key.rsplit('-').next().unwrap().into(),
                ..Default::default()
            },
        });
        view.run_until_parked();
    };
    let press = |view: &mut gpui_kit::VisualTestContext, key: &str| {
        view.simulate_keystrokes(key);
        view.run_until_parked();
        release(view, key);
    };
    click(&mut view, "track-wave-in");
    view.simulate_keystrokes("right");
    view.run_until_parked();
    view.simulate_keystrokes("right");
    view.run_until_parked();
    assert_eq!(cx.read(current).media.source_start_seconds, 6480. / 48000.);
    view.simulate_event(KeyDownEvent {
        keystroke: Keystroke {
            key: "right".into(),
            ..Default::default()
        },
        is_held: true,
        prefer_character_input: false,
    });
    view.run_until_parked();
    assert_eq!(cx.read(current).media.source_start_seconds, 6480. / 48000.);
    release(&mut view, "right");
    press(&mut view, "shift-left");
    assert_eq!(cx.read(current).media.source_start_seconds, 6432. / 48000.);
    press(&mut view, "tab");
    press(&mut view, "alt-right");
    let moved = cx.read(current);
    assert_eq!(moved.media.source_start_seconds, 6432. / 48000.);
    assert_eq!(moved.media.source_end_seconds, Some(30145. / 48000.));
    assert_eq!(moved.start, original.start);
    // An X11 repeat after releasing Shift is still the same physical press.
    view.simulate_keystrokes("alt-shift-left");
    view.run_until_parked();
    view.simulate_keystrokes("alt-left");
    view.run_until_parked();
    assert_eq!(cx.read(current), moved);
    release(&mut view, "left");
    // A vetoed inverse must not look like the subsequent Undo restoring its range.
    view.update(|_, cx| shell.update(cx, |s, _| s.picking = true));
    press(&mut view, "alt-left");
    assert_eq!(cx.read(current), moved);
    view.update(|_, cx| shell.update(cx, |s, _| s.picking = false));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(current).media.source_end_seconds,
        original.media.source_end_seconds
    );
    // The previous end's focus cannot survive a history change.
    press(&mut view, "alt-left");
    assert_eq!(cx.read(history), (true, true));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), moved);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(cx.read(history), (false, false));
    // An unrelated drag preview must never supply the authored endpoint to the key.
    let start = view.debug_bounds("track-wave-in").unwrap().center();
    let end = point(start.x + px(67.), start.y);
    let mods = Modifiers::none();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(current), moved);
    press(&mut view, "alt-right");
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(current).media.source_start_seconds, 6433. / 48000.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(current), moved);
    assert_eq!(cx.read(history), (false, true));
    click(&mut view, "track-wave-in");
    press(&mut view, "alt-left");
    assert_eq!(cx.read(current).media.source_start_seconds, 6431. / 48000.);
    assert_eq!(cx.read(history), (true, false));
    let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
    let (owner, scope) = view.update(|window, cx| {
        let editor = panel.read(cx);
        let state = editor.track_clip.as_ref().unwrap();
        let Some(WaveformPreview::Ready(wave)) = &state.waveform else {
            unreachable!()
        };
        let scope = editor
            .waveform_scope(&state.selection, editor.presentation, wave, window, cx)
            .unwrap();
        assert!(editor.track_scope_current(&scope, window, cx));
        (editor.project.clone(), scope)
    });
    // Same path and project revision, but these 48,000 frames now last 0.5 s.
    let source = root.join("source.wav");
    let mut bytes = std::fs::read(&source).unwrap();
    bytes[24..28].copy_from_slice(&96000u32.to_le_bytes());
    bytes[28..32].copy_from_slice(&(96000u32 * 4).to_le_bytes());
    std::fs::write(&source, bytes).unwrap();
    let before_reload = cx.read(current);
    view.update(|window, cx| {
        owner.update(cx, |project, cx| project.reload_waveform("source.wav", cx));
        // The Workbench publication check must fail before the panel resyncs.
        assert!(!panel.read(cx).track_scope_current(&scope, window, cx));
    });
    view.run_until_parked();
    view.update(|window, cx| {
        let editor = panel.read(cx);
        let state = editor.track_clip.as_ref().unwrap();
        let Some(WaveformPreview::Ready(wave)) = &state.waveform else {
            unreachable!()
        };
        assert_eq!(wave.duration_seconds, 0.5);
        assert_eq!(scope.selection, state.selection);
        assert!(!editor.track_scope_current(&scope, window, cx));
    });
    assert!(view.debug_bounds("track-wave-out").is_none());
    press(&mut view, "alt-left");
    assert_eq!(cx.read(current), before_reload);
    // Painting clips the visible range. A pointer trim must not adopt that
    // shorter displayed Out value as the authored endpoint.
    let plot = view.debug_bounds("track-wave-source").unwrap();
    let pos = point(
        plot.left() + plot.size.width * (before_reload.media.source_start_seconds / 0.5) as f32,
        plot.center().y,
    );
    let to = point(pos.x + px(64.), pos.y);
    let revision = cx.read(|cx| owner.read(cx).document().unwrap().revision());
    view.simulate_mouse_move(pos, None, mods);
    view.simulate_mouse_down(pos, Left, mods);
    view.update(|window, cx| assert!(!panel.read(cx).waveform_drag_focused(window)));
    view.simulate_mouse_move(to, Left, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(current), before_reload);
    assert_eq!(
        cx.read(|cx| owner.read(cx).document().unwrap().revision()),
        revision
    );
    let reopened = ProjectEditor::with_runtime(path, true, None, Some(root));
    let document = reopened.history().unwrap().document();
    let key = document.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    assert_eq!(document.track_clip_details(&key), Some(moved));
}

#[gpui::test]
fn track_waveform_cursor_inspects_before_setting_the_downbeat(cx: &mut TestAppContext) {
    use crate::{Input, project::ProjectEditor};
    use gpui_kit::{MouseButton::Left, point, px, size};
    test_support::init(cx);
    for legacy_loop in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("cursor.blue");
        let xml = if legacy_loop {
            TRACK_MEDIA.replace("<looping>false", "<looping>true")
        } else {
            include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue")
                .replace("<fileStart>", "<audioDuration>1</audioDuration><fileStart>")
        };
        std::fs::write(&path, xml.replace(">48000<", ">44100<")).unwrap();
        let source = root.join("source.wav");
        test_support::write_track_wave(&source, 2000, -1000);
        let (shell, mut view) = test_support::open(
            cx,
            Input::from(ProjectEditor::with_runtime(
                path.clone(),
                true,
                None,
                Some(root.clone()),
            )),
        );
        view.simulate_resize(size(px(1320.), px(960.)));
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        click(&mut view, "timeline-clip-0-0-0");
        view.dispatch_action(crate::ShowScoreEditor);
        view.run_until_parked();
        view.dispatch_action(crate::ToggleGroupZoom);
        view.run_until_parked();
        let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
        let project = cx.read(|cx| panel.read(cx).project.clone());
        let snapshot = |cx: &gpui_kit::App| {
            let project = project.read(cx);
            let history = project.history().unwrap();
            let doc = history.document();
            (
                doc.track_clip_details(project.selected_track_clip().unwrap())
                    .unwrap(),
                doc.revision(),
                history.dirty(),
                panel.read(cx).track_clip.as_ref().unwrap().cursor_frame,
            )
        };
        let before = cx.read(snapshot);
        let plot = view.debug_bounds("track-wave-source").unwrap();
        let at = |fraction: f32| point(plot.left() + plot.size.width * fraction, plot.center().y);
        let mods = Modifiers::none();
        if !legacy_loop {
            // Out is at 0.628 s. Do not silently clamp a later inspection point.
            view.simulate_click(at(0.75), mods);
            view.run_until_parked();
            assert_eq!(cx.read(snapshot).3, Some(36000));
            click(&mut view, "track-wave-downbeat");
            assert_eq!(cx.read(snapshot).1, before.1);
            view.simulate_mouse_move(at(0.375), None, mods);
            view.simulate_mouse_down(at(0.375), Left, mods);
            view.simulate_mouse_move(at(0.25), Left, mods);
            view.simulate_keystrokes("escape");
            view.simulate_mouse_up(at(0.25), Left, mods);
            view.run_until_parked();
            assert_eq!(cx.read(snapshot).3, Some(36000));
        }
        view.simulate_click(at(0.375), mods);
        view.run_until_parked();
        assert_eq!(cx.read(snapshot).3, Some(18000));
        view.simulate_keystrokes("right");
        view.run_until_parked();
        let inspected = cx.read(snapshot);
        assert_eq!(inspected.3, Some(18001));
        assert_eq!(inspected.1, before.1);
        assert!(!inspected.2);
        if legacy_loop {
            view.simulate_keystrokes("d");
            view.run_until_parked();
        } else {
            click(&mut view, "track-wave-zoom-in");
            assert_eq!(cx.read(snapshot).3, Some(18001));
            click(&mut view, "track-wave-downbeat");
        }
        let changed = cx.read(snapshot);
        assert_eq!(changed.1, before.1 + 1);
        assert!(changed.2);
        assert_eq!(changed.3, None);
        assert_eq!(changed.0.media.source_start_seconds, 18001. / 48000.);
        assert_eq!(
            changed.0.media.source_end_seconds,
            before.0.media.source_end_seconds
        );
        assert_eq!(changed.0.start, before.0.start);
        if legacy_loop {
            assert_eq!(changed.0.duration, before.0.duration);
            assert!(changed.0.media.source_end_seconds.is_none());
        }
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(snapshot).0, before.0);
        assert!(!cx.read(snapshot).2);
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(cx.read(snapshot).0, changed.0);
        view.dispatch_action(crate::SaveProject);
        view.run_until_parked();
        let reopened = ProjectEditor::with_runtime(path, true, None, Some(root));
        let doc = reopened.history().unwrap().document();
        let id = doc.keyed_score_timeline()[0].layers[0].clips[0]
            .key
            .to_opaque_id();
        assert_eq!(doc.track_clip_details(&id), Some(changed.0));

        // A different recording can arrive at the same path and revision.
        click(&mut view, "track-wave-source");
        let inspected = cx.read(snapshot);
        assert!(inspected.3.is_some());
        test_support::write_track_wave(&source, 1000, -2000);
        view.update(|_, cx| project.update(cx, |p, cx| p.reload_waveform("source.wav", cx)));
        view.run_until_parked();
        assert_eq!(cx.read(snapshot).3, None);
        click(&mut view, "track-wave-downbeat");
        assert_eq!(cx.read(snapshot).1, inspected.1);
    }
}
