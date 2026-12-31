mod controls;
mod exchange;
#[cfg(unix)]
mod existing_projects;
mod library_instrument;

use super::stereo_pcm16;
use crate::{
    engine::MeterObservation,
    project::ProjectEditor,
    test_support,
    welcome::Welcome,
    workbench::{
        Playback, Workbench,
        docking_test::{
            click_transport as click,
            server_playback::{capture, drive, finish_observing},
        },
        offline::Workers,
    },
};
use blue_data::{
    project::{
        ObjectPropertyEdit, PatternCell, PatternGridEdit, PianoRollEdit, ProjectDocument,
        ProjectOperation, ScoreGroupType, ScoreTimingEdit, StructureEdit, TimeBehavior,
    },
    time::{Curve, MeterChange, TempoPoint},
};
use gpui_kit::{
    self as gpui, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::Root, px, size,
};
use std::{
    fs, io,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn welcome(cx: &mut TestAppContext) -> VisualTestContext {
    let handle = cx.open_window(size(px(1300.), px(920.)), |window, cx| {
        let welcome = cx.new(|cx| Welcome::new(window, cx));
        Root::new(crate::document_content(welcome, cx), window, cx)
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view
}

fn workbench(view: &mut VisualTestContext) -> (Entity<Workbench>, Entity<ProjectEditor>) {
    view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        let shell = crate::window_content(root.read(cx), cx)
            .downcast::<Workbench>()
            .unwrap();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        assert!(project.read(cx).history().is_some());
        (shell, project.clone())
    })
}

fn submit(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    edit: impl FnOnce(&ProjectDocument) -> ProjectOperation,
) {
    view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        let operation = edit(project.read(cx).history().unwrap().document());
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(operation.into(), window, cx));
        });
    });
    view.run_until_parked();
}

fn structure(view: &mut VisualTestContext, shell: &Entity<Workbench>, edit: StructureEdit) {
    submit(view, shell, |doc| {
        ProjectOperation::Structure(doc.structure_patch(edit))
    });
}

fn author_instrument(view: &mut VisualTestContext, project: &Entity<ProjectEditor>) -> String {
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    click(view, "orchestra-add");
    click(view, "orchestra-add-generic");
    let bounds = view.debug_bounds("instrument-0").unwrap();
    let mut point = bounds.center();
    point.x = bounds.left() + px(4.);
    view.simulate_click(point, Modifiers::default());
    view.run_until_parked();
    let assignment = view.update(|window, cx| {
        let p = project.read(cx);
        let id = p.instruments()[0].arrangement_id.clone();
        let body = p.draft.as_ref().unwrap().body.clone().unwrap();
        body.update(cx, |body, cx| {
            // Route through the enabled mixer so the replay meter and PCM
            // observe the same authored signal.
            body.set_value(
                "aTone poscil 0.08, p4\nblueMixerOut aTone, aTone",
                window,
                cx,
            );
            body.focus(window, cx);
        });
        id
    });
    view.run_until_parked();
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    assignment
}

fn read<T>(
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    projection: impl FnOnce(&ProjectDocument) -> T,
) -> T {
    view.update(|_, cx| projection(project.read(cx).history().unwrap().document()))
}

fn move_note(doc: &ProjectDocument, target: &str, start: f64) -> ProjectOperation {
    ProjectOperation::PianoRoll(doc.piano_roll_patch(
        target.to_owned(),
        PianoRollEdit::MoveNote {
            index: 1,
            start,
            octave: 8,
            scale_degree: 7,
        },
    ))
}

