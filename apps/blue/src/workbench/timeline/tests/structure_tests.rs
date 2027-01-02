use super::*;
use gpui::{MouseButton::Right, Pixels, Point};

fn right_click(view: &mut VisualTestContext, point: Point<Pixels>) {
    let mods = Modifiers::default();
    view.simulate_mouse_move(point, None, mods);
    view.simulate_mouse_down(point, Right, mods);
    view.simulate_mouse_up(point, Right, mods);
    view.run_until_parked();
}

fn settle_typing(view: &mut VisualTestContext) {
    view.executor()
        .advance_clock(std::time::Duration::from_millis(550));
    view.run_until_parked();
}

fn choose(view: &mut VisualTestContext, keys: &str) {
    view.simulate_keystrokes(keys);
    view.run_until_parked();
}

#[gpui::test]
fn create_first_phrase_at_a_snapped_pointer_and_restore_its_key(cx: &mut TestAppContext) {
    let layer = TARGETS.find("<soundLayer ").unwrap();
    let end = TARGETS.rfind("</soundLayer>").unwrap() + "</soundLayer>".len();
    let xml = format!(
        "{}<soundLayer name=\"Empty\" />{}",
        &TARGETS[..layer],
        &TARGETS[end..]
    )
    .replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>",
        1,
    );
    let (dir, _, p, mut view) = setup(cx, &xml);
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    let clicked = point(lane.left() + px(151.), lane.center().y);
    right_click(&mut view, clicked);
    choose(&mut view, "down enter enter");

    let state = |cx: &App| {
        let project = p.read(cx);
        let history = project.history().unwrap();
        (
            history.document().keyed_score_timeline()[0].layers[0]
                .objects
                .clone(),
            project.selected_score().map(str::to_owned),
            history.dirty(),
        )
    };
    let (created, selection, dirty) = cx.read(state);
    assert!(dirty);
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].name, "GenericScore");
    assert_eq!((created[0].start_beat, created[0].duration_beats), (1., 4.));
    assert_eq!(selection, created[0].target);
    assert!(view.debug_bounds(FIRST).is_some());

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), (vec![], None, false));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), (created, selection, true));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let groups = reopened.history().unwrap().document().score_timeline();
    assert_eq!(groups[0].layers[0].objects[0].start_beat, 1.);
    assert_eq!(groups[0].layers[0].objects[0].name, "GenericScore");
}

const EMPTY: &str = include_str!("../../../../../../rust/fixtures/project-udos.blue");

fn insert(view: &mut VisualTestContext, keys: &str) {
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    right_click(view, point(lane.left() + px(104.), lane.center().y));
    choose(view, keys);
}

#[gpui::test]
fn score_menu_opens_new_piano_and_pattern_editors_by_key(cx: &mut TestAppContext) {
    for (keys, name) in [
        ("down enter down enter", "PatternObject"),
        ("down enter down down enter", "PianoRoll"),
    ] {
        let (dir, _, project, mut view) = setup(cx, EMPTY);
        insert(&mut view, keys);
        let object = |cx: &App| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .keyed_score_timeline()[0]
                .layers[0]
                .objects
                .first()
                .cloned()
        };
        let created = cx.read(object).unwrap();
        assert_eq!(created.name, name);
        assert_eq!(created.duration_beats, 4.);
        cx.read(|cx| {
            let editor = project.read(cx);
            assert_eq!(editor.inspected_object(), Some(&created.key));
            assert_eq!(editor.inspected_piano_roll().is_some(), name == "PianoRoll");
            assert_eq!(
                editor.inspected_pattern().is_some(),
                name == "PatternObject"
            );
        });
        let center = view.debug_bounds(FIRST).unwrap().center();
        right_click(&mut view, center);
        choose(&mut view, "down enter");
        assert!(cx.read(object).is_none());
        assert!(cx.read(|cx| project.read(cx).inspected_object().is_none()));
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(object).unwrap(), created);
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert!(cx.read(object).is_none());
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        view.dispatch_action(crate::SaveProject);
        view.run_until_parked();
        let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
        assert_eq!(
            saved.history().unwrap().document().score_timeline()[0].layers[0].objects[0].name,
            name
        );
    }
}

#[gpui::test]
fn remove_menu_highlights_only_the_clicked_placement_and_restores_inspection(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup(cx, EMPTY);
    let piano = "down enter down down enter";
    insert(&mut view, piano);
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    let end = view.debug_bounds(FIRST).unwrap().right();
    right_click(&mut view, point(end + px(40.), lane.center().y));
    choose(&mut view, piano);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let colors = |cx: &App| {
        let t = timeline.read(cx);
        let objects = &t.groups[0].layers[0].objects;
        assert_eq!(objects.len(), 2);
        assert_eq!(project.read(cx).inspected_object(), Some(&objects[1].key));
        let highlighted = t
            .structure_popup
            .as_ref()
            .into_iter()
            .flat_map(|m| m.targets.iter().map(String::as_str))
            .collect();
        [0, 1].map(|i| t.highlight_block(&objects[i], &highlighted, cx))
    };
    assert_eq!(cx.read(colors), [false, true]);
    let first = view.debug_bounds(FIRST).unwrap().center();
    right_click(&mut view, first);
    assert_eq!(cx.read(colors), [true, false]);
    choose(&mut view, "escape");
    assert_eq!(cx.read(colors), [false, true]);
}

#[gpui::test]
fn score_menu_creates_a_child_inside_a_new_polyobject(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, EMPTY);
    insert(&mut view, "down enter down down down enter");
    let root = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .objects[0]
            .clone()
    };
    let before = cx.read(root);
    assert_eq!(before.name, "PolyObject");
    open_group(&mut view, FIRST);
    assert!(view.debug_bounds("timeline-back").is_some());
    insert(&mut view, "down enter down down enter");
    let nested = cx.read(root);
    let child = &nested.layers[0].objects[0];
    assert_eq!(child.name, "PianoRoll");
    assert_eq!(
        cx.read(|cx| project.read(cx).inspected_object().cloned()),
        Some(child.key.clone())
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(root), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(root), nested);
    click(&mut view, "timeline-back");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let groups = saved.history().unwrap().document().keyed_score_timeline();
    assert_eq!(
        groups[0].layers[0].objects[0].layers[0].objects[0].name,
        "PianoRoll"
    );
}

#[gpui::test]
fn object_menu_duplicates_and_deletes_the_clicked_phrase_by_key(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup(cx, TARGETS);
    let targets = |cx: &App| p.read(cx).history().unwrap().document().score_targets();
    let original = cx.read(targets);

    // Open the nested view but leave the original (same-named) phrase selected.
    // The menu must apply to the clicked placement using its own key.
    open_group(&mut view, SECOND);
    let inner = view.debug_bounds(FIRST).unwrap().center();
    right_click(&mut view, inner);
    choose(&mut view, "down enter");
    let copied = cx.read(targets);
    assert_eq!(copied.len(), original.len() + 1);
    assert_eq!(&copied[..2], &original);
    assert_eq!(copied[2].text, original[1].text);
    assert_ne!(copied[2].id, original[1].id);
    cx.read(|cx| assert_eq!(p.read(cx).selected_score(), Some(copied[2].id.as_str())));

    let copy = view.debug_bounds(SECOND).unwrap().center();
    right_click(&mut view, copy);
    choose(&mut view, "down down enter");
    assert_eq!(cx.read(targets), original);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(targets), copied);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(targets), original);
}

