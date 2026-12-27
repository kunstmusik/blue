//! The address a gesture captured must identify the same sounding owner.
use super::*;
use blue_data::project::DynamicMixerKind;
use blue_host::engine::DynamicMixerControl;

fn binding(audio: &Capture, owner: &str) -> DynamicMixerControl {
    let bindings = audio.run.confirmed_dynamic_routes().unwrap();
    bindings
        .iter()
        .find(|entry| entry.target().owner == owner)
        .unwrap()
        .clone()
}

fn sample(audio: &mut Capture, name: &'static str, scale: f64) {
    let state = audio.run.state().unwrap();
    assert_eq!(state.pass_id, Some(audio.pass));
    let start = master_windows(&mut audio.run, state.sample_frames);
    audio.changes.push((name, start, scale));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn dynamic_previews_restore_both_lanes_and_fence_reincarnated_targets() {
    let mut doc = held(false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let dry = level(-6.);
    let mut audio = Capture::start(&doc, dry, false);
    assert!(audio.run.confirmed_dynamic_routes().unwrap().is_empty());

    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -9.,
        },
    );
    let tap = add_send(&mut doc, &source, MixerTap::Pre, &room, 0.25);
    let wet = dry + 0.25 * level(-9.);
    audio.adopt(&doc, "new Subchannel and Send", wet);
    let old_room = binding(&audio, &room);
    let old_tap = binding(&audio, &tap);

    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: tap.clone(),
        },
    );
    audio.adopt(&doc, "remove Send", dry);
    let deleted = edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.clone(),
        },
    );
    audio.adopt(&doc, "remove Subchannel", dry);
    assert!(audio.run.confirmed_dynamic_routes().unwrap().is_empty());
    doc.replay(&deleted.inverse).unwrap();
    audio.adopt(&doc, "restore Subchannel", dry);
    doc.replay(&removed.inverse).unwrap();
    audio.adopt(&doc, "restore Send", wet);

    let revision = doc.revision();
    let fader = binding(&audio, &room);
    let send = binding(&audio, &tap);
    assert_eq!(audio.run.confirmed_dynamic_routes().unwrap().len(), 2);
    assert_eq!(fader.target().kind, DynamicMixerKind::Level);
    assert_eq!(send.target().kind, DynamicMixerKind::Send);
    for (old, new) in [(&old_room, &fader), (&old_tap, &send)] {
        assert_eq!(old.target().token, new.target().token);
        assert_eq!(old.target().owner, new.target().owner);
        assert_ne!(old.target().incarnation, new.target().incarnation);
        assert!(matches!(
            audio.run.write_dynamic_mixer_control(old, 0.),
            Err(DeliveryError::Fenced)
        ));
    }
    for (target, value) in [
        (&fader, f64::NEG_INFINITY),
        (&fader, 13.),
        (&fader, -97.),
        (&send, f64::NAN),
        (&send, 1.1),
        (&send, -0.1),
    ] {
        assert!(matches!(
            audio.run.write_dynamic_mixer_control(target, value),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    sample(&mut audio, "refused writes", wet);
    audio.run.write_dynamic_mixer_control(&fader, -3.).unwrap();
    sample(&mut audio, "preview level", dry + 0.25 * level(-3.));
    audio.run.write_dynamic_mixer_control(&send, 0.5).unwrap();
    sample(&mut audio, "preview both", dry + 0.5 * level(-3.));
    audio
        .run
        .write_dynamic_mixer_control(&fader, fader.target().amount)
        .unwrap();
    sample(&mut audio, "restore level", dry + 0.5 * level(-9.));
    audio
        .run
        .write_dynamic_mixer_control(&send, send.target().amount)
        .unwrap();
    sample(&mut audio, "restore Send", wet);
    assert_eq!(doc.revision(), revision);
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn startup_send_handle_cannot_cross_an_identical_replay() {
    let doc = held(true);
    let tap = doc.mixer_snapshot().channels[0].post[0].id.clone();
    let gain = level(-6.) * level(-6.);
    let first = Capture::start(&doc, gain * 1.25, false);
    let old = binding(&first, &tap);
    first.verify();
    let mut second = Capture::start(&doc, gain * 1.25, false);
    let current = binding(&second, &tap);
    assert_eq!(old.target(), current.target());
    assert_eq!(second.run.confirmed_dynamic_routes().unwrap().len(), 1);
    assert!(matches!(
        second.run.write_dynamic_mixer_control(&old, 0.),
        Err(DeliveryError::Fenced)
    ));
    sample(&mut second, "foreign pass", gain * 1.25);
    second
        .run
        .write_dynamic_mixer_control(&current, 0.5)
        .unwrap();
    sample(&mut second, "current pass", gain * 1.5);
    second.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn balance_is_distinct_from_level_and_cannot_follow_a_reused_slot() {
    let xml = include_str!("../../../../../fixtures/automation-gain.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="true" panLawDb="-3">"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "balance.blue", "balance").ok);
    let mut audio = Capture::start(&doc, 1., false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let mut previous: Option<DynamicMixerControl> = None;
    let mut balanced = None;
    for i in 0..2 {
        edit(&mut doc, MixerEdit::AddSubchannel {});
        let room = doc.mixer_snapshot().channels[1].id.clone();
        edit(
            &mut doc,
            MixerEdit::SetOutput {
                target: source.clone(),
                destination: room.clone(),
            },
        );
        audio.adopt(&doc, "center", 1.);
        let controls = audio.run.confirmed_dynamic_routes().unwrap();
        assert_eq!(controls.len(), 2);
        let find = |kind| controls.iter().find(|c| c.target().kind == kind).unwrap();
        let pan = find(DynamicMixerKind::Pan);
        let level = find(DynamicMixerKind::Level);
        assert_eq!(pan.target().amount, 0.5);
        assert_eq!(pan.target().owner, room);
        assert_eq!(level.target().owner, room);
        assert_ne!(pan.target().parameter_id, level.target().parameter_id);
        for invalid in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                audio.run.write_dynamic_mixer_control(pan, invalid),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        if let Some(old) = previous.replace(pan.clone()) {
            assert_eq!(old.target().token, pan.target().token);
            assert_ne!(old.target().owner, room);
            assert_ne!(old.target().incarnation, pan.target().incarnation);
            assert!(matches!(
                audio.run.write_dynamic_mixer_control(&old, 0.),
                Err(DeliveryError::Fenced)
            ));
            sample(&mut audio, "replacement still centered", 1.);
            let hold = || blue_host::engine::Curve {
                kind: blue_host::engine::CurveKind::Linear,
                resolution: "-1".into(),
                points: vec![(0., 0.25), (10., 0.25)],
            };
            assert!(matches!(
                audio.run.set_dynamic_mixer_automation(&old, Some(hold())),
                Err(DeliveryError::Fenced)
            ));
            audio
                .run
                .set_dynamic_mixer_automation(pan, Some(hold()))
                .unwrap();
            let now = audio.run.state().unwrap().sample_frames;
            balanced = Some(master_windows(&mut audio.run, now));
            audio.run.set_dynamic_mixer_automation(pan, None).unwrap();
            sample(&mut audio, "Balance released", 1.);
        }
        if i == 0 {
            edit(&mut doc, MixerEdit::RemoveSubchannel { target: room });
            audio.adopt(&doc, "removed", 1.);
        }
    }
    audio.verify_with(|pcm| {
        let rms = stereo_rms(pcm, balanced.unwrap());
        for (lane, amplitude) in [0.16, 0.04].into_iter().enumerate() {
            let expected = amplitude * level(-6.) / std::f64::consts::SQRT_2;
            assert!((rms[lane] - expected).abs() < 1e-4, "Balance {rms:?}");
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn held_send_uses_the_running_clock_and_resumes_its_stored_amount() {
    use blue_host::engine::{AutomationUpdate, Curve, CurveKind};
    let mut doc = held(false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let dry = level(-6.);
    let mut audio = Capture::start(&doc, dry, false);

    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let tap = add_send(&mut doc, &source, MixerTap::Pre, &room, 0.25);
    audio.adopt(&doc, "stored Send", dry + 0.25);
    let send = binding(&audio, &tap);
    let curve = |amount| Curve {
        kind: CurveKind::Step,
        resolution: "-1".into(),
        // Already past the step at install. A restarted clock would
        // produce silence on the wet path in the measured window.
        points: vec![(0., 0.), (0.2, amount), (10., amount)],
    };
    audio
        .run
        .set_dynamic_mixer_automation(&send, Some(curve(0.5)))
        .unwrap();
    sample(&mut audio, "installed", dry + 0.5);
    assert!(matches!(
        audio.run.write_dynamic_mixer_control(&send, 0.),
        Err(DeliveryError::Rejected(_))
    ));
    let name = format!(
        "blue_route_send_{}_{}",
        send.target().token,
        send.target().incarnation
    );
    assert!(matches!(
        audio.run.update_automations(vec![AutomationUpdate {
            channel: name,
            curve: curve(0.)
        }]),
        Err(DeliveryError::InvalidInput(_))
    ));
    let delayed = Curve {
        kind: CurveKind::Linear,
        points: vec![(1., 0.), (2., 1.)],
        ..curve(0.)
    };
    let quantized = Curve {
        resolution: "0.6".into(),
        ..curve(1.)
    };
    for invalid in [curve(1.1), delayed, quantized] {
        assert!(matches!(
            audio.run.set_dynamic_mixer_automation(&send, Some(invalid)),
            Err(DeliveryError::InvalidInput(_))
        ));
        assert!(matches!(
            audio.run.write_dynamic_mixer_control(&send, 0.),
            Err(DeliveryError::Rejected(_))
        ));
    }
    sample(
        &mut audio,
        "refused curves preserve the installed amount",
        dry + 0.5,
    );
    for muted in [true, false] {
        edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: room.clone(),
                muted: Some(muted),
                solo: None,
            },
        );
        audio
            .run
            .publish_current_routing_and_effect(
                doc.live_mixer_routing_gates(&audio.startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
            .unwrap();
        sample(
            &mut audio,
            "Send across gate publication",
            if muted { dry } else { dry + 0.5 },
        );
    }
    assert!(matches!(
        audio.run.set_dynamic_mixer_automation(&send, None),
        Err(DeliveryError::Fenced)
    ));
    let send = binding(&audio, &tap);
    assert!(matches!(
        audio.run.write_dynamic_mixer_control(&send, 0.),
        Err(DeliveryError::Rejected(_))
    ));
    let fader = binding(&audio, &room);
    audio
        .run
        .set_dynamic_mixer_automation(&fader, Some(curve(-6.)))
        .unwrap();
    sample(&mut audio, "independent level", dry + 0.5 * level(-6.));
    audio
        .run
        .set_dynamic_mixer_automation(&send, Some(curve(0.75)))
        .unwrap();
    sample(&mut audio, "updated", dry + 0.75 * level(-6.));
    audio.run.set_dynamic_mixer_automation(&send, None).unwrap();
    sample(&mut audio, "released", dry + 0.25 * level(-6.));
    audio
        .run
        .set_dynamic_mixer_automation(&fader, None)
        .unwrap();
    sample(&mut audio, "restored level", dry + 0.25);
    audio.run.write_dynamic_mixer_control(&send, 0.).unwrap();
    assert!(matches!(
        audio.run.set_dynamic_mixer_automation(&send, None),
        Err(DeliveryError::Fenced)
    ));
    sample(&mut audio, "manual", dry);
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn parallel_route_requires_a_confirmed_send_and_preserves_its_completed_curve() {
    use blue_data::project::{AutomationEdit, ProjectOperation};
    use blue_host::engine::{Curve, CurveKind};

    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start(&doc, dry, false);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let tap = add_send(&mut doc, &source.id, MixerTap::Pre, &room.id, 0.25);
    audio.adopt(&doc, "manual Send", dry + 0.25);
    let send = binding(&audio, &tap);
    let id = send.target().parameter_id.clone();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let assignment = doc.automation_patch(
        layer.clone(),
        AutomationEdit::Assign {
            owner: tap.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(assignment))
        .unwrap()
        .unwrap();
    let publish = |audio: &mut Capture, doc: &ProjectDocument| {
        let proposal = doc
            .live_mixer_routing_with_automation(&audio.startup, &audio.plan)
            .unwrap();
        audio
            .run
            .publish_current_routing_and_effect(proposal, Arc::new(AtomicU32::new(doc.revision())))
    };

    // Identical wire graph, but no installation. Refusal must preserve the handle.
    assert!(matches!(
        publish(&mut audio, &doc),
        Err(DeliveryError::Rejected(_))
    ));
    let completed = |amount| Curve {
        kind: CurveKind::Step,
        resolution: "-1".into(),
        points: vec![(0., 0.), (0.01, amount)],
    };
    audio
        .run
        .set_dynamic_mixer_automation(&send, Some(completed(0.5)))
        .unwrap();
    sample(&mut audio, "completed curve", dry + 0.5);
    assert!(publish(&mut audio, &doc).unwrap().is_none());

    // The token is unchanged but the destination is different.
    let moved = edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: tap.clone(),
            destination: master.id,
        },
    );
    assert!(matches!(
        publish(&mut audio, &doc),
        Err(DeliveryError::Rejected(_))
    ));
    doc.replay(&moved.inverse).unwrap();
    sample(&mut audio, "refused destination", dry + 0.5);

    let parallel = add_send(&mut doc, &source.id, MixerTap::Post, &room.id, 0.125);
    let applied = publish(&mut audio, &doc).unwrap().unwrap();
    assert_eq!(applied.audible_revision, 2);
    let both = dry * 1.125;
    sample(&mut audio, "parallel Send", both + 0.5);
    assert!(matches!(
        audio.run.set_dynamic_mixer_automation(&send, None),
        Err(DeliveryError::Fenced)
    ));
    let current = binding(&audio, &tap);
    assert_eq!(send.target(), current.target());
    assert!(matches!(
        audio.run.write_dynamic_mixer_control(&current, 0.),
        Err(DeliveryError::Rejected(_))
    ));
    audio
        .run
        .set_dynamic_mixer_automation(&current, Some(completed(0.75)))
        .unwrap();
    sample(&mut audio, "updated curve", both + 0.75);
    let sibling = binding(&audio, &parallel);
    audio.run.write_dynamic_mixer_control(&sibling, 0.).unwrap();
    sample(&mut audio, "manual sibling", dry + 0.75);
    audio
        .run
        .write_dynamic_mixer_control(&sibling, 0.125)
        .unwrap();

    let removal = doc.automation_patch(layer, AutomationEdit::Remove { owner: tap, id });
    doc.submit(ProjectOperation::Automation(removal))
        .unwrap()
        .unwrap();
    // A strict candidate cannot omit a still-held control, even as a no-op.
    let strict = doc.live_mixer_routing_update(&audio.startup).unwrap();
    assert!(matches!(
        audio
            .run
            .publish_current_routing_and_effect(strict, Arc::new(AtomicU32::new(doc.revision()))),
        Err(DeliveryError::Rejected(_))
    ));
    sample(&mut audio, "still held", both + 0.75);
    audio
        .run
        .set_dynamic_mixer_automation(&current, None)
        .unwrap();
    sample(&mut audio, "manual handback", both + 0.25);
    audio.verify();
}
