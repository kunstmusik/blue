//! Labels never become media requests. Equal lengths distinguish comparison
//! by contents from length, and a change on one channel exposes a half-write.
use super::*;
use blue_data::project::BsbEdit;

const KNOB: &str = include_str!("../../../../../fixtures/live-selector.blue");
const SLIDER: &str = include_str!("../../../../../fixtures/live-selector-slider.blue");

fn paste_selector(doc: &mut ProjectDocument, xml: &str) -> String {
    let mut study = ProjectDocument::default();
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
    edit(doc, paste);
    doc.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone()
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn selector_and_gain_reach_the_same_held_score_without_opening_media() {
    verify_selector(KNOB, 0.25, 0.75);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn horizontal_slider_and_selector_follow_the_same_score_clock() {
    verify_selector(SLIDER, 0.2, 0.8);
}

fn verify_selector(xml: &str, initial: f64, target: f64) {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let key = paste_selector(&mut doc, xml);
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
    audio.adopt_stereo(&doc, "paste", scales(initial, 1.));
    let [manual] = audio.run.confirmed_manual_gains() else {
        panic!("expected one gain port")
    };
    let manual = manual.clone();
    if xml == SLIDER {
        assert!(matches!(
            audio.run.write_manual_gain(&manual, 0.37),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    edit(&mut doc, effect("new.wav", None));
    audio.adopt_stereo(&doc, "label only", scales(initial, 0.5));
    assert!(matches!(
        audio.run.write_manual_gain(&manual, 0.5),
        Err(DeliveryError::Fenced)
    ));
    let first = audio.changes[0].1;
    let switch = adoption(audio.changes[2].1);
    let changed = edit(&mut doc, effect("old.wav", Some(target)));
    audio.adopt_stereo(&doc, "both", scales(target, 1.));
    let undo = doc.replay(&changed.inverse).unwrap();
    audio.adopt_stereo(&doc, "undo", scales(initial, 0.5));
    doc.replay(&undo.inverse).unwrap();
    audio.adopt_stereo(&doc, "redo", scales(target, 1.));
    let paired = [audio.changes[3], audio.changes[4], audio.changes[5]];
    let invalid = edit(&mut doc, effect("unavailable.wav", Some(0.1)));
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let frame = audio.run.state().unwrap().sample_frames;
    let refused = master_windows(&mut audio.run, frame);
    doc.replay(&invalid.inverse).unwrap();
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    audio.adopt(&doc, "remove", dry);
    doc.replay(&removed.inverse).unwrap();
    audio.adopt_stereo(&doc, "restore", scales(target, 1.));
    audio.verify_with(|pcm| {
        for n in switch - QUANTUM as usize..switch + QUANTUM as usize {
            let factor = if n < switch { initial } else { initial * 0.5 };
            assert!(
                (sample(pcm, n, 0) - factor * sample(pcm, n, 1)).abs() < 1e-5,
                "label at {n}"
            );
        }
        let forward = (initial, target, 0.5, 1.);
        let reverse = (target, initial, 1., 0.5);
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
                (sample(pcm, n, 0) - target * sample(pcm, n, 1)).abs() < 1e-5,
                "refusal at {n}"
            );
        }
    });
    verify_saved_mix(
        &doc.project().unwrap().checked_save_xml().unwrap(),
        scales(target, 1.),
    );
}

// A selector replaces left with a multiple of right. The second processor
// masks the first until the order changes. Use different gains so swapping
// only the strings or only the gains cannot pass this check.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn two_selector_copies_keep_their_values_when_the_last_writer_changes() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let scale = |factor: f64| [dry * 0.5 * factor, dry];
    let first = paste_selector(&mut doc, KNOB);
    audio.adopt_stereo(&doc, "original", scale(0.25));
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    let second = doc.mixer_snapshot().channels.pop().unwrap().pre[1]
        .id
        .clone();
    assert_ne!(first, second);
    audio.adopt_stereo(&doc, "duplicate", scale(0.25));
    let change = |doc: &mut ProjectDocument, key: &str, label: &str, amount: f64| {
        let widgets = doc.effect_snapshot(key).unwrap().interface.widgets;
        edit(
            doc,
            MixerEdit::EditEffect {
                target: key.to_owned(),
                edits: vec![
                    EffectEdit::Widget {
                        edit: BsbEdit::SetText {
                            widget: widgets[2].id.clone(),
                            value: label.into(),
                        },
                    },
                    EffectEdit::Widget {
                        edit: BsbEdit::SetValue {
                            widget: widgets[1].id.clone(),
                            value: amount,
                        },
                    },
                ],
            },
        );
    };
    change(&mut doc, &first, "new.wav", 0.75);
    audio.adopt_stereo(&doc, "edit masked original", scale(0.25));
    let stale = audio
        .run
        .confirmed_manual_gains()
        .iter()
        .find(|handle| handle.owner() == first)
        .unwrap()
        .clone();
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: first.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    audio.adopt_stereo(&doc, "expose original", scale(0.375));
    assert!(matches!(
        audio.run.write_manual_gain(&stale, 0.5),
        Err(DeliveryError::Fenced)
    ));
    let undo = doc.replay(&moved.inverse).unwrap();
    audio.adopt_stereo(&doc, "expose duplicate", scale(0.25));
    doc.replay(&undo.inverse).unwrap();
    audio.adopt_stereo(&doc, "return original", scale(0.375));

    let reference = audio.changes[0].1;
    let moves = [audio.changes[4], audio.changes[5], audio.changes[6]];

    // Coalesce two complete edits into the next graph revision.
    change(&mut doc, &first, "old.wav", 0.875);
    change(&mut doc, &second, "new.wav", 0.625);
    audio.adopt_stereo(&doc, "both owners", scale(0.875));
    let start = adoption(audio.changes.last().unwrap().1);
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target: first });
    audio.adopt_stereo(&doc, "hear second after removal", scale(0.3125));
    doc.replay(&removed.inverse).unwrap();
    audio.adopt_stereo(&doc, "restore original", scale(0.875));
    audio.verify_with(|pcm| {
        // Topology changes offset both outputs from their previous sample,
        // decaying over 10 ms. Derive both sides from the dry reference.
        let right = |n: usize| sample(pcm, reference + (n - reference) % (RATE / 20), 1);
        let forward = (0.25, 0.375);
        for ((name, window, _), (before, after)) in
            moves.into_iter().zip([forward, (0.375, 0.25), forward])
        {
            let frame = adoption(window);
            for (lane, prior, next) in [(0, before, after), (1, 1., 1.)] {
                let offset = right(frame - 1) * prior - right(frame) * next;
                for n in frame - QUANTUM as usize..frame + RATE / 100 + QUANTUM as usize {
                    let expected = if n < frame {
                        right(n) * prior
                    } else {
                        right(n) * next + offset * (1. - ramp(n - frame))
                    };
                    let actual = sample(pcm, n, lane);
                    assert!(
                        (actual - expected).abs() < 1e-5,
                        "{name} lane {lane} frame {n} at {frame}: {actual} vs {expected}"
                    );
                }
            }
        }
        for n in start - QUANTUM as usize..start + RATE / 100 + QUANTUM as usize {
            let factor = if n < start {
                0.375
            } else {
                0.75 + 0.125 * ramp(n - start)
            };
            for (lane, expected) in [factor * right(n), right(n)].into_iter().enumerate() {
                assert!(
                    (sample(pcm, n, lane) - expected).abs() < 1e-5,
                    "two-owner publication frame {n} lane {lane}"
                );
            }
        }
    });
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    verify_saved_mix(&xml, scale(0.875));
}
