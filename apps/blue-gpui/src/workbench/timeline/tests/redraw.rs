use super::*;
use crate::workbench::timeline::{Timeline, TimelineWork};
use gpui::MouseButton::Left;

fn work(timeline: &Entity<Timeline>, view: &mut VisualTestContext) -> TimelineWork {
    view.run_until_parked();
    view.update(|_, cx| timeline.update(cx, |timeline, _| std::mem::take(&mut timeline.work)))
}

// The measured baseline caps invalidation work while allowing later reductions.
fn check_work(
    label: &str,
    timeline: &Entity<Timeline>,
    view: &mut VisualTestContext,
    baseline: TimelineWork,
) {
    let actual = work(timeline, view);
    eprintln!("{label}: {actual:?}");
    assert!(
        actual.renders <= baseline.renders
            && actual.project_notifications <= baseline.project_notifications
            && actual.player_notifications <= baseline.player_notifications
            && actual.score_changes <= baseline.score_changes,
        "{label}: {actual:?} exceeded {baseline:?}"
    );
}

#[gpui::test]
fn timeline_redraw_baseline(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let (timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.timeline.clone().unwrap(), shell.player.clone())
    });
    let block = view.debug_bounds(FIRST).unwrap();
    let initial_revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    // Drain construction, resize and first paint before measuring each input.
    work(&timeline, &mut view);
    check_work("idle", &timeline, &mut view, TimelineWork::default());

    // Exercise a general project notification with the score projection unchanged.
    view.update(|_, cx| project.update(cx, |_, cx| cx.notify()));
    check_work(
        "unrelated project notification",
        &timeline,
        &mut view,
        TimelineWork {
            renders: 1,
            project_notifications: 1,
            ..TimelineWork::default()
        },
    );
    for seconds in [0.25, 0.5, 0.75] {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_elapsed(Some(seconds));
                cx.notify();
            });
        });
        check_work(
            "playback progress",
            &timeline,
            &mut view,
            TimelineWork {
                renders: 1,
                player_notifications: 1,
                ..TimelineWork::default()
            },
        );
        let playhead = view.debug_bounds("timeline-playhead").unwrap();
        assert_eq!(playhead.left(), block.left() + px((seconds * 100.) as f32));
    }

    let mods = Modifiers::default();
    let from = block.center();
    view.simulate_mouse_move(from, None, mods);
    work(&timeline, &mut view);
    let before_selection = cx.read(|cx| project.read(cx).score_selection().to_vec());
    view.simulate_click(from, mods);
    check_work(
        "score selection",
        &timeline,
        &mut view,
        TimelineWork {
            renders: 2,
            project_notifications: 1,
            ..TimelineWork::default()
        },
    );
    assert_ne!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        before_selection
    );

    view.simulate_mouse_down(from, Left, mods);
    let drag_work = || TimelineWork {
        renders: 1,
        ..TimelineWork::default()
    };
    check_work("drag press", &timeline, &mut view, drag_work());
    for dx in [50., 100.] {
        let destination = from + point(px(dx), px(0.));
        view.simulate_mouse_move(destination, Left, mods);
        check_work("drag preview", &timeline, &mut view, drag_work());
        assert_eq!(
            view.debug_bounds(FIRST).unwrap().left(),
            block.left() + px(dx)
        );
    }
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        initial_revision
    );
    view.simulate_mouse_up(from + point(px(100.), px(0.)), Left, mods);
    check_work(
        "drag commit",
        &timeline,
        &mut view,
        TimelineWork {
            renders: 1,
            project_notifications: 1,
            player_notifications: 1,
            score_changes: 1,
        },
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        initial_revision + 1
    );
    assert_eq!(
        view.debug_bounds(FIRST).unwrap().left(),
        block.left() + px(100.)
    );
}

