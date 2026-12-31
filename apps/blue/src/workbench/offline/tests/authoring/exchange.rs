//! Desktop half of the exchange study. The paired Electron run is recorded
//! separately. Never open external project paths in this ordinary test.
mod lifecycle;

use super::{
    Entity, Path, PatternCell, PatternGridEdit, ProjectDocument, ProjectEditor, ProjectOperation,
    StructureEdit, TestAppContext, VisualTestContext, Workbench, fs, gpui, move_note, read,
    structure, submit, test_support, workbench,
};
use blue_data::project::{AudioClipSpeedMode, AutomationEdit, AutomationParameter};

const STUDY: &str = include_str!("../../../../../../../rust/fixtures/exchange-study.blue");

pub(super) fn recording(path: &Path) {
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
        audio_root: Some(root.canonicalize().unwrap()),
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
    edit_step_and_gain(view, shell, |p| p.id == "gain-id", 1.);
}

/// Both exchange studies add step 13 and change a gain point at beat two.
pub(super) fn edit_step_and_gain(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    matches_gain: impl Fn(&AutomationParameter) -> bool,
    value: f64,
) {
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
            .find(|p| matches_gain(p))
            .unwrap();
        let index = gain
            .points
            .iter()
            .position(|(beat, _)| *beat == 2.)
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
                index,
                time: 2.,
                value,
            },
        ))
    });
}