#[gpui::test]
fn score_menus_cancel_previews_and_preserve_pending_text(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, MouseDownEvent};
    let (_dir, _, p, mut view) = setup(cx, TARGETS);
    let revision = |cx: &App| p.read(cx).history().unwrap().document().revision();
    let original = cx.read(revision);
    let block = view.debug_bounds(FIRST).unwrap();
    let from = block.center();
    let to = point(from.x + px(100.), from.y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    let preview = view.debug_bounds(FIRST).unwrap();
    assert_ne!(preview, block);
    // Press right without simulating a preceding move that releases left.
    view.simulate_event(MouseDownEvent {
        button: Right,
        position: preview.center(),
        modifiers: mods,
        click_count: 1,
        first_mouse: false,
    });
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    choose(&mut view, "down enter");
    assert_eq!(view.debug_bounds(FIRST).unwrap(), block);
    assert_eq!(cx.read(revision), original);

    edit(&mut view, &p, "i1 0 2 660 0.2");
    right_click(&mut view, from);
    choose(&mut view, "down down enter");
    assert_eq!(cx.read(revision), original);
    assert!(cx.read(|cx| p.read(cx).pending(cx)));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn undo_invalidates_an_open_structure_menu(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let history = p.read(cx).history().unwrap();
        (
            history.document().revision(),
            history.document().score_targets(),
        )
    };
    let initial = cx.read(state);
    edit(&mut view, &p, "i1 0 2 660 0.2");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    let applied = cx.read(state);
    assert!(applied.0 > initial.0);
    assert_ne!(applied.1, initial.1);

    let from = view.debug_bounds(FIRST).unwrap().center();
    right_click(&mut view, from);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(state);
    assert!(undone.0 > applied.0);
    assert_eq!(undone.1, initial.1);
    choose(&mut view, "down down enter");
    assert_eq!(cx.read(state), undone);
}

#[gpui::test]
fn context_menu_pauses_playhead_follow_until_dismissal(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let (player, scroll, seconds) = cx.read(|cx| {
        let t = timeline.read(cx);
        (
            t.player.clone(),
            t.scroll.clone(),
            p.read(cx).transport().unwrap().seconds_at(24.),
        )
    });
    let block = view.debug_bounds(FIRST).unwrap();
    right_click(&mut view, block.center());
    assert!(cx.read(|cx| timeline.read(cx).structure_popup.is_some()));
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(seconds));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert_eq!(scroll.offset().x, px(0.));
    assert_eq!(view.debug_bounds(FIRST).unwrap(), block);
    choose(&mut view, "escape");
    assert!(cx.read(|cx| timeline.read(cx).structure_popup.is_none()));
    assert!(scroll.offset().x < px(0.));
}

#[gpui::test]
fn scrolling_away_from_a_menu_revokes_it_even_after_scrolling_back(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let block = view.debug_bounds(FIRST).unwrap();
    let focus = cx.read(|cx| timeline.read(cx).surface_focus());
    for submenu in [false, true] {
        view.update(|window, cx| window.focus(&focus, cx));
        let position = if submenu {
            let second = view.debug_bounds(SECOND).unwrap();
            point(second.right() + px(12.), second.center().y)
        } else {
            block.center()
        };
        right_click(&mut view, position);
        cx.read(|cx| {
            let menu = timeline.read(cx).structure_popup.as_ref().unwrap();
            assert_eq!(menu.previous_focus(), Some(&focus));
        });
        let root = view.update(|window, cx| window.focused(cx).unwrap());
        assert_ne!(root, focus);
        if submenu {
            choose(&mut view, "down right");
            view.update(|window, cx| {
                assert!(timeline.read(cx).structure_popup.is_some());
                let active = window.focused(cx).unwrap();
                assert_ne!(active, root);
                assert_ne!(active, focus);
            });
        }
        for offset in [-3600., 0.] {
            view.update(|_, cx| {
                timeline.update(cx, |t, cx| {
                    t.scroll.set_offset(point(px(offset), px(0.)));
                    cx.notify();
                })
            });
            view.run_until_parked();
            assert!(cx.read(|cx| timeline.read(cx).structure_popup.is_none()));
            view.update(|window, _| assert!(focus.is_focused(window)));
            assert_eq!(view.debug_bounds(FIRST).is_some(), offset == 0.);
        }
        choose(&mut view, "down enter");
        assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    }
}

#[gpui::test]
fn freeze_menu_rejects_partial_selections_and_preserves_both_on_missing_grant(
    cx: &mut TestAppContext,
) {
    for eligible in [false, true] {
        let start = TARGETS
            .find("<soundObject type=\"blue.soundObject.GenericScore\">")
            .unwrap();
        let end = TARGETS[start..].find("</soundObject>").unwrap() + start + "</soundObject>".len();
        let pair = format!(
            "{}{}{}",
            &TARGETS[..end],
            TARGETS[start..end].replace("<csoundBeats>0", "<csoundBeats>2"),
            &TARGETS[TARGETS.find("</soundLayer>\n    </soundObject>").unwrap()..]
        );
        let (_dir, _shell, project, mut view) = setup(cx, if eligible { &pair } else { TARGETS });
        click(&mut view, FIRST);
        let second = view.debug_bounds(SECOND).unwrap().center();
        view.simulate_click(second, SHIFT);
        view.run_until_parked();
        let selection = cx.read(|cx| project.read(cx).score_selection().to_vec());
        assert_eq!(selection.len(), 2);
        let from = view.debug_bounds(FIRST).unwrap().center();
        right_click(&mut view, from);
        assert_eq!(view.debug_bounds("score-freeze").is_some(), eligible);
        if eligible {
            click(&mut view, "score-freeze");
            view.run_until_parked();
            assert!(cx.pending_prompt().unwrap().1.contains("--audio-root"));
            cx.simulate_prompt_answer("OK");
        }
        cx.read(|cx| {
            assert_eq!(project.read(cx).score_selection(), selection);
            assert!(!project.read(cx).history().unwrap().dirty());
        });
    }
}

#[gpui::test]
fn undo_freeze_restores_pattern_inspection(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, EMPTY);
    insert(&mut view, "down enter down enter");
    let key = cx.read(|cx| project.read(cx).inspected_object().unwrap().clone());
    view.update(|window, cx| {
        let op = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .freeze_operation(key.to_opaque_id(), "freeze0.wav".into(), 2, 2.)
            .unwrap();
        shell.update(cx, |shell, cx| {
            assert!(shell.run_project_command(
                crate::workbench::Command::Operation(Box::new(op), "Freeze SoundObject"),
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).inspected_pattern().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).inspected_object(), Some(&key));
        assert!(project.read(cx).inspected_pattern().is_some());
    });
}

#[gpui::test]
fn freeze_from_project_window_requires_an_explicit_audio_root(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx, crate::test_support::SINE);
    let from = view.debug_bounds(FIRST).unwrap().center();
    right_click(&mut view, from);
    click(&mut view, "score-freeze");
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("--audio-root"));
    cx.simulate_prompt_answer("OK");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn clicking_duplicate_in_the_popup_updates_preview_and_leaves_playback(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let source = cx.read(|cx| p.read(cx).csd().unwrap().to_owned());
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(1.));
            cx.notify();
        })
    });
    view.run_until_parked();
    let from = view.debug_bounds(FIRST).unwrap().center();
    right_click(&mut view, from);
    let choice = from + point(px(43.), px(17.));
    view.simulate_mouse_move(choice, None, Modifiers::default());
    view.simulate_click(choice, Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| {
        let project = p.read(cx);
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Duplicate GenericScore")
        );
        assert_ne!(project.csd().unwrap(), source);
        assert_eq!(player.read(cx).elapsed(), Some(1.));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(p.read(cx).csd().unwrap(), source));
}

