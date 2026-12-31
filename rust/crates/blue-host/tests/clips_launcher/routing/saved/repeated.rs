//! Saved Sends to one Subchannel share a destination, never a control or gate.
use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn reopened_same_tap_sends_keep_independent_levels_and_gates_on_a_held_clip() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        for meters in [None, Some(3)] {
            check_repeated(tap, meters);
        }
    }
}

fn check_repeated(tap: MixerTap, meters: Option<usize>) {
    let mut doc = saved_mix(tap);
    for _ in 0..3 {
        add_path(&mut doc, tap);
    }
    let ids = |doc: &ProjectDocument| {
        let source = &doc.mixer_snapshot().channels[0];
        let chain = if tap == MixerTap::Pre {
            &source.pre
        } else {
            &source.post
        };
        assert_eq!(chain.len(), 4);
        [0usize, 1, 2, 3].map(|i| chain[i].id.clone())
    };
    let amounts = [0.375, 0.875, 0., 0.125];
    let authored = ids(&doc);
    for (target, amount) in authored[1..].iter().zip(&amounts[1..]) {
        apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: target.clone(),
                amount: *amount,
            },
        );
    }
    apply_edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: authored[1].clone(),
            enabled: false,
        },
    );
    let mut doc = reopen(&doc);
    let restored = ids(&doc);
    let root = Capture::new();
    let path = "repeated.pcm";
    let (mut session, startup, low, initial) = start_saved(&doc, &root, path, meters);
    let controls = session.confirmed_dynamic_routes().unwrap();
    let sends = restored
        .each_ref()
        .map(|id| controls.iter().find(|c| &c.target().owner == id).unwrap());
    assert_eq!(sends.map(|s| s.target().amount), amounts);
    for (index, send) in sends.iter().enumerate() {
        assert_eq!(send.target().token, startup.graph.sends[index].token);
        assert_eq!(startup.graph.sends[index].enabled, index != 1);
        assert!(
            sends[..index]
                .iter()
                .all(|prior| prior.target().token != send.target().token)
        );
    }
    let start = frame(&initial);
    let settle = |session: &mut EngineSession, at| {
        check_held(&state_after(session, at + 9600), &initial, &low);
    };
    settle(&mut session, start);
    // Distinct deltas expose two entries accidentally writing one slot.
    // A bypassed path must remain silent even while its value changes.
    let mut windows = vec![(start, 0.5)];
    for (index, amount, sum) in [
        (3, 0.625, 1.0),
        (1, 0.25, 1.0),
        (2, 0.25, 1.25),
        (0, 0.125, 1.0),
        (0, 0.375, 1.25),
        (2, 0., 1.0),
        (1, 0.875, 1.0),
        (3, 0.125, 0.5),
    ] {
        session
            .write_dynamic_mixer_control(sends[index], amount)
            .unwrap();
        let at = session.clips_state().unwrap().frame;
        settle(&mut session, at);
        windows.push((at, sum));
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
    let enable = apply_edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: restored[1].clone(),
            enabled: true,
        },
    );
    let on = publish(&doc, 1);
    doc.replay(&enable.inverse).unwrap();
    let off = publish(&doc, 2);
    session.stop().unwrap();

    let file = root.0.join(path);
    let pcm = mono(&file);
    let bytes = fs::read(file).unwrap();
    assert_eq!(bytes.len(), 16 + pcm.len() * 16);
    let dry = 10_f64.powf(-3. / 20.);
    let room = 10_f64.powf(-6. / 20.);
    let wet = room * if tap == MixerTap::Pre { 1. } else { dry };
    for (at, sum) in windows {
        let measured = gain(&pcm, at + 4800, 220.) / (0.12 * room);
        let expected = dry + wet * sum;
        assert!(
            (measured - expected).abs() < 1e-4,
            "{tap:?} at {at}: {measured} vs {expected}"
        );
    }

    // Every sample from the last restored preview through Undo must keep
    // the original oscillator phase. Opening ramps only this Send over 5 ms.
    // Closing removes its edge immediately and corrects Master once over 10 ms.
    let voice = |at: u64| {
        let phase = std::f64::consts::TAU * 220. * (at - start) as f64 / f64::from(RATE);
        0.12 * room * phase.sin()
    };
    let base = dry + wet * 0.5;
    let extra = wet * 0.875;
    let step = voice(off - 1) * (base + extra) - voice(off) * base;
    for at in on - BLOCK..off + 4800 {
        let expected = if at < on {
            voice(at) * base
        } else if at < off {
            let frames = ((at - on) / BLOCK + 1) * BLOCK;
            let gate = (frames as f64 / (0.005 * f64::from(RATE))).min(1.);
            voice(at) * (base + extra * gate)
        } else {
            let last = u64::from(RATE) / 100 - 1;
            voice(at) * base + step * last.saturating_sub(at - off) as f64 / last as f64
        };
        let right = 16 + at as usize * 16 + 8;
        let stereo = [
            pcm[at as usize],
            f64::from_le_bytes(bytes[right..right + 8].try_into().unwrap()),
        ];
        for (sample, level) in stereo.into_iter().zip([expected, expected * 0.5]) {
            assert!(
                (sample - level).abs() < 1e-5,
                "{tap:?} at {at}, on {on}, off {off}: {sample} vs {level}"
            );
        }
    }
}
