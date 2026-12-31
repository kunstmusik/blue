//! Check saved stereo delay history across Send and processor changes.
use super::*;
use blue_data::project::EffectEdit;
use blue_host::engine::{Curve, CurveKind};

fn study_delay(rate: u32) -> ProjectDocument {
    study_delay_at_reference(rate, 1)
}

fn study_delay_at_reference(rate: u32, full_scale: u32) -> ProjectDocument {
    let xml = study_xml().replace("48000", &rate.to_string()).replace(
        "<zeroDbFS>1</zeroDbFS>",
        &format!("<zeroDbFS>{full_scale}</zeroDbFS>"),
    );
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
        let (mut session, low, initial) = launch_delay(&root, &path, &score, &plan, &startup);
        let start = frame(&initial);
        let settle = |session: &mut EngineSession, at| {
            let state = state_after(session, at + 6400);
            check_held(&state, &initial, &low);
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

fn launch_delay(
    root: &Capture,
    path: &str,
    score: &blue_data::project::PreparedClipScore,
    plan: &blue_data::project::EnginePlan,
    startup: &blue_data::project::LiveMixerRoutingStartup,
) -> (EngineSession, PreparedClip, ClipEffect) {
    let mut config = root.config(path);
    if let Some(map) = &score.startup.meter_binding_map {
        let keys = map
            .entries
            .iter()
            .map(|e| e.csd_key.as_str())
            .collect::<Vec<_>>();
        config.shared_meters = Some(format!("1:2:{}", keys.join(",")));
    }
    let mut session =
        EngineSession::prepare_clips_with_routing(config, score, plan, startup, 1, None).unwrap();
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
    (session, low.clone(), initial)
}

fn to_master(doc: &mut ProjectDocument) -> blue_data::project::ProjectChange {
    let [_, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        doc,
        MixerEdit::MoveEntryTo {
            target: sub.pre[0].id.clone(),
            channel: master.id,
            tap: MixerTap::Post,
            index: 0,
        },
    )
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_saved_subchannel_delay_keeps_both_tails_at_master_post_and_on_undo() {
    let root = Capture::new();
    let path = "move.pcm";
    let mut doc = study_delay(RATE);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let (mut session, low, initial) = launch_delay(&root, path, &score, &plan, &startup);
    let controls = session.confirmed_dynamic_routes().unwrap();
    let start = frame(&initial);
    state_after(&mut session, start + 6400);
    let change = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
        let at = adopt(
            session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        assert_eq!(at % BLOCK, 0);
        let state = state_after(session, at + 6400);
        check_held(&state, &initial, &low);
        let current = session.confirmed_dynamic_routes().unwrap();
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].target(), controls[0].target());
        at as usize
    };
    let moved = to_master(&mut doc);
    let at_master = change(&mut session, &doc, 1);
    doc.replay(&moved.inverse).unwrap();
    let back = change(&mut session, &doc, 2);
    session.stop().unwrap();
    check_movement(&root.0.join(path), start, at_master, back);
}

fn check_movement(path: &Path, start: u64, at_master: usize, back: usize) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    assert!(at_master + 3200 <= back && back + 3200 <= frames.len());
    let sub = 10f64.powf(-6. / 20.);
    let master = 10f64.powf(-6. / 20.);
    let source = 0.12 * 10f64.powf(-3. / 20.);
    let at_post = |n| (at_master..back).contains(&n);
    for (lane, scale, lag, gain) in [(0usize, 1., 624, 0.125), (1, 0.5, 912, -0.25)] {
        let tone = |n: usize| {
            let phase =
                std::f64::consts::TAU * 220. * (n - start as usize) as f64 / f64::from(RATE);
            source * scale * phase.sin()
        };
        for boundary in [at_master, back] {
            // After ten milliseconds the transition correction is over.
            // Until the 13/19 ms delay elapses, every wet sample must
            // still have entered through the previous placement.
            let mut tail_peak = 0_f64;
            for (n, frame) in frames
                .iter()
                .enumerate()
                .take(boundary + 3200)
                .skip(boundary + 480)
            {
                let input = if at_post(n - lag) {
                    (1. + 0.5 * sub) * master
                } else {
                    0.5
                };
                let (dry, output) = if at_post(n) {
                    (0., 1.)
                } else {
                    (tone(n) * master, sub * master)
                };
                let wet = tone(n - lag) * input * gain * output;
                let actual = f64::from_le_bytes(frame[lane * 8..lane * 8 + 8].try_into().unwrap());
                assert!(
                    (actual - dry - wet).abs() < 1e-4,
                    "lane {lane} at {n}, boundary {boundary}: {actual} vs {}",
                    dry + wet
                );
                if n < boundary + lag {
                    tail_peak = tail_peak.max((actual - dry).abs());
                }
            }
            assert!(tail_peak > 0.001, "lost lane {lane} at {boundary}");
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn moving_cannot_reenable_the_confirmed_bypassed_delay() {
    let root = Capture::new();
    let mut doc = study_delay(RATE);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let (mut session, low, initial) = launch_delay(&root, "refusal.pcm", &score, &plan, &startup);
    let target = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: target.clone(),
        enabled,
    };
    apply_edit(&mut doc, switch(false));
    let disabled = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    state_after(&mut session, disabled + 6400);
    // Re-enable in the document only. The host still owns a bypassed
    // processor and must refuse the combined switch and move.
    let enabled = apply_edit(&mut doc, switch(true));
    let moved = to_master(&mut doc);
    let publish = |session: &mut EngineSession, doc: &ProjectDocument| {
        session.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    assert!(matches!(
        publish(&mut session, &doc),
        Err(DeliveryError::Unsupported)
    ));
    doc.replay(&moved.inverse).unwrap();
    let disabled_again = doc.replay(&enabled.inverse).unwrap();
    assert!(publish(&mut session, &doc).unwrap().is_none());
    doc.replay(&disabled_again.inverse).unwrap();
    let restored = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    state_after(&mut session, restored + 6400);
    to_master(&mut doc);
    let at = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        3,
    );
    check_held(&state_after(&mut session, at + 6400), &initial, &low);
    session.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn removing_and_undoing_a_saved_delay_twice_starts_fresh_stereo_echoes() {
    let root = Capture::new();
    let path = "retired.pcm";
    let mut doc = study_delay(RATE);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let (mut session, low, initial) = launch_delay(&root, path, &score, &plan, &startup);
    let start = frame(&initial);
    let controls = session.confirmed_dynamic_routes().unwrap();
    state_after(&mut session, start + 6400);
    let target = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    let removal = apply_edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    let publish = |session: &mut EngineSession, doc: &ProjectDocument, desired| {
        session.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(desired)),
        )
    };
    // Superseded removal must not retire the original owner. Its Undo
    // still matches the sounding graph and takes no audio revision.
    assert!(matches!(
        publish(&mut session, &doc, doc.revision() + 1),
        Err(DeliveryError::Fenced)
    ));
    let redo = doc.replay(&removal.inverse).unwrap();
    assert!(
        publish(&mut session, &doc, doc.revision())
            .unwrap()
            .is_none()
    );
    let change = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
        let at = adopt(
            session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        assert_eq!(at % BLOCK, 0);
        let state = state_after(session, at + 6400);
        check_held(&state, &initial, &low);
        let current = session.confirmed_dynamic_routes().unwrap();
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].target(), controls[0].target());
        at as usize
    };
    let removed = doc.replay(&redo.inverse).unwrap();
    let off = change(&mut session, &doc, 1);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[1].pre[0].id, target);
    let on = change(&mut session, &doc, 2);

    let bypass = apply_edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    assert!(matches!(
        publish(&mut session, &doc, doc.revision()),
        Err(DeliveryError::InvalidInput(_))
    ));
    doc.replay(&bypass.inverse).unwrap();
    assert!(
        publish(&mut session, &doc, doc.revision())
            .unwrap()
            .is_none()
    );

    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for edit in [
        MixerEdit::SetChannelGates {
            target: master.id,
            muted: Some(true),
            solo: None,
        },
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.75,
        },
    ] {
        let moved = to_master(&mut doc);
        let held = doc.live_mixer_routing_update(&startup).unwrap();
        let revision = doc.revision();
        let concurrent = apply_edit(&mut doc, edit);
        assert!(matches!(
            publish(&mut session, &doc, doc.revision()),
            Err(DeliveryError::InvalidInput(_))
        ));
        // No stale move or partial Undo may retry the declined placement.
        assert!(matches!(
            session.publish_current_routing_and_effect(held, Arc::new(AtomicU32::new(revision))),
            Err(DeliveryError::InvalidInput(_))
        ));
        doc.replay(&concurrent.inverse).unwrap();
        assert!(matches!(
            publish(&mut session, &doc, doc.revision()),
            Err(DeliveryError::Rejected(_))
        ));
        doc.replay(&moved.inverse).unwrap();
        assert!(
            publish(&mut session, &doc, doc.revision())
                .unwrap()
                .is_none()
        );
    }
    let moved = to_master(&mut doc);
    assert_eq!(doc.mixer_snapshot().channels[2].post[0].id, target);
    assert!(matches!(
        publish(&mut session, &doc, doc.revision() + 1),
        Err(DeliveryError::Fenced)
    ));
    let at_master = change(&mut session, &doc, 3);
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[1].pre[0].id, target);
    let back = change(&mut session, &doc, 4);

    let removed = apply_edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    let off_again = change(&mut session, &doc, 5);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[1].pre[0].id, target);
    let on_again = change(&mut session, &doc, 6);
    session.stop().unwrap();
    let capture = root.0.join(path);
    check_movement(&capture, start, at_master, back);
    check_retirement(&capture, start as usize, [(off, on), (off_again, on_again)]);
}

