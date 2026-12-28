use super::*;

// The fixture deliberately serializes the right parameter first. Bind the
// knobs by code and identity, then measure each lane independently.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn separate_lanes_share_one_processor_and_restore_the_other_preview_at_adoption() {
    let mut donor = ProjectDocument::default();
    let xml = include_str!("../../../../../../fixtures/mixer-stereo-gain.blue");
    assert!(donor.load_xml(xml, "pair.blue", "pair").ok);
    let original = donor.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let transfer = donor.copy_effect(&original).unwrap();
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let effect = doc.detached_effect_transfer(&transfer.xml()).unwrap();
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: master,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let key = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let knobs = doc.effect_snapshot(&key).unwrap().interface.widgets;
    let change = |index: usize, value| MixerEdit::EditEffect {
        target: key.clone(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue {
                widget: knobs[index].id.clone(),
                value,
            },
        }],
    };
    let levels = |l, r| [dry * l, dry * r];
    audio.adopt_stereo(&doc, "both ports", levels(0.75, 0.25));
    let install = audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    let [left, right] = audio.run.confirmed_manual_gains() else {
        panic!("expected two ports")
    };
    assert_eq!(left.owner(), key);
    assert_eq!(right.owner(), key);
    assert_ne!(
        left.binding().parameter_id(),
        right.binding().parameter_id()
    );
    assert_eq!((left.amount(), right.amount()), (0.75, 0.25));
    let (left, right) = (left.clone(), right.clone());
    let mut windows = Vec::new();
    let mut listen = |audio: &mut Capture, stage, pair| {
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let start = master_windows(&mut audio.run, state.sample_frames);
        windows.push((stage, start, pair));
    };
    audio.run.write_manual_gain(&right, 0.9).unwrap();
    listen(&mut audio, "right preview", levels(0.75, 0.9));
    audio.run.write_manual_gain(&right, right.amount()).unwrap();
    listen(&mut audio, "right cancel", levels(0.75, 0.25));
    audio.run.write_manual_gain(&left, 0.125).unwrap();
    listen(&mut audio, "left preview", levels(0.125, 0.25));
    let changed = edit(&mut doc, change(2, 0.5));
    audio.adopt_stereo(&doc, "commit right", levels(0.75, 0.5));
    let adoption = audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    for old in [&left, &right] {
        assert!(matches!(
            audio.run.write_manual_gain(old, 1.),
            Err(DeliveryError::Fenced)
        ));
    }
    let disabled = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    audio.adopt(&doc, "bypass both", dry);
    assert!(audio.run.confirmed_manual_gains().is_empty());
    doc.replay(&disabled.inverse).unwrap();
    audio.adopt_stereo(&doc, "enable both", levels(0.75, 0.5));
    doc.replay(&changed.inverse).unwrap();
    audio.adopt_stereo(&doc, "undo right", levels(0.75, 0.25));
    edit(&mut doc, change(1, 0.375));
    audio.adopt_stereo(&doc, "commit left", levels(0.375, 0.25));
    let first = audio.changes[0].1;
    audio.changes.extend(windows);
    audio.verify_with(|pcm| {
        let last = RATE / 100 - 1;
        for (lane, (from, to)) in [(0.125, 0.75), (0.25, 0.5)].into_iter().enumerate() {
            let sample = |frame: usize| {
                let i = 16 + frame * 16 + lane * 8;
                f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
            };
            // Compare the first audible contribution during the 10 ms
            // native dry-to-wet admission fade, including its endpoints.
            for i in 0..=last {
                let frame = install + i;
                let reference = first + (frame - first) % (RATE / 20);
                let amount = [0.75, 0.25][lane];
                let mix = i as f64 / last as f64;
                let expected = sample(reference) * (1. + (amount - 1.) * mix);
                assert!(
                    (sample(frame) - expected).abs() < 1e-5,
                    "initial lane {lane} frame {frame}: {} vs {expected}",
                    sample(frame)
                );
            }
            for i in 0..=last {
                let frame = adoption + i;
                let reference = first + (frame - first) % (RATE / 20);
                let expected = sample(reference) * (from + (to - from) * (i as f64 / last as f64));
                assert!(
                    (sample(frame) - expected).abs() < 1e-5,
                    "stereo adoption lane {lane} frame {frame}: {} vs {expected}",
                    sample(frame)
                );
            }
        }
    });
}