fn arrange(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    project: &Entity<ProjectEditor>,
    assignment: &str,
) -> String {
    structure(
        view,
        shell,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::PolyObject,
            index: 1,
        },
    );
    let group = read(view, project, |doc| {
        doc.keyed_score_timeline()[1].key.clone()
    });
    structure(
        view,
        shell,
        StructureEdit::MoveGroup {
            group: group.to_opaque_id(),
            index: 0,
        },
    );
    structure(
        view,
        shell,
        StructureEdit::AddLayer {
            group: group.to_opaque_id(),
            index: 1,
        },
    );
    let layers = |doc: &ProjectDocument| {
        let group_now = &doc.keyed_score_timeline()[0];
        assert_eq!(group_now.key, group);
        group_now
            .layers
            .iter()
            .map(|layer| layer.key.clone())
            .collect::<Vec<_>>()
    };
    let authored_layers = read(view, project, layers);
    let [melody, rhythm] = authored_layers.as_slice() else {
        panic!("expected two authored layers");
    };

    structure(
        view,
        shell,
        StructureEdit::CreatePolyObject {
            layer: melody.to_opaque_id(),
            start: 0.,
        },
    );
    let (poly, nested) = read(view, project, |doc| {
        let object = &doc.keyed_score_timeline()[0].layers[0].objects[0];
        (
            object.key.to_opaque_id(),
            object.layers[0].key.to_opaque_id(),
        )
    });
    submit(view, shell, |doc| {
        ProjectOperation::ObjectProperties(doc.object_properties_patch(
            poly,
            ObjectPropertyEdit::SetTimeBehavior {
                behavior: TimeBehavior::None,
            },
        ))
    });
    structure(
        view,
        shell,
        StructureEdit::CreatePianoRoll {
            layer: nested,
            start: 0.,
        },
    );
    let roll = read(view, project, |doc| doc.piano_roll_targets()[0].id.clone());
    for op in [
        PianoRollEdit::SetProperties {
            instrument_id: assignment.into(),
            template: "i <INSTR_ID> <START> <DUR> <FREQ>".into(),
            base_frequency: 440.,
            pch_generation_method: 0,
            transposition: 0,
        },
        PianoRollEdit::AddNote {
            start: 0.5,
            duration: 0.5,
            octave: 8,
            scale_degree: 0,
        },
        PianoRollEdit::AddNote {
            start: 1.5,
            duration: 0.5,
            octave: 8,
            scale_degree: 7,
        },
    ] {
        submit(view, shell, |doc| {
            ProjectOperation::PianoRoll(doc.piano_roll_patch(roll.clone(), op))
        });
    }

    structure(
        view,
        shell,
        StructureEdit::CreatePatternObject {
            layer: rhythm.to_opaque_id(),
            start: 0.,
        },
    );
    let pattern = read(view, project, |doc| {
        doc.pattern_grid_targets()[0].id.clone()
    });
    for op in [
        PatternGridEdit::AddRow {},
        PatternGridEdit::SetRowScore {
            row: 0,
            score: format!("i{assignment} 0 0.125 550"),
        },
        PatternGridEdit::SetSteps {
            cells: vec![
                PatternCell { row: 0, step: 12 },
                PatternCell { row: 0, step: 14 },
            ],
            enabled: true,
        },
    ] {
        submit(view, shell, |doc| {
            ProjectOperation::PatternGrid(doc.pattern_grid_patch(pattern.clone(), op))
        });
    }

    let notes = |doc: &ProjectDocument| doc.piano_roll(&roll).unwrap().notes;
    let initial = read(view, project, notes);
    submit(view, shell, |doc| move_note(doc, &roll, 2.));
    let moved = read(view, project, notes);
    assert_eq!(moved[1].start, 2.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(read(view, project, notes), initial);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(read(view, project, notes), moved);

    structure(
        view,
        shell,
        StructureEdit::MoveLayer {
            layer: rhythm.to_opaque_id(),
            index: 0,
        },
    );
    let reordered = [rhythm.clone(), melody.clone()];
    assert_eq!(read(view, project, layers), reordered);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(read(view, project, layers), authored_layers);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(read(view, project, layers), reordered);
    roll
}

fn wait_until(view: &mut VisualTestContext, label: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !ready() {
        assert!(Instant::now() < deadline, "{label}");
        drive(view);
    }
}

fn render(cx: &mut TestAppContext, view: &mut VisualTestContext, output: &Path) {
    view.dispatch_action(crate::RenderToDisk);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(output.to_owned()));
    view.run_until_parked();
    assert!(view.debug_bounds("offline-status").is_some());
}

