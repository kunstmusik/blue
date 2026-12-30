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
                renders: 0,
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
            ..TimelineWork::default()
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
fn track_excerpt_follows_combined_global_score_edits_and_history(cx: &mut TestAppContext) {
    use crate::{project::Command, test_support::TRACK_MEDIA};
    use blue_data::project::ProjectCodeField::{GlobalScore, Tables};
    let xml = TRACK_MEDIA.replace("<fileStart>0.125</fileStart>",
        r#"<audioDuration>4</audioDuration><fileStart>0.125</fileStart>
        <audioTiming version="1" mode="original" endSeconds="1.125"/>"#)
        .replace("<duration>0.75</duration>", r#"<subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>"#);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let clip = |cx: &App| timeline.read(cx).groups[0].layers[0].clips[0].clone();
    let original = cx.read(clip);
    assert_eq!(original.duration_beats, Some(1.));
    view.update(|window, cx| {
        for (field, text) in [(GlobalScore, "t 0 120"), (Tables, "; simultaneous draft")] {
            let editor = project.read(cx).project_code_editor(field).unwrap().clone();
            editor.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    });
    work(&timeline, &mut view);
    for (cmd, length) in [
        (Command::Apply, 2.),
        (Command::Undo, 1.),
        (Command::Redo, 2.),
    ] {
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                assert!(owner.apply_project_command(cmd, window, cx))
            })
        });
        assert_eq!(work(&timeline, &mut view).score_changes, 1);
        let current = cx.read(clip);
        assert_eq!(current.key, original.key);
        assert_eq!(
            (current.start_beat, current.duration_beats),
            (Some(1.), Some(length))
        );
        let clock = cx.read(|cx| project.read(cx).transport().unwrap().clone());
        assert_eq!(clock.score_end, 1. + length);
        assert_eq!(clock.project_beat_at(1.), 1.);
        assert_eq!(
            clock.track_audio_clock().unwrap().seconds_to_beats(1.),
            length
        );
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

// Headless input to parked frame. No engine, sleep, OS display or presentation timing.
fn measure_progress(cx: &mut TestAppContext, name: &str, xml: String) {
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    let (timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.timeline.clone().unwrap(), shell.player.clone())
    });
    let (layers, objects) = cx.read(|cx| {
        let layers = timeline.read(cx).groups.iter().flat_map(|g| &g.layers);
        (
            layers.clone().count(),
            layers.map(|l| l.objects.len()).sum::<usize>(),
        )
    });
    eprintln!("{name}: {layers} layers / {objects} objects");
    if name == "dense" {
        assert_eq!((layers, objects), (40, 2000));
    }
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.set_follow_playhead(false, cx);
        })
    });
    work(&timeline, &mut view);
    let offset = cx.read(|cx| timeline.read(cx).scroll.offset());
    let mut first = None;
    let mut samples = Vec::new();
    for step in 1..=23 {
        let start = std::time::Instant::now();
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_elapsed(Some(f64::from(step) * 0.04));
                cx.notify();
            })
        });
        view.run_until_parked();
        let elapsed = start.elapsed();
        let counts = work(&timeline, &mut view);
        let x = view.debug_bounds("timeline-playhead").unwrap().left();
        assert_eq!(cx.read(|cx| timeline.read(cx).scroll.offset()), offset);
        assert_eq!(counts.player_notifications, 1);
        assert_eq!(counts.score_changes, 0);
        let origin = *first.get_or_insert(x);
        if step == 23 {
            assert!(x > origin);
        }
        if step > 3 {
            samples.push(elapsed);
            eprintln!(
                "{name} step={step} us={} x={x:?} {counts:?}",
                elapsed.as_micros()
            );
        }
    }
    samples.sort_unstable();
    eprintln!("{name} progress p50={:?} p95={:?}", samples[9], samples[18]);
}

#[gpui::test]
#[ignore = "opt-in desktop Score progress measurement"]
fn desktop_score_progress_tape_piece(cx: &mut TestAppContext) {
    measure_progress(
        cx,
        "tapePiece",
        crate::test_support::composition::tape_piece(),
    );
}

#[gpui::test]
#[ignore = "opt-in desktop Score progress measurement"]
fn desktop_score_progress_syzygyr(cx: &mut TestAppContext) {
    measure_progress(cx, "syzygyr", crate::test_support::composition::syzygyr());
}

#[gpui::test]
#[ignore = "opt-in desktop Score progress measurement"]
fn desktop_score_progress_dense(cx: &mut TestAppContext) {
    measure_progress(cx, "dense", crate::test_support::composition::dense());
}