fn check_retirement(path: &Path, start: usize, cycles: [(usize, usize); 2]) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    let sub = 10f64.powf(-6. / 20.);
    let source = 0.12 * 10f64.powf((-3. - 6.) / 20.);
    for (lane, scale, lag, gain) in [(0usize, 1., 624, 0.125), (1, 0.5, 912, -0.25)] {
        let tone = |n: usize| {
            let phase = std::f64::consts::TAU * 220. * (n - start) as f64 / f64::from(RATE);
            source * scale * phase.sin()
        };
        let sample =
            |n: usize| f64::from_le_bytes(frames[n][lane * 8..lane * 8 + 8].try_into().unwrap());
        let ramp = |elapsed: usize| elapsed.min(479) as f64 / 479.;
        for (off, on) in cycles {
            assert!(on > off + lag && off > start + lag + 1024 && frames.len() > on + 3200);
            // Before retirement the delay is already full. After the
            // second fade the new line must be empty until its exact lag.
            for n in off - 1024..on + 3200 {
                let wet = if n < off {
                    1.
                } else if n < on {
                    1. - ramp(n - off)
                } else {
                    ramp(n - on)
                };
                let echo = if (on..on + lag).contains(&n) {
                    0.
                } else {
                    gain * tone(n - lag)
                };
                let dry = tone(n);
                let expected = dry + 0.5 * sub * (dry + wet * (echo - dry));
                assert!(
                    (sample(n) - expected).abs() < 1e-4,
                    "lane {lane} at {n} off {off} on {on}: {} vs {expected}",
                    sample(n)
                );
            }
            let first = (on + 480..on + lag + 16)
                .find(|&n| (sample(n) - tone(n)).abs() > 1e-4)
                .unwrap();
            assert!(
                (on + lag..=on + lag + 6).contains(&first),
                "lane {lane} first echo at {}",
                first - on
            );
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn refused_delay_removal_or_restore_requires_returning_to_confirmed_presence() {
    let root = Capture::new();
    for restoring in [false, true] {
        let mut doc = study_delay(RATE);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let startup = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let foreign = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let path = if restoring {
            "reject-restore.pcm"
        } else {
            "reject-remove.pcm"
        };
        let (mut session, low, initial) = launch_delay(&root, path, &score, &plan, &startup);
        state_after(&mut session, frame(&initial) + 6400);
        let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let remove = || MixerEdit::RemoveEntry {
            target: room.pre[0].id.clone(),
        };
        let removed = apply_edit(&mut doc, remove());
        let next = if restoring {
            let off = adopt(
                &mut session,
                &doc,
                doc.live_mixer_routing_update(&startup).unwrap(),
                1,
            );
            state_after(&mut session, off + 6400);
            doc.replay(&removed.inverse).unwrap();
            2
        } else {
            1
        };
        let held = doc.live_mixer_routing_update(&startup).unwrap();
        let original_revision = doc.revision();
        let publish = |session: &mut EngineSession, doc: &ProjectDocument| {
            session.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
        };
        let amount = apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: source.post[0].id.clone(),
                amount: 0.375,
            },
        );
        assert!(matches!(
            publish(&mut session, &doc),
            Err(DeliveryError::InvalidInput(_))
        ));
        // Even the earlier, individually valid candidate cannot reach the
        // engine after the current revision has been refused.
        assert!(matches!(
            session.publish_current_routing_and_effect(
                held,
                Arc::new(AtomicU32::new(original_revision))
            ),
            Err(DeliveryError::InvalidInput(_))
        ));
        doc.replay(&amount.inverse).unwrap();
        assert!(matches!(
            publish(&mut session, &doc),
            Err(DeliveryError::Unsupported)
        ));

        // Restore the actual receipt. Only a full proposal clears the fence.
        let reset = if restoring {
            apply_edit(&mut doc, remove())
        } else {
            doc.replay(&removed.inverse).unwrap()
        };
        assert!(
            session
                .publish_current_routing_and_effect(
                    doc.live_mixer_routing_gates(&startup).unwrap(),
                    Arc::new(AtomicU32::new(doc.revision()))
                )
                .unwrap()
                .is_none()
        );
        let retry = doc.replay(&reset.inverse).unwrap();
        assert!(matches!(
            publish(&mut session, &doc),
            Err(DeliveryError::Unsupported)
        ));
        let reset = doc.replay(&retry.inverse).unwrap();
        assert!(publish(&mut session, &doc).unwrap().is_none());
        doc.replay(&reset.inverse).unwrap();
        // A candidate from an independent startup cannot consume the
        // matching revision of this session.
        assert!(matches!(
            session.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&foreign).unwrap(),
                Arc::new(AtomicU32::new(doc.revision()))
            ),
            Err(DeliveryError::InvalidInput(_))
        ));
        // A delivery copy resolved outside the worker is spent, even
        // with the correct binding and current revision. Its rejection
        // must leave the original proposal usable at the same revision.
        let mut spent = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(!spent.dynamic_routes_resolved());
        spent
            .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
            .unwrap();
        assert!(spent.dynamic_routes_resolved());
        assert!(matches!(
            session.publish_current_routing_and_effect(
                spent,
                Arc::new(AtomicU32::new(doc.revision()))
            ),
            Err(DeliveryError::InvalidInput(_))
        ));
        let at = adopt(
            &mut session,
            &doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            next,
        );
        check_held(&state_after(&mut session, at + 6400), &initial, &low);
        session.stop().unwrap();
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn restored_subchannel_meter_never_inherits_the_removed_peak() {
    for reference in [1, 8] {
        check_restored_meter(reference);
    }
}

