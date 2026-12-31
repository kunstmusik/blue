use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn reopened_nested_sends_mix_parallel_taps_independently_on_a_held_clip() {
    // Source feeds Room directly through its saved Pre Send. Its main output
    // reaches Room twice more through Relay, which also feeds Master.
    let mut doc = saved_mix(MixerTap::Pre);
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, relay, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.id,
            destination: relay.id.clone(),
        },
    );
    apply_edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: relay.id.clone(),
            level: -9.,
        },
    );
    for (tap, amount) in [(MixerTap::Pre, 0.25), (MixerTap::Post, 0.625)] {
        apply_edit(
            &mut doc,
            MixerEdit::AddSend {
                channel: relay.id.clone(),
                tap,
                destination: room.id.clone(),
            },
        );
        let strip = &doc.mixer_snapshot().channels[2];
        let send = if tap == MixerTap::Pre {
            &strip.pre[0]
        } else {
            &strip.post[0]
        };
        apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount,
            },
        );
    }

    let mut doc = reopen(&doc);
    let relay = &doc.mixer_snapshot().channels[2];
    let ids = [&relay.pre[0].id, &relay.post[0].id];
    let root = Capture::new();
    let path = "nested.pcm";
    let (mut session, startup, low, initial) = start_saved(&doc, &root, path, Some(4));
    let controls = session.confirmed_dynamic_routes().unwrap();
    let sends = ids.map(|id| controls.iter().find(|c| &c.target().owner == id).unwrap());
    assert_eq!(sends.map(|s| s.target().amount), [0.25, 0.625]);
    assert_ne!(sends[0].target().token, sends[1].target().token);
    let first = frame(&initial);
    let settle = |session: &mut EngineSession, at| {
        check_held(&state_after(session, at + 12000), &initial, &low);
    };
    settle(&mut session, first);
    let mut windows = vec![(first, 0.25, 0.625)];
    for (index, amount, pre, post) in [
        (0, 0.75, 0.75, 0.625),
        (1, 0.125, 0.75, 0.125),
        (0, 0.25, 0.25, 0.125),
        (1, 0.625, 0.25, 0.625),
    ] {
        session
            .write_dynamic_mixer_control(sends[index], amount)
            .unwrap();
        let at = session.clips_state().unwrap().frame;
        settle(&mut session, at);
        windows.push((at, pre, post));
    }
    let mut publish = |doc: &ProjectDocument, revision| {
        let at = adopt(
            &mut session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        settle(&mut session, at);
        at
    };
    let bypass = apply_edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: ids[1].clone(),
            enabled: false,
        },
    );
    let off = publish(&doc, 1);
    doc.replay(&bypass.inverse).unwrap();
    let on = publish(&doc, 2);
    session.stop().unwrap();

    let file = root.0.join(path);
    let pcm = mono(&file);
    let bytes = fs::read(file).unwrap();
    assert_eq!(bytes.len(), 16 + pcm.len() * 16);
    let db = |level: f64| 10_f64.powf(level / 20.);
    let input = db(-3.);
    let output = input * db(-9.);
    let mix = |pre: f64, post: f64| output + db(-6.) * (0.375 + input * pre + output * post);
    for (at, pre, post) in windows {
        let measured = gain(&pcm, at + 4800, 220.) / (0.12 * db(-6.));
        let expected = mix(pre, post);
        assert!(
            (measured - expected).abs() < 1e-4,
            "at {at}: {measured} vs {expected}"
        );
    }

    // Closing removes only Relay's Post edge with a Master correction.
    // Undo opens that edge over five milliseconds without retriggering.
    let voice = |at: u64| {
        let phase = std::f64::consts::TAU * 220. * (at - first) as f64 / f64::from(RATE);
        0.12 * db(-6.) * phase.sin()
    };
    let full = mix(0.25, 0.625);
    let base = mix(0.25, 0.);
    let step = voice(off - 1) * full - voice(off) * base;
    let last = u64::from(RATE) / 100 - 1;
    for at in off - BLOCK..on + 4800 {
        let expected = if at < off {
            voice(at) * full
        } else if at < on {
            voice(at) * base + step * last.saturating_sub(at - off) as f64 / last as f64
        } else {
            let frames = ((at - on) / BLOCK + 1) * BLOCK;
            let gate = (frames as f64 / (0.005 * f64::from(RATE))).min(1.);
            voice(at) * (base + (full - base) * gate)
        };
        let right = 16 + at as usize * 16 + 8;
        let stereo = [
            pcm[at as usize],
            f64::from_le_bytes(bytes[right..right + 8].try_into().unwrap()),
        ];
        for (sample, level) in stereo.into_iter().zip([expected, expected * 0.5]) {
            assert!(
                (sample - level).abs() < 1e-5,
                "at {at}, off {off}, on {on}: {sample} vs {level}"
            );
        }
    }
}