#[gpui::test]
fn fit_audio_clip_to_beats_cancels_and_commits_by_key(cx: &mut TestAppContext) {
    use crate::test_support::TRACK_MEDIA;
    use blue_data::project::AudioClipSpeedMode;

    const BEATS: &str = "audio-fit-beats";
    let xml = TRACK_MEDIA.replacen(
        "<duration>0.75</duration>",
        concat!(
            "<subjectiveDuration type=\"SECONDS\"><totalSeconds>0.75</totalSeconds></subjectiveDuration>",
            "<audioTiming version=\"1\" mode=\"original\" endSeconds=\"0.875\"/>"
        ),
        1,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let clip = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .clips[0]
            .clone()
    };
    let original = cx.read(clip);
    assert_eq!(original.media.speed_mode, AudioClipSpeedMode::Original);
    assert_eq!(original.media.source_end_seconds, Some(0.875));
    let open_fit = |view: &mut VisualTestContext| {
        let center = view.debug_bounds("timeline-clip-0-0-0").unwrap().center();
        right_click(view, center);
        click(view, "score-fit-to-beats");
        assert!(view.debug_bounds(BEATS).is_some());
    };

    open_fit(&mut view);
    replace_field(&mut view, BEATS, "2");
    click(&mut view, "audio-fit-cancel");
    assert!(view.debug_bounds(BEATS).is_none());
    assert_eq!(cx.read(clip), original);
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), None);
        assert!(!history.dirty());
    });

    open_fit(&mut view);
    replace_field(&mut view, BEATS, "2");
    choose(&mut view, "enter");
    assert!(view.debug_bounds(BEATS).is_none());
    let fitted = cx.read(clip);
    assert_eq!(fitted.key, original.key);
    assert_eq!(fitted.start_beat, original.start_beat);
    assert_eq!(fitted.duration_beats, Some(2.));
    assert_eq!(fitted.media.speed_mode, AudioClipSpeedMode::Sync);
    assert_eq!(fitted.media.source_start_seconds, 0.125);
    assert_eq!(fitted.media.source_end_seconds, Some(0.875));
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Fit Audio Clip to Beats"));
        assert!(history.dirty());
    });

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clip), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clip), fitted);

    // An undo dispatched from another frame invalidates the open draft.
    open_fit(&mut view);
    replace_field(&mut view, BEATS, "3");
    assert!(view.update(|window, cx| shell.update(cx, |shell, cx| {
        shell.apply_project_command(crate::project::Command::Undo, window, cx)
    })));
    view.run_until_parked();
    if view.debug_bounds(BEATS).is_some() {
        choose(&mut view, "enter");
    }
    assert!(view.debug_bounds(BEATS).is_none());
    assert_eq!(cx.read(clip), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clip), fitted);
}

#[gpui::test]
fn relink_missing_recording_refreshes_peaks_and_preserves_history(cx: &mut TestAppContext) {
    use crate::{
        project::WaveformPreview,
        test_support::{self, TRACK_MEDIA},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repair.blue");
    std::fs::write(
        &path,
        TRACK_MEDIA.replace(
            "<projectProperties>",
            "<projectProperties><copyToMediaFileOnImport>false</copyToMediaFileOnImport>",
        ),
    )
    .unwrap();
    let audio = dir.path().join("new.wav");
    test_support::write_track_wave(&audio, 3000, -2000);
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            dir.path().as_os_str().to_owned(),
            path.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    test_support::init(cx);
    let (shell, mut view) = test_support::open(cx, input);
    if view.debug_bounds("missing-audio-close").is_some() {
        click(&mut view, "missing-audio-close");
    }
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone()
    });
    let pick = |view: &mut VisualTestContext| {
        let from = view.debug_bounds("timeline-clip-0-0-0").unwrap().center();
        right_click(view, from);
        click(view, "score-relink-audio");
    };
    assert!(cx.read(|cx| matches!(
        project.read(cx).waveform("source.wav"),
        Some(WaveformPreview::Missing)
    )));
    pick(&mut view);
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    pick(&mut view);
    cx.simulate_path_prompt_response(|_| Some(vec![audio.clone()]));
    view.run_until_parked();
    let linked = |cx: &App| {
        matches!(
            project.read(cx).waveform("new.wav"),
            Some(WaveformPreview::Ready(_))
        )
    };
    assert!(cx.read(linked));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert!(cx.read(|cx| matches!(
        project.read(cx).waveform("source.wav"),
        Some(WaveformPreview::Missing)
    )));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(linked));
}

#[gpui::test]
fn first_recording_waits_for_startup_then_links_in_an_external_folder(cx: &mut TestAppContext) {
    use crate::test_support;
    let mut xml = test_support::TRACK_MEDIA.replace(
        "<projectProperties>",
        "<projectProperties><copyToMediaFileOnImport>false</copyToMediaFileOnImport>",
    );
    let start = xml.find("<audioClip>").unwrap();
    let end = xml.find("</audioClip>").unwrap() + "</audioClip>".len();
    xml.replace_range(start..end, "");
    let (dir, shell, project, mut view) = setup(cx, &xml);
    let external = test_support::project_dir();
    let root = external.path().canonicalize().unwrap();
    let source = external.path().join("take.wav");
    test_support::write_track_wave(&source, 3000, -2000);
    let add = |view: &mut VisualTestContext| {
        let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
        right_click(view, point(lane.left() + px(20.), lane.center().y));
        click(view, "score-add-audio-clip");
    };

    // Simulate the interval before recovery has decided whether to prompt.
    cx.update(|cx| shell.update(cx, |owner, _| owner.audio_open_pending = true));
    add(&mut view);
    assert!(!view.has_pending_prompt());
    assert!(!cx.did_prompt_for_paths());
    cx.read(|cx| {
        assert!(!shell.read(cx).picking);
        assert!(project.read(cx).track_audio_root().is_none());
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    cx.update(|cx| shell.update(cx, |owner, _| owner.audio_open_pending = false));
    add(&mut view);
    assert!(
        view.pending_prompt()
            .unwrap()
            .1
            .contains("folder containing the recording")
    );
    view.simulate_prompt_answer("Choose Folder…");
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![external.path().to_owned()]));
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![source.clone()]));
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(editor.track_audio_root(), Some(root.as_path()));
        let score = editor.history().unwrap().document().keyed_score_timeline();
        let [clip] = score[0].layers[0].clips.as_slice() else {
            panic!("expected one linked clip");
        };
        assert_eq!(
            std::path::Path::new(&clip.media.path)
                .canonicalize()
                .unwrap(),
            source.canonicalize().unwrap()
        );
        assert!(!shell.read(cx).picking);
    });
    assert!(!dir.path().join("media").exists());
}

#[gpui::test]
fn audio_clip_create_reobserves_missing_source_and_rebases_saved_text(cx: &mut TestAppContext) {
    use crate::{
        project::WaveformPreview,
        test_support::{self, TRACK_MEDIA},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("author.blue");
    let audio = dir.path().join("source.wav");
    std::fs::write(
        &path,
        TRACK_MEDIA.replace(
            "<projectProperties>",
            "<projectProperties><copyToMediaFileOnImport>false</copyToMediaFileOnImport>",
        ),
    )
    .unwrap();
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            dir.path().as_os_str().to_owned(),
            path.clone().into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    test_support::init(cx);
    let (shell, mut view) = test_support::open(cx, input);
    let (project, timeline) = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        (project.clone(), shell.read(cx).timeline.clone().unwrap())
    });
    assert!(cx.read(|cx| matches!(
        project.read(cx).waveform("source.wav"),
        Some(WaveformPreview::Missing)
    )));
    // A missing source opens a modal on load. A click where the clip is
    // drawn can hit the dialog or its backdrop depending on menu height.
    click(&mut view, "missing-audio-close");
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    let from = view.debug_bounds("timeline-clip-0-0-0").unwrap().center();
    test_support::write_track_wave(&audio, 3000, -2000);
    right_click(&mut view, from + point(px(200.), px(0.)));
    click(&mut view, "score-add-audio-clip");
    cx.simulate_path_prompt_response(|_| Some(vec![audio.clone()]));
    view.run_until_parked();
    let clips = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .clips
            .clone()
    };
    let created = cx.read(clips);
    assert_eq!(created.len(), 2);
    assert!(cx.read(|cx| matches!(
        project.read(cx).waveform("source.wav"),
        Some(WaveformPreview::Ready(_))
    )));
    let target = created[1].key.to_opaque_id();
    assert!(cx.read(|cx| timeline.read(cx).is_track_copy_target(&target, cx)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clips).len(), 1);
    view.update(|window, cx| shell.update(cx, |shell, cx| shell.show_output(window, cx)));
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).score_panel_visible(cx)));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clips), created);
    assert!(cx.read(|cx| shell.read(cx).score_panel_visible(cx)));
    assert!(cx.read(|cx| timeline.read(cx).is_track_copy_target(&target, cx)));
    view.dispatch_action(crate::ShowProjectProperties);
    view.run_until_parked();
    replace_field(&mut view, "project-properties-title", "Audio edits");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("<title>Audio edits</title>")
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn score_copy_on_import_keeps_relative_collisions_available_through_reopen_and_history(
    cx: &mut TestAppContext,
) {
    use crate::{Input, test_support};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("study.blue");
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let first_file = first.path().join("sample.wav");
    let second_file = second.path().join("sample.wav");
    test_support::write_track_wave(&root.join("source.wav"), 100, 200);
    test_support::write_track_wave(&first_file, 1000, 2000);
    test_support::write_track_wave(&second_file, 3000, 4000);
    std::fs::write(
        &path,
        test_support::TRACK_MEDIA.replace(
            "<projectProperties>",
            "<projectProperties><mediaFolder>Project Media</mediaFolder><copyToMediaFileOnImport>true</copyToMediaFileOnImport>",
        ),
    ).unwrap();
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
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        project.clone()
    });
    let original = view.debug_bounds("timeline-clip-0-0-0").unwrap().center();
    let imported = |editor: &ProjectEditor| {
        editor.history().unwrap().document().keyed_score_timeline()[0].layers[0].clips[1].clone()
    };
    let media = root.join("Project Media");
    right_click(&mut view, original + point(px(200.), px(0.)));
    click(&mut view, "score-add-audio-clip");
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(!media.exists());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    right_click(&mut view, original + point(px(200.), px(0.)));
    click(&mut view, "score-add-audio-clip");
    cx.simulate_path_prompt_response(|_| Some(vec![first_file.clone()]));
    view.run_until_parked();
    let created = cx.read(|cx| imported(project.read(cx)));
    assert_eq!(created.media.path, "Project Media/sample.wav");

    let from = view.debug_bounds("timeline-clip-0-0-1").unwrap().center();
    right_click(&mut view, from);
    click(&mut view, "score-relink-audio");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![second_file.clone()]));
    view.run_until_parked();
    assert_eq!(std::fs::read_dir(&media).unwrap().count(), 1);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| imported(project.read(cx))), created);

    right_click(&mut view, from);
    click(&mut view, "score-relink-audio");
    cx.simulate_path_prompt_response(|_| Some(vec![second_file.clone()]));
    view.run_until_parked();
    let relinked = cx.read(|cx| imported(project.read(cx)));
    assert_eq!(relinked.key, created.key);
    assert_eq!(relinked.media.path, "Project Media/sample-001.wav");
    assert_eq!(
        std::fs::read(media.join("sample.wav")).unwrap(),
        std::fs::read(&first_file).unwrap()
    );
    assert_eq!(
        std::fs::read(media.join("sample-001.wav")).unwrap(),
        std::fs::read(&second_file).unwrap()
    );

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    drop(first);
    drop(second);
    let reopened = ProjectEditor::with_runtime(path, true, None, Some(root.clone()));
    assert_eq!(imported(&reopened).media, relinked.media);
    assert!(
        blue_host::read_track_waveform(
            &relinked.media.path,
            &blue_host::Options {
                audio_root: Some(root),
                ..Default::default()
            }
        )
        .is_ok()
    );

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(imported(editor), created);
        assert!(editor.history().unwrap().dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(imported(editor), relinked);
        assert!(!editor.history().unwrap().dirty());
    });
    assert_eq!(std::fs::read_dir(media).unwrap().count(), 2);
}