fn check_restored_meter(reference: u32) {
    let root = Capture::new();
    let mut doc = study_delay_at_reference(RATE, reference);
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let level = doc.mixer_control_parameter_id(&source.id, None).unwrap();
    let channel = &plan
        .controls
        .iter()
        .find(|c| c.parameter_id == level)
        .unwrap()
        .channel;
    let (mut session, low, initial) = launch_delay(&root, "rekey.pcm", &score, &plan, &startup);
    // Both lanes have the same absolute wet gain after the asymmetric
    // source and delay. The source runs at -3 dB and the Subchannel at -6.
    let expected = 0.12_f32 * 10_f32.powf(-9. / 20.) * 0.5 * 0.125 / reference as f32;
    let calibrated = |lanes: &[[f32; 3]]| {
        lanes.iter().all(|lane| {
            (lane[1] / expected - 1.).abs() < 0.02
                && (lane[0] / expected - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.05
        })
    };
    let sounding = wait(&mut session, |state| {
        (state.frame >= frame(&initial) + 6400 && state.meters.is_some()).then_some(state)
    });
    check_held(&sounding, &initial, &low);
    let initial_meter = &sounding.meters.as_ref().unwrap().lanes[2..4];
    assert!(
        calibrated(initial_meter),
        "reference {reference}, expected peak {expected}, observed {initial_meter:?}"
    );
    let deletion = apply_edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: sub.id.clone(),
        },
    );
    let off = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    // Silence the source while the compiled branch is absent. A stock
    // accumulator may retain the last loud sample across the entire gap.
    session
        .write_controls(vec![(channel.clone(), -96.)])
        .unwrap();
    state_after(&mut session, off + 9600);
    doc.replay(&deletion.inverse).unwrap();
    adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut windows = 0;
    let mut hearing_again = false;
    while !hearing_again {
        let (state, extra) = session.observe_clips_with_meters().unwrap();
        check_held(&state, &initial, &low);
        let extra = extra.expect("missing Subchannel binding");
        assert_eq!(extra.bindings.len(), 1);
        assert_eq!(extra.bindings[0].owner, sub.id);
        assert!(extra.bindings[0].incarnation > startup.graph.strips[1].incarnation);
        if let Some(window) = extra.window {
            assert_eq!(window.lanes.len(), 2);
            if windows < 4 {
                assert!(
                    window.lanes.iter().flatten().all(|v| *v < 0.00001),
                    "{window:?}"
                );
                windows += 1;
                if windows == 4 {
                    session
                        .write_controls(vec![(channel.clone(), source.level)])
                        .unwrap();
                }
            } else {
                hearing_again = calibrated(&window.lanes);
            }
        }
        assert!(
            Instant::now() < deadline,
            "only {windows} quiet windows or signal never returned"
        );
        thread::sleep(Duration::from_millis(5));
    }
    session.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn saved_send_preview_before_first_routing_receipt_allows_removal() {
    let root = Capture::new();
    let mut doc = study_delay(RATE);
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let (mut session, low, initial) = launch_delay(&root, "preview.pcm", &score, &plan, &startup);
    let controls = session.confirmed_dynamic_routes().unwrap();
    let [send] = controls.as_ref() else { panic!() };
    session.write_dynamic_mixer_control(send, 0.25).unwrap();
    session
        .write_dynamic_mixer_control(send, startup.graph.sends[0].amount)
        .unwrap();
    let target = doc.mixer_snapshot().channels[1].id.clone();
    apply_edit(&mut doc, MixerEdit::RemoveSubchannel { target });
    let at = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    let state = wait(&mut session, |state| {
        (state.frame >= at + 3200).then_some(state)
    });
    check_held(&state, &initial, &low);
    session.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn removing_the_sounding_subchannel_retargets_its_send_and_undo_starts_empty() {
    let root = Capture::new();
    let path = "subchannel.pcm";
    let mut doc = study_delay(RATE);
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let (mut session, low, initial) = launch_delay(&root, path, &score, &plan, &startup);
    let start = frame(&initial);
    state_after(&mut session, start + 6400);
    let original = doc.mixer_snapshot();
    let [source, sub, master] = original.channels.as_slice() else {
        panic!()
    };
    let remove = || MixerEdit::RemoveSubchannel {
        target: sub.id.clone(),
    };
    let publish = |session: &mut EngineSession, doc: &ProjectDocument| {
        session.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    // An unrelated edit cannot ride the retarget. Undo all the way back
    // before issuing a fresh removal.
    let deletion = apply_edit(&mut doc, remove());
    let amount = apply_edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.75,
        },
    );
    assert!(matches!(
        publish(&mut session, &doc),
        Err(DeliveryError::InvalidInput(_))
    ));
    doc.replay(&amount.inverse).unwrap();
    assert!(matches!(
        publish(&mut session, &doc),
        Err(DeliveryError::Unsupported)
    ));
    doc.replay(&deletion.inverse).unwrap();
    assert!(publish(&mut session, &doc).unwrap().is_none());

    let change = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
        let old = session.confirmed_dynamic_routes().unwrap();
        let at = adopt(
            session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        assert_eq!(at % BLOCK, 0);
        let current = session.confirmed_dynamic_routes().unwrap();
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].target(), old[0].target());
        assert!(matches!(
            session.write_dynamic_mixer_control(&old[0], 0.125),
            Err(DeliveryError::Fenced)
        ));
        let state = wait(session, |state| {
            (state.frame >= at + 6400 && state.meters.is_some()).then_some(state)
        });
        check_held(&state, &initial, &low);
        assert_eq!(state.meters.unwrap().lanes.len(), 6);
        at as usize
    };
    let mut cycles = [(0, 0); 2];
    let mut removal = apply_edit(&mut doc, remove());
    for (i, pair) in cycles.iter_mut().enumerate() {
        let reduced = doc.mixer_snapshot();
        assert_eq!(reduced.channels.len(), 2);
        let send = &reduced.channels[0].post[0];
        assert_eq!(send.id, source.post[0].id);
        assert_eq!(
            send.send.as_ref().unwrap().destination.as_ref(),
            Some(&master.id)
        );
        let off = change(&mut session, &doc, 2 * i as u64 + 1);
        let redo = doc.replay(&removal.inverse).unwrap();
        assert_eq!(doc.mixer_snapshot(), original);
        let on = change(&mut session, &doc, 2 * i as u64 + 2);
        *pair = (off, on);
        if i == 0 {
            removal = doc.replay(&redo.inverse).unwrap();
        }
    }
    let muted = apply_edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: sub.id.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let closed = change(&mut session, &doc, 5);
    doc.replay(&muted.inverse).unwrap();
    let reopened = change(&mut session, &doc, 6);
    session.stop().unwrap();
    check_subchannel(&root.0.join(path), start as usize, cycles, closed, reopened);
}

