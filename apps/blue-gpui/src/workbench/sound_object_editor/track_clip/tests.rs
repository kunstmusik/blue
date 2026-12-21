use super::{AudioClipSpeedMode, TimeValue, WaveformPreview};
use crate::{
    test_support::{self, TRACK_MEDIA},
    workbench::Playback,
};
use gpui_kit::{Modifiers, TestAppContext, gpui};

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
        assert_eq!(
            view.debug_bounds("track-clip-waveform-status").is_some(),
            !granted
        );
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