fn selected_content(
    project: &Entity<ProjectEditor>,
    cx: &App,
) -> crate::project::SoundObjectBinding {
    project
        .read(cx)
        .inspected_sound_object()
        .unwrap()
        .as_ref()
        .clone()
}

#[gpui::test]
fn undo_cannot_redeem_save_consent_for_an_oversized_comment(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, EMPTY);
    insert(&mut view, "down enter down down down down enter");
    project.update(cx, |p, _| p.set_test_history_limit(256));
    let before = cx.read(|cx| project.read(cx).history().unwrap().position());
    replace_field(&mut view, "sound-object-comment", "an oversized note");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .0
            .contains("reset undo history")
    );
    cx.simulate_prompt_answer("Allow Once");
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("exceeds this project's undo limit")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).history().unwrap().position() == before));
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
}

#[gpui::test]
fn comment_idle_publication_keeps_the_editor_and_insertion_point(cx: &mut TestAppContext) {
    use blue_data::project::SoundObjectContent;
    let (_dir, shell, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(&mut view, "down enter down down down down enter");
    let input = |cx: &App| {
        shell
            .read(cx)
            .score_panel()
            .unwrap()
            .sound_object
            .read(cx)
            .text_input_id()
    };
    let original = cx.read(input);
    replace_field(&mut view, "sound-object-comment", "ad");
    view.simulate_keystrokes("left");
    for (letter, expected) in [("b", "abd"), ("c", "abcd")] {
        view.simulate_input(letter);
        view.run_until_parked();
        settle_typing(&mut view);
        assert_eq!(cx.read(input), original);
        assert_eq!(
            cx.read(|cx| selected_content(&project, cx)).content,
            SoundObjectContent::Comment {
                text: expected.into()
            },
        );
        assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    }
}

#[gpui::test]
fn comment_created_from_score_menu_keeps_draft_until_save_and_replays_by_identity(
    cx: &mut TestAppContext,
) {
    use blue_data::project::SoundObjectContent;
    let (dir, shell, project, mut view) = setup(cx, EMPTY);
    insert(&mut view, "down enter down down down down enter");
    let created = cx.read(|cx| selected_content(&project, cx));
    assert!(matches!(&created.content, SoundObjectContent::Comment { text } if text.is_empty()));
    assert!(view.debug_bounds("sound-object-comment").is_some());
    replace_field(
        &mut view,
        "sound-object-comment",
        "An introduction\n  and a pause.",
    );
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), created);

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(saved.target, created.target);
    let expected = SoundObjectContent::Comment {
        text: "An introduction\n  and a pause.".into(),
    };
    assert_eq!(saved.content, expected);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert_eq!(doc.sound_object_content(&key).unwrap(), expected);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        created.content
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        expected
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn external_command_and_code_settle_together_and_escape_discards_followup_draft(
    cx: &mut TestAppContext,
) {
    use blue_data::project::SoundObjectContent;
    let (_dir, shell, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(&mut view, "down enter down down down down down down enter");
    let created = cx.read(|cx| selected_content(&project, cx));
    replace_field(&mut view, "sound-object-command", "python notes.py");
    replace_field(&mut view, "sound-object-external", "# Score description");
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), created);
    assert!(view.debug_bounds("sound-object-apply").is_none());
    settle_typing(&mut view);
    let edited = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(edited.revision, created.revision + 1);
    assert_eq!(edited.target, created.target);
    assert_eq!(
        edited.content,
        SoundObjectContent::External {
            command_line: "python notes.py".into(),
            score_text: "# Score description".into(),
            syntax_type: "Python".into(),
        }
    );

    replace_field(&mut view, "sound-object-command", "discard this text");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), edited);
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
}

#[gpui::test]
fn audio_file_chooser_replaces_name_and_path_then_post_code_has_its_own_history_step(
    cx: &mut TestAppContext,
) {
    use crate::{Input, test_support};
    use blue_data::project::SoundObjectContent;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("score.blue");
    let recording = root.join("freeze17.wav");
    let xml = EMPTY.replace(
        "</projectProperties>",
        "<copyToMediaFileOnImport>false</copyToMediaFileOnImport></projectProperties>",
    );
    std::fs::write(&path, xml).unwrap();
    test_support::write_track_wave(&recording, 4096, -4096);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            path,
            true,
            None,
            Some(root.clone()),
        )),
    );
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("missing project")
        };
        project.clone()
    });
    insert(&mut view, "down enter down down down down down enter");
    let created = cx.read(|cx| selected_content(&project, cx));
    // A new grant for exactly the same folder still retires the parked
    // picker and any worker holding the previous import permission.
    let pending = cx.read(|cx| {
        crate::workbench::timeline::audio::import::ImportGrant::capture(project.read(cx)).unwrap()
    });
    click(&mut view, "sound-object-audio-browse");
    assert!(cx.did_prompt_for_paths());
    view.update(|_, cx| {
        project.update(cx, |editor, cx| editor.grant_audio_folder(root.clone(), cx));
    });
    assert!(!cx.read(|cx| pending.current(project.read(cx))));
    assert!(pending.load(&recording, Default::default()).is_err());
    cx.simulate_path_prompt_response(|_| Some(vec![recording.clone()]));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), created);
    assert!(cx.read(|cx| shell.read(cx).audio_lookups.browse.active().is_none()));

    click(&mut view, "sound-object-audio-browse");
    assert!(cx.did_prompt_for_paths());
    view.update(|window, cx| shell.update(cx, |shell, cx| shell.show_output(window, cx)));
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![recording.clone()]));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), created);

    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_panel(shell.score_panel().unwrap().id, window, cx);
        })
    });
    view.run_until_parked();
    click(&mut view, "sound-object-audio-browse");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![recording.clone()]));
    view.run_until_parked();
    let linked = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(linked.target, created.target);
    assert_eq!(linked.revision, created.revision + 1);
    cx.read(|cx| {
        let project = project.read(cx);
        let properties = project
            .history()
            .unwrap()
            .document()
            .object_properties(&linked.target)
            .unwrap();
        assert_eq!(properties.name, "freeze17.wav");
        assert_eq!(properties.duration.beats, 4.);
    });
    assert!(
        matches!(&linked.content, SoundObjectContent::AudioFile { file_path, .. } if file_path == "freeze17.wav")
    );

    click(&mut view, "sound-object-audio-code-tab");
    replace_field(
        &mut view,
        "sound-object-audio-code",
        "outs aChannel1, aChannel2",
    );
    click(&mut view, "sound-object-audio-file-tab");
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    click(&mut view, "sound-object-audio-browse");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    let code = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(
        code.content,
        SoundObjectContent::AudioFile {
            file_path: "freeze17.wav".into(),
            csound_post_code: "outs aChannel1, aChannel2".into(),
        }
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        linked.content
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        created.content
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().highest_freeze()),
        Some(17)
    );
}

