//! Parallel paths distinguish placement even when the gain and fader commute.
use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_score_gain_follows_source_post_send_order_subchannel_taps_and_master_pre() {
    let mut doc = held(false);
    let dry = level(-6.);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let source_send = add_send(&mut doc, &source.id, MixerTap::Post, &room.id, 0.25);
    let room_send = add_send(&mut doc, &room.id, MixerTap::Pre, &master.id, 0.5);

    // Transfer the same automated effect used by the Master Post study.
    let mut library = held(false);
    paste(&mut library, 0.75, 0.25);
    let original = library.mixer_snapshot().channels.pop().unwrap();
    let xml = library.copy_effect(&original.post[0].id).unwrap().xml();

    // Relative to the Source fader: direct 1, Room output 1/4 and a
    // further 1/8 tapped before the Room fader. Master scales their sum.
    let total = 1.375;
    let initial = dry * total;
    // The pass keeps its original routing while only the gain changes.
    let mut audio = Capture::start_with(&doc, initial, false, true);
    let first = audio.changes[0].1;
    let mut revision = 1;
    let mut spans = Vec::new();
    for (name, channel, tap, before, affected) in [
        (
            "Source before Send",
            &source.id,
            MixerTap::Post,
            Some(source_send),
            total,
        ),
        ("Source after Send", &source.id, MixerTap::Post, None, 1.),
        (
            "Subchannel Pre",
            &room.id,
            MixerTap::Pre,
            Some(room_send),
            0.375,
        ),
        ("Subchannel Post", &room.id, MixerTap::Post, None, 0.25),
        ("Master Pre", &master.id, MixerTap::Pre, None, total),
    ] {
        let effect = doc.detached_effect_transfer(&xml).unwrap();
        let change = match before {
            Some(before) => MixerEdit::PasteEffectBefore {
                channel: channel.clone(),
                tap,
                before,
                effect,
            },
            None => MixerEdit::PasteEffect {
                channel: channel.clone(),
                tap,
                after: None,
                effect,
            },
        };
        let pasted = edit(&mut doc, change);
        let install = adopt(&doc, &mut audio, revision, true);
        assert!(audio.run.confirmed_inserted_gain().is_some());
        doc.replay(&pasted.inverse).unwrap();
        let retire = adopt(&doc, &mut audio, revision + 1, false);
        assert!(audio.run.confirmed_inserted_gain().is_none());
        spans.push((name, install, retire, affected));
        revision += 2;
    }

    audio.verify_with(|pcm| {
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        for (name, install, retire, affected) in spans {
            assert!(
                first + RATE / 20 <= install && install + RATE / 100 < retire && retire < 4 * RATE
            );
            // The held voice repeats every 50 ms. Scale only the paths
            // downstream of the insert, from the exact adoption sample.
            for frame in install..retire {
                let block = frame - frame % QUANTUM as usize;
                let gain = 0.75 - 0.125 * block as f64 / RATE as f64;
                let wet = ((frame - install) as f64 / (RATE / 100 - 1) as f64).min(1.);
                let ratio = 1. + affected / total * (gain - 1.) * wet;
                let reference = first + (frame - first) % (RATE / 20);
                for lane in 0..2 {
                    let expected = sample(reference, lane) * ratio;
                    let actual = sample(frame, lane);
                    assert!(
                        (actual - expected).abs() < 1e-6,
                        "{name} at {install}, lane {lane} frame {frame}: {actual} vs {expected}"
                    );
                }
            }
        }
    });
}