fn check_subchannel(
    path: &Path,
    start: usize,
    cycles: [(usize, usize); 2],
    closed: usize,
    reopened: usize,
) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    assert!(frames.len() >= reopened + 3200 && reopened >= closed + 3200);
    assert!(cycles[1].0 > cycles[0].1 + 3200);
    // The source fader is -3 dB and Master is -6 dB. Only the
    // original wet path also passes the -6 dB Subchannel fader.
    let sub = 10f64.powf(-6. / 20.);
    for (lane, scale, lag, gain) in [(0usize, 1., 624, 0.125), (1, 0.5, 912, -0.25)] {
        let direct = |n: usize| {
            let phase = std::f64::consts::TAU * 220. * (n - start) as f64 / f64::from(RATE);
            0.12 * scale * 10f64.powf(-9. / 20.) * phase.sin()
        };
        let sample =
            |n: usize| f64::from_le_bytes(frames[n][lane * 8..lane * 8 + 8].try_into().unwrap());
        let wet = |n| direct(n - lag) * 0.5 * sub * gain;
        let ramp = |age: usize| age.min(479) as f64 / 479.;
        // The rejected compound edit and its recovery must leave the
        // original wet signal uninterrupted right up to adoption.
        for n in start + lag..cycles[0].0 {
            assert!(
                (sample(n) - direct(n) - wet(n)).abs() < 1e-4,
                "lane {lane} at {n}"
            );
        }
        for (off, on) in cycles {
            assert!(off > start + lag + 1024 && on > off + 3200 && closed > on + 3200);
            let raw = |n| {
                if n < off || n >= on + lag {
                    direct(n) + wet(n)
                } else if n < on {
                    // No remaining Subchannel tail. The Post Send now adds
                    // half the source directly to the Master input.
                    direct(n) * 1.5
                } else {
                    // The new delay fades from unprocessed input into
                    // silence, then emits its own first stereo echoes.
                    direct(n) * (1. + 0.5 * sub * (1. - ramp(n - on)))
                }
            };
            for n in off - 1024..on + 3200 {
                let mut expected = raw(n);
                for boundary in [off, on] {
                    if (boundary..boundary + 480).contains(&n) {
                        expected += (raw(boundary - 1) - raw(boundary)) * (1. - ramp(n - boundary));
                    }
                }
                assert!(
                    (sample(n) - expected).abs() < 1e-4,
                    "lane {lane} at {n} ({off}, {on}): {} vs {expected}",
                    sample(n)
                );
            }
            let first = (on + 480..on + lag + 8)
                .find(|&n| (sample(n) - direct(n)).abs() > 1e-4)
                .unwrap();
            assert!(
                (on + lag..=on + lag + 6).contains(&first),
                "lane {lane} first echo at {} after Undo, expected {lag}",
                first - on
            );
        }
        for age in 1024..3200 {
            assert!((sample(closed + age) - direct(closed + age)).abs() < 1e-4);
            let n = reopened + age;
            assert!((sample(n) - direct(n) - wet(n)).abs() < 1e-4);
        }
    }
}