#[gpui::test]
fn audio_file_copy_on_import_copies_reuses_suffixes_and_cleans_up(cx: &mut TestAppContext) {
    use crate::{Input, test_support};
    use blue_data::project::SoundObjectContent;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let external = tempfile::tempdir().unwrap();
    let ext_root = external.path().canonicalize().unwrap();
    let path = root.join("score.blue");
    let source_a = ext_root.join("sample.wav");
    let source_b = ext_root.join("sample.wav");
    let xml = EMPTY.replace(
        "</projectProperties>",
        "<copyToMediaFileOnImport>true</copyToMediaFileOnImport><mediaFolder>media</mediaFolder></projectProperties>",
    );
    std::fs::write(&path, xml).unwrap();
    test_support::write_track_wave(&source_a, 4096, -4096);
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
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("missing project")
        };
        project.clone()
    });
    insert(&mut view, "down enter down down down down down enter");
    let created = cx.read(|cx| selected_content(&project, cx));

    // Stale browse cancelled by hiding score panel leaves no media folder or edits.
    click(&mut view, "sound-object-audio-browse");
    assert!(cx.did_prompt_for_paths());
    view.update(|window, cx| shell.update(cx, |shell, cx| shell.show_output(window, cx)));
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![source_a.clone()]));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), created);
    assert!(!root.join("media").exists());

    // First import copies into media/sample.wav and stores relative path.
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_panel(shell.score_panel().unwrap().id, window, cx);
        })
    });
    view.run_until_parked();
    click(&mut view, "sound-object-audio-browse");
    cx.simulate_path_prompt_response(|_| Some(vec![source_a.clone()]));
    view.run_until_parked();
    let first = cx.read(|cx| selected_content(&project, cx));
    assert!(
        matches!(&first.content, SoundObjectContent::AudioFile { file_path, .. } if file_path == "media/sample.wav"),
        "{:?}",
        first.content
    );
    assert!(root.join("media/sample.wav").exists());

    // Identical bytes reuse existing media/sample.wav without creating a suffix.
    click(&mut view, "sound-object-audio-browse");
    cx.simulate_path_prompt_response(|_| Some(vec![source_a.clone()]));
    view.run_until_parked();
    assert!(!root.join("media/sample-001.wav").exists());

    // Different bytes with the same filename allocate media/sample-001.wav.
    test_support::write_track_wave(&source_b, 8192, -8192);
    click(&mut view, "sound-object-audio-browse");
    cx.simulate_path_prompt_response(|_| Some(vec![source_b.clone()]));
    view.run_until_parked();
    let second = cx.read(|cx| selected_content(&project, cx));
    assert!(
        matches!(&second.content, SoundObjectContent::AudioFile { file_path, .. } if file_path == "media/sample-001.wav"),
        "{:?}",
        second.content
    );
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .object_properties(&second.target)
            .unwrap()
            .name),
        "sample-001.wav"
    );
    assert!(root.join("media/sample-001.wav").exists());

    // Undo / Redo / Save / Reopen preserves the copied relative path.
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(
        matches!(cx.read(|cx| selected_content(&project, cx)).content, SoundObjectContent::AudioFile { file_path, .. } if file_path == "media/sample.wav")
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::with_runtime(path, true, None, Some(root.clone()));
    let saved_xml = reopened
        .history()
        .unwrap()
        .document()
        .project()
        .unwrap()
        .save_xml();
    assert!(saved_xml.contains("media/sample-001.wav"));
}
#[gpui::test]
fn clicking_existing_sound_objects_opens_the_matching_editor(cx: &mut TestAppContext) {
    let (_dir,_shell,project,mut view)=setup(cx, &EMPTY.replace(r#"<soundLayer name="Layer 1"/>"#,r#"<soundLayer name="Layer 1"><soundObject type="blue.soundObject.Comment"><name>Existing</name><startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime><subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration><commentText>memo</commentText></soundObject></soundLayer>"#));
    click(&mut view, "timeline-block-0-0-0");
    assert!(view.debug_bounds("sound-object-comment").is_some());
    assert!(
        matches!(cx.read(|cx| selected_content(&project,cx)).content,blue_data::project::SoundObjectContent::Comment {text} if text=="memo")
    );
}

#[gpui::test]
fn line_canvas_cancels_stale_drag_and_commits_one_edit_on_release(cx: &mut TestAppContext) {
    use blue_data::project::SoundObjectContent;
    use gpui::MouseButton::Left;

    let (dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down enter",
    );
    assert!(matches!(
        cx.read(|cx| selected_content(&project, cx)).content,
        SoundObjectContent::LineObject { lines } if lines.is_empty()
    ));
    click(&mut view, "score-line-add");
    let initial = cx.read(|cx| selected_content(&project, cx));
    let plot = view.debug_bounds("score-line-graph").unwrap();
    let start = plot.center();
    let end = start + point(px(20.), px(-12.));
    let modifiers = Modifiers::default();
    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_move(end, Left, modifiers);
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);

    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_move(end, Left, modifiers);
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    let edited = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(edited.target, initial.target);
    assert_eq!(edited.revision, initial.revision + 1);
    let SoundObjectContent::LineObject { lines } = &edited.content else {
        panic!("line content")
    };
    assert_eq!(lines[0].line.points.len(), 3);

    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        edited.content
    );

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert_eq!(doc.sound_object_content(&key).unwrap(), edited.content);
}

#[gpui::test]
fn line_fields_accept_canonicalized_and_noop_values_without_losing_redo(cx: &mut TestAppContext) {
    use blue_data::project::SoundObjectContent;
    let (_dir, shell, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down enter",
    );
    click(&mut view, "score-line-add");
    replace_field(&mut view, "score-line-resolution", ".1");
    choose(&mut view, "enter");
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    let edited = cx.read(|cx| selected_content(&project, cx));
    assert!(
        matches!(&edited.content, SoundObjectContent::LineObject { lines } if lines[0].line.resolution == "0.1" && lines[0].name == "line0")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let before = cx.read(|cx| selected_content(&project, cx));
    replace_field(&mut view, "score-line-min", "0.0");
    choose(&mut view, "enter");
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        edited.content
    );
}

#[gpui::test]
fn line_right_endpoint_is_draggable_at_the_plot_boundary(cx: &mut TestAppContext) {
    use blue_data::project::SoundObjectContent;
    let (_dir, _shell, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down enter",
    );
    click(&mut view, "score-line-add");
    let canvas = view.debug_bounds("score-line-graph").unwrap();
    let at = point(canvas.right() - px(16.), canvas.center().y - px(7.));
    let end = at - point(px(14.), px(12.));
    let modifiers = Modifiers::default();
    view.simulate_mouse_move(at, None, modifiers);
    view.simulate_mouse_down(at, gpui::MouseButton::Left, modifiers);
    view.simulate_mouse_move(end, gpui::MouseButton::Left, modifiers);
    view.simulate_mouse_up(end, gpui::MouseButton::Left, modifiers);
    view.run_until_parked();
    let SoundObjectContent::LineObject { lines } =
        cx.read(|cx| selected_content(&project, cx)).content
    else {
        panic!()
    };
    assert_eq!(lines[0].line.points.len(), 2);
    assert_eq!(lines[0].line.points[1].x, 1.);
    assert!(lines[0].line.points[1].y > 0.5);
}

