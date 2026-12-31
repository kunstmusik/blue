//! A direct stereo insert on a held note. Compare both processor memories
//! with independent recurrences at every frame, including live relocation.
use super::private_filter::{dry_reference, low_pass};
use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn stereo_filter_preserves_both_histories_on_move_and_restarts_after_removal() {
    let mut doc = held(false);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.id,
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Stereo filter".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 butterlp ain1, 800\naout2 butterlp ain2, 250".into(),
                comments: String::new(),
            }],
        },
    );
    let key = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    let stale = doc.live_mixer_routing_update(&audio.startup).unwrap();
    assert!(matches!(
        audio.run.publish_current_routing_and_effect(
            stale,
            Arc::new(AtomicU32::new(doc.revision() + 1))
        ),
        Err(DeliveryError::Fenced)
    ));
    audio.adopt(&doc, "insert", dry);
    // Source Post and Master Pre here have identical input. A reset,
    // repeated fade or one-block hole is observable despite the unity move.
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: key.clone(),
            channel: source.id,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    audio.adopt(&doc, "move", dry);
    doc.replay(&moved.inverse).unwrap();
    audio.adopt(&doc, "undo move", dry);
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    audio.adopt(&doc, "remove", dry);
    doc.replay(&removed.inverse).unwrap();
    audio.adopt(&doc, "restore", dry);
    assert_eq!(doc.mixer_snapshot().channels[1].pre[0].id, key);

    audio.run.stop().unwrap();
    let pcm = fs::read(&audio.path).unwrap();
    let [start, inserted, moved, back, removed, restored] = audio.changes[..] else {
        panic!("missing accepted transition");
    };
    let first = adoption(inserted.1);
    let retirement = adoption(removed.1);
    let restart = adoption(restored.1);
    assert!(
        first < adoption(moved.1)
            && adoption(moved.1) < adoption(back.1)
            && adoption(back.1) < retirement
    );
    assert!(retirement + RATE / 100 < restart);
    let reference = dry_reference(&pcm, start.1, first, dry);
    for (lane, cutoff) in [800., 250.].into_iter().enumerate() {
        let mut filter = low_pass(cutoff);
        let mut previous = 0.;
        let mut correction = 0.;
        for n in start.1..restored.1 + RATE / 20 {
            let input = reference(n) * if lane == 0 { 2. } else { 1. };
            let mut expected = if n < first {
                input
            } else {
                let wet = if n >= restart {
                    if n == restart {
                        filter = low_pass(cutoff);
                    }
                    ramp(n - restart)
                } else if n >= retirement {
                    1. - ramp(n - retirement)
                } else {
                    ramp(n - first)
                };
                input + wet * (filter(input) - input)
            };
            // A topology move adds one decaying Master offset from the
            // previous output sample, even across equal-level sites.
            if n >= adoption(moved.1) {
                let boundary = if n >= adoption(back.1) {
                    adoption(back.1)
                } else {
                    adoption(moved.1)
                };
                if n == boundary {
                    correction = previous - expected;
                }
                expected += correction * (1. - ramp(n - boundary));
            }
            previous = expected;
            let actual = sample(&pcm, n, lane);
            assert!(
                (expected - actual).abs() < 1e-5,
                "lane {lane} at {n} vs {first}/{retirement}/{restart}: {actual} vs {expected}"
            );
        }
    }
}