#[gpui::test]
fn project_revision_retires_range_preview_without_a_score_change(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::{ProjectOperation, ProjectPropertiesEdit};
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let patch = |cx: &App| project.read(cx).transport().unwrap().patch.clone();
    let before = cx.read(patch);
    let from = ruler_point(&mut view, 100.);
    let to = ruler_point(&mut view, 300.);
    view.simulate_mouse_down(from, Left, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    assert!(cx.read(|cx| timeline.read(cx).gesture.is_some()));
    work(&timeline, &mut view);
    view.update(|window, cx| {
        let edit = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .project_properties_patch(ProjectPropertiesEdit {
                author: Some("Updated".into()),
                ..Default::default()
            });
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(
                Command::from(ProjectOperation::ProjectProperties(edit)),
                window,
                cx
            ));
        });
    });
    assert!(cx.read(|cx| timeline.read(cx).gesture.is_none()));
    view.simulate_mouse_up(to, Left, Modifiers::default());
    assert_eq!(work(&timeline, &mut view).score_changes, 0);
    let after = cx.read(patch);
    assert_eq!(after.range, before.range);
    assert_eq!(after.revision, before.revision + 1);
}

#[gpui::test]
fn playhead_tracks_the_visible_score_host(cx: &mut TestAppContext) {
    use crate::workbench::PanelKey;
    let (_dir, shell, _, mut main) = setup(cx, TARGETS);
    let (id, player) = cx.read(|cx| {
        let wb = shell.read(cx);
        (
            wb.pane_for(PanelKey::Score, cx).unwrap().entity_id().into(),
            wb.player.clone(),
        )
    });
    let progress = |view: &mut VisualTestContext, elapsed| {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_elapsed(elapsed);
                cx.notify();
            })
        });
        view.run_until_parked();
    };
    progress(&mut main, Some(0.25));
    assert!(main.debug_bounds("timeline-playhead").is_some());
    main.dispatch_action(crate::ShowGenerated);
    main.run_until_parked();
    assert!(main.debug_bounds("timeline-playhead").is_none());
    main.dispatch_action(crate::ShowScore);
    main.run_until_parked();
    main.update(|w, cx| shell.update(cx, |wb, cx| wb.float_panels(id, false, w, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    progress(&mut child, Some(0.5));
    assert!(main.debug_bounds("timeline-playhead").is_none());
    let start = child.debug_bounds(FIRST).unwrap().left();
    for mark in ["timeline-playhead", "timeline-primary-playhead"] {
        assert_eq!(child.debug_bounds(mark).unwrap().left(), start + px(50.));
    }
    progress(&mut child, None);
    assert!(child.debug_bounds("timeline-playhead").is_none());
    assert!(child.debug_bounds("timeline-primary-playhead").is_none());
}

#[gpui::test]
fn nested_progress_waits_for_return_to_root(cx: &mut TestAppContext) {
    let (_dir, shell, _, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let player = cx.read(|cx| timeline.read(cx).player.clone());
    let start = view.debug_bounds(FIRST).unwrap().left();
    open_group(&mut view, SECOND);
    work(&timeline, &mut view);
    for seconds in [0.25, 0.5] {
        view.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.set_test_elapsed(Some(seconds));
                cx.notify();
            });
        });
        let counts = work(&timeline, &mut view);
        assert_eq!(counts.player_notifications, 1);
        assert_eq!(counts.renders, 0);
        assert_eq!(counts.score_changes, 0);
        assert!(view.debug_bounds("timeline-playhead").is_none());
        assert!(view.debug_bounds("timeline-primary-playhead").is_none());
    }
    click(&mut view, "timeline-back");
    for mark in ["timeline-playhead", "timeline-primary-playhead"] {
        assert_eq!(view.debug_bounds(mark).unwrap().left(), start + px(50.));
    }
}

#[gpui::test]
fn playhead_stays_inside_short_score_pane(cx: &mut TestAppContext) {
    let (_dir, shell, _, mut view) = setup(cx, TARGETS);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    click(&mut view, "timeline-tempo-expand");
    for _ in 0..5 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.simulate_resize(size(px(1400.), px(520.)));
    view.run_until_parked();
    view.update(|_, cx| {
        player.update(cx, |p, cx| {
            p.set_test_elapsed(Some(0.25));
            cx.notify();
        });
    });
    view.run_until_parked();
    let pane = view.debug_bounds("score-split-divider").unwrap();
    let ruler = view.debug_bounds("timeline-ruler").unwrap();
    assert!(ruler.top() >= pane.bottom(), "{ruler:?} {pane:?}");
    assert!(view.debug_bounds("timeline-primary-playhead").is_none());
    assert!(view.debug_bounds("timeline-playhead").is_none());
    view.simulate_resize(size(px(1400.), px(1200.)));
    view.run_until_parked();
    let ruler = view.debug_bounds("timeline-ruler").unwrap();
    let head = view.debug_bounds("timeline-primary-playhead").unwrap();
    assert_eq!(head.top(), ruler.top());
    assert_eq!(
        head.left(),
        view.debug_bounds("timeline-playhead").unwrap().left()
    );
}