#[gpui::test]
fn zak_lines_edit_channel_space_and_active_line(cx: &mut TestAppContext) {
    use blue_data::project::SoundObjectContent;

    let (_dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down enter",
    );
    click(&mut view, "score-line-add");
    replace_field(&mut view, "score-line-channel", "3");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    replace_field(&mut view, "score-line-space", "2");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "score-line-add");
    let binding = cx.read(|cx| selected_content(&project, cx));
    let SoundObjectContent::ZakLineObject { zak_space, lines } = binding.content else {
        panic!("Zak content")
    };
    assert_eq!(zak_space, 2);
    assert_eq!(
        lines.iter().map(|line| line.channel).collect::<Vec<_>>(),
        [3, 4]
    );
    click(&mut view, "score-line-row-0");
    click(&mut view, "score-line-remove");
    let SoundObjectContent::ZakLineObject { lines, .. } =
        cx.read(|cx| selected_content(&project, cx)).content
    else {
        panic!("Zak content")
    };
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].channel, 4);
}

#[gpui::test]
fn jmask_creation_and_existing_block_reopen_a_scoped_draft(cx: &mut TestAppContext) {
    use blue_data::project::{JMaskGenerator, SoundObjectContent};

    let (dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down down enter",
    );
    let initial = cx.read(|cx| selected_content(&project, cx));
    assert!(matches!(initial.content, SoundObjectContent::JMask { .. }));

    replace_field(&mut view, "jmask-value-0", "3");
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    let test_key = if cfg!(target_os = "macos") {
        "cmd-t"
    } else {
        "ctrl-t"
    };
    choose(&mut view, test_key);
    assert!(view.debug_bounds("generated-score-preview").is_some());
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    choose(&mut view, "escape");

    choose(&mut view, "escape");
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    replace_field(&mut view, "jmask-value-0", "3");
    choose(&mut view, "enter");

    let edited = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(edited.target, initial.target);
    assert_eq!(edited.revision, initial.revision + 1);
    let SoundObjectContent::JMask { settings } = &edited.content else {
        panic!("JMask")
    };
    assert_eq!(
        settings.parameters[0].generator,
        JMaskGenerator::Constant { value: 3. }
    );

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );

    replace_field(&mut view, "jmask-value-0", "invalid");
    click(&mut view, "sequencer-test");
    assert!(view.debug_bounds("generated-score-preview").is_some());
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );
    choose(&mut view, "escape");

    choose(&mut view, "enter");
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    click(&mut view, "jmask-value-0");
    choose(&mut view, "escape");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        edited.content
    );

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    let (_reopen, _, reopened, mut reopened_view) = setup(cx, &saved);
    click(&mut reopened_view, FIRST);
    assert_eq!(
        cx.read(|cx| selected_content(&reopened, cx)).content,
        edited.content
    );
    assert!(reopened_view.debug_bounds("jmask-editor").is_some());
}

#[gpui::test]
fn jmask_generator_and_modifier_controls_stage_one_reversible_draft(cx: &mut TestAppContext) {
    use blue_data::project::{JMaskGenerator, SoundObjectContent};

    let (_dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down down enter",
    );
    let initial = cx.read(|cx| selected_content(&project, cx));

    let switch = |view: &mut VisualTestContext| {
        click(view, "jmask-generator-0");
        click(view, "jmask-generator-0-Item List");
    };
    click(&mut view, "jmask-generator-0");
    click(&mut view, "jmask-generator-0-Probability");
    click(&mut view, "jmask-use-seed");
    replace_field(&mut view, "jmask-seed", "13");
    click(&mut view, "sequencer-test");
    assert!(view.debug_bounds("generated-score-preview").is_some());
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    choose(&mut view, "escape");
    click(&mut view, "jmask-seed");
    choose(&mut view, "escape");
    assert!(view.debug_bounds("jmask-seed").is_none());

    switch(&mut view);
    replace_field(&mut view, "jmask-generator-items-item-0-0", "2");
    click(&mut view, "sequencer-test");
    click(&mut view, "generated-score-preview");
    choose(
        &mut view,
        if cfg!(target_os = "macos") {
            "cmd-a cmd-c"
        } else {
            "ctrl-a ctrl-c"
        },
    );
    let preview = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert!(
        preview
            .lines()
            .next()
            .is_some_and(|line| line.starts_with("i2\t")),
        "{preview}"
    );
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    choose(&mut view, "escape");
    click(&mut view, "jmask-generator-items-item-0-0");
    choose(&mut view, "escape");
    assert!(view.debug_bounds("jmask-value-0").is_some());

    switch(&mut view);
    replace_field(&mut view, "jmask-generator-items-item-0-0", "2");
    click(&mut view, "jmask-accumulator-accumulator-0");
    settle_typing(&mut view);
    let applied = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(applied.revision, initial.revision + 1);
    assert_eq!(applied.target, initial.target);
    let SoundObjectContent::JMask { settings } = &applied.content else {
        panic!("JMask");
    };
    let JMaskGenerator::ItemList { list_items, .. } = &settings.parameters[0].generator else {
        panic!("Item list");
    };
    assert_eq!(list_items, &[2.]);
    assert!(settings.parameters[0].accumulator.as_ref().unwrap().enabled);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );

    switch(&mut view);
    replace_field(&mut view, "jmask-generator-items-item-0-0", "4");
    choose(&mut view, "escape");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        applied.content
    );
}

#[gpui::test]
fn tracker_grid_retains_prior_cells_through_undo_and_reopen(cx: &mut TestAppContext) {
    use blue_data::project::SoundObjectContent;

    let (dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down down down enter",
    );
    let initial = cx.read(|cx| selected_content(&project, cx));
    assert!(matches!(
        initial.content,
        SoundObjectContent::TrackerObject { .. }
    ));

    replace_field(&mut view, "tracker-steps", "8");
    click(&mut view, "tracker-steps-per-beat");
    settle_typing(&mut view);
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("2");
    choose(&mut view, "enter");
    click(&mut view, "tracker-add");
    let with_track = cx.read(|cx| selected_content(&project, cx));
    let cell = "tracker-cell-0-0-0";
    click(&mut view, cell);
    view.simulate_input("8.00");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), with_track);
    choose(&mut view, "enter");
    let entered = cx.read(|cx| selected_content(&project, cx));
    let SoundObjectContent::TrackerObject { grid } = &entered.content else {
        panic!("Tracker")
    };
    assert_eq!(grid.steps, 8);
    assert_eq!(grid.steps_per_beat, 2);
    assert_eq!(grid.tracks[0].notes[0].cells, ["8.00", ""]);

    click(&mut view, "sequencer-test");
    assert!(view.debug_bounds("generated-score-preview").is_some());
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), entered);
    choose(&mut view, "escape");

    click(&mut view, "tracker-status-0-0");
    let tied = cx.read(|cx| selected_content(&project, cx));
    let SoundObjectContent::TrackerObject { grid } = &tied.content else {
        panic!("Tracker")
    };
    assert!(grid.tracks[0].notes[0].tied);
    assert_eq!(grid.tracks[0].notes[0].cells, ["8.00", ""]);
    let check_status = |view: &mut VisualTestContext, label: &str| {
        view.update(|window, _| {
            let row = gpui::base::test_support::snapshots(window)
                .into_iter()
                .find(|node| node.label() == Some(label))
                .unwrap();
            assert!(
                row.bounds().size.width >= crate::style::unit(24.).to_pixels(window.rem_size())
            );
        });
    };
    check_status(&mut view, "Track 1, step 0 status tied");
    let probe = crate::style::probe::Probe::start();
    click(&mut view, "tracker-status-0-0");
    check_status(&mut view, "Track 1, step 0 status off");
    let inner = view.debug_bounds("tracker-indicator-0-0").unwrap();
    assert!(
        inner.size.width
            >= view.update(|window, _| crate::style::unit(23.).to_pixels(window.rem_size())),
        "{inner:?}"
    );
    probe.assert_label(
        "OFF",
        crate::style::TextRole::Body,
        gpui::rgb(crate::style::palette::FOREGROUND).into(),
    );
    drop(probe);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    check_status(&mut view, "Track 1, step 0 status tied");

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        entered.content
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        tied.content
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();

    let saved = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    let (_reopen, _, reopened, mut reopened_view) = setup(cx, &saved);
    click(&mut reopened_view, FIRST);
    assert!(reopened_view.debug_bounds("tracker-editor").is_some());
    assert_eq!(
        cx.read(|cx| selected_content(&reopened, cx)).content,
        tied.content
    );
}

