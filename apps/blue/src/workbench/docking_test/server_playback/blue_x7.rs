//! BlueX7 voice edits on a running engine, measured in the captured PCM.
use super::{capture, click_transport, drive, editable, finish_observing, open_input};
use crate::{
    test_support::SINE,
    workbench::{Playback, Workbench},
};
use blue_data::project::{
    ArrangementEdit, BlueX7Edit, ChangeKind, MidiInputEdit, MidiKeyMapping, MidiVelocityMapping,
    ProjectDocument, ProjectOperation,
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

fn arrange(doc: &mut ProjectDocument, edit: ArrangementEdit) -> ChangeKind {
    let patch = doc.arrangement_patch(edit);
    doc.submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap()
        .kind
}

fn set(key: &str, value: i64) -> BlueX7Edit {
    BlueX7Edit::SetControl {
        key: key.into(),
        value,
    }
}

/// One unmodulated operator, so the capture is a sine whose level follows
/// `outputLevel` and whose pitch follows `frequencyCoarse`.
pub(super) fn project() -> String {
    let mut doc = ProjectDocument::default();
    let score = SINE
        .replace(
            "<csoundBeats>2</csoundBeats>",
            "<csoundBeats>6</csoundBeats>",
        )
        .replace(
            "<csoundBeats>4</csoundBeats>",
            "<csoundBeats>6</csoundBeats>",
        )
        .replace(
            "i1 0 2 440 0.2",
            "i2 0 2.6 220 100\ni2 2.8 2 220 100\ni2 5 1 220 100",
        );
    assert!(doc.load_xml(&score, "voice.blue", "voice").ok);
    single_operator(&mut doc);
    // bluex7.orc reserves release time with `xtratim`, up to 15 s, so a pass
    // without a render end finishes that much late.
    let mut range = doc.transport().unwrap().patch;
    range.range.end = 6.;
    doc.apply_transport(range).unwrap();
    doc.project().unwrap().checked_save_xml().unwrap()
}

/// Replace the first instrument with that voice, numbered 2.
pub(super) fn single_operator(doc: &mut ProjectDocument) {
    let generic = doc.instrument_targets()[0].id.clone();
    let ChangeKind::Arrangement(added) = arrange(doc, ArrangementEdit::AddBlueX7 {}) else {
        panic!("expected an arrangement change")
    };
    let target = added.target;
    arrange(doc, ArrangementEdit::Remove { target: generic });
    let mut edits = vec![
        set("common.algorithm", 32),
        set("common.feedback", 0),
        set("operator.1.outputLevel", 90),
        set("operator.1.velocitySensitivity", 0),
        set("operator.1.frequencyCoarse", 1),
        set("operator.1.detune", 0),
    ];
    edits.extend((2..=6).map(|op| set(&format!("operator.{op}.enabled"), 0)));
    edits.extend((0..4).map(|stage| BlueX7Edit::SetEnvelopePoint {
        operator: Some(0),
        stage,
        rate: 99,
        level: if stage == 3 { 0 } else { 99 },
    }));
    for edit in edits {
        let target = target.clone();
        let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit });
        // Some values already match the default voice.
        doc.submit(ProjectOperation::Arrangement(patch)).unwrap();
    }
}

/// The same single-operator voice at coarse ratio 3, as a DX7 dump.
fn voice_dump() -> Vec<u8> {
    let mut payload = vec![0; 155];
    for operator in payload[..126].chunks_mut(21) {
        operator[..7].fill(99);
        operator[20] = 7;
    }
    let first = &mut payload[105..126];
    first[16] = 90;
    first[18] = 3;
    payload[126..130].fill(99);
    payload[130..134].fill(50);
    payload[134] = 31;
    payload[136] = 1;
    payload[144] = 24;
    payload[145..].copy_from_slice(b"LIVE VOICE");
    let sum = payload.iter().copied().fold(0u8, u8::wrapping_add);
    let mut bytes = vec![0xf0, 0x43, 0, 0, 1, 0];
    bytes.append(&mut payload);
    bytes.extend([sum.wrapping_neg() & 127, 0xf7]);
    bytes
}

