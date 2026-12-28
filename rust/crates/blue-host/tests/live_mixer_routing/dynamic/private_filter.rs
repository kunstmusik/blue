//! Cold Master Post insertion on one held Score note, with silent stereo capture.
use super::*;
use blue_data::project::ProjectOpcodeEdit;

fn paste_filter(doc: &ProjectDocument) -> MixerEdit {
    paste_from_xml(
        doc,
        include_str!("../../../../../fixtures/live-private-filter.blue"),
    )
}

fn paste_from_xml(doc: &ProjectDocument, xml: &str) -> MixerEdit {
    let mut study = ProjectDocument::default();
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn private_filter_cutoff_history_blends_fresh_state_before_the_retiring_tail() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let paste = paste_filter(&doc);
    edit(&mut doc, paste);
    audio.adopt(&doc, "insert 800", dry);

    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let changed = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![EffectEdit::Definition {
                name: "Post filter".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 BlueLibraryFixtureFilter ain1, 250\naout2 = ain2".into(),
                comments: String::new(),
            }],
        },
    );
    audio.adopt(&doc, "replace with 250", dry);
    let redo = doc.replay(&changed.inverse).unwrap();
    audio.adopt(&doc, "undo to 800", dry);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt(&doc, "redo to 250", dry);
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    audio.adopt(&doc, "remove", dry);

    verify_cutoffs(
        audio,
        &[Some(800.), Some(250.), Some(800.), Some(250.), None],
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn same_name_macro_scales_both_lanes_without_rebinding_the_private_filter() {
    use super::cold::set_orchestra;
    let mut doc = held(false);
    set_orchestra(&mut doc, "#define BlueLibraryFixtureFilter #0.5#");
    let xml = include_str!("../../../../../fixtures/live-private-filter.blue")
        .replace("ain1, 800", "ain1, 1500")
        .replace("xout aWet", "xout aWet * $BlueLibraryFixtureFilter")
        .replace("aout2 = ain2", "aout2 = ain2 * $BlueLibraryFixtureFilter");
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let paste = paste_from_xml(&doc, &xml);
    let added = edit(&mut doc, paste);
    audio.adopt(&doc, "install scaled filter", dry);
    let changed = set_orchestra(&mut doc, "#define BlueLibraryFixtureFilter #0.75#");
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let frame = audio.run.state().unwrap().sample_frames;
    let refused = master_windows(&mut audio.run, frame);
    doc.replay(&changed.inverse).unwrap();
    let redo = doc.replay(&added.inverse).unwrap();
    audio.adopt(&doc, "undo scaled filter", dry);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt(&doc, "restore scaled filter", dry);
    assert!(audio.changes[1].1 < refused && refused + RATE / 20 <= adoption(audio.changes[2].1));
    verify_scaled(audio, &[Some(1500.), None, Some(1500.)], 0.5);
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
    let [_, pasted, removed, ..] = audio.changes[..] else {
        panic!("missing routing history");
    };
    assert!(pasted.1 < refused && refused + RATE / 20 <= adoption(removed.1));
    verify_cutoffs(audio, &[Some(800.), None, Some(800.), None, Some(800.)]);
}

fn verify_cutoffs(audio: Capture, cutoffs: &[Option<f64>]) {
    verify_scaled(audio, cutoffs, 1.);
}

fn verify_scaled(audio: Capture, cutoffs: &[Option<f64>], gain: f64) {
    audio.run.stop().unwrap();
    let pcm = fs::read(&audio.path).unwrap();
    let (start, changes) = audio.changes.split_first().unwrap();
    assert_eq!(changes.len(), cutoffs.len());
    let end = changes.last().unwrap().1 + RATE / 20;
    let reference = dry_reference(&pcm, start.1, adoption(changes[0].1), start.2[0]);
    for n in start.1..adoption(changes[0].1) {
        assert!(
            (sample(&pcm, n, 0) - 2. * reference(n)).abs() < 1e-5,
            "dry at {n}"
        );
    }
    let mut active = None;
    for (index, (&(name, window, _), &cutoff)) in changes.iter().zip(cutoffs).enumerate() {
        let begin = adoption(window);
        let until = changes.get(index + 1).map_or(end, |next| adoption(next.1));
        assert!(until >= begin + RATE / 100, "{name} fade did not settle");
        // With no surviving successor at Master Post, the retiring tail runs
        // last. Keep its history and feed it the new filter's blended output.
        let mut retiring = active;
        active = cutoff.map(low_pass);
        for n in begin..until {
            let wet = ramp(n - begin);
            let mut right = reference(n);
            let mut x = 2. * right;
            if let Some(filter) = &mut active {
                x += wet * (gain * filter(x) - x);
                right += wet * (gain * right - right);
            }
            if let Some(filter) = &mut retiring {
                x += (1. - wet) * (gain * filter(x) - x);
                right += (1. - wet) * (gain * right - right);
            }
            assert!(
                (sample(&pcm, n, 1) - right).abs() < 1e-5,
                "{name} right at {n}"
            );
            let actual = sample(&pcm, n, 0);
            assert!(
                (actual - x).abs() < 1e-5,
                "{name} at {n} (+{}): {actual} vs {x}",
                n - begin
            );
        }
    }
}

pub(super) fn dry_reference(
    pcm: &[u8],
    start: usize,
    end: usize,
    dry: f64,
) -> impl Fn(usize) -> f64 + '_ {
    // At 440 Hz the original 50 ms window repeats after exactly 22 cycles.
    let period = RATE / 20;
    let reference = move |n: usize| sample(pcm, start + (n - start) % period, 1);
    let expected = 0.08 * dry * level(-6.) / std::f64::consts::SQRT_2;
    assert!((stereo_rms(pcm, start)[1] - expected).abs() < 1e-5);
    for n in start..end {
        assert!(
            (sample(pcm, n, 1) - reference(n)).abs() < 1e-5,
            "right at {n}"
        );
    }
    reference
}

// Independent second-order Butterworth recurrence, starting from silence.
pub(super) fn low_pass(cutoff: f64) -> impl FnMut(f64) -> f64 {
    let k = (std::f64::consts::PI * cutoff / RATE as f64).tan();
    let norm = 1. / (1. + std::f64::consts::SQRT_2 * k + k * k);
    let b = k * k * norm;
    let a1 = 2. * (k * k - 1.) * norm;
    let a2 = (1. - std::f64::consts::SQRT_2 * k + k * k) * norm;
    let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
    move |x| {
        let y = b * (x + 2. * x1 + x2) - a1 * y1 - a2 * y2;
        (x1, x2, y1, y2) = (x, x1, y, y1);
        y
    }
}