#[gpui::test]
fn machine_creation_edits_output_and_retains_inactive_notes(cx: &mut TestAppContext) {
    use blue_data::project::MachineOutput;

    let (_dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down down down down enter",
    );
    let selected = |cx: &App| {
        project
            .read(cx)
            .inspected_machine()
            .expect("selected Machine")
    };
    assert_eq!(cx.read(selected).sound.output, MachineOutput::Audio);
    let output = |view: &mut VisualTestContext, selector: &'static str| {
        click(view, "machine-output");
        click(view, selector);
    };
    output(&mut view, "machine-output-Score");
    click(&mut view, "machine-tab-score");
    click(&mut view, "machine-score-mode");
    click(&mut view, "machine-score-mode-Note text");
    if !cx.read(selected).sound.edit_enabled {
        click(&mut view, "machine-edit-code");
    }
    replace_field(&mut view, "machine-note-text", "i1 0 1");
    assert!(view.debug_bounds("machine-apply").is_none());
    settle_typing(&mut view);
    let edited = cx.read(selected);
    assert_eq!(edited.sound.note_text, "i1 0 1");

    output(&mut view, "machine-output-Audio");
    assert!(view.debug_bounds("machine-tab-score").is_none());
    assert_eq!(cx.read(selected).sound.note_text, "i1 0 1");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(selected).sound, edited.sound);
}

#[gpui::test]
fn machine_private_automation_keeps_same_parameter_id_in_sibling_untouched(
    cx: &mut TestAppContext,
) {
    let machine = |start| {
        format!(
            r#"<soundObject type="Machine"><outputMode>AUDIO</outputMode>
        <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>kGain = &lt;gain&gt;</instrumentText>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
              <objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
            </bsbObject>
          </bsbObject></graphicInterface>
          <parameterList><parameter uniqueId="same" name="gain" min="0" max="1" value="0.25" automationEnabled="true">
            <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
          </parameter></parameterList>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
        <comment/></soundObject>"#
        )
    };
    let xml = EMPTY.replace(
        r#"<soundLayer name="Layer 1"/>"#,
        &format!(
            r#"<soundLayer name="Layer 1">{}{}</soundLayer>"#,
            machine(0),
            machine(4)
        ),
    );
    let (dir, shell, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    let pair = |cx: &App| {
        let project = project.read(cx);
        let doc = project.history().unwrap().document();
        let placements = doc.keyed_score_timeline();
        let first = placements[0].layers[0].objects[0].key.to_opaque_id();
        let second = placements[0].layers[0].objects[1].key.to_opaque_id();
        (
            doc.machine_sound(&first).unwrap(),
            doc.machine_sound(&second).unwrap(),
        )
    };
    let original = cx.read(pair);
    assert_eq!(original.0.parameters[0].id, original.1.parameters[0].id);
    click(&mut view, FIRST);
    click(&mut view, "machine-tab-automation");
    view.update(|window, cx| {
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
        });
    });
    view.run_until_parked();
    replace_field(&mut view, "machine-automation-points", "0, 0.5\n1, 0.25");
    assert_eq!(cx.read(pair), original);
    choose(&mut view, "escape");
    assert_eq!(cx.read(pair), original);
    replace_field(&mut view, "machine-automation-points", "0, 0.5\n1, 0.25");
    click(&mut view, "machine-tab-interface");
    assert!(view.debug_bounds("machine-private-interface").is_some());

    let changed = cx.read(pair);
    assert_eq!(changed.0.parameters[0].points[1].y, 0.25);
    assert_eq!(changed.1, original.1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(pair), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(pair), changed);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    let (_reopen, _, reopened, mut reopened_view) = setup(cx, &saved);
    click(&mut reopened_view, SECOND);
    assert_eq!(
        cx.read(|cx| reopened.read(cx).inspected_machine().unwrap().sound.clone()),
        original.1
    );
}

#[gpui::test]
fn jmask_graph_cancels_and_commits_one_undoable_edit(cx: &mut TestAppContext) {
    use blue_data::project::{JMaskGenerator, SoundObjectContent};
    use gpui::MouseButton::Left;
    let (dir, shell, project, mut view) = setup(cx, EMPTY);
    let editor = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
    let feedback = |cx: &App| editor.read(cx).jmask_feedback();
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down down enter",
    );
    click(&mut view, "jmask-generator-0");
    click(&mut view, "jmask-generator-0-Segment");
    settle_typing(&mut view);
    let initial = cx.read(|cx| selected_content(&project, cx));
    let plot = view.debug_bounds("jmask-generator-table-0-graph").unwrap();
    let start = plot.center();
    let end = start + point(px(20.), px(-12.));
    let modifiers = Modifiers::default();
    let edge = point(plot.left() + px(5.), start.y);
    view.simulate_mouse_move(edge, None, modifiers);
    view.run_until_parked();
    let first = cx.read(feedback).unwrap();
    assert_eq!((first.time, first.value), (0., 0.5));
    for (button, mods) in [
        (
            Left,
            Modifiers {
                shift: true,
                ..modifiers
            },
        ),
        (Right, modifiers),
    ] {
        view.simulate_mouse_down(edge, button, mods);
        view.simulate_mouse_move(start, button, mods);
        view.run_until_parked();
        assert!(cx.read(feedback).is_none());
        view.simulate_mouse_move(edge, button, mods);
        view.run_until_parked();
        assert_eq!(cx.read(feedback), Some(first));
        view.simulate_mouse_up(edge, button, mods);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    }
    view.simulate_mouse_move(start, None, modifiers);
    view.run_until_parked();
    assert!(cx.read(feedback).is_none());
    view.simulate_mouse_down(edge, Left, modifiers);
    view.simulate_mouse_move(end, Left, modifiers);
    view.run_until_parked();
    let constrained = cx.read(feedback).unwrap();
    assert_eq!(constrained.time, 0.);
    assert!(constrained.value > 0.5);
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    assert!(cx.read(feedback).is_none());
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_move(end, Left, modifiers);
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    let proposed = cx.read(feedback).unwrap();
    view.simulate_keystrokes("escape");
    assert!(cx.read(feedback).is_none());
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);
    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_move(end, Left, modifiers);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected_content(&project, cx)), initial);

    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_move(end, Left, modifiers);
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    let edited = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(edited.target, initial.target);
    assert_eq!(edited.revision, initial.revision + 1);
    let SoundObjectContent::JMask { settings } = &edited.content else {
        panic!("JMask")
    };
    let JMaskGenerator::Segment { table } = &settings.parameters[0].generator else {
        panic!("Segment")
    };
    assert_eq!(table.points.len(), 3);
    assert_eq!(table.points[1], proposed);
    assert!(table.points[1].time > 0.5 && table.points[1].value > 0.5);
    view.simulate_mouse_move(start, None, modifiers);
    view.simulate_mouse_down(start, Left, modifiers);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(feedback).is_none());
    view.simulate_mouse_up(end, Left, modifiers);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        edited.content
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let saved = doc.sound_object_content(&key).unwrap();
    assert_eq!(saved, edited.content);
    let SoundObjectContent::JMask { settings } = saved else {
        panic!("JMask")
    };
    assert_eq!(
        crate::workbench::sound_object_editor::SoundObjectEditor::jmask_segment_fields(settings),
        proposed
    );
    view.simulate_mouse_move(end, None, modifiers);
    view.simulate_mouse_down(end, gpui::MouseButton::Right, modifiers);
    view.simulate_mouse_up(end, gpui::MouseButton::Right, modifiers);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| selected_content(&project, cx)).content,
        initial.content
    );
}