fn verify_wave(wave: &[u8]) {
    let (rate, samples) = stereo_pcm16(wave);
    eprintln!("Stereo PCM16, {rate} Hz, {} frames", samples.len());
    assert_eq!(rate, 44_100);
    let frame = |seconds: f64| (seconds * f64::from(rate)).round() as usize;
    assert!(
        samples.len().abs_diff(frame(2.625)) <= 64,
        "{} frames",
        samples.len()
    );

    // The tempo changes from 120 to 60 BPM at beat 2. The moved second
    // note lands on that change, and both pattern steps land after it.
    let last_pitch = 440. * 2_f64.powf(7. / 12.);
    for (start, end, pitch) in [
        (0.28, 0.47, 440.),
        (1.04, 1.46, last_pitch),
        (2.02, 2.10, 550.),
        (2.52, 2.60, 550.),
    ] {
        let tone = &samples[frame(start)..frame(end)];
        let crossings = tone
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        let expected = (pitch * (end - start)).round() as usize;
        eprintln!("{start}–{end} s, {pitch:.2} Hz target, {crossings} rising crossings");
        assert!(
            crossings.abs_diff(expected) <= 1,
            "at {start}s expected {expected} crossings, got {crossings}"
        );
        assert!(
            tone.iter().any(|sample| sample.unsigned_abs() > 1000),
            "inaudible tone at {start}s"
        );
    }
    for (start, end) in [(0., 0.23), (0.52, 0.98), (1.52, 1.98), (2.15, 2.48)] {
        let peak = samples[frame(start)..frame(end)]
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max()
            .unwrap();
        eprintln!("{start}–{end} s, silence peak {peak}");
        assert!(peak <= 1, "expected silence from {start}s to {end}s");
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null playback and disposable WAV only"]
fn compose_from_welcome_save_reopen_play_and_render(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    test_support::init(cx);
    cx.update(|cx| crate::recents::install_at(temp.path().join("recents.json"), cx));
    let mut view = welcome(cx);
    click(&mut view, "welcome-new");
    let (shell, project) = workbench(&mut view);
    assert_eq!(view.document_path(), None);
    cx.read(|cx| assert!(project.read(cx).instruments().is_empty()));
    let assignment = author_instrument(&mut view, &project);
    let roll = arrange(&mut view, &shell, &project, &assignment);

    let tempo = vec![
        TempoPoint {
            beat: 0.,
            bpm: 120.,
            curve: Curve::Constant,
        },
        TempoPoint {
            beat: 2.,
            bpm: 60.,
            curve: Curve::Constant,
        },
    ];
    let meters = vec![
        MeterChange {
            bar: 1,
            numerator: 3,
            denominator: 4,
        },
        MeterChange {
            bar: 2,
            numerator: 7,
            denominator: 8,
        },
    ];
    for edit in [
        ScoreTimingEdit::ReplaceTempo {
            points: tempo.clone(),
        },
        ScoreTimingEdit::SetTempoEnabled { enabled: true },
        ScoreTimingEdit::ReplaceMeters {
            entries: meters.clone(),
        },
    ] {
        // A new project may already enable its default tempo map.
        if matches!(&edit, ScoreTimingEdit::SetTempoEnabled { .. })
            && read(&mut view, &project, |doc| {
                doc.score_timing().unwrap().tempo_enabled
            })
        {
            continue;
        }
        submit(&mut view, &shell, |doc| {
            ProjectOperation::ScoreTiming(doc.score_timing_patch(edit))
        });
    }

    let path = temp.path().join("New composition.blue");
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    let dirty = |cx: &gpui::App| project.read(cx).history().unwrap().dirty();
    let saved = fs::read_to_string(&path).unwrap();
    let csd = cx.read(|cx| {
        assert!(!dirty(cx));
        project.read(cx).csd().unwrap()
    });
    assert!(csd.contains("poscil 0.08, p4"));
    submit(&mut view, &shell, |doc| move_note(doc, &roll, 2.25));
    assert!(cx.read(dirty));
    assert_ne!(cx.read(|cx| project.read(cx).csd().unwrap()), csd);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    assert_eq!(cx.read(|cx| project.read(cx).csd().unwrap()), csd);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop((project, shell));

    let mut view = welcome(cx);
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (shell, project) = workbench(&mut view);
    cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        let doc = history.document();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        assert_eq!(project.instruments()[0].arrangement_id, assignment);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        assert_eq!(project.csd().unwrap(), csd);
        let timing = doc.score_timing().unwrap();
        assert!(timing.tempo_enabled);
        assert_eq!(timing.tempo_points, tempo);
        assert_eq!(timing.meters, meters);
    });

    let stopped = temp.path().join("first.pcm");
    let player = capture(&shell, &mut view, &stopped);
    click(&mut view, "blue-play");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let started = view.update(|_, cx| {
            let player = player.read(cx);
            assert!(
                player.active(),
                "{}: {}",
                player.status(),
                player.messages()
            );
            player.elapsed().is_some()
        });
        if started {
            break;
        }
        assert!(Instant::now() < deadline, "waiting for playback progress");
        drive(&mut view);
    }
    click(&mut view, "blue-stop");
    let teardown = cx.read(|cx| {
        let player = player.read(cx);
        assert_eq!(player.status(), "Stopped");
        assert!(!player.active());
        player.generation.clone()
    });
    drop(teardown.lock().unwrap());

    let replay = temp.path().join("replay.pcm");
    capture(&shell, &mut view, &replay);
    click(&mut view, "blue-play");
    // Welcome now follows Electron's metered mixer default. Require a
    // genuine non-silent meter packet on replay as well as captured PCM.
    let mut signal = false;
    let (status, log, _) = finish_observing(&player, &mut view, 3., |meters| match meters {
        MeterObservation::Unavailable { .. } => {}
        MeterObservation::Data(frame) => {
            signal |= frame.lanes.iter().any(|lane| lane.peak > 0.01);
        }
        other => panic!("Expected metered replay, got {other:?}"),
    });
    assert!(signal, "No meter signal during replay: {log}");
    assert_eq!(status, "Finished", "{log}");
    let pcm = fs::read(&replay).unwrap();
    assert!(pcm.len() > 16);
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert!(
        pcm[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .any(|sample| f64::from_le_bytes(*sample).abs() > 0.01)
    );

    let output = temp.path().join("Composition.wav");
    render(cx, &mut view, &output);
    wait_until(&mut view, "WAV publication timed out", || output.is_file());
    let wave = fs::read(&output).unwrap();
    verify_wave(&wave);
    wait_for_render_worker(cx, &mut view);
    click(&mut view, "offline-dismiss");
    assert!(view.debug_bounds("offline-status").is_none());

    // Wait until the second real render has written and validated its staged
    // WAV. Holding publication makes the Cancel click independent of render speed.
    let (staged, arrived) = mpsc::channel();
    cx.update(|cx| {
        cx.global_mut::<Workers>().before_wave_publication = Some(Box::new(move |cancel| {
            staged.send(()).map_err(io::Error::other)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while !cancel.cancelled() {
                if Instant::now() >= deadline {
                    return Err(io::Error::other(
                        "Timed out waiting for the test to cancel.",
                    ));
                }
                thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        }));
    });
    let before = directory_entries(temp.path());
    let cancelled = temp.path().join("Cancelled.wav");
    render(cx, &mut view, &cancelled);
    wait_until(&mut view, "second render did not reach publication", || {
        arrived.try_recv().is_ok()
    });
    assert!(!cancelled.exists());
    click(&mut view, "offline-dismiss");
    wait_for_render_worker(cx, &mut view);
    click(&mut view, "offline-dismiss");
    assert!(view.debug_bounds("offline-status").is_none());
    assert!(!cancelled.exists());
    assert_eq!(directory_entries(temp.path()), before);
    assert_eq!(fs::read(&output).unwrap(), wave);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

fn wait_for_render_worker(cx: &TestAppContext, view: &mut VisualTestContext) {
    wait_until(view, "render cleanup timed out", || {
        cx.read(|cx| cx.global::<Workers>().active.is_empty())
    });
}

fn directory_entries(path: &Path) -> Vec<std::ffi::OsString> {
    let mut entries: Vec<_> = fs::read_dir(path)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    entries.sort();
    entries
}