// Count projection rebuilds separately from regular paint and general edits.
// Mixer operations all invalidate playback, but only linked headers and
// their group titles require a new keyed Score walk.
#[gpui::test]
fn mixer_edits_only_rebuild_affected_score_headers(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::{EffectEdit, MixerEdit, MixerPanControl, ProjectOperation};
    let (_dir, shell, project, mut view) =
        setup(cx, &crate::workbench::mixer_test::linked_study_xml());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let channels = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels
    });
    let effect = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .effect_snapshot(&channels[4].pre[0].id)
            .unwrap()
    });
    work(&timeline, &mut view);
    for (edit, expected) in [
        (
            MixerEdit::SetChannelLevel {
                target: channels[0].id.clone(),
                level: -12.,
            },
            0,
        ),
        (MixerEdit::SetExtraRenderTime { beats: 0.75 }, 0),
        (MixerEdit::SetPanningEnabled { enabled: true }, 0),
        (
            MixerEdit::SetPanValue {
                target: channels[0].id.clone(),
                control: MixerPanControl::Position,
                value: 0.25,
            },
            0,
        ),
        (
            MixerEdit::SetSendAmount {
                target: channels[0].pre[0].id.clone(),
                amount: 0.25,
            },
            0,
        ),
        (
            MixerEdit::EditEffect {
                target: channels[4].pre[0].id.clone(),
                edits: vec![EffectEdit::Definition {
                    name: "Unrelated Effect".into(),
                    inputs: effect.inputs,
                    outputs: effect.outputs,
                    modern: effect.modern,
                    code: effect.code,
                    comments: effect.comments,
                }],
            },
            0,
        ),
        (MixerEdit::SetMetersEnabled { enabled: true }, 0),
        (
            MixerEdit::SetMeterProfile {
                profile: "k20-rms-peak".into(),
            },
            0,
        ),
        (
            MixerEdit::SetChannelGates {
                target: channels[4].id.clone(),
                muted: Some(true),
                solo: None,
            },
            0,
        ),
        (
            MixerEdit::SetEntryEnabled {
                target: channels[4].pre[0].id.clone(),
                enabled: false,
            },
            0,
        ),
        (
            MixerEdit::SetChannelGates {
                target: channels[0].id.clone(),
                muted: Some(true),
                solo: None,
            },
            1,
        ),
        (
            MixerEdit::RenameGroup {
                association: "grp-1".into(),
                name: "Rhythm".into(),
            },
            1,
        ),
        (MixerEdit::SetEnabled { enabled: false }, 1),
    ] {
        let label = edit.label();
        let patch = cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .mixer_patch(edit)
        });
        let before = patch.revision;
        for (index, command) in [
            Command::from(ProjectOperation::Mixer(patch)),
            Command::Undo,
            Command::Redo,
        ]
        .into_iter()
        .enumerate()
        {
            view.update(|w, cx| {
                shell.update(cx, |wb, cx| {
                    assert!(wb.apply_project_command(command, w, cx))
                })
            });
            let measured = work(&timeline, &mut view);
            eprintln!("{label}: {measured:?}");
            assert_eq!(measured.score_changes, expected, "{label}");
            assert_eq!(
                cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
                before + index as u32 + 1,
                "{label} must be an effective history transition"
            );
        }
    }
}

#[gpui::test]
fn project_sample_rate_rebuilds_frame_placement_on_edit_and_history(cx: &mut TestAppContext) {
    use crate::{project::Command, test_support::SINE};
    use blue_data::project::{ProjectOperation, ProjectPropertiesEdit};

    let xml = SINE.replace(
        "          <startTime type=\"BEATS\">\n            <csoundBeats>0</csoundBeats>\n          </startTime>",
        r#"<startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>"#,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let placement = |cx: &App| timeline.read(cx).groups[0].layers[0].objects[0].clone();
    let original = cx.read(placement);
    assert_eq!(original.start_beat, 1.);
    work(&timeline, &mut view);

    for (edit, projection_changed) in [
        (
            ProjectPropertiesEdit {
                sample_rate: Some("88200".into()),
                ..Default::default()
            },
            true,
        ),
        (
            ProjectPropertiesEdit {
                author: Some("Test author".into()),
                ..Default::default()
            },
            false,
        ),
        (
            ProjectPropertiesEdit {
                sample_rate: Some("88200.0".into()),
                ..Default::default()
            },
            false,
        ),
    ] {
        let patch = cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .project_properties_patch(edit)
        });
        let operation = ProjectOperation::ProjectProperties(patch);
        for (command, expected_beat) in [
            (Command::from(operation), 0.5),
            (Command::Undo, if projection_changed { 1. } else { 0.5 }),
            (Command::Redo, 0.5),
        ] {
            view.update(|window, cx| {
                shell.update(cx, |shell, cx| {
                    assert!(shell.apply_project_command(command, window, cx));
                });
            });
            let measured = work(&timeline, &mut view);
            assert_eq!(measured.score_changes, usize::from(projection_changed));
            let cached = cx.read(placement);
            assert_eq!(cached.key, original.key);
            assert_eq!(cached.start_beat, expected_beat);
        }
    }
}

#[gpui::test]
fn automation_curves_rebuild_only_for_changed_visible_geometry(cx: &mut TestAppContext) {
    use crate::workbench::timeline::curves::tests::automation_xml;
    use blue_data::project::{LayerEdit, MixerEdit, ProjectOperation};

    let (_dir, shell, project, mut view) = setup(cx, &automation_xml("EXPONENTIAL", "-1"));
    let (timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.timeline.clone().unwrap(), shell.player.clone())
    });
    view.run_until_parked();
    let builds = |cx: &App| timeline.read(cx).curves.builds();
    let initial = cx.read(builds);
    assert!(initial > 0);

    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let patch = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 0.75 });
        let operation = ProjectOperation::Mixer(patch);
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(operation.into(), window, cx))
        });
    });
    view.run_until_parked();
    assert_eq!(cx.read(builds), initial, "non-curve project changes");
    for seconds in [0.25, 0.5, 0.75] {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_elapsed(Some(seconds));
                cx.notify();
            })
        });
        view.run_until_parked();
        assert_eq!(cx.read(builds), initial, "stationary viewport playhead");
    }
    click(&mut view, "score-mode-single-line");
    assert_eq!(cx.read(builds), initial + 1, "mode change");
    view.update(|_, cx| {
        timeline.update(cx, |s, cx| {
            s.follow_playhead = false;
            s.scroll.set_offset(point(px(-250.), px(0.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(builds), initial + 2, "horizontal scroll");
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
        let patch = doc.layer_patch(layer, LayerEdit::SetHeight { height: 80 });
        let operation = ProjectOperation::Layer(patch);
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(operation.into(), window, cx))
        });
    });
    view.run_until_parked();
    assert_eq!(cx.read(builds), initial + 3, "row resize");
}