#[gpui::test]
fn dense_range_history_builds_only_nearby_controls_and_reveals_editable_bars(
    cx: &mut TestAppContext,
) {
    use crate::workbench::{Command, ProjectOperation};

    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::composition::dense());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let first = view.debug_bounds(FIRST).unwrap();
    let scroll = cx.read(|cx| timeline.read(cx).scroll.clone());
    let mut patch = cx.read(|cx| project.read(cx).transport().unwrap().patch.clone());
    patch.range.start = 0.25;
    let middle = "timeline-block-0-0-24";
    work(&timeline, &mut view);
    for command in [
        Command::from(ProjectOperation::Transport(patch)),
        Command::Undo,
        Command::Redo,
    ] {
        view.update(|window, cx| {
            assert!(project.update(cx, |p, cx| p.command(command, |_| {}, window, cx)));
        });
        let actual = work(&timeline, &mut view);
        assert_eq!(actual.score_changes, 0);
        // Each of the 40 rows covers 50 bars. Allow two viewports plus
        // partially intersecting neighbors in every rendered frame.
        let per_row = (2. * (scroll.bounds().size.width / first.size.width)).ceil() as usize + 2;
        assert!(per_row < 50);
        assert!(actual.object_controls.get() > 0);
        assert!(
            actual.object_controls.get() <= 40 * per_row * actual.renders,
            "{actual:?}"
        );
        assert_eq!(view.debug_bounds(FIRST).unwrap(), first);
        assert!(view.debug_bounds(middle).is_none());
    }

    // Scroll from the ruler. A partial bar must still receive pointer input.
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.header_scroll
                .set_offset(point(first.size.width * -24.75, px(0.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds(FIRST).is_none());
    let partial = view.debug_bounds(middle).unwrap();
    assert!(partial.left() < scroll.bounds().left() && partial.right() > scroll.bounds().left());
    let from = point(
        partial.right() - first.size.width * 0.125,
        partial.center().y,
    );
    let to = from + point(first.size.width, px(0.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    let start = |cx: &App| timeline.read(cx).groups[0].layers[0].objects[24].start_beat;
    assert_eq!(cx.read(start), 50.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(start), 48.);
    assert_eq!(view.debug_bounds(middle).unwrap(), partial);
}

#[gpui::test]
fn offscreen_bars_remain_in_the_marquee_snapshot(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<startTime type=\"BEATS\"><csoundBeats>2</csoundBeats>",
        "<startTime type=\"BEATS\"><csoundBeats>50</csoundBeats>",
        1,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let first = view.debug_bounds(FIRST).unwrap();
    assert!(view.debug_bounds(SECOND).is_none());
    let from = point(first.right() + px(20.), first.top() + px(2.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.scroll.set_offset(point(first.size.width * -24., px(0.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    let to = view.debug_bounds(SECOND).unwrap().center();
    view.simulate_mouse_move(to, Left, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        let selected = project.read(cx).score_selection();
        let object = &timeline.read(cx).groups[0].layers[0].objects[1];
        assert_eq!(
            selected,
            [super::super::selection::object_selection_target(object)]
        );
    });
    // Even when both scroll handles clamp together during prepaint, the
    // previously omitted controls must return at the settled offset.
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.scroll.set_offset(point(px(10_000.), px(0.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert_eq!(view.debug_bounds(FIRST).unwrap(), first);
    assert!(view.debug_bounds(SECOND).is_none());
}

#[gpui::test]
fn resize_and_zoom_restore_edge_controls_and_keep_copy_focus(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<startTime type=\"BEATS\"><csoundBeats>2</csoundBeats>",
        "<startTime type=\"BEATS\"><csoundBeats>16</csoundBeats>",
        1,
    );
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let scroll = cx.read(|cx| timeline.read(cx).scroll.clone());
    view.simulate_resize(size(px(900.), px(920.)));
    view.run_until_parked();
    assert!(view.debug_bounds(SECOND).is_none());
    let width = view.debug_bounds(FIRST).unwrap().size.width;
    let wider = px(900.) + width * 8.5 - scroll.bounds().size.width;
    view.simulate_resize(size(wider, px(920.)));
    view.run_until_parked();
    let edge = view.debug_bounds(SECOND).unwrap();
    assert!(edge.left() < scroll.bounds().right() && edge.right() > scroll.bounds().right());
    zoom_score(&mut view, true);
    assert!(view.debug_bounds(SECOND).is_none());
    zoom_score(&mut view, false);
    assert_eq!(view.debug_bounds(SECOND).unwrap(), edge);

    view.update(|window, cx| {
        timeline.update(cx, |t, cx| {
            let key = t.groups[0].layers[0].objects[1].key.to_opaque_id();
            t.focus_track_copy(key, window, cx);
        })
    });
    view.simulate_resize(size(px(900.), px(920.)));
    view.run_until_parked();
    assert!(view.debug_bounds(SECOND).unwrap().left() > scroll.bounds().right());
    view.update(|window, cx| assert!(timeline.read(cx).track_copy_focus.is_focused(window)));
}

// Each sample starts with the previous edits retained. Measure input through
// the parked headless frame only. Read model and projection outside timers.
#[gpui::test]
#[ignore = "opt-in dense Score pan, selection, drag and history measurement"]
fn desktop_dense_score_gestures(cx: &mut TestAppContext) {
    fn measure(view: &mut VisualTestContext, input: impl FnOnce(&mut VisualTestContext)) -> u128 {
        let now = std::time::Instant::now();
        input(view);
        view.run_until_parked();
        now.elapsed().as_micros()
    }

    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::composition::dense());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let bar = view.debug_bounds(SECOND).unwrap();
    let from = bar.center();
    let to = from - point(bar.size.width * 0.5, px(0.));
    let ruler = point(
        bar.left(),
        view.debug_bounds("timeline-ruler").unwrap().center().y,
    );
    let mods = Modifiers::default();
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let initial = cx.read(revision);
    for step in 1..=23 {
        let index = step + 1;
        let original = (index * 2) as f64;
        let start = |cx: &App| timeline.read(cx).groups[0].layers[0].objects[index].start_beat;
        let pan = measure(&mut view, |view| {
            view.simulate_event(gpui::ScrollEvent {
                position: ruler,
                delta: gpui::ScrollDelta::Pixels(point(-bar.size.width, px(0.))),
                ..Default::default()
            });
        });
        cx.read(|cx| {
            let t = timeline.read(cx);
            assert_eq!(t.scroll.offset().x, -bar.size.width * step as f32);
            assert_eq!(t.scroll.offset().x, t.header_scroll.offset().x);
            assert_eq!(start(cx), original);
        });
        view.simulate_mouse_move(from, None, mods);
        view.run_until_parked();
        let select = measure(&mut view, |view| view.simulate_click(from, mods));
        cx.read(|cx| {
            let object = &timeline.read(cx).groups[0].layers[0].objects[index];
            assert_eq!(
                project.read(cx).score_selection(),
                [super::super::selection::object_selection_target(object)]
            );
            assert_eq!(revision(cx), initial + (step as u32 - 1) * 3);
        });
        let drag = measure(&mut view, |view| {
            view.simulate_mouse_down(from, Left, mods);
            view.simulate_mouse_move(to, Left, mods);
            view.simulate_mouse_up(to, Left, mods);
        });
        assert_eq!(cx.read(start), original - 1.);
        let undo = measure(&mut view, |view| view.dispatch_action(crate::UndoProject));
        assert_eq!(cx.read(start), original);
        let redo = measure(&mut view, |view| view.dispatch_action(crate::RedoProject));
        assert_eq!(cx.read(start), original - 1.);
        assert_eq!(cx.read(revision), initial + step as u32 * 3);
        // Retain the three warmups (1–3) separately from measured steps 4–23.
        eprintln!(
            "dense-score step={step} pan_us={pan} select_us={select} drag_us={drag} undo_us={undo} redo_us={redo}"
        );
    }
    cx.read(|cx| {
        let rows = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline();
        assert_eq!(rows[0].layers.len(), 40);
        for (row, layer) in rows[0].layers.iter().enumerate() {
            assert_eq!(layer.objects.len(), 50);
            for (index, object) in layer.objects.iter().enumerate() {
                let moved = row == 0 && (2..=24).contains(&index);
                assert_eq!(object.start_beat, (index * 2 - usize::from(moved)) as f64);
            }
        }
    });
}
