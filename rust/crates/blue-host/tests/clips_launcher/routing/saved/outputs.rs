use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn reverse_saved_outputs_sum_a_parallel_send_before_the_subchannel_fader() {
    // The saved Pre Send already feeds the first Subchannel at 0.375.
    // Place an empty bus between it and the two upstream main outputs.
    let mut doc = saved_mix(MixerTap::Pre);
    for _ in 0..3 {
        apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    }
    let [source, room, _empty, relay, entry, _master] =
        doc.mixer_snapshot().channels.try_into().unwrap();
    for (target, level) in [(relay.id.clone(), -9.), (entry.id.clone(), -12.)] {
        apply_edit(&mut doc, MixerEdit::SetChannelLevel { target, level });
    }
    for (target, destination) in [
        (source.id, entry.id.clone()),
        (entry.id, relay.id.clone()),
        (relay.id, room.id),
    ] {
        apply_edit(
            &mut doc,
            MixerEdit::SetOutput {
                target,
                destination,
            },
        );
    }

    let mut doc = reopen(&doc);
    let root = Capture::new();
    let path = "outputs.pcm";
    let (mut session, startup, low, initial) = start_saved(&doc, &root, path, Some(6));
    let first = frame(&initial);
    check_held(&state_after(&mut session, first + 12000), &initial, &low);
    let [_, _, _, relay, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let bypass = apply_edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: relay.id,
            destination: master.id,
        },
    );
    let mut publish = |doc: &ProjectDocument, revision| {
        let at = adopt(
            &mut session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        check_held(&state_after(&mut session, at + 12000), &initial, &low);
        at
    };
    let direct = publish(&doc, 1);
    doc.replay(&bypass.inverse).unwrap();
    let restored = publish(&doc, 2);
    session.stop().unwrap();

    let file = root.0.join(path);
    let left = mono(&file);
    let bytes = fs::read(file).unwrap();
    assert_eq!(bytes.len(), 16 + left.len() * 16);
    let db = |level: f64| 10_f64.powf(level / 20.);
    let main = db(-3.) * db(-12.) * db(-9.);
    let nested = (main + 0.375) * db(-6.);
    let separate = main + 0.375 * db(-6.);
    let tone = |at: u64| {
        let phase = std::f64::consts::TAU * 220. * (at - first) as f64 / f64::from(RATE);
        0.12 * db(-6.) * phase.sin()
    };
    // Compare every stereo frame with a single uninterrupted oscillator.
    // The main edge changes instantly. Only the final output receives a
    // ten-millisecond correction from the preceding sample at each receipt.
    for (start, end, previous, current) in [
        (first, direct, None, nested),
        (direct, restored, Some(nested), separate),
        (restored, restored + 12000, Some(separate), nested),
    ] {
        let offset = previous.map_or(0., |gain| tone(start - 1) * gain - tone(start) * current);
        let last = u64::from(RATE) / 100 - 1;
        for at in start..end {
            let correction = offset * last.saturating_sub(at - start) as f64 / last as f64;
            let expected = tone(at) * current + correction;
            let index = 16 + at as usize * 16 + 8;
            let right = f64::from_le_bytes(bytes[index..index + 8].try_into().unwrap());
            for (sample, level) in [(left[at as usize], expected), (right, expected * 0.5)] {
                assert!(
                    (sample - level).abs() < 1e-5,
                    "at {at} after {start}: {sample} vs {level}"
                );
            }
        }
    }
}
