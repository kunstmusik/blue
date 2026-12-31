//! A dry source strip to Master, with no pan, inserts or automation.
use super::*;
use blue_data::project::{EnginePlan, MixerEdit};
use blue_host::engine::{EngineError, OrchestraApplied};

#[test]
fn refuse_missing_foreign_or_modified_mixer_writer_before_launch() {
    let doc = dry_score(1, 18);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    assert!(plan.has_mixer_writer());
    let config = || EngineConfig::new("missing-engine".into(), "missing-zmq".into());
    let refused = |result| {
        assert!(
            matches!(result, Err(EngineError::InvalidInput(_))),
            "{result:?}"
        );
    };
    refused(EngineSession::start_live_orchestra(config(), &plan, 1));
    let check = |other: &EnginePlan| {
        refused(EngineSession::start_live_orchestra_with_plan(
            config(),
            &plan,
            other,
            1,
        ));
    };
    check(&doc.to_realtime_engine_plan().unwrap());
    let mutations: [fn(&mut EnginePlan); 6] = [
        |p| p.revision += 1,
        |p| p.controls.swap(0, 1),
        |p| p.controls[0].owner.push('x'),
        |p| p.controls[1].value = 0.,
        |p| p.playback.mixer_gate_bindings = None,
        |p| {
            p.playback
                .mixer_gate_bindings
                .as_mut()
                .unwrap()
                .signature
                .push('x')
        },
    ];
    for mutate in mutations {
        let mut other = writer.clone();
        mutate(&mut other);
        check(&other);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn held_and_revised_attacks_share_the_fader_and_gate_until_release_pcm() {
    let mut doc = dry_score(1, 18);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    let source = doc.mixer_snapshot().channels.remove(0).id;
    let signature = &writer
        .playback
        .mixer_gate_bindings
        .as_ref()
        .unwrap()
        .signature;
    let mut state = writer.running_state(&doc).unwrap();
    let root = CaptureDirectory::new();
    let path = root.0.join("mixer-voice.pcm");
    let mut session =
        EngineSession::start_live_orchestra_with_plan(root.config(&path), &startup, &writer, 1)
            .unwrap();
    let first = wait_beat(&mut session, 1.);
    let original = startup.authored_body();
    change_body(
        &mut doc,
        original.replace("aTone poscil", "aBad linseg 0, aEnv, 1\naTone poscil"),
    );
    let bad = startup.prepare_replacement(&doc, false).unwrap();
    assert!(matches!(
        session.replace_orchestra(bad),
        Err(DeliveryError::Rejected(_))
    ));
    assert_eq!(
        session
            .scheduled_state()
            .unwrap()
            .orchestra
            .unwrap()
            .sounding_request,
        0
    );

    change_body(&mut doc, original.replace("p5, p4", "p5 * 0.5, p4 + 550"));
    let candidate = startup.prepare_replacement(&doc, false).unwrap();
    let OrchestraApplied::Applied {
        request,
        frame: applied,
        ..
    } = session.replace_orchestra(candidate).unwrap()
    else {
        panic!("Corrected body did not apply")
    };
    assert!(applied >= first.frame && applied < first.origin_frame + frame(9.) as u64);

    let mut edit = |beat, edit| {
        wait_beat(&mut session, beat);
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        let next = writer.running_state(&doc).unwrap();
        let update = state.update_to(&next).unwrap();
        state = next;
        if let Some(gates) = update.gates {
            assert!(update.values.is_empty());
            session.publish_gates(signature.clone(), gates).unwrap();
        } else {
            let [level] = update.values.as_slice() else {
                panic!("Expected one source level")
            };
            session
                .write_controls(vec![(level.channel.clone(), level.value)])
                .unwrap();
        }
    };
    edit(
        11.,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -9.,
        },
    );
    for (beat, muted) in [(13., true), (15., false)] {
        edit(
            beat,
            MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(muted),
                solo: None,
            },
        );
    }
    let last = wait_beat(&mut session, 22.);
    assert_eq!(last.run_token, first.run_token);
    assert_eq!(last.origin_frame, first.origin_frame);
    assert_eq!(last.orchestra.unwrap().sounding_request, request);
    session.stop().unwrap();

    let held = startup.score().events[0].pfields[3];
    let later = startup.score().events[1].pfields[3];
    // The strip starts at -3 dB and moves to -9 dB. Master stays at -6 dB.
    let initial = 0.12 * 10_f64.powf(-9. / 20.);
    let reduced = 0.12 * 10_f64.powf(-15. / 20.);
    for side in 0..2 {
        let pcm = read_channel(&path, side);
        let pcm = &pcm[first.origin_frame as usize..];
        for (beat, old, new) in [
            (0.2, initial, 0.),
            (7., initial, 0.),
            (10., initial, initial * 0.5),
            (12., reduced, reduced * 0.5),
            (14., 0., 0.),
            (16., reduced, reduced * 0.5),
            (19., 0., reduced * 0.5),
            (21.2, 0., 0.),
        ] {
            for (pitch, expected) in [
                (held, old),
                (held + 550., 0.),
                (later, 0.),
                (later + 550., new),
            ] {
                let actual = gain(pcm, frame(beat), 0.12, pitch);
                assert!(
                    (actual - expected).abs() < 0.001,
                    "side {side} beat {beat} {pitch} Hz: {actual} vs {expected}"
                );
            }
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn sparse_live_assignment_matches_scheduled_mixer_first_block_and_phase_pcm() {
    let doc = dry_score(2, 1);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let score = doc.prepare_scheduled_score().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    let root = CaptureDirectory::new();
    let ordinary = root.0.join("sparse-scheduled.pcm");
    let live = root.0.join("sparse-live.pcm");
    let scheduled_origin = record_attack(
        EngineSession::start_scheduled_with_plan(root.config(&ordinary), &score, &writer, 1)
            .unwrap(),
    );
    let live_origin = record_attack(
        EngineSession::start_live_orchestra_with_plan(root.config(&live), &plan, &writer, 2)
            .unwrap(),
    );

    assert_same_attack(&ordinary, scheduled_origin, &live, live_origin);
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn reject_live_orchestra_meter_requests_before_launch() {
    let doc = dry_score(1, 18);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    for shared in [true, false] {
        let mut config = EngineConfig::new("missing-engine".into(), "missing-zmq".into());
        config.shared_meters = shared.then(|| "1:2:source,master".into());
        config.project = Some(blue_host::engine::ProjectOutput {
            meter_manifest: (!shared).then(|| "1:2:source,master".into()),
        });
        let result = EngineSession::start_live_orchestra_with_plan(config, &plan, &writer, 1);
        assert!(
            matches!(
                result,
                Err(EngineError::UnsupportedCapability(
                    "Live Orchestra requires Score playback without meter bindings"
                ))
            ),
            "{result:?}"
        );
    }
}
