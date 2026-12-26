//! Desktop half of the exchange study. The paired Electron run is recorded
//! separately. Never open external project paths in this ordinary test.
use super::{
    Entity, Path, PatternCell, PatternGridEdit, ProjectDocument, ProjectEditor, ProjectOperation,
    StructureEdit, TestAppContext, VisualTestContext, Workbench, fs, gpui, move_note, read,
    structure, submit, test_support, workbench,
};
use blue_data::project::{AudioClipSpeedMode, AutomationEdit};

const STUDY: &str = include_str!("../../../../../../../rust/fixtures/exchange-study.blue");

fn recording(path: &Path) {
    test_support::write_track_wave(path, 0, 0);
    let mut wave = fs::read(path).unwrap();
    for (i, frame) in wave[44..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let sample =
            (4096. * (i as f64 * std::f64::consts::TAU * 880. / 48000.).sin()).round() as i16;
        frame[..2].copy_from_slice(&sample.to_le_bytes());
        frame[2..].copy_from_slice(&(-sample).to_le_bytes());
    }
    fs::write(path, wave).unwrap();
}

fn open(
    cx: &mut TestAppContext,
    path: &Path,
) -> (VisualTestContext, Entity<Workbench>, Entity<ProjectEditor>) {
    let input = ProjectEditor::with_runtime(
        path.to_owned(),
        true,
        None,
        Some(path.parent().unwrap().canonicalize().unwrap()),
    );
    let (_, mut view) = test_support::open(cx, input.into());
    let (shell, project) = workbench(&mut view);
    (view, shell, project)
}

fn check(doc: &ProjectDocument, edited: bool) {
    let groups = doc.keyed_score_timeline();
    let [score, media] = groups.as_slice() else {
        panic!("expected Score and Media")
    };
    let [rhythm, keys] = score.layers.as_slice() else {
        panic!("expected two layers")
    };
    assert_eq!(rhythm.objects[0].name, "Pulse");
    let pattern = doc.pattern_grid(&doc.pattern_grid_targets()[0].id).unwrap();
    assert_eq!(
        pattern.rows[0].steps,
        if edited {
            "0000000000001110"
        } else {
            "0000000000001010"
        }
    );
    assert_eq!(pattern.rows[0].score, "i1 0 0.125 550 0.12");
    let phrase = &keys.objects[0];
    assert_eq!(phrase.name, "Phrase");
    assert_eq!(phrase.layers[0].objects[0].name, "Melody");
    let roll = doc.piano_roll(&doc.piano_roll_targets()[0].id).unwrap();
    assert_eq!(roll.instrument_id, "1");
    assert_eq!(roll.base_frequency, 440.);
    assert_eq!(
        roll.notes
            .iter()
            .map(|n| (n.start, n.duration, n.octave, n.scale_degree))
            .collect::<Vec<_>>(),
        [(0.5, 0.5, 8, 0), (2., 0.5, 8, 7)]
    );
    let snapshot = doc.automation_snapshot();
    let gain = snapshot
        .parameters
        .iter()
        .find(|p| p.id == "gain-id")
        .unwrap();
    assert!(gain.enabled);
    assert_eq!(gain.name, "gain");
    assert_eq!(
        gain.points,
        [
            (0., 0.5),
            (1., 0.5),
            (2., if edited { 1. } else { 0.75 }),
            (4., 0.75)
        ]
    );
    let layer = snapshot
        .layers
        .iter()
        .find(|l| l.id == keys.key.to_opaque_id())
        .unwrap();
    assert_eq!(layer.ids, ["gain-id"]);
    let clip = &media.layers[0].clips[0];
    assert_eq!(clip.start_beat, Some(4.));
    assert_eq!(clip.media.path, "source.wav");
    assert_eq!(clip.media.source_start_seconds, 0.125);
    assert_eq!(clip.media.source_end_seconds, Some(0.625));
    assert_eq!(clip.media.speed_mode, AudioClipSpeedMode::Original);
    let timing = doc.score_timing().unwrap();
    assert!(timing.tempo_enabled);
    assert_eq!(
        timing
            .tempo_points
            .iter()
            .map(|t| (t.beat, t.bpm))
            .collect::<Vec<_>>(),
        [(0., 120.), (2., 60.)]
    );
    assert_eq!(
        timing
            .meters
            .iter()
            .map(|m| (m.bar, m.numerator, m.denominator))
            .collect::<Vec<_>>(),
        [(1, 3, 4), (2, 7, 8)]
    );
}

fn profiles(doc: &ProjectDocument, root: &Path) -> [String; 2] {
    let host = blue_host::Options {
        audio_root: Some(root.to_owned()),
        ..Default::default()
    };
    [false, true].map(|disk| blue_host::compile(doc, disk, &host).unwrap())
}

