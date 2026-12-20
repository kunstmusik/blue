use super::*;
use gpui::{MouseButton::Right, Pixels, Point};

fn right_click(view: &mut VisualTestContext, point: Point<Pixels>) {
    let mods = Modifiers::default();
    view.simulate_mouse_move(point, None, mods);
    view.simulate_mouse_down(point, Right, mods);
    view.simulate_mouse_up(point, Right, mods);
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
    right_click(&mut view, block.center());
    for offset in [-600., 0.] {
        view.update(|_, cx| {
            timeline.update(cx, |t, cx| {
                t.scroll.set_offset(point(px(offset), px(0.)));
                cx.notify();
            })
        });
        view.run_until_parked();
        assert!(cx.read(|cx| timeline.read(cx).structure_popup.is_none()));
    }
    choose(&mut view, "down enter");
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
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
fn clicking_duplicate_in_the_popup_updates_preview_and_invalidates_playback(
    cx: &mut TestAppContext,
) {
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
        assert_eq!(player.read(cx).elapsed(), None);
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
    click(&mut view, "timeline-clip-0-0-0");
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
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clips), created);
    assert!(cx.read(|cx| timeline.read(cx).is_track_copy_target(&target, cx)));
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |s, cx| s.set_value("Audio edits", window, cx));
    });
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("<title>Audio edits</title>")
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