#[gpui::test]
fn line_and_zak_line_splitters_drag_cancel_keyboard_persist_and_keep_history_clean(
    cx: &mut TestAppContext,
) {
    use crate::window_layout::{self, SplitKey};
    use gpui::MouseButton::Left;

    let layout_dir = tempfile::tempdir().unwrap();
    let (_dir, _, project, mut view) = setup(cx, EMPTY);
    cx.update(|cx| window_layout::storage::install(cx, Some(layout_dir.path().to_owned())));
    view.update(|window, _| window.activate_window());
    let mods = Modifiers::default();

    // 1. LineObject (line-object.lines)
    insert(
        &mut view,
        "down enter down down down down down down down enter",
    );
    view.run_until_parked();
    let dirty_after_insert = cx.read(|cx| project.read(cx).history().unwrap().dirty());
    let undo_after_insert = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .undo_label()
            .map(str::to_owned)
    });

    let divider = view.debug_bounds("score-line-divider").unwrap().center();
    view.simulate_mouse_move(divider, None, mods);
    view.simulate_mouse_down(divider, Left, mods);
    view.simulate_mouse_move(divider + point(px(50.), px(0.)), Left, mods);
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(divider + point(px(50.), px(0.)), Left, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::LineObjectLines, cx)),
        None
    );

    view.simulate_mouse_move(divider, None, mods);
    view.simulate_mouse_down(divider, Left, mods);
    view.simulate_mouse_move(divider + point(px(36.), px(0.)), Left, mods);
    view.simulate_mouse_up(divider + point(px(36.), px(0.)), Left, mods);
    view.run_until_parked();
    let line_after_drag = cx
        .read(|cx| window_layout::split(SplitKey::LineObjectLines, cx))
        .expect("committed line split persisted");
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let line_expected = cx
        .read(|cx| window_layout::split(SplitKey::LineObjectLines, cx))
        .unwrap();
    assert!(line_expected > line_after_drag);
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx)),
        None
    );

    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().dirty()),
        dirty_after_insert
    );
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .undo_label()
            .map(str::to_owned)),
        undo_after_insert
    );

    // 2. ZakLineObject (zak-line-object.lines) — fresh window, independent from LineObject
    cx.read(window_layout::storage::flush);
    view.update(|w, _| w.remove_window());
    cx.run_until_parked();
    let (_dir2, _, _project, mut view) = setup(cx, EMPTY);
    cx.update(|cx| window_layout::storage::install(cx, Some(layout_dir.path().to_owned())));
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down enter",
    );
    view.run_until_parked();
    let zak_divider = view.debug_bounds("score-line-divider").unwrap().center();
    view.simulate_mouse_move(zak_divider, None, mods);
    view.simulate_mouse_down(zak_divider, Left, mods);
    view.simulate_mouse_move(zak_divider + point(px(40.), px(0.)), Left, mods);
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(zak_divider + point(px(40.), px(0.)), Left, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx)),
        None
    );

    view.simulate_mouse_move(zak_divider, None, mods);
    view.simulate_mouse_down(zak_divider, Left, mods);
    view.simulate_mouse_move(zak_divider + point(px(28.), px(0.)), Left, mods);
    view.simulate_mouse_up(zak_divider + point(px(28.), px(0.)), Left, mods);
    view.run_until_parked();
    let zak_after_drag = cx
        .read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx))
        .expect("committed zak line split persisted");
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let zak_expected = cx
        .read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx))
        .unwrap();
    assert!(zak_expected > zak_after_drag);

    // Narrowing clamps display only; persisted logical widths remain intact.
    view.simulate_resize(gpui::size(px(420.), px(420.)));
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::LineObjectLines, cx)),
        Some(line_expected)
    );
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx)),
        Some(zak_expected)
    );

    // Persisted values survive reload and Reset Windows clears both.
    cx.read(window_layout::storage::flush);
    cx.update(|cx| window_layout::storage::install(cx, Some(layout_dir.path().to_owned())));
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::LineObjectLines, cx)),
        Some(line_expected)
    );
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx)),
        Some(zak_expected)
    );
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::LineObjectLines, cx)),
        None
    );
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::ZakLineObjectLines, cx)),
        None
    );
}

#[gpui::test]
fn phase_237_popup_does_not_interrupt_the_next_audition(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let start = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            let transport = p.read(cx).transport().unwrap().clone();
            player.update(cx, |player, cx| {
                player.set_test_audition(transport);
                cx.notify();
            });
        });
        view.run_until_parked();
    };
    start(&mut view);
    let from = view.debug_bounds(FIRST).unwrap().center();
    right_click(&mut view, from);
    assert!(!cx.read(|cx| player.read(cx).active()));
    start(&mut view);
    let choice = from + point(px(43.), px(17.));
    view.simulate_mouse_move(choice, None, Modifiers::default());
    view.simulate_click(choice, Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            p.read(cx).history().unwrap().undo_label(),
            Some("Duplicate GenericScore")
        );
        assert!(player.read(cx).standalone_audition().is_some());
    });
}

#[gpui::test]
fn tracker_freeze_menu_and_history_restore_the_grid_editor(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, crate::test_support::TRACKER_FREEZE);
    click(&mut view, SECOND);
    let before = cx.read(|cx| selected_content(&project, cx));
    assert!(matches!(
        &before.content,
        blue_data::project::SoundObjectContent::TrackerObject { .. }
    ));
    let point = view.debug_bounds(SECOND).unwrap().center();
    right_click(&mut view, point);
    click(&mut view, "score-freeze");
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("--audio-root"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.update(|window, cx| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        let operation = history
            .document()
            .freeze_operation(before.target.clone(), "freeze0.wav".into(), 2, 2.)
            .unwrap();
        shell.update(cx, |shell, cx| {
            assert!(shell.run_project_command(
                crate::workbench::Command::Operation(Box::new(operation), "Freeze SoundObject"),
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).history().unwrap().dirty());
        assert!(project.read(cx).inspected_sound_object().is_none());
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let restored = selected_content(&project, cx);
        assert_eq!(restored.target, before.target);
        assert_eq!(restored.content, before.content);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).history().unwrap().dirty());
        assert!(project.read(cx).inspected_sound_object().is_none());
    });
}

#[gpui::test]
fn keyboard_line_traversal_and_activation_preserve_the_project(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down down enter",
    );
    click(&mut view, "score-line-add");
    click(&mut view, "score-line-add");
    let before = cx.read(|cx| selected_content(&project, cx));
    tab_to_button(&mut view, "Select line 1 zak1");
    let selected = |view: &mut VisualTestContext, label| {
        assert_eq!(
            crate::style::probe::named_nodes(view, gpui::Role::Group, label).len(),
            1,
            "{label}"
        );
    };
    selected(&mut view, "Selected line 2 zak2");
    crate::test_support::press_key(&mut view, "enter");
    selected(&mut view, "Selected line 1 zak1");
    let after = cx.read(|cx| selected_content(&project, cx));
    assert_eq!(after.content, before.content);
}

#[gpui::test]
fn keyboard_line_traversal_reveals_offscreen_choices(cx: &mut TestAppContext) {
    let (_dir, _, _, mut view) = setup(cx, EMPTY);
    view.update(|window, _| window.activate_window());
    insert(
        &mut view,
        "down enter down down down down down down down enter",
    );
    for _ in 0..12 {
        click(&mut view, "score-line-add");
    }
    view.simulate_resize(gpui::size(px(920.), px(640.)));
    view.run_until_parked();
    let table = view.debug_bounds("score-line-table").unwrap();
    assert!(table.size.height < px(12. * 27.));
    assert!(view.debug_bounds("score-line-row-0").unwrap().top() < table.top());
    for (label, selector) in [
        ("Select line 1 line0", "score-line-row-0"),
        ("Select line 11 line10", "score-line-row-10"),
    ] {
        tab_to_button(&mut view, label);
        let table = view.debug_bounds("score-line-table").unwrap();
        let row = view.debug_bounds(selector).unwrap();
        assert!(
            row.top() >= table.top() && row.bottom() <= table.bottom(),
            "{label}: {row:?} outside {table:?}"
        );
    }
}