fn edit(shell: &Entity<Workbench>, cx: &mut VisualTestContext, edit: BlueX7Edit) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!("expected editable project")
            };
            let doc = project.read(cx).history().unwrap().document();
            let target = doc.instrument_targets()[0].id.clone();
            let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit });
            let command = ProjectOperation::Arrangement(patch).into();
            assert!(shell.apply_project_command(command, window, cx));
        })
    });
    cx.run_until_parked();
}

/// Left channel level and pitch over `seconds` of the capture.
pub(super) fn tone(path: &Path, seconds: std::ops::Range<f64>) -> (f64, f64) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let rate = f64::from(u32::from_le_bytes(bytes[8..12].try_into().unwrap()));
    let frames = bytes[16..].as_chunks::<16>().0;
    measure(
        &frames[(seconds.start * rate) as usize..(seconds.end * rate) as usize],
        rate,
    )
}

fn measure(frames: &[[u8; 16]], rate: f64) -> (f64, f64) {
    let left: Vec<_> = frames
        .iter()
        .map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()))
        .collect();
    let rms = (left.iter().map(|x| x * x).sum::<f64>() / left.len() as f64).sqrt();
    let rising: Vec<_> = (1..left.len())
        .filter(|&i| left[i - 1] < 0. && left[i] >= 0.)
        .collect();
    let hz = match rising[..] {
        [first, .., last] => (rising.len() - 1) as f64 * rate / (last - first) as f64,
        _ => 0.,
    };
    (rms, hz)
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn live_blue_x7_edits_reach_held_and_later_notes(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&project());
    let (shell, cx) = open_input(cx, input);
    let mut passes = vec![];
    for (name, live) in [("control.pcm", false), ("edited.pcm", true)] {
        let path = dir.path().join(name);
        let player = capture(&shell, cx, &path);
        click_transport(cx, "blue-play");
        let until = |cx: &mut VisualTestContext, at: f64| {
            let deadline = Instant::now() + Duration::from_secs(15);
            while cx.update(|_, cx| player.read(cx).elapsed().unwrap_or_default()) < at {
                cx.update(|_, cx| {
                    let player = player.read(cx);
                    assert!(player.active(), "{} {}", player.status(), player.messages());
                });
                assert!(Instant::now() < deadline, "waiting for {at}");
                drive(cx);
            }
        };
        if live {
            until(cx, 0.6);
            edit(&shell, cx, set("operator.1.outputLevel", 78));
            until(cx, 1.4);
            edit(&shell, cx, set("operator.1.frequencyCoarse", 2));
            until(cx, 3.6);
            let bytes = voice_dump();
            edit(&shell, cx, BlueX7Edit::ImportSysex { bytes, slot: None });
        }
        let (status, log, elapsed) = finish_observing(&player, cx, 7., |_| {});
        assert_eq!(status, "Finished", "{log}");
        assert!(elapsed > 5.8, "{elapsed} {log}");
        passes.push(
            [0.2..0.5, 1.0..1.3, 1.9..2.4, 3.0..3.5, 4.1..4.7, 5.2..5.8]
                .map(|window| tone(&path, window)),
        );
    }
    let [control, edited] = passes[..] else {
        panic!("two passes")
    };
    eprintln!("BlueX7 (RMS, Hz) control {control:?}\nBlueX7 (RMS, Hz) edited {edited:?}");
    let full = control[0].0;
    assert!(
        full > 0.01 && (control[0].1 - 220.).abs() < 5.,
        "{control:?}"
    );
    for (rms, hz) in control {
        assert!(
            (rms / full - 1.).abs() < 0.02 && (hz - control[0].1).abs() < 1.,
            "{control:?}"
        );
    }
    let base = control[0].1;
    let [before, level, pitch, next, imported, later] = edited;
    let near = |(rms, hz): (f64, f64), level: f64, pitch: f64| {
        assert!(
            (rms / level - 1.).abs() < 0.02 && (hz / pitch - 1.).abs() < 0.015,
            "expected ({level}, {pitch}), got ({rms}, {hz}) in {edited:?}"
        );
    };
    near(before, full, base);
    // The output level changes the held note.
    let quiet = level.0;
    assert!((0.2..0.5).contains(&(quiet / full)), "{edited:?}");
    near(level, quiet, base);
    // A next-note ratio leaves it alone and sounds from the next note.
    near(pitch, quiet, base);
    near(next, quiet, 2. * base);
    // An imported voice moves the held note's level but keeps its ratio.
    near(imported, full, 2. * base);
    near(later, full, 3. * base);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn live_blue_x7_edits_reach_powered_project_audio(cx: &mut TestAppContext) {
    use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers};

    // Keys send their frequency in p4 and velocity 100 in p5.
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&project(), "voice.blue", "keys").ok);
    let patch = doc.midi_input_patch(MidiInputEdit {
        key_mapping: Some(MidiKeyMapping::TuningCps),
        velocity_mapping: Some(MidiVelocityMapping::Constant),
        amp_constant: Some("100".into()),
        ..Default::default()
    });
    doc.submit(ProjectOperation::MidiInput(patch)).unwrap();
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("powered.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|window, cx| {
        window.activate_window();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let project = project.clone();
        let doc = project.read(cx).history().unwrap().document();
        let id = doc.instrument_targets()[0].id.clone();
        project.update(cx, |project, cx| {
            project.accept_selection(&crate::project::Target::Instrument(id), window, cx);
        });
    });
    cx.dispatch_action(crate::ShowVirtualKeyboard);
    cx.run_until_parked();
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active(), "{}", player.messages());
        player.clips_status().is_some_and(|s| s.input.ready())
    }) {
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready"
        );
        drive(cx);
    }
    let settled = |cx: &mut VisualTestContext| {
        let deadline = Instant::now() + Duration::from_millis(330);
        while Instant::now() < deadline {
            drive(cx);
        }
        cx.update(|_, cx| {
            let player = player.read(cx);
            assert!(player.active(), "{}", player.messages());
        });
        let bytes = fs::read(&pcm).unwrap();
        let rate = f64::from(u32::from_le_bytes(bytes[8..12].try_into().unwrap()));
        let frames = bytes[16..].as_chunks::<16>().0;
        measure(&frames[frames.len() - 8192..], rate)
    };
    let keystroke = || Keystroke {
        key: "z".into(),
        ..Default::default()
    };
    let press = |cx: &mut VisualTestContext| {
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke(),
            is_held: false,
            prefer_character_input: false,
        })
    };
    let release = |cx: &mut VisualTestContext| {
        cx.simulate_event(KeyUpEvent {
            keystroke: keystroke(),
        })
    };
    let piano = cx.debug_bounds("virtual-keyboard-piano").unwrap();
    cx.simulate_click(piano.center(), Modifiers::default());
    assert!(settled(cx).0 < 0.001);

    press(cx);
    let held = settled(cx);
    edit(&shell, cx, set("operator.1.outputLevel", 78));
    let level = settled(cx);
    edit(&shell, cx, set("operator.1.frequencyCoarse", 2));
    let pitch = settled(cx);
    release(cx);
    let released = settled(cx);
    press(cx);
    let next = settled(cx);
    release(cx);
    click_transport(cx, "blue-audio");

    eprintln!(
        "Powered BlueX7 (RMS, Hz): held {held:?}, level {level:?}, ratio {pitch:?}, \
         released {released:?}, next {next:?}"
    );
    assert!(held.0 > 0.01 && released.0 < 0.001);
    assert!((0.2..0.5).contains(&(level.0 / held.0)));
    assert!((level.1 / held.1 - 1.).abs() < 0.02);
    assert!((pitch.1 / held.1 - 1.).abs() < 0.02 && (pitch.0 / level.0 - 1.).abs() < 0.02);
    assert!((next.1 / held.1 - 2.).abs() < 0.04 && (next.0 / level.0 - 1.).abs() < 0.02);
}

