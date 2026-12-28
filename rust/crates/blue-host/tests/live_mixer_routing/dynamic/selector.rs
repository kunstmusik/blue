//! Labels never become media requests. Equal lengths distinguish comparison
//! by contents from length, and a change on one channel exposes a half-write.
use super::*;
use blue_data::project::BsbEdit;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn selector_and_gain_reach_the_same_held_score_without_opening_media() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let mut study = ProjectDocument::default();
    let xml = include_str!("../../../../../fixtures/live-selector.blue");
    assert!(study.load_xml(xml, "selector.blue", "donor").ok);
    let source = study.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let transfer = study.copy_effect(&source).unwrap();
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Pre,
        after: None,
        effect: doc.detached_effect_transfer(&transfer.xml()).unwrap(),
    };
    edit(&mut doc, paste);
    let key = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let controls = doc.effect_snapshot(&key).unwrap().interface.widgets;
    let effect = |label: &str, gain: Option<f64>| {
        let mut edits = vec![EffectEdit::Widget {
            edit: BsbEdit::SetText {
                widget: controls[2].id.clone(),
                value: label.into(),
            },
        }];
        if let Some(value) = gain {
            edits.push(EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget: controls[1].id.clone(),
                    value,
                },
            });
        }
        MixerEdit::EditEffect {
            target: key.clone(),
            edits,
        }
    };

    // Left is now derived from the half-amplitude right input. The two
    // controls adopt together, but only gain has a 10 ms ramp. The selector
    // alone must switch on exactly the confirmed frame.
    let scales = |gain: f64, selector: f64| [dry * 0.5 * gain * selector, dry];
    audio.adopt_stereo(&doc, "paste", scales(0.25, 1.));
    let [manual] = audio.run.confirmed_manual_gains() else {
        panic!("expected one gain port")
    };
    let manual = manual.clone();
    edit(&mut doc, effect("new.wav", None));
    audio.adopt_stereo(&doc, "label only", scales(0.25, 0.5));
    assert!(matches!(
        audio.run.write_manual_gain(&manual, 0.5),
        Err(DeliveryError::Fenced)
    ));
    let first = audio.changes[0].1;
    let switch = adoption(audio.changes[2].1);
    let changed = edit(&mut doc, effect("old.wav", Some(0.75)));
    audio.adopt_stereo(&doc, "both", scales(0.75, 1.));
    let undo = doc.replay(&changed.inverse).unwrap();
    audio.adopt_stereo(&doc, "undo", scales(0.25, 0.5));
    doc.replay(&undo.inverse).unwrap();
    audio.adopt_stereo(&doc, "redo", scales(0.75, 1.));
    let paired = [audio.changes[3], audio.changes[4], audio.changes[5]];
    let invalid = edit(&mut doc, effect("unavailable.wav", Some(0.125)));
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let frame = audio.run.state().unwrap().sample_frames;
    let refused = master_windows(&mut audio.run, frame);
    doc.replay(&invalid.inverse).unwrap();
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    audio.adopt(&doc, "remove", dry);
    doc.replay(&removed.inverse).unwrap();
    audio.adopt_stereo(&doc, "restore", scales(0.75, 1.));
    audio.verify_with(|pcm| {
        for n in switch - QUANTUM as usize..switch + QUANTUM as usize {
            let factor = if n < switch { 0.25 } else { 0.125 };
            assert!(
                (sample(pcm, n, 0) - factor * sample(pcm, n, 1)).abs() < 1e-5,
                "label at {n}"
            );
        }
        let forward = (0.25, 0.75, 0.5, 1.);
        let reverse = (0.75, 0.25, 1., 0.5);
        for ((name, window, _), (from, to, previous, selector)) in
            paired.into_iter().zip([forward, reverse, forward])
        {
            let begin = adoption(window);
            for n in begin - QUANTUM as usize..begin + RATE / 100 + QUANTUM as usize {
                let reference = first + (n - first) % (RATE / 20);
                let right = sample(pcm, reference, 1);
                let factor = if n < begin {
                    from * previous
                } else {
                    (from + (to - from) * ramp(n - begin)) * selector
                };
                for (lane, expected) in [right * factor, right].into_iter().enumerate() {
                    assert!(
                        (sample(pcm, n, lane) - expected).abs() < 1e-5,
                        "{name} frame {n} lane {lane}: expected {expected}"
                    );
                }
            }
        }
        for n in refused..refused + RATE / 20 {
            assert!(
                (sample(pcm, n, 0) - 0.75 * sample(pcm, n, 1)).abs() < 1e-5,
                "refusal at {n}"
            );
        }
    });
}
