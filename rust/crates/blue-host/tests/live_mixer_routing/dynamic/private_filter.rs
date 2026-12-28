//! Cold Master Post insertion on one held Score note, with silent stereo capture.
use super::*;
use blue_data::project::ProjectOpcodeEdit;

fn paste_filter(doc: &ProjectDocument) -> MixerEdit {
    let mut study = ProjectDocument::default();
    let xml = include_str!("../../../../../fixtures/live-private-filter.blue");
    assert!(study.load_xml(xml, "study.blue", "filter-source").ok);
    let key = study.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let effect = study.copy_effect(&key).unwrap();
    MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.last().unwrap().id.clone(),
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn private_filter_preserves_the_dry_lane_and_survives_refusal_and_history() {
    check_filter(held(false));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn private_filter_keeps_an_unused_subchannel_on_the_same_pass() {
    let mut doc = held(false);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut reopened = ProjectDocument::default();
    assert!(
        reopened
            .load_xml(&xml, "empty.blue", "unused-subchannel")
            .ok
    );
    assert_eq!(reopened.mixer_snapshot().channels.len(), 3);
    check_filter(reopened);
}

fn check_filter(mut doc: ProjectDocument) {
    let strips = |doc: &ProjectDocument| {
        doc.mixer_snapshot()
            .channels
            .into_iter()
            .map(|channel| (channel.id, channel.output_target))
            .collect::<Vec<_>>()
    };
    let initial = strips(&doc);
    let mut audio = Capture::start_with(&doc, level(-6.), false, true);
    let paste = paste_filter(&doc);
    edit(&mut doc, paste);
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let id = doc.effect_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    let dry = level(-6.);
    // Capture's ordinary waveform check assumes an instantaneous gain.
    // Check the full filter response ourselves, keeping its receipt checks.
    audio.adopt(&doc, "paste", dry);
    let changed = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![EffectEdit::Opcode {
                edit: ProjectOpcodeEdit::Edit {
                    id: id.clone(),
                    code: Some(
                        "aInput, kCutoff xin\naWet butterlp aInput, kCutoff\nxout aWet * 0.5"
                            .into(),
                    ),
                    name: None,
                    inputs: None,
                    out_types: None,
                    comments: None,
                },
            }],
        },
    );
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let frame = audio.run.state().unwrap().sample_frames;
    let refused = master_windows(&mut audio.run, frame);
    doc.replay(&changed.inverse).unwrap();

    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    audio.adopt(&doc, "remove", dry);
    let redo = doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.effect_opcode_state(&target).unwrap().opcodes[0].id, id);
    audio.adopt(&doc, "undo removal", dry);
    let undo = doc.replay(&redo.inverse).unwrap();
    audio.adopt(&doc, "redo removal", dry);
    doc.replay(&undo.inverse).unwrap();
    audio.adopt(&doc, "restore again", dry);

    assert_eq!(strips(&doc), initial);
    audio.run.stop().unwrap();
    let pcm = fs::read(audio.path).unwrap();
    let [start, pasted, removed, restored, redone, last] = audio.changes[..] else {
        panic!("unexpected routing history");
    };
    let sample = |frame: usize, lane: usize| {
        let i = 16 + frame * 16 + lane * 8;
        f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
    };
    // At 440 Hz the original 50 ms window repeats after exactly 22 cycles.
    let period = RATE / 20;
    let reference = |n: usize| sample(start.1 + (n - start.1) % period, 1);
    let expected = 0.08 * dry * level(-6.) / std::f64::consts::SQRT_2;
    assert!((stereo_rms(&pcm, start.1)[1] - expected).abs() < 1e-5);
    for n in start.1..last.1 + period {
        assert!((sample(n, 1) - reference(n)).abs() < 1e-5, "right at {n}");
    }
    let adoption = |window| window + RATE / 20 - RATE / 8;
    assert!(pasted.1 < refused && refused + period <= adoption(removed.1));
    // Predict each complete lifetime, including the first samples of
    // restoration, when retained state would differ from a fresh filter.
    for ((name, window, _), removal, end) in [
        (pasted, adoption(removed.1), adoption(restored.1)),
        (restored, adoption(redone.1), adoption(last.1)),
        (last, last.1 + period, last.1 + period),
    ] {
        let begin = adoption(window);
        verify_low_pass(
            name,
            begin,
            removal,
            end,
            |n| 2. * reference(n),
            |n| sample(n, 0),
        );
    }
    for n in start.1..adoption(pasted.1) {
        assert!(
            (sample(n, 0) - 2. * reference(n)).abs() < 1e-5,
            "dry at {n}"
        );
    }
}

// Independent second-order Butterworth recurrence, starting from silence.
// The dry/wet blend reaches unity on the last sample of the 10 ms fade.
fn verify_low_pass(
    name: &str,
    begin: usize,
    removal: usize,
    end: usize,
    input: impl Fn(usize) -> f64,
    left: impl Fn(usize) -> f64,
) {
    let k = (std::f64::consts::PI * 800. / RATE as f64).tan();
    let norm = 1. / (1. + std::f64::consts::SQRT_2 * k + k * k);
    let b = k * k * norm;
    let a1 = 2. * (k * k - 1.) * norm;
    let a2 = (1. - std::f64::consts::SQRT_2 * k + k * k) * norm;
    let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
    for n in begin..end {
        let x = input(n);
        let y = b * (x + 2. * x1 + x2) - a1 * y1 - a2 * y2;
        let ramp = |elapsed: usize| (elapsed as f64 / (RATE / 100 - 1) as f64).min(1.);
        let wet = if n < removal {
            ramp(n - begin)
        } else {
            1. - ramp(n - removal)
        };
        let expected = x + wet * (y - x);
        let actual = left(n);
        assert!(
            (actual - expected).abs() < 1e-5,
            "{name} at {n} (+{}): {actual} vs {expected}",
            n - begin
        );
        (x1, x2, y1, y2) = (x, x1, y, y1);
    }
}
