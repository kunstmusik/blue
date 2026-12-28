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
    audio.changes.push((name, start, [scale; 2]));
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn indexed_gain_cannot_cross_an_active_send_until_explicit_handback() {
    use blue_data::project::{AutomationEdit, ProjectOperation};
    use blue_host::engine::{Curve, CurveKind};

    let mut doc = held(false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source.clone(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Half".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let gain = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let dry = level(-6.);
    let direct = dry * 0.5;
    let mut audio = Capture::start_with(&doc, direct, false, true);
    // Score automation can own a new Send, never the saved manual Send.
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let tap = add_send(&mut doc, &source, MixerTap::Post, &room, 0.25);
    audio.adopt(&doc, "both paths halved", direct * 1.25);
    let send = binding(&audio, &tap);
    let id = send.target().parameter_id.clone();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let assign = doc.automation_patch(
        layer.clone(),
        AutomationEdit::Assign {
            owner: tap.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(assign))
        .unwrap()
        .unwrap();
    let curve = |amount| Curve {
        kind: CurveKind::Step,
        resolution: "-1".into(),
        points: vec![(0., amount), (10., amount)],
    };
    audio
        .run
        .set_dynamic_mixer_automation(&send, Some(curve(0.5)))
        .unwrap();
    let publish = |audio: &mut Capture, doc: &ProjectDocument| {
        let proposal = doc
            .live_mixer_routing_with_automation(&audio.startup, &audio.plan)
            .unwrap();
        audio
            .run
            .publish_current_routing_and_effect(proposal, Arc::new(AtomicU32::new(doc.revision())))
    };
    assert!(publish(&mut audio, &doc).unwrap().is_none());
    sample(&mut audio, "active before move", direct * 1.5);

    // The Post Send stays at index zero. Only its upstream processor
    // changes, so checking the tap, position and token alone is insufficient.
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: gain.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[0].post[0].id, tap);
    assert!(matches!(
        publish(&mut audio, &doc),
        Err(DeliveryError::Rejected(reason)) if reason.contains("routing site")
    ));
    sample(&mut audio, "refused crossing", direct * 1.5);
    assert!(matches!(
        audio.run.write_dynamic_mixer_control(&send, 0.),
        Err(DeliveryError::Rejected(_))
    ));
    audio
        .run
        .set_dynamic_mixer_automation(&send, Some(curve(0.75)))
        .unwrap();
    sample(&mut audio, "same curve owner after refusal", direct * 1.75);

    let remove = doc.automation_patch(
        layer,
        AutomationEdit::Remove {
            owner: tap.clone(),
            id,
        },
    );
    doc.submit(ProjectOperation::Automation(remove))
        .unwrap()
        .unwrap();
    let retry = |audio: &mut Capture, doc: &ProjectDocument| {
        let proposal = doc.live_mixer_routing_update(&audio.startup).unwrap();
        audio
            .run
            .publish_current_routing_and_effect(proposal, Arc::new(AtomicU32::new(doc.revision())))
    };
    assert!(matches!(
        retry(&mut audio, &doc),
        Err(DeliveryError::Rejected(_))
    ));
    audio.run.set_dynamic_mixer_automation(&send, None).unwrap();
    sample(&mut audio, "manual before retry", direct * 1.25);
    // Handback alone does not authorize replay of a refused revision.
    assert!(matches!(
        retry(&mut audio, &doc),
        Err(DeliveryError::InvalidInput(_))
    ));
    let reverted = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: gain,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    assert!(retry(&mut audio, &doc).unwrap().is_none());
    doc.replay(&reverted.inverse).unwrap();
    let applied = retry(&mut audio, &doc).unwrap().unwrap();
    assert_eq!(applied.audible_revision, 2);
    sample(&mut audio, "only direct path halved", direct + dry * 0.25);
    assert!(matches!(
        audio.run.write_dynamic_mixer_control(&send, 0.),
        Err(DeliveryError::Fenced)
    ));
    let current = binding(&audio, &tap);
    assert_eq!(send.target(), current.target());
    audio
        .run
        .write_dynamic_mixer_control(&current, 0.5)
        .unwrap();
    sample(&mut audio, "manual after retry", direct + dry * 0.5);
    audio.verify();
}

fn unsupported_master_insert(doc: &mut ProjectDocument) -> blue_data::project::ProjectChange {
    let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    edit(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Unsupported".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 + ain2 * 0.5\naout2 = ain2".into(),
                comments: String::new(),
            }],
        },
    )
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn indexed_send_closure_retains_the_confirmed_rack_until_correction() {
    let mut doc = held(true);
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let tap = source.post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Half".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let direct = 0.5 * level(-6.) * level(-6.);
    let mut audio = Capture::start_with(&doc, direct * 1.25, false, true);
    let sibling = add_send(&mut doc, &source.id, MixerTap::Pre, &master.id, 0.125);
    let mut parallel = doc.live_mixer_routing_update(&audio.startup).unwrap();
    let initial = audio.startup.dynamic_owners().unwrap();
    let installed = parallel.resolve_dynamic(&initial, 256, 1024).unwrap();
    audio.adopt(&doc, "additional path", direct * 1.25 + 0.0625);
    let old = binding(&audio, &sibling);
    let invalid = unsupported_master_insert(&mut doc);
    let disable = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: tap.clone(),
            enabled: false,
        },
    );
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let closure = doc
        .live_mixer_send_closure(&audio.startup, &installed)
        .unwrap();
    assert!(closure.send_closure() && closure.gates_only() && closure.retain_effect());
    let mut projection = closure.clone();
    let closed = projection.resolve_dynamic(&installed, 256, 1024).unwrap();
    let applied = audio
        .run
        .publish_current_routing_and_effect(closure, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
        .unwrap();
    assert_eq!(applied.audible_revision, 2);
    sample(&mut audio, "only original Send closes", direct + 0.0625);
    assert!(matches!(
        audio.run.write_dynamic_mixer_control(&old, 0.),
        Err(DeliveryError::Fenced)
    ));
    let current = binding(&audio, &sibling);
    assert_eq!(old.target(), current.target());
    audio
        .run
        .write_dynamic_mixer_control(&current, 0.5)
        .unwrap();
    sample(&mut audio, "sibling still independent", direct + 0.25);
    audio
        .run
        .write_dynamic_mixer_control(&current, 0.125)
        .unwrap();

    doc.replay(&disable.inverse).unwrap();
    assert!(
        doc.live_mixer_send_closure(&audio.startup, &closed)
            .is_err()
    );
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    sample(&mut audio, "invalid insert cannot reopen", direct + 0.0625);
    doc.replay(&invalid.inverse).unwrap();
    let restored = doc.live_mixer_routing_update(&audio.startup).unwrap();
    let applied = audio
        .run
        .publish_current_routing_and_effect(restored, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
        .unwrap();
    assert_eq!(applied.audible_revision, 3);
    sample(
        &mut audio,
        "corrected graph reopens",
        direct * 1.25 + 0.0625,
    );
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn indexed_send_closure_cannot_steal_an_installed_writer() {
    use blue_host::engine::{Curve, CurveKind};
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let tap = add_send(&mut doc, &source.id, MixerTap::Pre, &room.id, 0.25);
    let sibling = add_send(&mut doc, &source.id, MixerTap::Post, &room.id, 0.125);
    let parallel = dry * 1.125;
    let installed = doc
        .live_mixer_routing_update(&audio.startup)
        .unwrap()
        .resolve_dynamic(&audio.startup.dynamic_owners().unwrap(), 256, 1024)
        .unwrap();
    audio.adopt(&doc, "manual", parallel + 0.25);
    let send = binding(&audio, &tap);
    unsupported_master_insert(&mut doc);
    let disabled = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: tap,
            enabled: false,
        },
    );
    let closure = doc
        .live_mixer_send_closure(&audio.startup, &installed)
        .unwrap();
    // A lock can arrive after the UI prepared a manual closure.
    audio
        .run
        .set_dynamic_mixer_automation(
            &send,
            Some(Curve {
                kind: CurveKind::Step,
                resolution: "-1".into(),
                points: vec![(0., 0.5), (10., 0.5)],
            }),
        )
        .unwrap();
    let desired = Arc::new(AtomicU32::new(doc.revision()));
    assert!(
        matches!(audio.run.publish_current_routing_and_effect(closure.clone(),desired.clone()),
        Err(DeliveryError::Rejected(message)) if message.contains("automation"))
    );
    sample(&mut audio, "writer still owns Send", parallel + 0.5);
    audio.run.set_dynamic_mixer_automation(&send, None).unwrap();
    assert!(matches!(
        audio
            .run
            .publish_current_routing_and_effect(closure, desired),
        Err(DeliveryError::InvalidInput(_))
    ));
    sample(&mut audio, "handback does not retry", parallel + 0.25);

    // Disabling B leaves two differences. Undoing B leaves only A's
    // refused closure, but the new revision still belongs to B.
    let sibling_off = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: sibling.clone(),
            enabled: false,
        },
    );
    assert!(
        doc.live_mixer_send_closure(&audio.startup, &installed)
            .is_err()
    );
    doc.replay(&sibling_off.inverse).unwrap();
    assert!(
        doc.live_mixer_send_closure(&audio.startup, &installed)
            .is_err()
    );
    assert_eq!(binding(&audio, &sibling).target().amount, 0.125);
    sample(
        &mut audio,
        "sibling switches leave both paths sounding",
        parallel + 0.25,
    );

    let undo = doc.replay(&disabled.inverse).unwrap();
    assert!(
        doc.live_mixer_send_closure(&audio.startup, &installed)
            .is_err()
    );
    doc.replay(&undo.inverse).unwrap();
    let retry = doc
        .live_mixer_send_closure(&audio.startup, &installed)
        .unwrap();
    let applied = audio
        .run
        .publish_current_routing_and_effect(retry, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
        .unwrap();
    assert_eq!(applied.audible_revision, 2);
    sample(&mut audio, "fresh manual closure", parallel);
    audio.verify();
}
