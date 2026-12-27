//! Compare both delay tails across a single acknowledged Send retarget.
use super::*;
use blue_data::project::EffectEdit;
use blue_host::engine::{Curve, CurveKind};

fn study_delay(rate: u32) -> ProjectDocument {
    let xml = study_xml().replace("48000", &rate.to_string());
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "delay.blue", "delay").ok);
    let mut doc = save_mix(doc, MixerTap::Post);
    let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.5,
        },
    );
    apply_edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: sub.id,
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Stereo delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019".into(),
                comments: String::new(),
            }],
        },
    );
    reopen(&doc)
}

#[test]
fn saved_delay_needs_its_own_compiled_layout_before_spawn() {
    let doc = study_delay(RATE);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let owners = startup.dynamic_owners().unwrap();
    assert_eq!(owners.warm_placement(), Some((2, 0)));
    assert_eq!(startup.post_site, 5);
    assert!(startup.graph.chains[2].is_empty());
    assert_eq!(startup.graph.chains[1], [1024]);
    let config = || EngineConfig::new(PathBuf::new(), PathBuf::new());
    let (_, other) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(matches!(
        EngineSession::prepare_clips_with_routing(config(), &score, &other, &startup, 1, None),
        Err(EngineError::InvalidInput(_))
    ));
    for change in 0..4 {
        let mut wrong = startup.clone();
        match change {
            0 => wrong.post_site = 2,
            1 => wrong.graph.sends[0].destination = 2,
            2 => wrong.graph.chains.swap(1, 0),
            _ => wrong.csd_text.push(' '),
        }
        assert!(matches!(
            EngineSession::prepare_clips_with_routing(config(), &score, &plan, &wrong, 1, None),
            Err(EngineError::InvalidInput(_))
        ));
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_saved_pre_delay_drains_across_a_held_clip_retarget_and_restore() {
    let root = Capture::new();
    for rate in [44_100, RATE] {
        let mut doc = study_delay(rate);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let startup = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let foreign = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let path = format!("delay-{rate}.pcm");
        let mut session = EngineSession::prepare_clips_with_routing(
            root.config(&path),
            &score,
            &plan,
            &startup,
            1,
            None,
        )
        .unwrap();
        let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
        let ticket = session
            .reserve_clips(
                &[ClipLaunch {
                    track_key: low.track_key,
                    instance_id: low.instance_id,
                    entry: ClipEntry::FromStart,
                }],
                ClipGrid::Immediate,
                true,
            )
            .unwrap();
        let initial = applied(&mut session, ticket);
        let start = frame(&initial);
        let settle = |session: &mut EngineSession, at| {
            let state = state_after(session, at + 6400);
            check_held(&state, &initial, low);
            assert_eq!((state.sample_rate, state.ksmps), (f64::from(rate), 64));
        };
        settle(&mut session, start);
        let controls = session.confirmed_dynamic_routes().unwrap();
        let [send] = &*controls else {
            panic!("one manual Send")
        };
        let curve = Curve {
            kind: CurveKind::Linear,
            resolution: "-1".into(),
            points: vec![(0., 0.25), (1., 0.75)],
        };
        assert!(matches!(
            session.set_dynamic_mixer_automation(send, Some(curve)),
            Err(DeliveryError::Unsupported)
        ));
        let [source, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let target = source.post[0].id.clone();
        let destination = apply_edit(
            &mut doc,
            MixerEdit::SetSendDestination {
                target: target.clone(),
                destination: master.id,
            },
        );
        let amount = apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: target.clone(),
                amount: 0.375,
            },
        );
        let stale = doc.live_mixer_routing_update(&foreign).unwrap();
        assert!(matches!(
            session.publish_current_routing_and_effect(
                stale,
                Arc::new(AtomicU32::new(doc.revision()))
            ),
            Err(DeliveryError::InvalidInput(_))
        ));
        let change = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
            let at = adopt(
                session,
                doc,
                doc.live_mixer_routing_update(&startup).unwrap(),
                revision,
            );
            settle(session, at);
            at
        };
        let direct = change(&mut session, &doc, 1);
        assert!(matches!(
            session.write_dynamic_mixer_control(send, 0.125),
            Err(DeliveryError::Fenced)
        ));
        doc.replay(&amount.inverse).unwrap();
        doc.replay(&destination.inverse).unwrap();
        let restored = change(&mut session, &doc, 2);
        let bypass = apply_edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: sub.pre[0].id.clone(),
                enabled: false,
            },
        );
        let dry = change(&mut session, &doc, 3);
        doc.replay(&bypass.inverse).unwrap();
        let wet = change(&mut session, &doc, 4);
        let disabled = apply_edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
        let muted = change(&mut session, &doc, 5);
        doc.replay(&disabled.inverse).unwrap();
        let enabled = change(&mut session, &doc, 6);
        session.stop().unwrap();
        check_capture(
            &root.0.join(&path),
            rate,
            [start, direct, restored, dry, wet, muted, enabled],
        );
    }
}

fn check_capture(path: &Path, rate: u32, times: [u64; 7]) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), rate);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    let [start, direct, restored, dry, wet, muted, enabled] = times.map(|v| v as usize);
    let db = |v: f64| 10f64.powf(v / 20.);
    let rate = f64::from(rate);
    let ramp = (rate * 0.010).round() as usize - 1;
    for (lane, scale, seconds, gain) in [(0usize, 1., 0.013, 0.125), (1, 0.5, 0.019, -0.25)] {
        let sample =
            |at: usize| f64::from_le_bytes(frames[at][lane * 8..lane * 8 + 8].try_into().unwrap());
        let source = |at: usize| {
            let phase = std::f64::consts::TAU * 220. * (at - start) as f64 / rate;
            0.12 * scale * db(-3.) * db(-6.) * phase.sin()
        };
        // Measure the first wet sample independently of pitch periodicity.
        // The oscillator starts at zero. At 44.1 kHz the authored times
        // fall between samples; use the observed adjacent sample thereafter.
        let arrival = (start..start + 1200)
            .find(|&at| (sample(at) - source(at)).abs() > 1e-5)
            .unwrap();
        let lag = arrival - start - 1;
        let exact = seconds * rate;
        assert!(
            (lag as f64 - exact).abs() < 1.,
            "lane {lane}: {lag} vs {exact}"
        );
        let raw = |at: usize| {
            let mut expected = source(at);
            if (direct..restored).contains(&at) {
                expected *= 1.375;
            }
            if at >= start + lag && !(direct..restored).contains(&(at - lag)) {
                expected += source(at - lag) * 0.5 * db(-6.) * gain;
            }
            expected
        };
        let check = |at: usize, expected: f64| {
            let actual = sample(at);
            assert!(
                (actual - expected).abs() < 1e-4,
                "{rate} Hz lane {lane} at {at}: {actual} vs {expected}"
            );
        };
        // Blue corrects a topology step from the last output sample over
        // ten milliseconds. The delay keeps processing throughout.
        for at in start..dry {
            let mut expected = raw(at);
            for boundary in [direct, restored] {
                if (boundary..boundary + ramp).contains(&at) {
                    expected += (raw(boundary - 1) - raw(boundary))
                        * (1. - (at - boundary) as f64 / ramp as f64);
                }
            }
            check(at, expected);
        }
        for i in 3200..6000 {
            check(dry + i, source(dry + i) * (1. + 0.5 * db(-6.)));
            check(wet + i, raw(wet + i));
            check(muted + i, source(muted + i));
            check(enabled + i, raw(enabled + i));
        }
    }
}