/// A confirmed channel sample must follow the running line. Neither plateau
/// matches the saved control or the other plateau. Verify the actual signal too.
#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null capture"]
fn automated_blue_x7_tracks_rendered_plateaus_without_editing(cx: &mut TestAppContext) {
    use blue_data::project::AutomationEdit;
    const KEY: &str = "operator.1.outputLevel";
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&project(), "level.blue", "level").ok);
    let snapshot = doc.automation_snapshot();
    let parameter = snapshot
        .parameters
        .into_iter()
        .find(|p| p.name == KEY)
        .unwrap();
    let owner = parameter.owner;
    let id = parameter.id;
    let apply = |doc: &mut ProjectDocument, edit| {
        let patch = doc.automation_patch(snapshot.layers[0].id.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
    };
    apply(
        &mut doc,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    let points = doc
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
        .points;
    assert!(points.len() <= 1, "{points:?}");
    for (index, (time, value)) in [(0., 70.), (0.3, 55.), (2.5, 55.), (2.8, 84.), (6., 84.)]
        .into_iter()
        .enumerate()
    {
        let owner = owner.clone();
        let id = id.clone();
        let edit = if index < points.len() {
            AutomationEdit::MovePoint {
                owner,
                id,
                index,
                time,
                value,
            }
        } else {
            AutomationEdit::InsertPoint {
                owner,
                id,
                index,
                time,
                value,
            }
        };
        apply(&mut doc, edit);
    }
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    cx.dispatch_action(crate::ShowOrchestra);
    cx.run_until_parked();
    click_transport(cx, "tab-operators");
    let read = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let shell = shell.read(cx);
            shell
                .orchestra
                .as_ref()
                .unwrap()
                .read(cx)
                .blue_x7_display(KEY)
                .unwrap()
        })
    };
    assert_eq!(read(cx), 90);
    let path = dir.path().join("plateaus.pcm");
    let player = capture(&shell, cx, &path);
    click_transport(cx, "blue-play");
    let mut confirmed = [0; 2];
    let mut previous = None;
    let mut seen = std::collections::BTreeSet::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        drive(cx);
        let at = cx.read(|cx| player.read(cx).elapsed().unwrap_or_default());
        let displayed = read(cx);
        seen.insert(displayed);
        if let Some((timestamp, value)) = cx.read(|cx| player.read(cx).test_channel_sample())
            && previous != Some(timestamp)
        {
            previous = Some(timestamp);
            for (i, (window, expected)) in [(0.6..2.2, 55), (3.4..4.7, 84)].into_iter().enumerate()
            {
                if window.contains(&at) && value == expected as f64 && displayed == expected {
                    confirmed[i] += 1;
                }
            }
        }
        if at >= 4.8 {
            break;
        }
        cx.read(|cx| {
            let p = player.read(cx);
            assert!(
                p.active() && Instant::now() < deadline,
                "{} {} {at} {seen:?}",
                p.status(),
                p.messages()
            );
        });
    }
    let (status, log, _) = finish_observing(&player, cx, 7., |_| {});
    assert_eq!(status, "Finished", "{log}");
    assert_eq!(read(cx), 90);
    cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert_eq!(
            history
                .document()
                .project()
                .unwrap()
                .checked_save_xml()
                .unwrap(),
            xml
        );
    });
    let low = tone(&path, 0.8..1.9);
    let high = tone(&path, 3.4..4.6);
    eprintln!("Observed {seen:?}, confirmations {confirmed:?}, captured {low:?} {high:?}");
    assert!(low.0 > 0. && high.0 > low.0 * 2.);
    assert!((low.1 - 220.).abs() < 5. && (high.1 - 220.).abs() < 5.);
    assert!(confirmed.into_iter().all(|n| n >= 2), "{seen:?}");
}
