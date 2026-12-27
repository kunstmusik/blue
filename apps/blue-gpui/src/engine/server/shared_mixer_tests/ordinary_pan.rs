//! Live panning on one ordinary Score pass. Compare the complex amplitude
//! of each input in each output against the same note at startup.
use super::*;
use crate::history::ProjectHistory;
use blue_data::project::{MixerPanControl as Control, MixerPanMode as Mode};

fn project() -> ProjectDocument {
    // Hold two disjoint tones. Keep this study on the ordinary path.
    let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .replace("44100", "48000")
        .replace("<mixer>", r#"<mixer panningEnabled="true" panLawDb="-3">"#)
        .replace(
            "</arrangement>",
            "</arrangement><globalOrcSco><globalOrc>gkStudy init 0</globalOrc></globalOrcSco>",
        )
        .replace("0.16, 440", "0.16, 448\naSide poscil 0.08, 712")
        .replace("aTone, aTone * 0.5", "aTone, aSide")
        .replace("<csoundBeats>6", "<csoundBeats>8")
        .replace("i1 0 6", "i1 0 8");
    load(&xml, "ordinary-pan")
}

#[test]
fn shared_panner_settings_wait_while_ordinary_history_writes_mode_and_law() {
    for (mut doc, ordinary) in [(project(), true), (metered(MIXER), false)] {
        let (mut player, request) = built(&doc, !ordinary);
        assert_eq!(request.shared.is_none(), ordinary);
        assert!(request.mixer.is_none());
        player.position = Some(0.5);
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let mut delivery = live::Delivery::default();
        for (edit, expected) in [
            (
                MixerEdit::SetPanMode {
                    target,
                    mode: Mode::DualPan,
                },
                "gk_blue_pan_mode_0=2",
            ),
            (MixerEdit::SetPanLaw { db: -6. }, "gk_blue_score_pan_law=-6"),
            (
                MixerEdit::SetPanBoost { enabled: true },
                "gk_blue_score_pan_boost=1",
            ),
        ] {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            let notice = player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            let mut writes = Vec::new();
            delivery
                .record(&request.plan, &request.queue, &mut writes)
                .unwrap();
            if ordinary {
                assert_eq!(writes, [expected]);
                assert_eq!(notice, None);
            } else {
                assert!(writes.is_empty());
                assert!(notice.unwrap().contains("next Play"));
            }
        }
    }
}

// A 125 ms window contains an integer number of cycles of both tones.
// Reference phase to the whole pass, never to a particular edit boundary.
fn phasor(signal: &[f64], at: f64, hz: f64) -> [f64; 2] {
    let first = (at * RATE as f64).round() as usize;
    let count = RATE / 8;
    let mut v = [0.; 2];
    for (n, &sample) in signal[first..first + count].iter().enumerate() {
        let angle = std::f64::consts::TAU * hz * (first + n) as f64 / RATE as f64;
        let (s, c) = angle.sin_cos();
        v[0] += s * sample;
        v[1] += c * sample;
    }
    v.map(|value| 2. * value / count as f64)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn ordinary_pan_modes_preserve_stereo_phase_preview_history_and_recovery() {
    let mut history = ProjectHistory::new(project());
    let doc = history.document();
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let param = |control| {
        doc.mixer_control_parameter_id(&target, Some(control))
            .unwrap()
            .to_owned()
    };
    let position = param(Control::Position);
    let width = param(Control::Width);
    let left = param(Control::Left);
    let right = param(Control::Right);
    let preview = |doc: &ProjectDocument, player: &Player, id: &str, value| {
        player.preview(
            doc.document_id(),
            doc.revision(),
            vec![(target.clone(), id.to_owned(), value)],
        )
    };
    let set = |control, value| MixerEdit::SetPanValue {
        target: target.clone(),
        control,
        value,
    };
    let mode = |mode| MixerEdit::SetPanMode {
        target: target.clone(),
        mode,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("pan.pcm"));
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert!(request.shared.is_none() && request.mixer.is_none());
    let mut gesture = None;
    let mut step = 0;
    const STEP: f64 = 0.43;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if elapsed < STEP * f64::from(step + 1) || step >= 16 {
            return;
        }
        let doc = history.document();
        let edit = match step {
            0 => {
                gesture = Some(preview(doc, player, &position, 0.25).unwrap());
                None
            }
            1 => {
                drop(gesture.take().unwrap());
                assert!(!history.dirty());
                assert_eq!(history.undo_label(), None);
                None
            }
            2 => Some(mode(Mode::StereoPan)),
            3 => {
                gesture = Some(preview(doc, player, &width, 0.).unwrap());
                None
            }
            4 => Some(set(Control::Width, 0.)),
            5 | 6 => {
                history.travel(step == 6).unwrap().unwrap();
                assert_eq!(
                    player.reconcile(Some((
                        history.document(),
                        history.live_change(step == 5).unwrap()
                    ))),
                    None
                );
                None
            }
            7 => Some(MixerEdit::SetPanLaw { db: -6. }),
            8 => Some(mode(Mode::DualPan)),
            9 => {
                assert!(preview(doc, player, &left, 2.).is_none());
                let invalid = set(Control::Left, 2.);
                let patch = doc.mixer_patch(invalid.clone());
                let before = doc.revision();
                assert!(
                    history
                        .perform(ProjectOperation::Mixer(patch), invalid.label(), &[], None)
                        .is_err()
                );
                assert_eq!(history.document().revision(), before);
                None
            }
            10 => {
                gesture = Some(preview(doc, player, &left, 1.).unwrap());
                None
            }
            11 => Some(set(Control::Left, 1.)),
            12 => {
                gesture = Some(preview(doc, player, &right, 0.).unwrap());
                None
            }
            13 => Some(set(Control::Right, 0.)),
            14 => Some(MixerEdit::SetPanLaw { db: -3. }),
            15 => Some(MixerEdit::SetPanBoost { enabled: true }),
            _ => unreachable!(),
        };
        if let Some(edit) = edit {
            let label = edit.label();
            let patch = history.document().mixer_patch(edit);
            history
                .perform(ProjectOperation::Mixer(patch), label, &[], None)
                .unwrap()
                .unwrap();
            assert_eq!(history.undo_label(), Some(label));
            assert_eq!(
                player.reconcile(Some((
                    history.document(),
                    history.live_change(false).unwrap()
                ))),
                None
            );
            drop(gesture.take());
        }
        step += 1;
    });
    assert_eq!(step, 16);
    assert!(player.server.is_none() && player.generation.try_lock().is_ok());
    assert_eq!(history.document().mixer_snapshot().channels[0].id, target);
    let full = [[1., 0.], [0., 1.]];
    let mono = [[std::f64::consts::FRAC_1_SQRT_2; 2]; 2];
    let together = [[0., 0.], [1., 1.]];
    let swap = [[0., 1.], [1., 0.]];
    let boost = gain(3.);
    let expected = [
        full,
        [[1., 0.], [0., 0.5]],
        full,
        full,
        mono,
        mono,
        full,
        mono,
        [[0.5; 2]; 2],
        full,
        full,
        together,
        together,
        swap,
        swap,
        swap,
        [[0., boost], [boost, 0.]],
    ];
    for (input, hz) in [448., 712.].into_iter().enumerate() {
        let [s, c] = phasor(&stereo[input], 0.22, hz);
        close(s.hypot(c), [0.16, 0.08][input] * gain(-6.));
        for (index, matrix) in expected.iter().enumerate() {
            for (output, lane) in stereo.iter().enumerate() {
                let [a, b] = phasor(lane, STEP * index as f64 + 0.22, hz);
                let scale = matrix[output][input];
                let error = (a - scale * s).hypot(b - scale * c) / s.hypot(c);
                eprintln!(
                    "pan window {index}, {hz} Hz to {output}, gain {}, phase-sensitive error {error}",
                    a.hypot(b) / s.hypot(c)
                );
                assert!(
                    error < 0.002,
                    "window {index}, {hz} Hz to {output}: {error}"
                );
            }
        }
    }
}