use super::{
    Workers, capture, click, directory_entries, drive, finish_observing, render,
    wait_for_render_worker, wait_until,
};
use std::{
    io,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn verify_audio(wave: &[u8]) -> usize {
    let (rate, samples) = test_support::interleaved_pcm16(wave);
    assert_eq!(rate, 48000);
    assert!((samples.len() / 2).abs_diff(192000) <= 64);
    let mut previous = 0;
    let mut prior_step = [f64::INFINITY; 2];
    // 120 BPM until beat two, then 60. Independent positive crossings in
    // 80 ms give a one-period tolerance. Bound each onset by one engine block.
    for (frame, length, hz, peak) in [
        (12000, 12000, 440., 0.06),
        (48000, 24000, 659.255, 0.12),
        (96000, 6000, 550., 0.105),
        (108000, 6000, 550., 0.10125),
        (120000, 6000, 550., 0.0975),
        (144000, 24000, 880., 0.125),
    ] {
        let silence_start = if previous == 0 { 0 } else { previous + 64 };
        assert!(
            samples[silence_start * 2..(frame - 64) * 2]
                .iter()
                .all(|v| *v == 0)
        );
        previous = frame + length;
        for channel in [0, 1] {
            assert!(
                samples[(frame - 64) * 2 + channel..(frame + 66) * 2]
                    .iter()
                    .step_by(2)
                    .any(|x| x.unsigned_abs() > 50)
            );
            assert!(
                samples[(previous - 66) * 2 + channel..(previous + 64) * 2]
                    .iter()
                    .step_by(2)
                    .any(|x| x.unsigned_abs() > 50),
                "truncated before {previous} in channel {channel}"
            );
            let part: Vec<_> = samples[(frame + 480) * 2 + channel..(frame + 4320) * 2]
                .iter()
                .step_by(2)
                .copied()
                .collect();
            let freq = part.windows(2).filter(|p| p[0] < 0 && p[1] >= 0).count() as f64 / 0.08;
            let measured = f64::from(part.iter().map(|n| n.unsigned_abs()).max().unwrap()) / 32768.;
            if hz == 550. {
                assert!(
                    measured < prior_step[channel],
                    "gain ramp flattened at {frame}"
                );
                prior_step[channel] = measured;
            }
            assert!(
                (freq - hz).abs() <= 12.5,
                "frame {frame} channel {channel}: {freq} Hz"
            );
            assert!(
                (measured - peak).abs() < 0.005,
                "frame {frame} channel {channel}: {measured}"
            );
        }
        let sign = if frame == 144000 { -1 } else { 1 };
        for pair in samples[(frame + 64) * 2..(previous - 64) * 2]
            .as_chunks::<2>()
            .0
        {
            assert!((i32::from(pair[0]) - sign * i32::from(pair[1])).abs() <= 1);
        }
    }
    assert!(samples[(previous + 64) * 2..].iter().all(|v| *v == 0));
    samples.len() / 2
}

fn saved_study(
    study: &str,
    cx: &mut TestAppContext,
    root: &Path,
) -> (
    VisualTestContext,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    String,
) {
    test_support::init(cx);
    cx.update(|cx| crate::recents::install_at(root.join("recent.json"), cx));
    recording(&root.join("source.wav"));
    let path = root.join("study.blue");
    fs::write(&path, study).unwrap();
    let (mut view, shell, project) = open(cx, &path);
    receiver_edits(&mut view, &shell);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = fs::read_to_string(&path).unwrap();
    read(&mut view, &project, |doc| {
        check(doc, true);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    });
    (view, shell, project, saved)
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null playback and disposable WAV only"]
fn exchanged_study_stop_replay_cancel_and_retry(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("study.blue");
    let (mut view, shell, project, saved) = saved_study(STUDY, cx, temp.path());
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

    let (status, log, _) = finish_observing(&player, &mut view, 5., |_| {});
    assert_eq!(status, "Finished", "{log}");
    let bytes = fs::read(&replay).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    assert!(
        bytes[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .any(|sample| f64::from_le_bytes(*sample).abs() > 0.01)
    );

    let output = temp.path().join("study.wav");
    cancel_before_publication(cx, &mut view, &output);
    render(cx, &mut view, &output);
    wait_until(&mut view, "retry did not publish", || output.is_file());
    wait_for_render_worker(cx, &mut view);
    verify_audio(&fs::read(&output).unwrap());
    click(&mut view, "offline-dismiss");
    // 880 Hz repeats exactly over the selected 0.125 s offset. Silence
    // outside the source range turns an incorrect origin into a missing attack.
    let source = temp.path().join("source.wav");
    let mut bytes = fs::read(&source).unwrap();
    bytes[44..44 + 6000 * 4].fill(0);
    bytes[44 + 30000 * 4..].fill(0);
    fs::write(&source, bytes).unwrap();
    let seek = temp.path().join("seek.wav");
    render(cx, &mut view, &seek);
    wait_until(&mut view, "seek control did not publish", || seek.is_file());
    wait_for_render_worker(cx, &mut view);
    verify_audio(&fs::read(&seek).unwrap());
    click(&mut view, "offline-dismiss");
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

fn cancel_before_publication(
    cx: &mut TestAppContext,
    view: &mut VisualTestContext,
    output: &Path,
) -> [Instant; 5] {
    use std::io::Write as _;
    // A pre-existing path is refused before staging. Simulate a competing
    // publisher arriving at the chosen destination while the render runs.
    let (staged, arrived) = mpsc::channel();
    let (cancel_seen, observed) = mpsc::channel();
    cx.update(|cx| {
        cx.global_mut::<Workers>().before_wave_publication = Some(Box::new(move |cancel| {
            staged.send(Instant::now()).map_err(io::Error::other)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while !cancel.cancelled() {
                if Instant::now() >= deadline {
                    return Err(io::Error::other(
                        "Timed out waiting for the test to cancel.",
                    ));
                }
                thread::sleep(Duration::from_millis(1));
            }
            cancel_seen.send(Instant::now()).map_err(io::Error::other)
        }));
    });

    let directory = output.parent().unwrap();
    let before = directory_entries(directory);
    let command = Instant::now();
    render(cx, view, output);
    let staged = loop {
        match arrived.try_recv() {
            Ok(time) => break time,
            Err(mpsc::TryRecvError::Disconnected) => panic!("render failed before publication"),
            Err(mpsc::TryRecvError::Empty) => {
                assert!(
                    command.elapsed() < Duration::from_secs(15),
                    "render did not reach publication"
                );
                drive(view);
            }
        }
    };
    assert!(!output.exists());
    fs::File::create_new(output)
        .unwrap()
        .write_all(b"sentinel")
        .unwrap();
    let cancel = Instant::now();
    click(view, "offline-dismiss");
    wait_for_render_worker(cx, view);
    let cleanup = Instant::now();
    let seen = observed
        .try_recv()
        .expect("worker did not see cancellation");
    click(view, "offline-dismiss");
    assert_eq!(
        cx.update(|cx| cx.global_mut::<Workers>().failed.take())
            .as_deref(),
        Some("Cancelled")
    );
    assert_eq!(fs::read(output).unwrap(), b"sentinel");
    fs::remove_file(output).unwrap();
    assert_eq!(directory_entries(directory), before);
    [command, staged, cancel, seen, cleanup]
}