#[gpui::test]
fn exchange_composition_through_save_and_reopen(cx: &mut TestAppContext) {
    test_support::init(cx);
    let temp = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recents::install_at(temp.path().join("recent.json"), cx));
    recording(&temp.path().join("source.wav"));
    let path = temp.path().join("study.blue");
    fs::write(&path, STUDY).unwrap();
    let (mut view, shell, project) = open(cx, &path);
    let original = read(&mut view, &project, |doc| {
        check(doc, false);
        profiles(doc, temp.path())
    });
    // Move the media group and melody layer independently, replay each,
    // then restore the authored order before committing receiver edits.
    for group in [true, false] {
        let groups = read(&mut view, &project, ProjectDocument::keyed_score_timeline);
        let op = if group {
            StructureEdit::MoveGroup {
                group: groups[1].key.to_opaque_id(),
                index: 0,
            }
        } else {
            StructureEdit::MoveLayer {
                layer: groups[0].layers[1].key.to_opaque_id(),
                index: 0,
            }
        };
        structure(&mut view, &shell, op);
        let moved = read(&mut view, &project, ProjectDocument::keyed_score_timeline);
        let mut expected = groups.clone();
        if group {
            expected.swap(0, 1);
        } else {
            expected[0].layers.swap(0, 1);
        }
        assert_eq!(
            moved.iter().map(|g| &g.key).collect::<Vec<_>>(),
            expected.iter().map(|g| &g.key).collect::<Vec<_>>()
        );
        for (a, b) in moved.iter().zip(expected.iter()) {
            assert_eq!(
                a.layers.iter().map(|l| &l.key).collect::<Vec<_>>(),
                b.layers.iter().map(|l| &l.key).collect::<Vec<_>>()
            );
        }
        for redo in [false, true, false] {
            if redo {
                view.dispatch_action(crate::RedoProject)
            } else {
                view.dispatch_action(crate::UndoProject)
            }
            view.run_until_parked();
            let current = read(&mut view, &project, ProjectDocument::keyed_score_timeline);
            assert_eq!(&current, if redo { &moved } else { &groups });
        }
    }
    let dirty = |cx: &gpui::App| project.read(cx).history().unwrap().dirty();
    assert!(!cx.read(dirty));
    receiver_edits(&mut view, &shell);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let saved = fs::read_to_string(&path).unwrap();
    let after = read(&mut view, &project, |doc| {
        check(doc, true);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        profiles(doc, temp.path())
    });
    for (before, next) in original.iter().zip(&after) {
        assert!(!before.contains("i1\t3.25\t"));
        assert!(next.contains("i1\t3.25\t0.125\t550"));
    }
    submit(&mut view, &shell, |doc| {
        move_note(doc, &doc.piano_roll_targets()[0].id, 2.25)
    });
    let second = |doc: &ProjectDocument| {
        doc.piano_roll(&doc.piano_roll_targets()[0].id)
            .unwrap()
            .notes[1]
            .start
    };
    assert_eq!(read(&mut view, &project, second), 2.25);
    for redo in [false, true, false] {
        if redo {
            view.dispatch_action(crate::RedoProject)
        } else {
            view.dispatch_action(crate::UndoProject)
        }
        view.run_until_parked();
        assert_eq!(cx.read(dirty), redo);
        assert_eq!(
            read(&mut view, &project, second),
            if redo { 2.25 } else { 2. }
        );
        if !redo {
            read(&mut view, &project, |doc| {
                check(doc, true);
                assert_eq!(doc.project().unwrap().save_xml(), saved);
            });
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    }
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let (mut view, _, project) = open(cx, &path);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    read(&mut view, &project, |doc| {
        check(doc, true);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        assert_eq!(profiles(doc, temp.path()), after);
    });
}

fn receiver_edits(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    submit(view, shell, |doc| {
        ProjectOperation::PatternGrid(doc.pattern_grid_patch(
            doc.pattern_grid_targets()[0].id.clone(),
            PatternGridEdit::SetSteps {
                cells: vec![PatternCell { row: 0, step: 13 }],
                enabled: true,
            },
        ))
    });
    submit(view, shell, |doc| {
        let snapshot = doc.automation_snapshot();
        let gain = snapshot
            .parameters
            .iter()
            .find(|p| p.id == "gain-id")
            .unwrap();
        let layer = snapshot
            .layers
            .iter()
            .find(|l| l.ids.contains(&gain.id))
            .unwrap();
        ProjectOperation::Automation(doc.automation_patch(
            layer.id.clone(),
            AutomationEdit::MovePoint {
                owner: gain.owner.clone(),
                id: gain.id.clone(),
                index: 2,
                time: 2.,
                value: 1.,
            },
        ))
    });
}
